//! The playback thread (« softlight lecture »): keeps the show playing and
//! its DMX computed at a steady pace when the window does not, because it
//! is slow (a weak graphics card: 100 ms and more per frame), hidden, or
//! held by a file dialog. Light fades then stay smooth whatever the screen
//! does.
//!
//! The application's state sits behind one lock (`shell.rs`). The window
//! plays the show in each of its frames; this thread wakes `STEP` after
//! the last tick, takes the lock, and ticks itself only if nobody did
//! meanwhile (`decide`). With the window at 60 frames per second it only
//! looks and goes back to sleep. While it ticks alone it keeps a timetable
//! (`next_slot`): a tick done a few milliseconds late (a busy processor)
//! is followed by one that much sooner, so the pace stays 50 per second.
//! It never touches the window, the graphics card or files. Before the
//! window's first frame there is no clock to play at: its ticks then do
//! nothing (`continued_clock`).
//!
//! A tick is short, with one exception it shares with the window's own
//! ticks: when the network card of the DMX output is changed while the
//! output is on, the tick that sees it opens the network part again
//! (`DmxOutput::sync` → `open_network`), which waits 120 ms for the old
//! sending thread's dark frames and opens a socket, all under the lock.
//!
//! A tick that panics ends this thread; the lock it held stays usable and
//! the window then plays the show alone (`Shell::check_playback`). That is
//! all that is survived: if the same state makes the window's own tick
//! panic too, the window ends with it.
//!
//! Started by the window's shell at launch (`start`), stopped and waited
//! for when softlight closes, before the light is cut. The wait between
//! two ticks is a plain sleep of at most `STEP`, after which the stop
//! request is read: no busy loop, and a stop is answered within one step.
//! A sleep rather than a wait that can be woken (a condition variable, a
//! parked thread): on Windows those round 20 ms up to 31 ms (the system's
//! 15.6 ms tick), where `thread::sleep` uses the precise timer (20.2 ms
//! measured). `tick.rs` holds what one tick does.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::threads::{Worker, lock};

/// Time between two ticks the thread aims for: 50 per second, a little
/// faster than the DMX outputs send (44 per second at most).
pub const STEP: Duration = Duration::from_millis(20);
/// A tick of the window more recent than this was "just done": the thread
/// leaves the work to the window (at 60 frames per second it ticks every
/// 17 ms). A little under `STEP`, so a window at 50 frames per second and
/// the thread do not take turns for nothing.
const RECENT: Duration = Duration::from_millis(18);
/// The least time between two ticks of the thread: how much sooner than
/// `STEP` a tick may follow a late one to keep the timetable.
const CATCH_UP_MIN: Duration = Duration::from_millis(10);
/// The thread's name, as debuggers and crash reports show it.
const NAME: &str = "softlight lecture";

/// What the thread drives: the application (`tick.rs`), or a small fake in
/// tests.
pub trait Played: Send + 'static {
    /// When the last tick was done, by the window or by the thread; `None`
    /// before the first.
    fn last_tick(&self) -> Option<Instant>;
    /// Plays the show and computes its DMX now (`at`), from the thread.
    /// Does nothing, and counts no tick, while there is no clock yet
    /// (`continued_clock`).
    fn tick_from_thread(&mut self, at: Instant);
}

/// What the thread does when it wakes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Nobody ticked for long enough: tick now.
    Tick,
    /// A tick was just done: sleep this long, then look again.
    Wait(Duration),
}

/// The rule, when the thread wakes at its slot. `since_last_tick`: how old
/// the last tick is (`None`: there was none); `own`: the thread did that
/// tick itself. After someone else's tick (the window's) less than
/// `RECENT` old, it sleeps until `STEP` after it; otherwise it ticks: the
/// window is late, or the thread is alone and follows its own timetable.
#[must_use]
pub fn decide(since_last_tick: Option<Duration>, own: bool) -> Decision {
    match since_last_tick {
        Some(since) if !own && since < RECENT => Decision::Wait(STEP.saturating_sub(since)),
        _ => Decision::Tick,
    }
}

/// The thread's next slot after it ticked at `now` for the slot `slot`:
/// one `STEP` after the slot, so a tick done late is followed by one that
/// much sooner and the pace holds, unless that would be less than
/// `CATCH_UP_MIN` away (the thread was held for long: the timetable
/// starts again from now).
#[must_use]
pub fn next_slot(slot: Instant, now: Instant) -> Instant {
    let kept = slot + STEP;
    if kept >= now + CATCH_UP_MIN { kept } else { now + STEP }
}

