//! Frame timings for the Performances window (`perf_window.rs`) and the
//! timing log (`SOFTLIGHT_PERF_LOG`): how long each part of a frame took,
//! kept for the last frames in a fixed ring (no allocation per frame), and
//! summed up over the last second (average and maximum).
//!
//! `DesignApp::frame` (main.rs) calls `begin` at the start of a frame and
//! `lap` after each part; `DesignApp::end_frame`, once the output windows
//! are shown, calls the last `lap` and `end`; all on the window's thread. A
//! lap costs one `Instant::now`.
//!
//! `TickLog` keeps when the show was last played and its DMX computed (a
//! "tick"), and by whom: the window, each frame, or the playback thread
//! (`playback_thread.rs`), when the window is slow, hidden or held by a
//! file dialog. Written under the application's lock by whoever ticks
//! (`tick.rs`).

use std::time::{Duration, Instant};

/// Frames kept: a second at up to 480 frames per second.
const CAPACITY: usize = 480;
/// The window the summaries cover, in seconds.
const WINDOW: f64 = 1.0;

/// The parts of a frame measured, in the order a frame runs them, then the
/// totals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Sleeping for the frame cap (`frame_pace`).
    Wait,
    /// Before the pictures: shortcuts, the patch's mirror, the show's
    /// output, screens, materials.
    Prepare,
    /// The pictures on the graphics card (`Layers::update`), recorded and
    /// submitted.
    Pictures,
    /// The palette, the help sheet and every panel of the main window.
    Panels,
    /// The actions asked, the files (question, unsaved mark, recovery
    /// copy) and the DMX.
    FilesDmx,
    /// The output windows: drawn, then shown, which can wait for the
    /// screen (without the application's lock).
    Outputs,
    /// All of the frame's work, without the cap's wait.
    Ui,
    /// The part of it spent with the application's lock held: the playback
    /// thread waits meanwhile.
    Locked,
    /// What eframe measured for the previous frame: the frame plus drawing the
    /// window (egui's shapes into triangles, sent to the card), without
    /// waiting for the screen.
    Eframe,
    /// Time between the starts of two frames: everything, waits included.
    Interval,
}

impl Part {
    /// Every part, in display order.
    pub const ALL: [Self; 10] = [Self::Wait, Self::Prepare, Self::Pictures, Self::Panels, Self::FilesDmx, Self::Outputs, Self::Ui, Self::Locked, Self::Eframe, Self::Interval];
    /// The parts timed by laps, in the order a frame runs them.
    #[cfg(test)]
    const LAPS: [Self; 5] = [Self::Prepare, Self::Pictures, Self::Panels, Self::FilesDmx, Self::Outputs];

    /// Its place in a row.
    const fn slot(self) -> usize {
        self as usize
    }

    /// Its French name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Wait => "attente du plafond",
            Self::Prepare => "préparation (spectacle, patch)",
            Self::Pictures => "images (carte graphique)",
            Self::Panels => "panneaux",
            Self::FilesDmx => "fichiers et DMX",
            Self::Outputs => "sorties (fenêtres)",
            Self::Ui => "total du programme",
            Self::Locked => "dont verrou tenu (le fil de lecture attend)",
            Self::Eframe => "programme + dessin de la fenêtre",
            Self::Interval => "intervalle réel entre images",
        }
    }
}

/// One frame's times, in milliseconds, with its start in seconds.
#[derive(Debug, Clone, Copy, Default)]
struct Row {
    at: f64,
    ms: [f32; Part::ALL.len()],
}

impl Row {
    /// A frame starting at `at`, nothing measured yet.
    const fn starting(at: f64) -> Self {
        Self { at, ms: [0.0; Part::ALL.len()] }
    }

    /// The time of `part` (every part has a place: 0 is never needed).
    fn get(&self, part: Part) -> f32 {
        self.ms.get(part.slot()).copied().unwrap_or(0.0)
    }

    /// Sets the time of `part`.
    fn set(&mut self, part: Part, value: f32) {
        if let Some(slot) = self.ms.get_mut(part.slot()) {
            *slot = value;
        }
    }

    /// Adds to the time of `part`.
    fn add(&mut self, part: Part, value: f32) {
        self.set(part, self.get(part) + value);
    }
}

