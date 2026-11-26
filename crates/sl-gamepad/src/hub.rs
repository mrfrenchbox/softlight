//! The pads in the background: one thread, « softlight manettes », owns
//! the system's game controller context (gilrs) and lists Sony's HID pads
//! every second (`hid.rs`, one more thread per pad read that way). Every
//! change goes into one bounded queue that the application drains at each
//! tick (`Hub::drain`), so pads work with the window hidden, and nothing
//! the application does waits for a pad.
//!
//! When the queue is full (the application stopped draining it), changes
//! are dropped and counted, and the pad's whole state is sent again as
//! soon as there is room (`Outbox`): a stick let go during the gap never
//! stays pushed in the show.
//!
//! `Hub::start` is called once by the application at launch; dropping the
//! hub asks every thread to stop (they finish within a tenth of a second,
//! nobody waits for them).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::hid::HidPads;
use crate::pad::{Change, Incoming, PadId, PadState};
use crate::system;
use crate::tracker::Tracker;

/// Room in the queue: at 50 ticks a second, far more than pads send.
const QUEUE: usize = 2048;
/// How long the thread waits for a system event before looking at the
/// rest (stop asked, HID pads, owed states).
const POLL: Duration = Duration::from_millis(10);
/// How often Sony's HID pads are listed.
const SCAN_EVERY: Duration = Duration::from_secs(1);
/// How long a pad's arrival or departure waits for room in the queue.
const SURE_TRIES: u32 = 100;
const SURE_PAUSE: Duration = Duration::from_millis(10);

/// The pads in the background (see the module's header).
#[derive(Debug)]
pub struct Hub {
    rx: Receiver<Incoming>,
    stop: Arc<AtomicBool>,
    problems: Arc<Mutex<Vec<String>>>,
    dropped: Arc<AtomicU64>,
}

