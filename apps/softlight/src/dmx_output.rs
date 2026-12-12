//! The DMX output as the window sees it: off at launch (nothing lights up
//! by surprise), switched on and off by the user (the DMX button of the top
//! bar, or the Interfaces view: `DesignApp::toggle_dmx`), and switched off
//! when another show is put in place or softlight ends. While on, it is fed
//! new frames at every tick (`tick.rs`): in each frame of the window, and
//! from the playback thread every 20 ms when the window is slow, hidden or
//! held by a file dialog. The switch
//! follows the user alone, never the output's health, so a part that
//! failed never keeps the rest from being switched off. It drives two
//! kinds of outputs:
//! - the network: one Art-Net/sACN thread (`sl_engine::Output`), opened
//!   with the first network destination (never for a USB-only show) and
//!   again when the network card changes. One that failed waits for
//!   "Relancer le réseau" (`restart_network`), another card, or the
//!   output switched off and on;
//! - the USB DMX boxes: one thread per box that has a destination
//!   (`sl_engine::UsbOutput`), each opening its box again by itself when
//!   it is unplugged and plugged back. A box whose protocol changes gets a
//!   new thread once the old one has let go of it.
//!
//! Switching it off (or quitting) first cuts the light, keeping moving
//! heads where they are, so nodes and boxes are not left holding the last
//! look (many boxes repeat the last frame they got). A destination that is
//! removed gets the same treatment for a moment before it stops receiving.
//!
//! Everything here runs under the application's lock, on the window's
//! thread (the switch, the views) or the playback thread (`set_blackout`
//! and `sync`, in a tick): waits are bounded (the
//! light-cut wait, `DARK_WAIT_LIMIT`; the end of the boxes' threads,
//! `JOIN_WAIT`; the old network thread's dark frames, `DARK_BEFORE_STOP`,
//! when the network part opens again), and slower work happens on the
//! output threads.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sl_dmx::sacn::SacnSource;
use sl_engine::{BoxId, DEFAULT_RATE_HZ, Family, Frames, MAX_PORTS, Opener, Output, PortMap, Route, StatsSnapshot, Target, UniverseFrame, UsbError, UsbOutput, UsbRoute, UsbStart, UsbState};
use sl_show::OutputSettings;
use sl_usbdmx::Driver;

/// Name softlight gives itself in sACN.
const SOURCE_NAME: &str = "softlight";
/// sACN priority (100 is the standard default).
const PRIORITY: u8 = 100;
/// Time given to the network output to send its dark frames before
/// stopping (it sends one every 23 ms).
const DARK_BEFORE_STOP: Duration = Duration::from_millis(120);
/// Longest wait for USB boxes to send their light-cut frame. Each box says
/// when it has: most take a few tens of ms, the slowest (a Velleman with a
/// full universe) about 0.75 s per frame.
const DARK_WAIT_LIMIT: Duration = Duration::from_millis(1500);
/// How long a removed network destination keeps receiving the look, light cut.
const FADE_FOR: Duration = Duration::from_millis(500);
/// How often the window checks whether the boxes have gone dark.
const DARK_CHECK_EVERY: Duration = Duration::from_millis(5);
/// Longest the window waits for the boxes' threads to end once the light
/// is cut. A thread still opening its box (listing devices, a box's hello:
/// up to about a second) ends in the background instead.
const JOIN_WAIT: Duration = Duration::from_millis(250);

/// Opens a box from its identity, with the protocol of its family.
type OpenBox = fn(&BoxId, Family) -> Result<Box<dyn Driver>, UsbError>;

/// The network part's state, for the bars and the Interfaces view. The
/// USB boxes have theirs, box by box ([`DmxOutput::usb_lines`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Switched off: nothing is sent.
    Off,
    /// The network thread is sending.
    Running {
        /// Frames sent during about the last second.
        frames_per_second: u64,
        /// Packets the system refused since the output started.
        errors: u64,
        /// Frames sent more than half a period late since it started.
        late: u64,
        /// Whether packets were refused during the last second: an old
        /// error does not keep the warning on for good.
        failing: bool,
    },
    /// The sending thread stopped by itself: the network light no longer
    /// follows.
    Stopped,
    /// The network part could not open.
    Failed(String),
    /// On, but no network part is open: the show has had no network
    /// destination since the output was switched on (it opens with the
    /// first one, and stays open until the output is switched off).
    Unused,
}