/// Average and maximum of one part over the last second, in milliseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Summary {
    pub average: f32,
    pub max: f32,
}

/// Every part's summary over the last second, worked out in one pass over
/// the frames (`Timings::summaries`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Summaries {
    /// Frames counted in that second.
    pub frames: usize,
    /// One summary per part, in `Part::ALL`'s order.
    parts: [Summary; Part::ALL.len()],
}

impl Summaries {
    /// The summary of `part`.
    #[must_use]
    pub fn of(&self, part: Part) -> Summary {
        self.parts.get(part.slot()).copied().unwrap_or_default()
    }
}

/// The ring of frame timings and the frame being measured.
#[derive(Debug)]
pub struct Timings {
    rows: Box<[Row; CAPACITY]>,
    /// Where the next row goes.
    next: usize,
    /// Rows written so far, at most `CAPACITY`.
    len: usize,
    /// The frame being measured.
    current: Row,
    /// The last lap's end.
    lap_start: Instant,
    /// The frame's start, after the wait.
    frame_start: Instant,
    /// The previous frame's start, in seconds, for the interval.
    previous_at: Option<f64>,
    /// The previous frame's wait for the cap, in ms.
    previous_wait: f32,
}

impl Default for Timings {
    fn default() -> Self {
        let now = Instant::now();
        Self { rows: Box::new([Row::default(); CAPACITY]), next: 0, len: 0, current: Row::default(), lap_start: now, frame_start: now, previous_at: None, previous_wait: 0.0 }
    }
}

/// Milliseconds of a duration, as `f32`.
fn ms(duration: Duration) -> f32 {
    #[allow(clippy::cast_possible_truncation)] // frame times in ms fit an f32
    let value = (duration.as_secs_f64() * 1000.0) as f32;
    value
}

impl Timings {
    /// A frame starts: `waited` is the frame cap's sleep, `at` the frame's
    /// time in seconds (egui's clock).
    pub fn begin(&mut self, waited: Duration, at: f64) {
        let now = Instant::now();
        self.current = Row::starting(at);
        self.current.set(Part::Wait, ms(waited));
        if let Some(previous) = self.previous_at {
            #[allow(clippy::cast_possible_truncation)] // a frame interval in ms
            let interval = ((at - previous) * 1000.0).max(0.0) as f32;
            self.current.set(Part::Interval, interval);
        }
        self.previous_at = Some(at);
        self.frame_start = now;
        self.lap_start = now;
    }

    /// `part` ended now: the time since the previous lap (or the frame's
    /// start) is added to it.
    pub fn lap(&mut self, part: Part) {
        let now = Instant::now();
        self.current.add(part, ms(now.saturating_duration_since(self.lap_start)));
        self.lap_start = now;
    }

    /// The frame ends: `eframe_seconds` is eframe's measure of the
    /// previous frame (`frame.info().cpu_usage`), which counts the cap's
    /// sleep (the shell takes it inside eframe's `ui`): that frame's wait
    /// is taken off. `locked`: how long the frame held the application's
    /// lock in all (measured by the shell).
    pub fn end(&mut self, eframe_seconds: Option<f32>, locked: Duration) {
        self.current.set(Part::Ui, ms(self.frame_start.elapsed()));
        self.current.set(Part::Locked, ms(locked));
        let eframe = eframe_seconds.map_or(0.0, |s| (s * 1000.0 - self.previous_wait).max(0.0));
        self.current.set(Part::Eframe, eframe);
        self.previous_wait = self.current.get(Part::Wait);
        self.push(self.current);
    }

    fn push(&mut self, row: Row) {
        if let Some(slot) = self.rows.get_mut(self.next) {
            *slot = row;
        }
        self.next = (self.next + 1) % CAPACITY;
        self.len = (self.len + 1).min(CAPACITY);
    }

    /// The rows of the last second before `now`.
    fn recent(&self, now: f64) -> impl Iterator<Item = &Row> {
        self.rows.iter().take(self.len).filter(move |row| row.at > now - WINDOW && row.at <= now)
    }

