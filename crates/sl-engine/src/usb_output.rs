//! One thread per USB DMX box. It sends the box's universes at the pace
//! the box's driver asks for, reading the latest frames and the blackout
//! switch without waiting (the window replaces them, as for the network
//! output in `output.rs`). When the box is unplugged, stops answering, or
//! its driver panics, the thread closes it and tries to open it again
//! every second (every three seconds after ten failed attempts in a row),
//! so plugging it back resumes the show by itself. A box softlight does
//! not drive (licence lock, unknown protocol) is not retried.
//!
//! An output of the box that loses its universe while the box keeps others
//! first gets that universe's look with the light cut: boxes repeat the
//! last frame they got, so that output would otherwise stay lit for good.
//!
//! The thread never allocates while sending: frames are read through
//! `ArcSwap`, a blacked-out frame is written into a buffer made once, and
//! drivers build their messages into their own fixed buffers (the one
//! exception is the uDMX: nusb copies each of its control requests). It
//! only allocates when its state changes (opened, failed), for the
//! interface.
//!
//! Started by the window (`apps/softlight/src/dmx_output.rs`) for each box
//! that has a destination, and by `sl-test usb-chenillard`. The thread is
//! named "softlight USB" plus the box's label, and asks for the highest
//! priority.
//! Everything that may block (opening a box, a slow write) happens on this
//! thread, never on the window's; only dropping a `UsbOutput` waits for it.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use sl_dmx::DmxFrame;
use sl_usbdmx::{Driver, UsbError};

use crate::frames::Frames;
use crate::output::AliveGuard;

/// Time between two attempts to open a box that is absent or refused: a
/// box plugged back resumes within a second.
const RETRY_EVERY: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(1) };
/// Failed attempts in a row tried at `RETRY_EVERY`; after them, attempts
/// come three times less often, so a box waiting for a driver does not
/// make its thread list the system's devices every second for hours.
const QUICK_RETRIES: u32 = 10;
/// Granularity of the thread's waits, so a stop request is seen quickly.
const WAIT_STEP: Duration = Duration::from_millis(20);
/// Frames an output that lost its universe still gets, light cut. One is
/// enough for the box to hold dark; the second is margin.
const DARK_WRITES: u8 = 2;
/// Most DMX outputs on one box (the biggest families have two).
pub const MAX_PORTS: usize = 4;

/// The universe sent on each output of a box (index: the output, 0 first).
pub type PortMap = [Option<u16>; MAX_PORTS];

/// Opens the box: called by its thread at start and after each failure.
/// It finds the box by its identity each time, since a box plugged into
/// another socket gets another COM port or USB address.
pub type Opener = Box<dyn FnMut() -> Result<Box<dyn Driver>, UsbError> + Send>;

/// Where a box's thread stands, for the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsbState {
    /// Trying to open the box.
    Opening,
    /// Open and sending.
    Sending,
    /// Not sending, and why. Tried again every second (every three after
    /// ten failed attempts in a row), unless unsupported.
    Waiting(UsbError),
    /// The thread has ended: the box no longer follows the show. After a
    /// stop request this is expected; otherwise it should never happen
    /// (every opening and every write is guarded; only a driver panicking
    /// elsewhere, in `period` for instance, ends the thread) and the
    /// window shows it loudly.
    Stopped,
}

/// What the window shares with a box's thread.
#[derive(Debug)]
struct Shared {
    /// The latest frames, shared with the network output and other boxes.
    frames: ArcSwap<Frames>,
    /// The universe of each output of the box; replaced only on change.
    ports: ArcSwap<PortMap>,
    /// Emergency blackout switch, read once per frame.
    blackout: AtomicBool,
    /// Asked by `request_stop` or by dropping the `UsbOutput`.
    stop: AtomicBool,
    /// False once the thread has ended (normally or not).
    alive: AtomicBool,
    /// The last state the thread set; `UsbOutput::state` says `Stopped`
    /// instead once the thread has ended.
    state: ArcSwap<UsbState>,
    /// Frames written to the box without error since the thread started.
    frames_sent: AtomicU64,
    /// Times the box failed while open (a write error or a panic).
    failures: AtomicU64,
}