/// One USB box with a destination, as the Interfaces view shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbLine {
    /// The box, by its identity (not its COM port or USB socket).
    pub id: BoxId,
    /// Where its thread stands: opening, sending, waiting (and why), ended.
    pub state: UsbState,
    /// Frames written to the box per second (0 while it is not sending).
    pub frames_per_second: u64,
}

/// A box with at least one destination, and its thread.
#[derive(Debug)]
struct UsbBox {
    id: BoxId,
    /// The protocol it was opened with: another one means another thread.
    family: Family,
    /// Its sending thread.
    output: UsbOutput,
    /// Frames written at the last count, and when: for the rate shown.
    counted: (Instant, u64),
    /// The rate at the last count (`DmxOutput::usb_lines`).
    frames_per_second: u64,
}

impl UsbBox {
    /// Cuts its light and returns how many frames it had written then. The
    /// switch comes first: every frame counted after the mark plus one
    /// started after it, so it was dark.
    fn cut_light(&self) -> u64 {
        self.output.set_blackout(true);
        self.output.frames_sent()
    }

    /// Whether nothing lit of ours can stay on the box (the engine's rule,
    /// `UsbOutput::has_gone_dark`). A box that only failed a write is still
    /// powered and repeating its last frame: it is dark only once opened
    /// again and sent the cut look.
    fn has_gone_dark(&self, mark: u64) -> bool {
        self.output.has_gone_dark(mark)
    }
}

/// A box that lost its last destination (or changes protocol): kept until
/// it has sent the look with the light cut (or the limit passed), then its
/// thread is asked to stop and forgotten once ended.
#[derive(Debug)]
struct Closing {
    usb: UsbBox,
    /// Frames it had written when its light was cut.
    mark: u64,
    /// When its light was cut: the waits are counted from here.
    since: Instant,
    /// Its thread was asked to stop: it can no longer be taken back.
    stopping: bool,
}

/// A box wanted with a new thread (new destination, or another protocol),
/// with the outputs it sends.
type Wanted = (BoxId, (Family, PortMap));

/// Stops a box's thread without making the window wait for it: the thread
/// ends after the frame it is writing, or after the opening in progress.
/// If no thread can be made to wait for it, the window waits.
fn close_later(usb: UsbBox) {
    usb.output.request_stop();
    if usb.output.is_finished() {
        return; // dropped here, nothing to wait for
    }
    // On failure the closure, and the box with it, is dropped right here.
    let _detached = std::thread::Builder::new().name("softlight USB fermeture".to_owned()).spawn(move || drop(usb));
}

/// The DMX output, owned by the window (`DesignApp::dmx`).
#[derive(Debug)]
pub struct DmxOutput {
    /// Switched on by the user (each part may still have failed).
    on: bool,
    /// The network part's thread, once opened.
    output: Option<Output>,
    /// The card the network output was opened on.
    interface: Option<Ipv4Addr>,
    /// That card's own broadcast address (2.255.255.255 for 2.0.0.1/8),
    /// where Art-Net "diffusion" is sent: see [`directed`].
    broadcast: Option<Ipv4Addr>,
    /// The network routes as the engine has them (with fading destinations).
    engine_routes: Vec<Route>,
    /// The network destinations as the show last gave them.
    sent_routes: Vec<Route>,
    /// Network destinations just removed, and since when.
    fading: Vec<(Route, Instant)>,
    /// The USB destinations as last applied.
    sent_usb: Vec<UsbRoute>,
    /// Boxes with at least one destination, each with its thread.
    boxes: Vec<UsbBox>,
    /// Boxes that lost their last destination: light cut, closed soon.
    closing: Vec<Closing>,
    /// Boxes whose new thread waits for the closing one to let go of the
    /// box (a protocol change): opening it now would fail, and the message
    /// would blame another program.
    starting: Vec<Wanted>,
    /// How boxes are opened: `sl_usbdmx::open`, or a fake in tests.
    open_box: OpenBox,
    /// The emergency blackout as the window last set it: given to every
    /// thread started later.
    blackout: bool,
    /// Why the network part could not open.
    error: Option<String>,
    /// Why a box's thread could not start (the system refused a thread).
    usb_error: Option<String>,
    /// Last statistics read and when, to compute frames per second.
    last_stats: Option<(Instant, StatsSnapshot)>,
    /// The network rate at the last count (`status`).
    frames_per_second: u64,
    /// Packets refused during the last second counted.
    failing: bool,
}

