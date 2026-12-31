//! The OSC link in the application (« Lien OSC »): `Osc`, owned by
//! `DesignApp`, between the network (`sl_osc`: a listening thread and a
//! sending socket) and the show. It shares the tempo, the first beat of
//! the bar, the scenes launched and the colour given by hand with
//! MadMapper or another computer, both ways. Off unless this computer's
//! preferences say otherwise.
//!
//! `exchange` runs at every tick, after the tempo heard (`listen.rs`) and
//! before the show is played (`tick.rs`, and `DesignApp::prepare_frame`
//! for the window's own tick), so the link works with the window hidden.
//! It first tells what happened in the show since the last exchange
//! (`Show::happened`, and the tempo), then applies what came (bounded,
//! never waits): what it applied is never told back.
//!
//! « Qui mène » (`Lead`) keeps two programs from relaunching each other:
//! softlight only tells, only follows, or both. What comes back within a
//! second of being told (MadMapper's feedback repeats what it was sent)
//! is taken for an echo and left alone.
//!
//! What comes is applied as a controller would (`remote/orders.rs`), never
//! as a step of the undo history: a scene launched by its number, a colour
//! given by hand to every fixture that takes one (until the next scene),
//! the tempo typed (not while the sound or a MIDI clock sets it), the bar
//! line put where the message arrived. The blackout stays as it is.
//!
//! The « Lien OSC » window (`osc_window.rs`) switches it and sets the
//! ports, where to send, who leads and what is shared; `DesignApp` keeps
//! the choice in this computer's preferences (`preferences.rs`).

#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Instant;

use sl_osc::{Event, Receiver, Sender};

use crate::model::{Happened, Show};
use crate::state::{Setting, Value};
use crate::tiles::colors;

/// The port softlight listens on unless chosen otherwise: where MadMapper
/// sends its feedback by default.
pub const DEFAULT_LISTEN: u16 = 8011;
/// The port softlight sends to unless chosen otherwise: where MadMapper
/// listens by default.
pub const DEFAULT_SEND: u16 = 8010;
/// Messages applied in one tick at most; the rest waits for the next.
const PER_TICK: usize = 64;
/// The tempo is told at most this often, in seconds: a tempo heard in the
/// sound moves a little at every beat.
const TEMPO_EVERY: f64 = 0.1;
/// A colour is told at most this often, in seconds: a colour picker
/// dragged gives one at every frame.
const COLOR_EVERY: f64 = 0.05;
/// While softlight alone leads, its tempo is told again this often, in
/// seconds, for a program that started after it.
const TEMPO_AGAIN: f64 = 2.0;
/// The smallest change of tempo told, in BPM.
const TEMPO_STEP: f32 = 0.01;
/// What comes back within this many seconds of being told is its echo.
const ECHO: f64 = 1.0;
/// The same for the first beat of the bar, which comes back every bar.
const DOWNBEAT_ECHO: f64 = 0.25;
/// An echo may come back rounded: a tempo to one decimal, a colour's
/// numbers to two.
const TEMPO_ROUNDED: f32 = 0.06;
const COLOR_ROUNDED: u8 = 2;
/// Messages told kept to know their echoes.
const ECHOES_KEPT: usize = 32;

/// Who leads (« Qui mène »).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lead {
    /// softlight tells; what comes is left alone.
    #[default]
    Softlight,
    /// softlight follows what comes, and tells nothing.
    Other,
    /// Both tell and follow.
    Both,
}

impl Lead {
    /// Whether softlight tells what happens.
    #[must_use]
    pub const fn tells(self) -> bool {
        matches!(self, Self::Softlight | Self::Both)
    }

    /// Whether softlight does what comes.
    #[must_use]
    pub const fn follows(self) -> bool {
        matches!(self, Self::Other | Self::Both)
    }
}

/// What is shared, both ways.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Share {
    pub tempo: bool,
    /// The first beat of the bar.
    pub downbeat: bool,
    pub scenes: bool,
    /// The colour given by hand.
    pub color: bool,
}

impl Default for Share {
    fn default() -> Self {
        Self { tempo: true, downbeat: true, scenes: true, color: true }
    }
}