/// A box's running thread. Dropping it asks the thread to stop and waits
/// for it: for the frame being written, or for an opening in progress
/// (listing the devices, a box's hello), which can take about a second.
/// The window avoids waiting on its own thread with `request_stop` and
/// `is_finished`.
#[derive(Debug)]
pub struct UsbOutput {
    shared: Arc<Shared>,
    /// Taken and joined when the output is dropped.
    thread: Option<JoinHandle<()>>,
}

/// What a box's thread sends from its very first frame: given at start so
/// the thread never sends one frame with ports set but no levels yet
/// (moving heads would jump to 0), nor one lit frame during a blackout.
#[derive(Debug, Clone)]
pub struct UsbStart {
    /// The frames to send first (the window's latest).
    pub frames: Arc<Frames>,
    /// The universe of each output of the box.
    pub ports: PortMap,
    /// Whether the emergency blackout is on.
    pub blackout: bool,
}

impl UsbOutput {
    /// Starts the thread named after the box; it opens the box with `open`.
    /// Returns at once: the box is opened on the new thread. Fails only if
    /// the system refuses a thread.
    pub fn start(name: &str, open: Opener, first: UsbStart) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            frames: ArcSwap::new(first.frames),
            ports: ArcSwap::from_pointee(first.ports),
            blackout: AtomicBool::new(first.blackout),
            stop: AtomicBool::new(false),
            alive: AtomicBool::new(true),
            state: ArcSwap::from_pointee(UsbState::Opening),
            frames_sent: AtomicU64::new(0),
            failures: AtomicU64::new(0),
        });
        let worker = Arc::clone(&shared);
        // A serial number may hold control characters, even a NUL, which
        // would make the spawn panic on the window's thread.
        let name: String = name.chars().filter(|c| !c.is_control()).collect();
        // `name` is the box's label, which already says "USB".
        let thread = std::thread::Builder::new().name(format!("softlight {name}")).spawn(move || run(&worker, open))?;
        Ok(Self { shared, thread: Some(thread) })
    }

    /// The frames sent from the next frame on, shared with the network
    /// output and the other boxes (no copy).
    pub fn set_frames(&self, frames: Arc<Frames>) {
        self.shared.frames.store(frames);
    }

    /// Which universe goes to which output of the box. An output that
    /// loses its universe gets that universe's look, light cut, first.
    pub fn set_ports(&self, ports: PortMap) {
        if **self.shared.ports.load() != ports {
            self.shared.ports.store(Arc::new(ports));
        }
    }

    /// Emergency blackout: intensities at zero from the next frame.
    /// Sequentially consistent, like the frame count and the thread's own
    /// reads: a `frames_sent` read after this call then counts every frame
    /// that started before the switch (see `has_gone_dark`).
    pub fn set_blackout(&self, on: bool) {
        self.shared.blackout.store(on, Ordering::SeqCst);
    }

    /// Where the thread stands, for the interface: `Stopped` once it has
    /// ended, whatever it last said. Copies the state (and its message).
    #[must_use]
    pub fn state(&self) -> UsbState {
        if self.is_running() { (**self.shared.state.load()).clone() } else { UsbState::Stopped }
    }

    /// Whether the thread still runs: false once it has ended, after a stop
    /// request or by itself.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.shared.alive.load(Ordering::Acquire)
    }

    /// Whether the box is not sending for now (waiting for its plug, a
    /// driver, or its thread ended). Cheap: no copy of the state, so the
    /// status bar can ask every frame.
    #[must_use]
    pub fn is_waiting(&self) -> bool {
        !self.is_running() || matches!(**self.shared.state.load(), UsbState::Waiting(_))
    }

    /// Whether the thread is completely over: dropping the output then
    /// waits for nothing.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Frames written to the box since the thread started.
    #[must_use]
    pub fn frames_sent(&self) -> u64 {
        self.shared.frames_sent.load(Ordering::SeqCst)
    }

    /// Whether the box cannot be written to for now: unplugged, taken by
    /// another program, not driven by softlight, or its thread over. A box
    /// that only failed a write is not: it is opened again a moment later,
    /// still powered and repeating its last frame meanwhile.
    #[must_use]
    pub fn is_unreachable(&self) -> bool {
        matches!(self.state(), UsbState::Stopped | UsbState::Waiting(UsbError::Absent | UsbError::NoAccess(_) | UsbError::Unsupported(_)))
    }

    /// Whether nothing lit of ours can stay on the box, its light cut when
    /// it had written `mark` frames (read after `set_blackout(true)`): it
    /// has written a whole frame since (the one in flight then may have
    /// been lit), it never wrote any and is not writing one, or it cannot
    /// be reached any more. A box that is sending its very first frame
    /// counts as writing a lit one.
    #[must_use]
    pub fn has_gone_dark(&self, mark: u64) -> bool {
        let sent = self.frames_sent();
        let state = self.state();
        let never_lit = sent == 0 && state != UsbState::Sending;
        never_lit || sent >= mark + 2 || self.is_unreachable()
    }

    /// Times the box failed (unplugged, stopped answering) while open.
    #[must_use]
    pub fn failures(&self) -> u64 {
        self.shared.failures.load(Ordering::Relaxed)
    }

    /// Asks the thread to stop without waiting for it, so several boxes
    /// stop together; dropping the output then only waits for the end.
    pub fn request_stop(&self) {
        self.shared.stop.store(true, Ordering::Release);
    }
}