impl Default for DmxOutput {
    fn default() -> Self {
        Self::with_opener(sl_usbdmx::open)
    }
}

impl DmxOutput {
    /// An output that opens USB boxes with `open_box` (tests use a fake).
    #[must_use]
    pub fn with_opener(open_box: OpenBox) -> Self {
        Self {
            on: false,
            output: None,
            interface: None,
            broadcast: None,
            engine_routes: Vec::new(),
            sent_routes: Vec::new(),
            fading: Vec::new(),
            sent_usb: Vec::new(),
            boxes: Vec::new(),
            closing: Vec::new(),
            starting: Vec::new(),
            open_box,
            blackout: false,
            error: None,
            usb_error: None,
            last_stats: None,
            frames_per_second: 0,
            failing: false,
        }
    }

    /// Whether the user switched the output on (a part may have failed
    /// since: see [`DmxOutput::is_healthy`]). The DMX button is a switch on
    /// this alone, so the output can always be switched off.
    #[must_use]
    pub const fn is_on(&self) -> bool {
        self.on
    }

    /// Whether the network part is down while the show has network
    /// destinations: it could not open, or its thread stopped by itself.
    /// [`DmxOutput::restart_network`] opens it again.
    #[must_use]
    pub fn network_down(&self) -> bool {
        self.on && !self.sent_routes.is_empty() && !self.output.as_ref().is_some_and(Output::is_running)
    }

    /// On, the network part working (or not needed), and no box thread
    /// ended by itself. A USB box waiting for its plug is not a failure of
    /// the output: it shows on its own line in the Interfaces view.
    #[must_use]
    pub fn is_healthy(&self) -> bool {
        self.on && !self.network_down() && !self.boxes.iter().any(|b| !b.output.is_running())
    }

    /// Frames per second the network part sent at the last count (`status`
    /// counts, about once a second), while it runs; for the Performances
    /// window.
    #[must_use]
    pub fn network_rate(&self) -> Option<u64> {
        self.output.as_ref().filter(|output| self.on && output.is_running()).map(|_| self.frames_per_second)
    }

    /// Boxes the output sends to that are not sending for now. Cheap
    /// enough for every frame (the status bar).
    #[must_use]
    pub fn usb_waiting(&self) -> usize {
        self.boxes.iter().filter(|b| b.output.is_waiting()).count()
    }

    /// Why a box's thread could not start, if one could not.
    #[must_use]
    pub fn usb_error(&self) -> Option<&str> {
        self.usb_error.as_deref()
    }

    /// Starts sending `frames` as `settings` say. The network part opens
    /// only when the show has network destinations (`sync`): a USB-only
    /// show binds no socket and shows no network error.
    pub fn start(&mut self, settings: &OutputSettings, frames: Frames) {
        self.stop();
        self.on = true;
        self.sync(settings, frames);
    }

    /// Opens the network part again (after it could not open, or its thread
    /// stopped by itself); the USB boxes carry on sending.
    pub fn restart_network(&mut self, settings: &OutputSettings) {
        if self.on {
            self.open_network(settings.interface);
        }
    }