/// The show's clock at a tick: the window's last frame time (seconds of
/// egui's clock) carried on by the real time since (`frame`: both), and
/// never before `previous`, the clock of the last tick. Both the window
/// and the thread read their time here, so the two never disagree by more
/// than the order they got the lock in.
///
/// `None` while the window has had no frame yet (`frame` is `None`):
/// egui's clock, which started with the program, is not known, so nobody
/// plays the show. Played from a guess, its clock would jump forward by
/// the start-up time at the first frame.
#[must_use]
pub fn continued_clock(frame: Option<(f64, Duration)>, previous: f64) -> Option<f64> {
    let (frame_time, since_frame) = frame?;
    Some((frame_time + since_frame.as_secs_f64()).max(previous))
}

/// The running thread. Dropping it stops it (`stop` says so in words).
#[derive(Debug)]
pub struct PlaybackThread {
    /// Asked to stop and waited for when dropped (`threads::Worker`).
    worker: Worker,
}

impl PlaybackThread {
    /// Whether the thread has ended by itself: it never does, unless a
    /// tick panicked. The window's shell then plays the show alone (and
    /// ends like any program if its own tick panics too).
    #[must_use]
    pub fn has_ended(&self) -> bool {
        self.worker.has_ended()
    }

    /// Asks the thread to stop and waits until it has: it ends within one
    /// step, or once the tick it is doing is done. The caller must not
    /// hold the state's lock (the thread may be waiting for it).
    pub fn stop(self) {
        drop(self.worker);
    }
}

/// Starts the thread on `state`. Fails only if the system refuses a new
/// thread: the window then plays the show alone, as it can.
pub fn start<T: Played>(state: Arc<Mutex<T>>) -> std::io::Result<PlaybackThread> {
    let worker = Worker::spawn(NAME, move |stop| run(&state, stop))?;
    Ok(PlaybackThread { worker })
}