impl Drop for UsbOutput {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // A panic already ended the thread and was printed; the state
            // has said `Stopped` since.
            let _ = thread.join();
        }
    }
}

fn stopping(shared: &Shared) -> bool {
    shared.stop.load(Ordering::Acquire)
}

/// Sleeps until `until`, waking often enough to see a stop request.
fn wait_until(shared: &Shared, until: Instant) {
    loop {
        let now = Instant::now();
        if now >= until || stopping(shared) {
            return;
        }
        std::thread::sleep((until - now).min(WAIT_STEP));
    }
}

/// Publishes `state` only if it differs from the current one, so attempts
/// that keep failing the same way allocate nothing.
fn set_state(shared: &Shared, state: UsbState) {
    if **shared.state.load() != state {
        shared.state.store(Arc::new(state));
    }
}

/// The thread's body: open the box, then write one frame per
/// `Driver::period` until a stop is asked; on a failure, drop the driver
/// and open the box again.
fn run(shared: &Shared, mut open: Opener) {
    // First, so it covers the whole thread: however it ends, the window
    // can tell (`state` then says `Stopped`).
    let _alive = AliveGuard(&shared.alive);
    // More margin when the machine is busy; works without it too (the
    // system may refuse a higher priority to a normal user).
    let _ = thread_priority::ThreadPriority::Max.set_for_current();
    let mut sender = Sender::new(**shared.ports.load());
    let mut driver: Option<Box<dyn Driver>> = None;
    let mut deadline = Instant::now();
    let mut failed_in_a_row = 0;
    while !stopping(shared) {
        let Some(open_box) = driver.as_mut() else {
            driver = reopen(shared, &mut open, failed_in_a_row);
            failed_in_a_row = if driver.is_some() { 0 } else { failed_in_a_row.saturating_add(1) };
            deadline = Instant::now();
            continue;
        };
        wait_until(shared, deadline);
        if stopping(shared) {
            break;
        }
        // A constant in every driver, read before the write.
        let period = open_box.period();
        if let Err(e) = sender.send_guarded(open_box.as_mut(), shared) {
            shared.failures.fetch_add(1, Ordering::Relaxed);
            driver = None;
            set_state(shared, UsbState::Waiting(e));
            wait_until(shared, Instant::now() + RETRY_EVERY);
            continue;
        }
        // Sequentially consistent with the blackout switch: see `set_blackout`.
        shared.frames_sent.fetch_add(1, Ordering::SeqCst);
        deadline += period;
        // A slow box (or a busy machine) fell behind: carry on from now,
        // never send missed frames in a burst.
        let now = Instant::now();
        if deadline + period <= now {
            deadline = now;
        }
    }
    finish(shared, &mut driver);
}