    /// Opens the network output on `interface`, after cutting the light of
    /// the one running, if any. Under the application's lock, and from a
    /// tick when `sync` sees another card: the wait for the old thread's
    /// dark frames (`DARK_BEFORE_STOP`), the question to the system about
    /// the card and the opening of the socket all hold the lock, so no
    /// tick is done meanwhile (the USB boxes keep sending the frames they
    /// have). The one wait a tick can meet.
    fn open_network(&mut self, interface: Option<Ipv4Addr>) {
        if let Some(old) = self.output.take() {
            old.set_blackout(true);
            std::thread::sleep(DARK_BEFORE_STOP);
        }
        self.interface = interface;
        // Looked up once here, not every frame (it asks the system).
        self.broadcast = card_broadcast(interface);
        self.engine_routes.clear();
        self.last_stats = None;
        let started = SacnSource::new(source_id(), SOURCE_NAME, PRIORITY)
            .map_err(|e| e.to_string())
            .and_then(|source| Output::start(DEFAULT_RATE_HZ, source, interface).map_err(|e| format!("réseau : {e}")));
        match started {
            Ok(output) => {
                output.set_blackout(self.blackout);
                self.output = Some(output);
                self.error = None;
            }
            Err(e) => self.error = Some(format!("sortie DMX réseau impossible : {e}")),
        }
    }

    /// Cuts the light, then stops sending, on the network and every box.
    /// Waits until each box has sent its look with the light cut (it says
    /// so), at most `DARK_WAIT_LIMIT`, since many boxes keep repeating the
    /// last frame they got. The window waits meanwhile (switch, show
    /// replaced, quit); with nothing running it returns at once.
    pub fn stop(&mut self) {
        if let Some(output) = &self.output {
            output.set_blackout(true);
        }
        self.starting.clear();
        let boxes: Vec<(UsbBox, u64)> = std::mem::take(&mut self.boxes)
            .into_iter()
            .map(|b| {
                let mark = b.cut_light();
                (b, mark)
            })
            .chain(std::mem::take(&mut self.closing).into_iter().map(|c| (c.usb, c.mark)))
            .collect();
        if self.output.is_some() || !boxes.is_empty() {
            let started = Instant::now();
            let dark = |boxes: &[(UsbBox, u64)]| boxes.iter().all(|(b, mark)| b.has_gone_dark(*mark));
            while started.elapsed() < DARK_WAIT_LIMIT && !(started.elapsed() >= DARK_BEFORE_STOP && dark(&boxes)) {
                std::thread::sleep(DARK_CHECK_EVERY);
            }
        }
        // Every box thread stops at once. Most end within a frame; one
        // still opening its box ends in the background.
        for (b, _) in &boxes {
            b.output.request_stop();
        }
        let asked = Instant::now();
        while asked.elapsed() < JOIN_WAIT && !boxes.iter().all(|(b, _)| b.output.is_finished()) {
            std::thread::sleep(DARK_CHECK_EVERY);
        }
        for (b, _) in boxes {
            close_later(b);
        }
        self.output = None;
        self.on = false;
        self.engine_routes.clear();
        self.sent_routes.clear();
        self.fading.clear();
        self.sent_usb.clear();
        self.error = None;
        self.usb_error = None;
    }

    /// The emergency blackout: intensities to zero from the next frame on
    /// every thread, positions kept. Called every frame by `send_dmx`,
    /// even while the output is off.
    pub fn set_blackout(&mut self, on: bool) {
        self.blackout = on;
        if let Some(output) = &self.output {
            output.set_blackout(on);
        }
        for b in &self.boxes {
            b.output.set_blackout(on);
        }
    }