    /// Average and maximum of every part, and the frames counted, over the
    /// last second before `now`: one pass over the frames kept, whatever
    /// the number of parts.
    #[must_use]
    pub fn summaries(&self, now: f64) -> Summaries {
        let mut sums = [0.0f32; Part::ALL.len()];
        let mut found = Summaries::default();
        for row in self.recent(now) {
            found.frames += 1;
            for ((sum, summary), value) in sums.iter_mut().zip(found.parts.iter_mut()).zip(row.ms) {
                *sum += value;
                summary.max = summary.max.max(value);
            }
        }
        if found.frames > 0 {
            #[allow(clippy::cast_precision_loss)] // at most CAPACITY frames
            let count = found.frames as f32;
            for (sum, summary) in sums.iter().zip(found.parts.iter_mut()) {
                summary.average = sum / count;
            }
        }
        found
    }
}

/// Who played the show and computed its DMX at one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ticker {
    /// The window, in one of its frames.
    Window,
    /// The playback thread, because the window had not for a while.
    Thread,
}

/// Ticks kept: more than a second of them at any frame rate softlight
/// reaches.
const TICKS_KEPT: usize = 512;
/// What the tick summary covers.
const TICK_WINDOW: Duration = Duration::from_secs(1);

/// The ticks of the last second: how many the window did, how many the
/// playback thread did, and the longest time the light went without one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TickSummary {
    /// Ticks done by the window's frames.
    pub by_window: u32,
    /// Ticks done by the playback thread.
    pub by_thread: u32,
    /// Longest time between two ticks in a row, in milliseconds (the time
    /// before each tick of the last second is counted, however long).
    pub longest_gap_ms: f32,
}

impl TickSummary {
    /// Ticks per second, whoever did them: the rate the DMX is computed at.
    #[must_use]
    pub const fn total(&self) -> u32 {
        self.by_window + self.by_thread
    }
}

/// When the last ticks happened, in a fixed ring (no allocation per tick).
#[derive(Debug)]
pub struct TickLog {
    ticks: Box<[Option<(Instant, Ticker)>; TICKS_KEPT]>,
    /// Where the next tick goes.
    next: usize,
    /// The newest tick.
    last: Option<Instant>,
}

impl Default for TickLog {
    fn default() -> Self {
        Self { ticks: Box::new([None; TICKS_KEPT]), next: 0, last: None }
    }
}

impl TickLog {
    /// A tick was done at `at` by `by`.
    pub fn note(&mut self, at: Instant, by: Ticker) {
        if let Some(slot) = self.ticks.get_mut(self.next) {
            *slot = Some((at, by));
        }
        self.next = (self.next + 1) % TICKS_KEPT;
        self.last = Some(at);
    }

    /// When the newest tick was done, if any was.
    #[must_use]
    pub const fn last(&self) -> Option<Instant> {
        self.last
    }