/// The thread is ending: some boxes apply a frame only when the next one
/// begins (Velleman), so the last frame sent, the light-cut one, takes
/// effect only now. A failure here is counted so it shows.
fn finish(shared: &Shared, driver: &mut Option<Box<dyn Driver>>) {
    let Some(open_box) = driver.as_mut() else { return };
    let finished = std::panic::catch_unwind(AssertUnwindSafe(|| open_box.finish()));
    if !matches!(finished, Ok(Ok(()))) {
        shared.failures.fetch_add(1, Ordering::Relaxed);
    }
}

/// How long to wait after `failed_in_a_row` failed attempts to open.
const fn retry_delay(failed_in_a_row: u32) -> Duration {
    if failed_in_a_row < QUICK_RETRIES { RETRY_EVERY } else { RETRY_EVERY.saturating_mul(3) }
}

/// One attempt to open the box. On failure, waits before the next attempt;
/// a box softlight does not drive is not tried again (waits for the stop).
/// While retrying, the last reason stays shown: the interface does not
/// blink between "ouverture…" and the reason every second.
fn reopen(shared: &Shared, open: &mut Opener, failed_in_a_row: u32) -> Option<Box<dyn Driver>> {
    if !matches!(**shared.state.load(), UsbState::Waiting(_)) {
        set_state(shared, UsbState::Opening);
    }
    // Opening lists the system's devices, which can panic: that counts as
    // one failed attempt, tried again after the usual delay.
    let opened = std::panic::catch_unwind(AssertUnwindSafe(open)).unwrap_or_else(|_| Err(UsbError::Io("la recherche du boîtier a échoué".to_owned())));
    match opened {
        Ok(driver) => {
            set_state(shared, UsbState::Sending);
            Some(driver)
        }
        Err(UsbError::Unsupported(why)) => {
            set_state(shared, UsbState::Waiting(UsbError::Unsupported(why)));
            // Nothing will change by retrying.
            while !stopping(shared) {
                std::thread::sleep(WAIT_STEP);
            }
            None
        }
        Err(e) => {
            set_state(shared, UsbState::Waiting(e));
            wait_until(shared, Instant::now() + retry_delay(failed_in_a_row));
            None
        }
    }
}

/// What the thread keeps from one frame to the next, made once.
#[derive(Debug)]
struct Sender {
    /// A blacked-out frame is written here: no allocation per frame.
    scratch: DmxFrame,
    /// Each output's universe at the previous frame, to see one removed.
    previous: PortMap,
    /// Outputs that lost their universe while the box stays routed: the
    /// universe they had, and how many light-cut frames they still get.
    fading: [Option<(u16, u8)>; MAX_PORTS],
}

impl Sender {
    /// `ports`: the outputs' universes at start, so none of them counts as
    /// just removed on the first frame.
    fn new(ports: PortMap) -> Self {
        Self { scratch: DmxFrame::default(), previous: ports, fading: [None; MAX_PORTS] }
    }

    /// One frame, with a panicking driver treated like a box that stopped
    /// answering: closed and opened again, instead of ending the thread.
    fn send_guarded(&mut self, driver: &mut dyn Driver, shared: &Shared) -> Result<(), UsbError> {
        std::panic::catch_unwind(AssertUnwindSafe(|| self.send_frame(driver, shared))).unwrap_or_else(|_| Err(UsbError::Io("le pilote du boîtier a planté".to_owned())))
    }