impl Hub {
    /// Starts the background thread. An error (in French) when it cannot
    /// start; a system without game controller support starts anyway and
    /// says so in `problems`.
    pub fn start() -> Result<Self, String> {
        let (tx, rx) = sync_channel(QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        let problems = Arc::new(Mutex::new(Vec::new()));
        let dropped = Arc::new(AtomicU64::new(0));
        let thread = Watch { tx, stop: Arc::clone(&stop), problems: Arc::clone(&problems), dropped: Arc::clone(&dropped) };
        std::thread::Builder::new().name("softlight manettes".to_owned()).spawn(move || thread.run()).map_err(|e| format!("lecture des manettes impossible : {e}"))?;
        Ok(Self { rx, stop, problems, dropped })
    }

    /// Hands at most `max` waiting changes to `take`, oldest first; never
    /// waits.
    pub fn drain(&self, max: usize, take: &mut dyn FnMut(Incoming)) {
        for incoming in self.rx.try_iter().take(max) {
            take(incoming);
        }
    }

    /// What went wrong, in French (no system support, no HID access).
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        self.problems.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Changes dropped because the queue was full, since the start.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What the « softlight manettes » thread owns.
struct Watch {
    tx: SyncSender<Incoming>,
    stop: Arc<AtomicBool>,
    problems: Arc<Mutex<Vec<String>>>,
    dropped: Arc<AtomicU64>,
}

impl Watch {
    fn run(self) {
        let mut gilrs = match gilrs::Gilrs::new() {
            Ok(gilrs) => Some(gilrs),
            Err(gilrs::Error::NotImplemented(_)) => {
                self.problem("les manettes du système ne sont pas prises en charge ici".to_owned());
                None
            }
            Err(e) => {
                self.problem(format!("manettes du système illisibles : {e}"));
                None
            }
        };
        let mut hid = HidPads::new();
        let mut system = SystemPads { outbox: Outbox::new(self.tx.clone(), Arc::clone(&self.dropped)), all: Tracker::default(), quiet: Vec::new() };
        let mut next_scan = Instant::now();
        while !self.stop.load(Ordering::Relaxed) {
            match gilrs.as_mut() {
                Some(gilrs) => system.follow(gilrs, &hid.serving()),
                None => std::thread::sleep(POLL),
            }
            if Instant::now() >= next_scan {
                hid.scan(&self.tx, &self.dropped);
                if let Some(problem) = hid.problem.take() {
                    self.problem(problem);
                }
                if let Some(gilrs) = gilrs.as_ref() {
                    system.quiet_twins(gilrs, &hid.serving());
                }
                next_scan = Instant::now() + SCAN_EVERY;
            }
        }
        hid.stop_all();
    }

    /// Notes a problem once.
    fn problem(&self, text: String) {
        let mut problems = self.problems.lock().unwrap_or_else(PoisonError::into_inner);
        if !problems.contains(&text) {
            problems.push(text);
        }
    }
}

/// The pads the system shows, all followed (`all`), those whose Sony
/// twin is read as HID kept quiet (`quiet`).
struct SystemPads {
    outbox: Outbox,
    all: Tracker,
    quiet: Vec<PadId>,
}

impl SystemPads {
    /// Waits a moment for the system's events, then hands them on.
    fn follow(&mut self, gilrs: &mut gilrs::Gilrs, serving: &[(u16, u16)]) {
        let mut next = gilrs.next_event_blocking(Some(POLL));
        while let Some(event) = next {
            let pad = system::pad_id(event.id);
            let found: Vec<Change> = match event.event {
                gilrs::EventType::Connected => vec![Change::Connected(system::info(&gilrs.gamepad(event.id)))],
                other => system::changes(&other),
            };
            for change in found {
                self.pass(Incoming { pad, change }, serving);
            }
            next = gilrs.next_event();
        }
        let all = &self.all;
        self.outbox.settle(|pad| all.get(pad).map(|p| p.state));
    }

    /// Follows one change, and hands it on unless its pad is kept quiet.
    fn pass(&mut self, incoming: Incoming, serving: &[(u16, u16)]) {
        let pad = incoming.pad;
        if let Change::Connected(info) = &incoming.change {
            self.quiet.retain(|q| *q != pad);
            if system::twin_of_hid(info, serving) {
                self.quiet.push(pad);
            }
        }
        self.all.apply(incoming.clone());
        if !self.quiet.contains(&pad) {
            self.outbox.send(incoming);
        }
    }

    /// A pad now read as HID goes quiet (said gone); one no longer read
    /// that way speaks again (said come back, with where it is).
    fn quiet_twins(&mut self, gilrs: &gilrs::Gilrs, serving: &[(u16, u16)]) {
        let pads: Vec<(PadId, bool, PadState)> = self.all.pads().iter().map(|p| (p.id, system::twin_of_hid(&p.info, serving), p.state)).collect();
        for (pad, twin, state) in pads {
            let quiet = self.quiet.contains(&pad);
            if twin && !quiet {
                self.quiet.push(pad);
                self.outbox.send_surely(Incoming { pad, change: Change::Disconnected }, &AtomicBool::new(false));
            } else if !twin && quiet {
                self.quiet.retain(|q| *q != pad);
                let info = gilrs.gamepads().find(|(id, _)| system::pad_id(*id) == pad).map(|(_, g)| system::info(&g));
                if let Some(info) = info {
                    self.outbox.send_surely(Incoming { pad, change: Change::Connected(info) }, &AtomicBool::new(false));
                    self.outbox.send(Incoming { pad, change: Change::Full(state) });
                }
            }
        }
    }
}

/// One thread's way into the queue: a change that finds it full is
/// dropped and counted, and its pad owed its whole state (`settle`).
#[derive(Debug)]
pub struct Outbox {
    tx: SyncSender<Incoming>,
    owed: Vec<PadId>,
    dropped: Arc<AtomicU64>,
}

impl Outbox {
    /// A way into the queue `tx`, counting drops in `dropped`.
    #[must_use]
    pub const fn new(tx: SyncSender<Incoming>, dropped: Arc<AtomicU64>) -> Self {
        Self { tx, owed: Vec::new(), dropped }
    }

    /// Sends a change, or drops it when the queue is full (its pad is then
    /// owed its whole state).
    pub fn send(&mut self, incoming: Incoming) {
        if let Err(TrySendError::Full(lost)) = self.tx.try_send(incoming) {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            if !self.owed.contains(&lost.pad) {
                self.owed.push(lost.pad);
            }
        }
    }

    /// Sends a pad's arrival or departure, waiting a moment for room (at
    /// most a second, less when `stop` is set).
    pub fn send_surely(&mut self, incoming: Incoming, stop: &AtomicBool) {
        let mut waiting = incoming;
        for _ in 0..SURE_TRIES {
            match self.tx.try_send(waiting) {
                Ok(()) | Err(TrySendError::Disconnected(_)) => return,
                Err(TrySendError::Full(back)) => waiting = back,
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(SURE_PAUSE);
        }
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }

    /// Sends each owed pad's whole state (`state_of`), while there is room.
    pub fn settle(&mut self, state_of: impl Fn(PadId) -> Option<PadState>) {
        let tx = &self.tx;
        self.owed.retain(|pad| state_of(*pad).is_some_and(|state| tx.try_send(Incoming { pad: *pad, change: Change::Full(state) }).is_err()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad::{Axis, Button};

    fn axis(pad: u64, value: f32) -> Incoming {
        Incoming { pad: PadId(pad), change: Change::Axis(Axis::LeftX, value) }
    }

    #[test]
    fn a_full_queue_drops_counts_and_owes_the_whole_state() {
        let (tx, rx) = sync_channel(2);
        let dropped = Arc::new(AtomicU64::new(0));
        let mut outbox = Outbox::new(tx, Arc::clone(&dropped));
        outbox.send(axis(1, 0.5));
        outbox.send(axis(1, 1.0));
        outbox.send(axis(1, 0.0));
        assert_eq!(dropped.load(Ordering::Relaxed), 1);
        let mut rest = PadState::default();
        rest.set(Button::East, true);
        // Still full: the state stays owed.
        outbox.settle(|_| Some(rest));
        assert_eq!(rx.try_iter().count(), 2);
        outbox.settle(|_| Some(rest));
        let sent: Vec<Incoming> = rx.try_iter().collect();
        assert_eq!(sent, vec![Incoming { pad: PadId(1), change: Change::Full(rest) }]);
        outbox.settle(|_| Some(rest));
        assert!(rx.try_iter().next().is_none(), "owed once");
    }

    #[test]
    fn an_arrival_waits_for_room_and_a_closed_queue_is_not_waited_for() {
        let (tx, rx) = sync_channel(1);
        let mut outbox = Outbox::new(tx, Arc::new(AtomicU64::new(0)));
        outbox.send(axis(1, 0.5));
        let drain = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            (0..2).filter(|_| rx.recv_timeout(Duration::from_secs(2)).is_ok()).count()
        });
        outbox.send_surely(Incoming { pad: PadId(1), change: Change::Disconnected }, &AtomicBool::new(false));
        assert_eq!(drain.join().unwrap(), 2);
        // The receiver is gone: nothing waits.
        let started = Instant::now();
        outbox.send_surely(Incoming { pad: PadId(1), change: Change::Disconnected }, &AtomicBool::new(false));
        assert!(started.elapsed() < Duration::from_millis(500));
    }
}