    /// The ticks of the second before `now`, read oldest first.
    #[must_use]
    pub fn summary(&self, now: Instant) -> TickSummary {
        let (newer, older) = self.ticks.split_at(self.next.min(TICKS_KEPT));
        let mut found = TickSummary::default();
        let mut previous: Option<Instant> = None;
        for (at, by) in older.iter().chain(newer).flatten() {
            if *at <= now && now.saturating_duration_since(*at) <= TICK_WINDOW {
                match by {
                    Ticker::Window => found.by_window += 1,
                    Ticker::Thread => found.by_thread += 1,
                }
                if let Some(before) = previous {
                    found.longest_gap_ms = found.longest_gap_ms.max(ms(at.saturating_duration_since(before)));
                }
            }
            previous = Some(*at);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(at: f64, part: Part, value: f32) -> Row {
        let mut row = Row::starting(at);
        row.set(part, value);
        row
    }

    #[test]
    fn summaries_cover_the_last_second_only() {
        let mut timings = Timings::default();
        timings.push(row(0.2, Part::Panels, 50.0));
        timings.push(row(1.5, Part::Panels, 4.0));
        timings.push(row(2.0, Part::Panels, 8.0));
        let found = timings.summaries(2.0);
        assert_eq!(found.of(Part::Panels), Summary { average: 6.0, max: 8.0 });
        assert_eq!(found.frames, 2);
        assert_eq!(found.of(Part::Ui), Summary::default(), "a part nothing was measured for");
        assert_eq!(timings.summaries(10.0), Summaries::default(), "nothing recent: zeros");
    }

    #[test]
    fn the_ring_keeps_the_newest_frames() {
        let mut timings = Timings::default();
        for i in 0..CAPACITY + 10 {
            #[allow(clippy::cast_precision_loss)]
            let at = i as f64 * 0.0001;
            timings.push(row(at, Part::Ui, 1.0));
        }
        assert_eq!(timings.len, CAPACITY);
        assert_eq!(timings.next, 10);
        assert_eq!(timings.summaries(1.0).frames, CAPACITY);
    }

    #[test]
    fn laps_fill_their_parts_and_the_interval_comes_from_the_clock() {
        let mut timings = Timings::default();
        timings.begin(Duration::from_millis(3), 1.0);
        for part in Part::LAPS {
            timings.lap(part);
        }
        timings.end(Some(0.010), Duration::from_millis(4));
        timings.begin(Duration::ZERO, 1.020);
        // eframe's 13 ms for the first frame count its 3 ms of sleep.
        timings.end(Some(0.013), Duration::from_millis(2));
        let found = timings.summaries(1.02);
        let wait = found.of(Part::Wait);
        assert!((wait.max - 3.0).abs() < 1e-3);
        let interval = found.of(Part::Interval);
        assert!((interval.max - 20.0).abs() < 1e-3, "{interval:?}");
        let eframe = found.of(Part::Eframe);
        assert!((eframe.max - 10.0).abs() < 1e-3 && (eframe.average - 10.0).abs() < 1e-3, "{eframe:?}");
        let locked = found.of(Part::Locked);
        assert!((locked.max - 4.0).abs() < 1e-3 && (locked.average - 3.0).abs() < 1e-3, "the lock's time is the shell's measure: {locked:?}");
    }

    #[test]
    fn every_part_has_a_distinct_slot() {
        for (index, part) in Part::ALL.into_iter().enumerate() {
            assert_eq!(part.slot(), index);
        }
    }

    #[test]
    fn one_pass_sums_up_every_part() {
        let mut timings = Timings::default();
        for (at, value) in [(1.00, 2.0f32), (1.01, 4.0), (1.02, 9.0)] {
            let mut frame = Row::starting(at);
            for part in Part::ALL {
                frame.set(part, value + f32::from(u8::try_from(part.slot()).unwrap()));
            }
            timings.push(frame);
        }
        let found = timings.summaries(1.5);
        assert_eq!(found.frames, 3);
        for part in Part::ALL {
            let shift = f32::from(u8::try_from(part.slot()).unwrap());
            let summary = found.of(part);
            assert!((summary.average - (5.0 + shift)).abs() < 1e-4, "{part:?}: {summary:?}");
            assert!((summary.max - (9.0 + shift)).abs() < 1e-4, "{part:?}: {summary:?}");
        }
    }

    #[test]
    fn ticks_are_counted_by_who_did_them_over_the_last_second() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut log = TickLog::default();
        assert_eq!(log.summary(at(0)), TickSummary::default());
        assert_eq!(log.last(), None);
        // An old tick, nothing for 700 ms, then the thread every 20 ms and
        // one frame of the window.
        log.note(at(100), Ticker::Window);
        for ms in [800, 820, 840, 860] {
            log.note(at(ms), Ticker::Thread);
        }
        log.note(at(865), Ticker::Window);
        let found = log.summary(at(1500));
        assert_eq!((found.by_window, found.by_thread, found.total()), (1, 4, 5), "the tick at 100 ms is older than a second");
        assert!((found.longest_gap_ms - 700.0).abs() < 1e-3, "the wait before the tick at 800 ms counts: {found:?}");
        assert_eq!(log.last(), Some(at(865)));
        assert_eq!(log.summary(at(5000)), TickSummary::default(), "nothing recent");
    }

    #[test]
    fn the_tick_ring_keeps_the_newest_ticks() {
        let start = Instant::now();
        let at = |i: usize| start + Duration::from_millis(u64::try_from(i).unwrap());
        let mut log = TickLog::default();
        for i in 0..TICKS_KEPT + 40 {
            log.note(at(i), Ticker::Thread);
        }
        let found = log.summary(at(TICKS_KEPT + 39));
        assert_eq!(found.by_thread, u32::try_from(TICKS_KEPT).unwrap(), "all within the second, the oldest 40 replaced");
        assert!((found.longest_gap_ms - 1.0).abs() < 1e-3, "in order across the ring's end: {found:?}");
    }
}