/// What the user chose for this computer (`preferences.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub on: bool,
    /// The port listened on, on every network card.
    pub listen: u16,
    /// Where messages go: a computer, this one (127.0.0.1), or a whole
    /// network (an address ending in .255).
    pub to: SocketAddrV4,
    pub lead: Lead,
    pub share: Share,
}

impl Default for Choice {
    fn default() -> Self {
        Self { on: false, listen: DEFAULT_LISTEN, to: SocketAddrV4::new(Ipv4Addr::LOCALHOST, DEFAULT_SEND), lead: Lead::default(), share: Share::default() }
    }
}

/// How many messages came and went since the link was switched on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub received: u64,
    pub applied: u64,
    /// Understood, but left alone: softlight leads, not shared, an echo,
    /// a scene the show does not have, a tempo the sound sets.
    pub left: u64,
    pub sent: u64,
}

/// What the window shows of the link.
#[derive(Debug, Clone, Copy)]
pub struct Status<'a> {
    /// The port open, while it listens.
    pub listening: Option<u16>,
    /// Why it cannot listen or send, in French.
    pub error: Option<&'a str>,
    pub counts: Counts,
    /// Packets that meant nothing to softlight (damaged, or for another
    /// program), and messages lost because softlight could not keep up.
    pub garbled: u64,
    pub dropped: u64,
    /// The last message done, in French.
    pub last: Option<&'a str>,
    /// Why the last message left alone was, when worth saying.
    pub note: Option<&'a str>,
}

/// The link's state (see the module's header).
#[derive(Debug, Default)]
pub struct Osc {
    /// The choice it follows (`set`).
    choice: Choice,
    receiver: Option<Receiver>,
    sender: Option<Sender>,
    /// Why the port could not open, in French.
    failed: Option<String>,
    /// Why the last message could not be sent, in French.
    send_failed: Option<String>,
    /// What happened in the show, as last told or done here.
    seen: Happened,
    /// The tempo last told or done, and when it was told (show's seconds).
    tempo: Option<f32>,
    tempo_told: Option<f64>,
    /// When a colour was last told.
    color_told: Option<f64>,
    /// What was told lately, and when: what comes back is its echo.
    told: VecDeque<(Event, f64)>,
    counts: Counts,
    last: Option<String>,
    note: Option<String>,
}

impl Osc {
    /// The link as this computer's preferences want it, for the show in
    /// place (what it did before is not told).
    #[must_use]
    pub fn start(choice: Choice, show: &Show) -> Self {
        let mut osc = Self::default();
        osc.set(choice, show);
        osc
    }

    /// Follows a new choice: the port opened, closed or changed, where it
    /// sends changed, as needed. A port that could not open is tried again.
    pub fn set(&mut self, choice: Choice, show: &Show) {
        let was = self.choice;
        self.choice = choice;
        if !choice.on {
            // The thread stops at once: closing waits 25 ms at most.
            (self.receiver, self.sender, self.failed, self.send_failed) = (None, None, None, None);
            return;
        }
        if !was.on || was.listen != choice.listen || self.receiver.is_none() {
            // The old port is let go before the new one opens.
            self.receiver = None;
            match Receiver::start(Ipv4Addr::UNSPECIFIED, choice.listen) {
                Ok(receiver) => (self.receiver, self.failed) = (Some(receiver), None),
                Err(e) => self.failed = Some(open_error(&e, choice.listen)),
            }
        }
        if !was.on || was.to != choice.to || self.sender.is_none() {
            self.send_failed = None;
            self.sender = match Sender::new(SocketAddr::V4(choice.to)) {
                Ok(sender) => Some(sender),
                Err(e) => {
                    self.send_failed = Some(format!("Envoi impossible : {}", send_error(&e)));
                    None
                }
            };
        }
        if !was.on {
            self.seen = show.happened();
            (self.color_told, self.counts, self.last, self.note) = (None, Counts::default(), None, None);
            self.told.clear();
        }
        if !was.on || was.lead != choice.lead || was.to != choice.to {
            // Told at the next exchange, to whoever listens now.
            (self.tempo, self.tempo_told) = (None, None);
        }
    }

    /// Whether the link is on (its port may be taken).
    #[must_use]
    pub const fn is_on(&self) -> bool {
        self.choice.on
    }