    /// Notes the outputs that lost their universe since the previous frame.
    fn follow(&mut self, ports: &PortMap) {
        for ((before, now), fading) in self.previous.iter().zip(ports).zip(&mut self.fading) {
            match (*before, *now) {
                (Some(universe), None) => *fading = Some((universe, DARK_WRITES)),
                (_, Some(_)) => *fading = None,
                (None, None) => {}
            }
        }
        self.previous = *ports;
    }

    /// Writes every routed output of the box once, and every output still
    /// fading. A routed universe the show gives no levels for is sent dark,
    /// as on the network.
    fn send_frame(&mut self, driver: &mut dyn Driver, shared: &Shared) -> Result<(), UsbError> {
        static DARK: DmxFrame = DmxFrame::blackout();
        // Ports before frames: the window stores frames before ports, so
        // new outputs always come with frames at least as new.
        let ports = **shared.ports.load();
        let frames = shared.frames.load();
        self.follow(&ports);
        let blackout = shared.blackout.load(Ordering::SeqCst);
        let outputs = usize::from(driver.ports()).min(MAX_PORTS);
        // The outputs this frame writes, told first: the ultraDMX Pro picks
        // its labels before its first write.
        let used = ports.iter().zip(self.fading).take(outputs).enumerate().filter(|(_, (routed, fading))| routed.is_some() || fading.is_some()).fold(0_u8, |mask, (port, _)| mask | (1 << port));
        driver.begin_frame(used);
        for (port, (routed, fading)) in ports.iter().zip(self.fading).enumerate().take(outputs) {
            let (universe, cut) = match (*routed, fading) {
                (Some(universe), _) => (universe, blackout),
                (None, Some((universe, _))) => (universe, true),
                (None, None) => continue,
            };
            let levels = match frames.universe(universe) {
                Some(frame) if cut => {
                    frame.blacked_out_into(&mut self.scratch);
                    &self.scratch
                }
                Some(frame) => &frame.levels,
                // A fading output without its universe's look: a dark frame
                // would also send every position to 0, so it is left alone.
                None if routed.is_none() => continue,
                None => &DARK,
            };
            // `port` is below MAX_PORTS, so it fits.
            driver.send(u8::try_from(port).unwrap_or(u8::MAX), levels)?;
        }
        for fading in &mut self.fading {
            *fading = fading.and_then(|(universe, left)| (left > 1).then_some((universe, left - 1)));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frames::UniverseFrame;
    use std::sync::Mutex;

    /// What a fake box received, and how it should behave.
    #[derive(Debug, Default)]
    struct Log {
        sent: Vec<(u8, DmxFrame)>,
        opened: usize,
        /// Fail every write after this many.
        fail_after: Option<usize>,
        /// Panic on the write after this many (once).
        panic_after: Option<usize>,
    }

    #[derive(Debug)]
    struct FakeBox(Arc<Mutex<Log>>);

    impl Driver for FakeBox {
        fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
            let mut log = self.0.lock().unwrap();
            if log.fail_after.is_some_and(|n| log.sent.len() >= n) {
                return Err(UsbError::Io("débranché".to_owned()));
            }
            if log.panic_after.is_some_and(|n| log.sent.len() >= n) {
                log.panic_after = None;
                drop(log); // never panic holding the lock the test reads
                panic!("pilote en faute");
            }
            log.sent.push((port, frame.clone()));
            Ok(())
        }

        fn period(&self) -> Duration {
            Duration::from_millis(5)
        }

        fn ports(&self) -> u8 {
            2
        }
    }

    fn opener(log: &Arc<Mutex<Log>>, absent_first: usize) -> Opener {
        let log = Arc::clone(log);
        Box::new(move || {
            let mut l = log.lock().unwrap();
            l.opened += 1;
            if l.opened <= absent_first {
                return Err(UsbError::Absent);
            }
            Ok(Box::new(FakeBox(Arc::clone(&log))) as Box<dyn Driver>)
        })
    }

    fn frames() -> Arc<Frames> {
        let mut u = UniverseFrame::new(1);
        u.levels.set(1, 255).unwrap(); // a dimmer
        u.levels.set(2, 100).unwrap(); // a pan
        u.intensities.insert(1);
        Arc::new(Frames { universes: vec![u] })
    }

    fn wait_for(output: &UsbOutput, enough: impl Fn() -> bool) {
        let until = Instant::now() + Duration::from_secs(2);
        while !enough() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(enough(), "state: {:?}", output.state());
    }

    fn first(ports: PortMap, blackout: bool) -> UsbStart {
        UsbStart { frames: frames(), ports, blackout }
    }

    #[test]
    fn each_output_of_the_box_gets_its_universe() {
        let log = Arc::new(Mutex::new(Log::default()));
        let output = UsbOutput::start("test", opener(&log, 0), first([Some(1), Some(9), None, None], false)).unwrap();
        wait_for(&output, || log.lock().unwrap().sent.iter().any(|(p, _)| *p == 1));
        drop(output);
        let log = log.lock().unwrap();
        let first = log.sent.iter().rev().find(|(p, _)| *p == 0).unwrap();
        assert_eq!(first.1.get(1), Ok(255));
        let second = log.sent.iter().rev().find(|(p, _)| *p == 1).unwrap();
        assert_eq!(second.1, DmxFrame::blackout(), "universe 9 has no levels: sent dark");
    }

    #[test]
    fn the_blackout_cuts_intensities_but_keeps_positions() {
        let log = Arc::new(Mutex::new(Log::default()));
        let output = UsbOutput::start("test", opener(&log, 0), first([Some(1), None, None, None], false)).unwrap();
        let count = || log.lock().unwrap().sent.len();
        wait_for(&output, || count() > 0);
        assert_eq!(log.lock().unwrap().sent[0].1.get(1), Ok(255), "lit before the blackout");
        output.set_blackout(true);
        let before = count();
        wait_for(&output, || count() > before + 2);
        drop(output);
        let (_, last) = log.lock().unwrap().sent.last().cloned().unwrap();
        assert_eq!((last.get(1), last.get(2)), (Ok(0), Ok(100)));
    }

    #[test]
    fn a_box_started_during_a_blackout_never_sends_a_lit_frame() {
        let log = Arc::new(Mutex::new(Log::default()));
        let output = UsbOutput::start("test", opener(&log, 0), first([Some(1), None, None, None], true)).unwrap();
        wait_for(&output, || log.lock().unwrap().sent.len() > 2);
        drop(output);
        assert!(log.lock().unwrap().sent.iter().all(|(_, f)| f.get(1) == Ok(0) && f.get(2) == Ok(100)));
    }

    #[test]
    fn an_output_that_loses_its_universe_is_left_dark() {
        let log = Arc::new(Mutex::new(Log::default()));
        let output = UsbOutput::start("test", opener(&log, 0), first([Some(1), Some(1), None, None], false)).unwrap();
        wait_for(&output, || log.lock().unwrap().sent.iter().any(|(p, _)| *p == 1));
        output.set_ports([Some(1), None, None, None]);
        let before = log.lock().unwrap().sent.len();
        wait_for(&output, || log.lock().unwrap().sent.len() > before + 10);
        drop(output);
        let log = log.lock().unwrap();
        let after: Vec<&DmxFrame> = log.sent[before..].iter().filter(|(p, _)| *p == 1).map(|(_, f)| f).collect();
        assert!(!after.is_empty() && after.len() <= usize::from(DARK_WRITES) + 1, "a few frames, then nothing: {}", after.len());
        let last = after.last().unwrap();
        assert_eq!((last.get(1), last.get(2)), (Ok(0), Ok(100)), "light cut, head in place");
        let (_, kept) = log.sent.iter().rev().find(|(p, _)| *p == 0).unwrap();
        assert_eq!(kept.get(1), Ok(255), "the output still routed stays lit");
    }

    /// A box whose first write takes a while and says when it starts.
    #[derive(Debug)]
    struct SlowFirstBox {
        started: Arc<AtomicBool>,
        writes: u64,
    }

    impl Driver for SlowFirstBox {
        fn send(&mut self, _port: u8, _frame: &DmxFrame) -> Result<(), UsbError> {
            self.started.store(true, Ordering::SeqCst);
            if self.writes == 0 {
                std::thread::sleep(Duration::from_millis(150));
            }
            self.writes += 1;
            Ok(())
        }

        fn period(&self) -> Duration {
            Duration::from_millis(5)
        }
    }

    #[test]
    fn a_box_writing_its_first_lit_frame_is_not_dark_yet() {
        let started = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&started);
        let open: Opener = Box::new(move || Ok(Box::new(SlowFirstBox { started: Arc::clone(&flag), writes: 0 }) as Box<dyn Driver>));
        let output = UsbOutput::start("test", open, first([Some(1), None, None, None], false)).unwrap();
        wait_for(&output, || started.load(Ordering::SeqCst));
        // The first frame, lit, is on its way: cutting the light now must
        // wait for the frames after it.
        output.set_blackout(true);
        let mark = output.frames_sent();
        assert_eq!(mark, 0);
        assert!(!output.has_gone_dark(mark), "a lit frame is still being written");
        wait_for(&output, || output.has_gone_dark(mark));
        assert!(output.frames_sent() >= 2);
    }