    /// Sends the latest frames (the show moves all the time: call once per
    /// frame of the window). Routes reach the engine only when they change:
    /// storing them is a copy the engine would otherwise get every frame.
    pub fn sync(&mut self, settings: &OutputSettings, frames: Frames) {
        if !self.on {
            return;
        }
        // The network part opens with the first network destination, and
        // again on another card (the USB boxes carry on). After a failure it
        // waits for "Relancer le réseau" or another card: no retry per frame.
        let needed = !settings.routes.is_empty();
        if !needed && self.output.is_none() {
            // A part that failed and is no longer needed is no failure: the
            // status shows it unused, as the top bar does.
            self.error = None;
        }
        let card_changed = settings.interface != self.interface;
        let first_time = self.output.is_none() && self.error.is_none();
        if (needed && (first_time || card_changed)) || (self.output.is_some() && card_changed) {
            self.open_network(settings.interface);
        }
        let routes = &settings.routes;
        if *routes != self.sent_routes {
            fade_removed(&mut self.fading, &self.sent_routes, routes, Instant::now());
            self.sent_routes.clone_from(routes);
        }
        self.fading.retain(|(_, since)| since.elapsed() < FADE_FOR);
        let (frames, routes) = with_fading(frames, &self.sent_routes, &self.fading);
        let routes = directed(routes, self.broadcast);
        // One copy of the frames, shared by the network thread and every box.
        let frames = Arc::new(frames);
        if let Some(output) = &self.output {
            // Frames first: a route stored before its frames would make the
            // engine send that universe all at zero (heads to 0, shutters
            // closed) for one frame.
            output.set_shared_frames(Arc::clone(&frames));
            if routes != self.engine_routes {
                output.set_routes(routes.clone());
                self.engine_routes = routes;
            }
        }
        self.sync_usb(&settings.usb, &frames);
    }

    /// One thread per box with a destination. A box that loses its last
    /// destination keeps receiving the look with the light cut until it has
    /// sent it (or the limit passed), then its thread is stopped.
    fn sync_usb(&mut self, usb: &[UsbRoute], frames: &Arc<Frames>) {
        // Frames first, as for the network: a box thread reads its outputs
        // before its frames, so new outputs always come with these frames.
        for b in self.boxes.iter().chain(self.closing.iter().map(|c| &c.usb)) {
            b.output.set_frames(Arc::clone(frames));
        }
        if usb != self.sent_usb.as_slice() {
            self.apply_usb_routes(usb, frames);
        }
        if !self.closing.is_empty() {
            self.follow_closing();
        }
        if !self.starting.is_empty() {
            self.start_boxes(frames);
        }
    }

    /// Closing boxes: asked to stop once dark (or the wait limit passed),
    /// forgotten once their thread has ended (dropping them then waits for
    /// nothing), or left to end in the background past `JOIN_WAIT` more.
    fn follow_closing(&mut self) {
        let mut kept = Vec::with_capacity(self.closing.len());
        for mut c in std::mem::take(&mut self.closing) {
            if !c.stopping && (c.usb.has_gone_dark(c.mark) || c.since.elapsed() >= DARK_WAIT_LIMIT) {
                c.usb.output.request_stop();
                c.stopping = true;
            }
            // Past the limit a thread stuck in an opening is left to end in
            // the background; a new thread for the same box may then find it
            // still held for a moment, and simply tries again a second later.
            if c.usb.output.is_finished() || c.since.elapsed() >= DARK_WAIT_LIMIT + JOIN_WAIT {
                close_later(c.usb);
            } else {
                kept.push(c);
            }
        }
        self.closing = kept;
    }

    /// Starts the threads of wanted boxes, except those still held by their
    /// closing thread: they start once it has let go.
    fn start_boxes(&mut self, frames: &Arc<Frames>) {
        let now = Instant::now();
        for (id, (family, ports)) in std::mem::take(&mut self.starting) {
            if self.closing.iter().any(|c| c.usb.id == id) {
                self.starting.push((id, (family, ports)));
                continue;
            }
            let first = UsbStart { frames: Arc::clone(frames), ports, blackout: self.blackout };
            match UsbOutput::start(&id.label(), self.opener(&id, family), first) {
                Ok(output) => self.boxes.push(UsbBox { id, family, output, counted: (now, 0), frames_per_second: 0 }),
                // Kept apart from the network's error: it is about one box.
                Err(e) => self.usb_error = Some(format!("{} : fil d'envoi impossible ({e})", id.label())),
            }
        }
    }