    /// What the window shows.
    #[must_use]
    pub fn status(&self) -> Status<'_> {
        let receiver = self.receiver.as_ref();
        Status {
            listening: receiver.map(Receiver::port),
            error: self.failed.as_deref().or(self.send_failed.as_deref()),
            counts: self.counts,
            garbled: receiver.map_or(0, Receiver::ignored),
            dropped: receiver.map_or(0, Receiver::dropped),
            last: self.last.as_deref(),
            note: self.note.as_deref(),
        }
    }

    /// Another show is in place: what it did before is not told as if it
    /// had just happened.
    pub fn show_replaced(&mut self, show: &Show) {
        self.seen = show.happened();
        self.told.clear();
    }

    /// Tells what happened since the last exchange, then does what came.
    /// `now` is the show's clock at this tick, in seconds.
    pub fn exchange(&mut self, show: &mut Show, now: f64) {
        if !self.choice.on {
            return;
        }
        self.tell(show, now);
        let mut came = Vec::new();
        if let Some(receiver) = &self.receiver {
            let real_now = Instant::now();
            // When each arrived, on the show's clock.
            receiver.drain(PER_TICK, |event, at| came.push((event, now - real_now.saturating_duration_since(at).as_secs_f64())));
        }
        self.apply(show, now, came);
    }

    /// Tells what happened in the show since it was last seen, when
    /// softlight tells; otherwise, it is only seen.
    fn tell(&mut self, show: &Show, now: f64) {
        let happened = show.happened();
        if !self.choice.lead.tells() || self.sender.is_none() {
            (self.seen, self.tempo) = (happened, Some(show.bpm));
            return;
        }
        let share = self.choice.share;
        if happened.launches != self.seen.launches {
            if let Some(index) = show.current_scene.filter(|_| share.scenes) {
                self.send(Event::Scene(index), now);
            }
            self.seen.launches = happened.launches;
        }
        if happened.downbeats != self.seen.downbeats {
            if share.downbeat {
                self.send(Event::Downbeat, now);
            }
            self.seen.downbeats = happened.downbeats;
        }
        // A colour dragged waits a moment; the last one is told.
        if happened.colors != self.seen.colors && !lately(self.color_told, now, COLOR_EVERY) {
            if share.color {
                self.send(Event::Color(happened.color), now);
                self.color_told = Some(now);
            }
            (self.seen.colors, self.seen.color) = (happened.colors, happened.color);
        }
        if share.tempo {
            let bpm = show.bpm;
            let changed = self.tempo.is_none_or(|told| (told - bpm).abs() >= TEMPO_STEP);
            let again = self.choice.lead == Lead::Softlight && !lately(self.tempo_told, now, TEMPO_AGAIN);
            if (changed && !lately(self.tempo_told, now, TEMPO_EVERY)) || again {
                self.send(Event::Tempo(bpm), now);
                (self.tempo, self.tempo_told) = (Some(bpm), Some(now));
            }
        }
    }

    /// Sends one message, and keeps it to know its echo.
    fn send(&mut self, event: Event, now: f64) {
        let Some(sender) = &self.sender else { return };
        match sender.send(&event) {
            Ok(()) => {
                self.counts.sent += 1;
                self.send_failed = None;
            }
            Err(e) => self.send_failed = Some(format!("Envoi impossible vers {} : {}", sender.target(), send_error(&e))),
        }
        if self.told.len() >= ECHOES_KEPT {
            self.told.pop_front();
        }
        self.told.push_back((event, now));
    }

    /// Does what came (`exchange` drained it; tests give it directly):
    /// each message with the moment it arrived, on the show's clock. What
    /// it does is never told back.
    fn apply(&mut self, show: &mut Show, now: f64, came: Vec<(Event, f64)>) {
        let mut done = false;
        for (event, at) in came {
            self.counts.received += 1;
            match self.carry_out(show, now, event, at) {
                Ok(said) => {
                    self.counts.applied += 1;
                    self.last = Some(said);
                    done = true;
                }
                Err(why) => {
                    self.counts.left += 1;
                    if why.is_some() {
                        self.note = why;
                    }
                }
            }
        }
        if done {
            // A colour of this show's waiting to be told is over: the
            // light now shows the one that came.
            self.seen = show.happened();
        }
    }

    /// Does one message: what it did, in French; or why it was left
    /// alone, when worth saying.
    fn carry_out(&mut self, show: &mut Show, now: f64, event: Event, at: f64) -> Result<String, Option<String>> {
        if !self.choice.lead.follows() || !shared(self.choice.share, &event) || self.is_echo(&event, now) {
            return Err(None);
        }
        match event {
            Event::Tempo(bpm) => {
                if show.tempo.sound_followed {
                    return Err(Some("Tempo reçu laissé de côté : le tempo suit le son de cet ordinateur (« Source du tempo »)".to_owned()));
                }
                if show.tempo.clock_followed {
                    return Err(Some("Tempo reçu laissé de côté : le tempo suit une horloge MIDI".to_owned()));
                }
                show.set_bpm(bpm);
                self.tempo = Some(show.bpm);
                Ok(format!("tempo {:.1} BPM", show.bpm))
            }
            Event::Downbeat => {
                show.downbeat_at(at);
                Ok("premier temps de la mesure".to_owned())
            }
            Event::Scene(index) => {
                let Some(name) = show.scenes.get(index).map(|scene| scene.name.clone()) else {
                    return Err(Some(format!("Scène {} reçue : le show en a {}", index + 1, show.scenes.len())));
                };
                show.launch_scene(index);
                Ok(format!("scène {} « {name} »", index + 1))
            }
            Event::Color(rgb) => {
                give_color(show, rgb);
                Ok(format!("couleur #{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]))
            }
        }
    }

    /// Whether `event` is what softlight told a moment ago, coming back.
    fn is_echo(&self, event: &Event, now: f64) -> bool {
        let window = if *event == Event::Downbeat { DOWNBEAT_ECHO } else { ECHO };
        self.told.iter().any(|(told, at)| comes_back_as(told, event) && (0.0..window).contains(&(now - at)))
    }
}

/// Whether `event` may be `told` sent back, rounded on the way.
fn comes_back_as(told: &Event, event: &Event) -> bool {
    match (told, event) {
        (Event::Tempo(told), Event::Tempo(back)) => (told - back).abs() < TEMPO_ROUNDED,
        (Event::Color(told), Event::Color(back)) => told.iter().zip(back).all(|(t, b)| t.abs_diff(*b) <= COLOR_ROUNDED),
        _ => told == event,
    }
}

/// Whether `event` is of what is shared.
const fn shared(share: Share, event: &Event) -> bool {
    match event {
        Event::Tempo(_) => share.tempo,
        Event::Downbeat => share.downbeat,
        Event::Scene(_) => share.scenes,
        Event::Color(_) => share.color,
    }
}

/// Whether `at` is less than `window` seconds before `now`.
fn lately(at: Option<f64>, now: f64, window: f64) -> bool {
    at.is_some_and(|at| (0.0..window).contains(&(now - at)))
}

/// Gives `rgb` to every fixture that takes a colour, as a phone's « Tout »
/// does: held by hand until the next scene.
fn give_color(show: &mut Show, rgb: [u8; 3]) {
    let settings: Vec<(Setting, Value)> = (0..show.elements.len()).filter(|i| colors::takes_color(show, *i)).flat_map(|i| colors::color_on(show, i, rgb)).collect();
    for (setting, value) in settings {
        show.set_from_controller(setting, value);
    }
}

/// Why `port` does not open, in French.
fn open_error(e: &std::io::Error, port: u16) -> String {
    match e.kind() {
        ErrorKind::AddrInUse => format!("Le port {port} est déjà pris (par un autre programme, ou un autre softlight) : choisis-en un autre."),
        ErrorKind::PermissionDenied => format!("Le système refuse le port {port} : choisis-en un autre."),
        _ => format!("Le port {port} ne s'ouvre pas : {e}"),
    }
}

/// Why a message could not be sent, in French.
fn send_error(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::NetworkUnreachable => "réseau injoignable (l'ordinateur est-il branché ?)".to_owned(),
        ErrorKind::HostUnreachable => "ordinateur injoignable".to_owned(),
        ErrorKind::PermissionDenied => "refusé par le système".to_owned(),
        _ => e.to_string(),
    }
}