    /// A box that notes the outputs announced before each frame, and how
    /// often it was told its thread ends.
    #[derive(Debug)]
    struct TellingBox {
        announced: Arc<AtomicU64>,
        finished: Arc<AtomicU64>,
    }

    impl Driver for TellingBox {
        fn send(&mut self, _port: u8, _frame: &DmxFrame) -> Result<(), UsbError> {
            Ok(())
        }

        fn period(&self) -> Duration {
            Duration::from_millis(5)
        }

        fn ports(&self) -> u8 {
            2
        }

        fn begin_frame(&mut self, outputs: u8) {
            self.announced.store(u64::from(outputs), Ordering::SeqCst);
        }

        fn finish(&mut self) -> Result<(), UsbError> {
            self.finished.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[test]
    fn a_box_hears_its_outputs_before_each_frame_and_its_end_once() {
        let (announced, finished) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let (a, f) = (Arc::clone(&announced), Arc::clone(&finished));
        let open: Opener = Box::new(move || Ok(Box::new(TellingBox { announced: Arc::clone(&a), finished: Arc::clone(&f) }) as Box<dyn Driver>));
        let output = UsbOutput::start("test", open, first([Some(1), Some(9), None, None], false)).unwrap();
        wait_for(&output, || output.frames_sent() > 2);
        assert_eq!(announced.load(Ordering::SeqCst), 0b11, "both outputs are written");
        drop(output);
        assert_eq!(finished.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_box_plugged_in_late_is_opened_when_it_arrives() {
        let log = Arc::new(Mutex::new(Log::default()));
        let output = UsbOutput::start("test", opener(&log, 2), first([Some(1), None, None, None], false)).unwrap();
        wait_for(&output, || output.state() == UsbState::Sending);
        assert!(log.lock().unwrap().opened >= 3);
    }

    #[test]
    fn an_absent_box_keeps_its_reason_shown_while_it_is_tried_again() {
        let log = Arc::new(Mutex::new(Log::default()));
        let output = UsbOutput::start("test", opener(&log, usize::MAX), first([Some(1), None, None, None], false)).unwrap();
        wait_for(&output, || output.state() == UsbState::Waiting(UsbError::Absent));
        let until = Instant::now() + RETRY_EVERY * 6;
        while Instant::now() < until {
            assert_eq!(output.state(), UsbState::Waiting(UsbError::Absent), "never back to « ouverture… » between attempts");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(log.lock().unwrap().opened >= 3, "still tried again");
    }

    #[test]
    fn attempts_slow_down_after_many_failures() {
        assert_eq!(retry_delay(0), RETRY_EVERY);
        assert_eq!(retry_delay(QUICK_RETRIES - 1), RETRY_EVERY);
        assert_eq!(retry_delay(QUICK_RETRIES), RETRY_EVERY * 3);
    }

    #[test]
    fn a_serial_number_with_a_nul_still_starts_its_thread() {
        let log = Arc::new(Mutex::new(Log::default()));
        let output = UsbOutput::start("USB 16C0:05DC · n° A\0B", opener(&log, 0), first([Some(1), None, None, None], false));
        assert!(output.is_ok(), "the spawn would panic on the window's thread");
    }

    #[test]
    fn a_box_that_stops_answering_is_opened_again() {
        let log = Arc::new(Mutex::new(Log { fail_after: Some(3), ..Log::default() }));
        let output = UsbOutput::start("test", opener(&log, 0), first([Some(1), None, None, None], false)).unwrap();
        wait_for(&output, || output.failures() > 0);
        wait_for(&output, || log.lock().unwrap().opened >= 2);
    }

    #[test]
    fn a_driver_that_panics_is_opened_again() {
        let log = Arc::new(Mutex::new(Log { panic_after: Some(3), ..Log::default() }));
        let output = UsbOutput::start("test", opener(&log, 0), first([Some(1), None, None, None], false)).unwrap();
        wait_for(&output, || output.failures() > 0);
        wait_for(&output, || log.lock().unwrap().opened >= 2 && log.lock().unwrap().sent.len() > 5);
        assert!(output.is_running());
        assert_eq!(output.state(), UsbState::Sending);
    }

    #[test]
    fn a_search_that_panics_is_tried_again() {
        let log = Arc::new(Mutex::new(Log::default()));
        let mut inner = opener(&log, 0);
        let mut tries = 0;
        let open: Opener = Box::new(move || {
            tries += 1;
            if tries == 1 {
                panic!("liste des appareils illisible");
            }
            inner()
        });
        let output = UsbOutput::start("test", open, first([Some(1), None, None, None], false)).unwrap();
        wait_for(&output, || output.state() == UsbState::Sending);
        assert!(output.is_running());
    }

    /// A box whose driver panics outside a write (here in `period`, which
    /// every real driver answers with a constant).
    #[derive(Debug)]
    struct BrokenBox;

    impl Driver for BrokenBox {
        fn send(&mut self, _port: u8, _frame: &DmxFrame) -> Result<(), UsbError> {
            Ok(())
        }

        fn period(&self) -> Duration {
            panic!("pilote en faute");
        }
    }

    #[test]
    fn a_thread_that_ends_by_itself_shows_as_stopped() {
        let open: Opener = Box::new(|| Ok(Box::new(BrokenBox) as Box<dyn Driver>));
        let output = UsbOutput::start("test", open, first([Some(1), None, None, None], false)).unwrap();
        wait_for(&output, || output.state() == UsbState::Stopped);
        assert!(!output.is_running());
        wait_for(&output, || output.is_finished());
    }

    #[test]
    fn an_unsupported_box_is_not_retried() {
        let opens = Arc::new(AtomicU64::new(0));
        let counter = Arc::clone(&opens);
        let open: Opener = Box::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
            Err(UsbError::Unsupported("verrou du fabricant".to_owned()))
        });
        let output = UsbOutput::start("test", open, first([None; MAX_PORTS], false)).unwrap();
        wait_for(&output, || matches!(output.state(), UsbState::Waiting(UsbError::Unsupported(_))));
        std::thread::sleep(RETRY_EVERY * 4);
        assert_eq!(opens.load(Ordering::Relaxed), 1);
    }
}