    /// New USB destinations: boxes kept get their new output map, boxes no
    /// longer wanted (or wanted with another protocol) go to `closing`,
    /// and boxes that need a new thread to `starting`.
    fn apply_usb_routes(&mut self, usb: &[UsbRoute], frames: &Arc<Frames>) {
        let mut wanted = port_maps(usb);
        let now = Instant::now();
        self.usb_error = None;
        // A closing box wanted again with the same protocol is taken back:
        // its outputs and frames first, its light last, so it never sends
        // one lit frame of its old outputs.
        for c in std::mem::take(&mut self.closing) {
            match wanted.remove(&c.usb.id) {
                Some((family, ports)) if family == c.usb.family && !c.stopping => {
                    c.usb.output.set_ports(ports);
                    c.usb.output.set_frames(Arc::clone(frames));
                    c.usb.output.set_blackout(self.blackout);
                    self.boxes.push(c.usb);
                }
                other => {
                    if let Some(still) = other {
                        wanted.insert(c.usb.id.clone(), still);
                    }
                    self.closing.push(c);
                }
            }
        }
        for b in std::mem::take(&mut self.boxes) {
            match wanted.get(&b.id) {
                Some((family, ports)) if *family == b.family => {
                    b.output.set_ports(*ports);
                    wanted.remove(&b.id);
                    self.boxes.push(b);
                }
                _ => {
                    // No destination left, or another protocol chosen:
                    // light cut, then closed; if still wanted, a new
                    // thread opens it with the new protocol once the old
                    // one has let go (`start_boxes`).
                    let mark = b.cut_light();
                    self.closing.push(Closing { usb: b, mark, since: now, stopping: false });
                }
            }
        }
        // `wanted` holds every box that needs a new thread: it replaces
        // what was waiting to start.
        self.starting = wanted.into_iter().collect();
        self.start_boxes(frames);
        self.sent_usb = usb.to_vec();
    }

    /// What a box's thread calls to open it, at start and after each
    /// failure.
    fn opener(&self, id: &BoxId, family: Family) -> Opener {
        let (id, open) = (id.clone(), self.open_box);
        Box::new(move || open(&id, family))
    }

    /// The USB boxes with a destination and how they are doing (a box
    /// waiting for its old thread to let go shows as opening). Builds a
    /// list: called only while the Interfaces view is drawn.
    pub fn usb_lines(&mut self) -> Vec<UsbLine> {
        let now = Instant::now();
        let running = self.boxes.iter_mut().map(|b| {
            let sent = b.output.frames_sent();
            let (at, before) = b.counted;
            if now.duration_since(at) >= Duration::from_secs(1) {
                b.frames_per_second = per_second(sent.saturating_sub(before), now.duration_since(at));
                b.counted = (now, sent);
            }
            let state = b.output.state();
            let frames_per_second = if state == UsbState::Sending { b.frames_per_second } else { 0 };
            UsbLine { id: b.id.clone(), state, frames_per_second }
        });
        let waiting = self.starting.iter().map(|(id, _)| UsbLine { id: id.clone(), state: UsbState::Opening, frames_per_second: 0 });
        running.chain(waiting).collect()
    }

    /// The network part's state (the USB boxes have theirs: `usb_lines`).
    /// Rates are counted over about a second. Cheap: asked every frame for
    /// the status bar.
    #[must_use]
    pub fn status(&mut self) -> Status {
        if !self.on {
            return Status::Off;
        }
        if let Some(e) = &self.error {
            return Status::Failed(e.clone());
        }
        let Some(output) = &self.output else { return Status::Unused };
        if !output.is_running() {
            return Status::Stopped;
        }
        let stats = output.stats();
        let now = Instant::now();
        match self.last_stats {
            Some((at, before)) if now.duration_since(at) >= Duration::from_secs(1) => {
                self.frames_per_second = per_second(stats.frames.saturating_sub(before.frames), now.duration_since(at));
                self.failing = stats.send_errors > before.send_errors;
                self.last_stats = Some((now, stats));
            }
            None => self.last_stats = Some((now, stats)),
            Some(_) => {}
        }
        Status::Running { frames_per_second: self.frames_per_second, errors: stats.send_errors, late: stats.late_frames, failing: self.failing }
    }
}