/// The thread's whole life: sleep until its slot, look, tick if the
/// window did not, until asked to stop.
fn run<T: Played>(state: &Mutex<T>, stop: &AtomicBool) {
    // Ahead of the other threads when the processor is busy (one drawing
    // the window by itself, without a graphics card, keeps every core
    // busy: ticks then came up to 24 ms late). A tick is short (but the
    // one that opens the network again, see the header). Works without it
    // too: the system may refuse a higher priority.
    let _ = thread_priority::ThreadPriority::Max.set_for_current();
    let mut slot = Instant::now() + STEP;
    // The thread's own last tick, to tell it from the window's.
    let mut mine: Option<Instant> = None;
    while !stop.load(Ordering::Acquire) {
        // Never more than a step at once: a stop is answered within one.
        std::thread::sleep(slot.saturating_duration_since(Instant::now()).min(STEP));
        let mut played = lock(state);
        // Read again under the lock: closing asks for the stop before it
        // takes the lock to cut the light, so no tick follows the cut.
        if stop.load(Ordering::Acquire) {
            return;
        }
        let now = Instant::now();
        let last = played.last_tick();
        let own = last.is_some() && last == mine;
        slot = match decide(last.map(|at| now.saturating_duration_since(at)), own) {
            Decision::Tick => {
                played.tick_from_thread(now);
                mine = Some(now);
                next_slot(slot, now)
            }
            Decision::Wait(left) => now + left,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for the application: it only counts who ticked.
    #[derive(Debug, Default)]
    struct Fake {
        last: Option<Instant>,
        by_thread: Vec<Instant>,
        by_window: usize,
    }

    impl Played for Fake {
        fn last_tick(&self) -> Option<Instant> {
            self.last
        }

        fn tick_from_thread(&mut self, at: Instant) {
            self.last = Some(at);
            self.by_thread.push(at);
        }
    }

    const fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn the_thread_skips_when_the_window_just_ticked() {
        assert_eq!(decide(Some(ms(0)), false), Decision::Wait(STEP));
        assert_eq!(decide(Some(ms(5)), false), Decision::Wait(ms(15)));
        // The window at 60 frames per second: its tick is at most 17 ms old.
        assert_eq!(decide(Some(ms(17)), false), Decision::Wait(ms(3)));
    }

    #[test]
    fn the_thread_ticks_when_the_window_is_late() {
        assert_eq!(decide(None, false), Decision::Tick, "nobody ticked yet");
        assert_eq!(decide(Some(RECENT), false), Decision::Tick);
        assert_eq!(decide(Some(STEP), false), Decision::Tick);
        assert_eq!(decide(Some(Duration::from_secs(30)), false), Decision::Tick, "a window held by a file dialog");
    }

    #[test]
    fn alone_the_thread_keeps_its_timetable() {
        // Its own tick was 5 ms late: 15 ms later, at its slot, it ticks.
        assert_eq!(decide(Some(ms(15)), true), Decision::Tick);
        let start = Instant::now();
        let at = |value: u64| start + ms(value);
        assert_eq!(next_slot(at(100), at(100)), at(120), "on time: a step later");
        assert_eq!(next_slot(at(100), at(105)), at(120), "5 ms late: the next one 15 ms later");
        assert_eq!(next_slot(at(100), at(110)), at(120), "never closer than 10 ms");
        assert_eq!(next_slot(at(100), at(111)), at(131), "too late to catch up: a step from now");
        assert_eq!(next_slot(at(100), at(400)), at(420), "held for long: the timetable starts again");
    }

    #[test]
    fn the_clock_carries_on_from_the_last_frame_and_never_goes_back() {
        let at = |frame_time: f64, since: Duration, previous: f64| continued_clock(Some((frame_time, since)), previous).unwrap();
        // A frame at 12.0 s, 60 ms ago: the thread plays at 12.06 s.
        assert!((at(12.0, ms(60), 12.0) - 12.06).abs() < 1e-9);
        // A new frame whose time is a little before the thread's last tick.
        assert!((at(12.05, ms(0), 12.06) - 12.06).abs() < 1e-9, "not backwards");
        assert!((at(f64::NAN, ms(5), 3.0) - 3.0).abs() < 1e-9, "not a number: the previous time");
    }

    #[test]
    fn there_is_no_clock_before_the_window_s_first_frame() {
        // The thread wakes before the window has drawn anything: egui's
        // clock is not known yet, so there is no time to play the show at.
        assert_eq!(continued_clock(None, 0.0), None);
        // The first frame comes 1.5 s into egui's clock (softlight took
        // that long to start): the show's clock starts there...
        let first = continued_clock(Some((1.5, ms(0))), 0.0).unwrap();
        assert!((first - 1.5).abs() < 1e-9);
        // ... and a tick 20 ms later is 20 ms later.
        let next = continued_clock(Some((1.5, ms(20))), first).unwrap();
        assert!((next - first - 0.02).abs() < 1e-9);
    }

    #[test]
    fn ticks_go_on_while_the_window_holds_off() {
        let state = Arc::new(Mutex::new(Fake::default()));
        let thread = start(Arc::clone(&state)).unwrap();
        // The "window" does nothing for 400 ms (a slow frame, a dialog).
        std::thread::sleep(ms(400));
        let ticks = lock(&state).by_thread.clone();
        thread.stop();
        // 20 per 400 ms when nothing else runs; a loaded machine does fewer.
        assert!(ticks.len() >= 8, "only {} ticks in 400 ms", ticks.len());
        assert!(ticks.windows(2).all(|pair| pair[1] >= pair[0] + CATCH_UP_MIN), "never two ticks in a burst");
    }

    #[test]
    fn the_thread_leaves_the_work_to_a_window_that_keeps_up() {
        let state = Arc::new(Mutex::new(Fake::default()));
        lock(&state).last = Some(Instant::now());
        let thread = start(Arc::clone(&state)).unwrap();
        // A window ticking every 5 ms for 300 ms.
        let started = Instant::now();
        while started.elapsed() < ms(300) {
            {
                let mut window = lock(&state);
                window.last = Some(Instant::now());
                window.by_window += 1;
            }
            std::thread::sleep(ms(5));
        }
        thread.stop();
        let (by_window, by_thread) = {
            let fake = lock(&state);
            (fake.by_window, fake.by_thread.len())
        };
        // Only a stall of the test itself (13 ms and more) lets the thread in.
        assert!(by_thread * 4 <= by_window, "thread {by_thread}, window {by_window}");
    }

    /// A stand-in whose first tick panics (quietly: no message printed).
    struct Broken;

    impl Played for Broken {
        fn last_tick(&self) -> Option<Instant> {
            None
        }

        fn tick_from_thread(&mut self, _at: Instant) {
            std::panic::resume_unwind(Box::new(()));
        }
    }

    #[test]
    fn a_thread_whose_tick_panicked_is_seen_ended_and_the_state_stays_usable() {
        let state = Arc::new(Mutex::new(Broken));
        let thread = start(Arc::clone(&state)).unwrap();
        let started = Instant::now();
        while !thread.has_ended() && started.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(ms(5));
        }
        assert!(thread.has_ended(), "the shell can tell, and plays the show itself");
        // The lock it held is taken all the same.
        assert!(lock(&state).last_tick().is_none());
        thread.stop();
    }

    #[test]
    fn stopping_is_prompt_and_final() {
        let state = Arc::new(Mutex::new(Fake::default()));
        let thread = start(Arc::clone(&state)).unwrap();
        std::thread::sleep(ms(60));
        let asked = Instant::now();
        thread.stop();
        assert!(asked.elapsed() < ms(500), "stopping took {:?}", asked.elapsed());
        let after_stop = lock(&state).by_thread.len();
        std::thread::sleep(ms(80));
        assert_eq!(lock(&state).by_thread.len(), after_stop, "no tick once stopped");
        // The thread let go of the state: the window's shell owns it alone.
        assert_eq!(Arc::strong_count(&state), 1);
    }
}