/// The chosen card's own broadcast address, if it has one.
fn card_broadcast(interface: Option<Ipv4Addr>) -> Option<Ipv4Addr> {
    let ip = interface?;
    crate::discovery::cards().ok()?.into_iter().find(|c| c.ip == ip)?.broadcast
}

/// Art-Net "diffusion" routes sent to the chosen card's own broadcast
/// address rather than 255.255.255.255, which macOS can send through
/// another card (the Wi-Fi of a MacBook) while the nodes are on the cable.
/// Without a chosen card, the system picks, as before. Reuses the list.
fn directed(routes: Vec<Route>, broadcast: Option<Ipv4Addr>) -> Vec<Route> {
    let Some(card) = broadcast else { return routes };
    routes
        .into_iter()
        .map(|route| match route.target {
            Target::ArtNet { node, port } if node == Ipv4Addr::BROADCAST => Route { target: Target::ArtNet { node: card, port }, ..route },
            _ => route,
        })
        .collect()
}

impl Drop for DmxOutput {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A count over a duration, as a whole number per second.
fn per_second(count: u64, over: Duration) -> u64 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // a frame rate, small and positive
    let rate = (count as f64 / over.as_secs_f64().max(1e-3)).round() as u64;
    rate
}

/// For each box: its protocol (the first destination's) and which universe
/// each of its outputs sends. Two destinations on the same output of a
/// box: the last one wins (the interface offers one per output).
fn port_maps(usb: &[UsbRoute]) -> BTreeMap<BoxId, (Family, PortMap)> {
    let mut maps: BTreeMap<BoxId, (Family, PortMap)> = BTreeMap::new();
    for route in usb {
        let (_, ports) = maps.entry(route.device.clone()).or_insert((route.family, [None; MAX_PORTS]));
        if let Some(slot) = ports.get_mut(usize::from(route.port)) {
            *slot = Some(route.universe);
        }
    }
    maps
}

/// The destinations to fade once the routes go from `before` to `after` at
/// `now`: those no universe is sent to any more. One that another universe
/// still feeds, or feeds from now on, is never sent a dark look: it would
/// flicker with the lit one.
fn fade_removed(fading: &mut Vec<(Route, Instant)>, before: &[Route], after: &[Route], now: Instant) {
    fading.extend(before.iter().map(|r| (*r, now)));
    fading.retain(|(gone, _)| !after.iter().any(|r| r.target == gone.target));
}

/// The frames and routes to send, with each removed destination still fed
/// its universe's look, light cut, through a spare universe number.
fn with_fading(mut frames: Frames, routes: &[Route], fading: &[(Route, Instant)]) -> (Frames, Vec<Route>) {
    let mut all = routes.to_vec();
    let mut spare = u16::MAX;
    for (route, _) in fading {
        // Without the universe's look, a dark frame would also send every
        // position to 0: then the destination simply stops receiving.
        let Some(mut dark_levels) = frames.universe(route.universe).map(|u| u.levels.clone()) else { continue };
        if let Some(source) = frames.universe(route.universe) {
            source.blacked_out_into(&mut dark_levels);
        }
        while frames.universe(spare).is_some() || routes.iter().any(|r| r.universe == spare) {
            spare = spare.saturating_sub(1);
        }
        let mut dark = UniverseFrame::new(spare);
        dark.levels = dark_levels;
        frames.universes.push(dark);
        all.push(Route { universe: spare, target: route.target });
        spare = spare.saturating_sub(1);
    }
    (frames, all)
}

/// A source id different at each launch (sACN asks for one per sender).
fn source_id() -> [u8; 16] {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    nanos.to_le_bytes()
}

#[cfg(test)]
mod tests;
