//! The cap on frames per second (« Max : 60 img/s » in the status bar),
//! kept without fighting the screen's vertical sync.
//!
//! The old rule slept until 1/limit after the previous frame's start. A
//! frame that waited for the screen (vertical sync) starts a little late;
//! measured from that late start, the next one slept again and missed the
//! next refresh: at 60 on a 60 Hz screen, frames could fall to 30, and on a
//! 144 Hz screen a cap of 60 gave 48. Now the frames keep a timetable:
//! each slot is 1/limit after the previous slot (not after the previous
//! start), a frame within `TOLERANCE` of its slot does not sleep, and a
//! frame later than its slot moves the timetable to itself. On average the
//! cap is exact; a frame already held by the screen never waits again.
//!
//! `Pacer::wait` is called by the window's shell (`shell.rs`) before each
//! frame, on the window's thread and without the application's lock (the
//! playback thread ticks during the sleep); `plan` is the pure rule it
//! follows.
//!
//! Also here: `Standing`, which tells when softlight's frames are held
//! back because it is not the program in front (a graphics driver's own
//! limit, which no cap of softlight's explains), from `in_front`.

use std::time::{Duration, Instant};

/// Share of a slot a frame may start early without sleeping: covers the
/// jitter of a frame released by the screen's refresh.
const TOLERANCE: f64 = 0.125;

/// The lowest cap `Pacer::wait` follows: a lower one (none is offered, see
/// `bars::FPS_LIMITS`) would make every click wait for the next slot, and
/// the window look frozen. A frame never sleeps longer than 1/15 s.
pub const MIN_FPS: u32 = 15;

/// What `plan` decides for one frame, in seconds on one clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    /// How long to sleep before starting the frame.
    pub sleep: f64,
    /// Earliest start of the next frame (its slot).
    pub next: f64,
}

/// The pacing rule. `now`: this frame's arrival; `next`: its slot (from
/// the previous `plan`); `slot`: 1/limit. Never sleeps more than one slot.
#[must_use]
pub fn plan(now: f64, next: f64, slot: f64) -> Plan {
    let slot = slot.max(0.0);
    let tolerance = slot * TOLERANCE;
    // A slot further than one frame away (the cap was just raised from a
    // slow one…) is brought back; one started early by the tolerance is not.
    let next = next.min(now + slot + tolerance);
    let start = now.max(next - tolerance);
    Plan { sleep: start - now, next: (next + slot).max(start + slot - tolerance) }
}

/// The time between two frames at a cap of `limit` frames per second,
/// never longer than at `MIN_FPS`.
#[must_use]
pub fn slot_of(limit: u32) -> f64 {
    1.0 / f64::from(limit.max(MIN_FPS))
}

/// The frame timetable kept by the window.
#[derive(Debug)]
pub struct Pacer {
    /// Where the clock's seconds count from.
    origin: Instant,
    /// The next frame's slot, in seconds since `origin`.
    next: f64,
}

impl Default for Pacer {
    fn default() -> Self {
        Self { origin: Instant::now(), next: 0.0 }
    }
}

impl Pacer {
    /// Holds the frame back to its slot when `limit` is set; returns how
    /// long it slept. Without a cap it only notes the frame. A cap below
    /// `MIN_FPS` is followed as `MIN_FPS`. Called by the window's shell
    /// (`shell.rs`) without the application's lock, so the playback thread
    /// keeps the light going during the sleep.
    pub fn wait(&mut self, limit: Option<u32>) -> Duration {
        let now = self.origin.elapsed().as_secs_f64();
        let Some(limit) = limit else {
            self.next = now;
            return Duration::ZERO;
        };
        let decided = plan(now, self.next, slot_of(limit));
        self.next = decided.next;
        let sleep = Duration::from_secs_f64(decided.sleep.max(0.0));
        if !sleep.is_zero() {
            std::thread::sleep(sleep);
        }
        sleep
    }

    /// Time left until the next slot, for egui's repaint request.
    #[must_use]
    pub fn until_next(&self) -> Duration {
        Duration::from_secs_f64((self.next - self.origin.elapsed().as_secs_f64()).max(0.0))
    }
}

/// Share of the pace softlight had in front under which it counts as held
/// back while it is not the program in front: 30 frames per second where
/// it showed 60, not the few a busy moment costs.
const BEHIND_SHARE: f64 = 0.75;
/// How long frames are counted before the pace is judged, in seconds.
const JUDGED_EVERY: f64 = 1.0;
/// A count that lasted more than this many times `JUDGED_EVERY` is not a
/// pace but a window that was held (a file dialog, a long stall).
const STALL_FACTOR: f64 = 2.0;

/// Whether softlight is the program in front, and whether its frames are
/// held back while it is not. Some graphics drivers hold the programs
/// behind to a few frames per second for all their windows together
/// (NVIDIA's « Fréquence d'images max. en arrière-plan » : measured 30,
/// 20 and 15 frames per second with 1, 2 and 3 output windows, whatever
/// the way of showing frames); softlight cannot lift that, it says so
/// (`bars::status_bar`, `perf_window`). Kept by `DesignApp`, noted at the
/// start of each frame (`DesignApp::begin_frame`).
///
/// The pace is counted second by second. A second spent in front gives
/// the pace softlight has on this card with this show; a second spent
/// behind is compared with it (and with the cap, if that is lower). A
/// card slow in front too is not "held back", and before softlight was
/// ever in front nothing is known: no alarm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standing {
    /// One of softlight's windows has the keyboard.
    pub in_front: bool,
    /// softlight is behind and shows clearly fewer frames than in front.
    pub slowed: bool,
    /// softlight was slowed behind at some time since launch: the
    /// Performances window keeps the explanation (looking at it brings
    /// softlight in front, and the slowdown stops).
    pub was_slowed: bool,
    /// Frames per second over the last whole second spent in front.
    front_fps: Option<f64>,
    /// When the second being counted started, on egui's clock.
    since: f64,
    /// Frames counted since.
    frames: u32,
    /// softlight was in front at every one of them.
    all_front: bool,
    /// softlight was behind at every one of them.
    all_behind: bool,
}

impl Default for Standing {
    fn default() -> Self {
        Self { in_front: true, slowed: false, was_slowed: false, front_fps: None, since: 0.0, frames: 0, all_front: true, all_behind: true }
    }
}

impl Standing {
    /// A frame starts at `now` (seconds of egui's clock), softlight in
    /// front or not, with the cap `limit`. Coming back in front ends a
    /// slowdown at once; the rest is judged once per `JUDGED_EVERY`.
    pub fn note(&mut self, in_front: bool, limit: Option<u32>, now: f64) {
        self.in_front = in_front;
        if in_front {
            self.slowed = false;
        }
        self.frames += 1;
        self.all_front &= in_front;
        self.all_behind &= !in_front;
        let elapsed = now - self.since;
        if elapsed < JUDGED_EVERY {
            return;
        }
        // A window held for long (a file dialog, a stall of several
        // seconds) says nothing of the pace: counted again from here.
        if elapsed <= JUDGED_EVERY * STALL_FACTOR {
            self.judge(f64::from(self.frames) / elapsed, limit);
        }
        (self.since, self.frames, self.all_front, self.all_behind) = (now, 0, true, true);
    }

    /// The count that just ended gave `fps` frames per second: in front
    /// all along, that is softlight's pace here; behind all along, it is
    /// compared with that pace and the cap; a mix judges nothing.
    fn judge(&mut self, fps: f64, limit: Option<u32>) {
        if self.all_front {
            self.front_fps = Some(fps);
        } else if self.all_behind {
            let expected = self.front_fps.map(|front| limit.map_or(front, |cap| front.min(f64::from(cap))));
            self.slowed = expected.is_some_and(|expected| fps < expected * BEHIND_SHARE);
            self.was_slowed |= self.slowed;
        }
    }
}

/// Whether one of softlight's windows has the keyboard, from what the
/// system says of each (`None`: it does not say). When it says nothing of
/// any, softlight counts as in front: no false alarm.
#[must_use]
pub fn in_front(windows: impl Iterator<Item = Option<bool>>) -> bool {
    let mut known = false;
    for focused in windows {
        match focused {
            Some(true) => return true,
            Some(false) => known = true,
            None => {}
        }
    }
    !known
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLOT_60: f64 = 1.0 / 60.0;

    /// Plays `seconds` of frames at `fps` into `standing`, from the clock
    /// `now` on; returns the clock afterwards.
    fn play(standing: &mut Standing, now: f64, in_front: bool, limit: Option<u32>, fps: f64, seconds: f64) -> f64 {
        let mut at = now;
        while at < now + seconds {
            at += 1.0 / fps;
            standing.note(in_front, limit, at);
        }
        at
    }

    #[test]
    fn behind_and_under_its_pace_in_front_is_slowed_and_remembered() {
        let mut standing = Standing::default();
        let now = play(&mut standing, 0.0, true, Some(60), 60.0, 3.0);
        assert!(standing.in_front && !standing.slowed && !standing.was_slowed);
        // Another program comes in front; the driver holds softlight's
        // three windows to 60 pictures per second together.
        let now = play(&mut standing, now, false, Some(60), 20.0, 2.5);
        assert!(!standing.in_front && standing.slowed && standing.was_slowed);
        // Back in front: no longer slowed from the first frame, but it is
        // remembered.
        standing.note(true, Some(60), now + 0.02);
        assert!(standing.in_front && !standing.slowed && standing.was_slowed);
    }

    #[test]
    fn behind_at_its_usual_pace_is_not_slowed() {
        let mut standing = Standing::default();
        let now = play(&mut standing, 0.0, true, Some(60), 60.0, 3.0);
        play(&mut standing, now, false, Some(60), 55.0, 3.0);
        assert!(!standing.slowed && !standing.was_slowed, "a few frames less: not held back");
        // A slow card: 2 frames per second in front, 2 behind, cap of 30.
        let mut weak = Standing::default();
        let now = play(&mut weak, 0.0, true, Some(30), 2.0, 4.0);
        let now = play(&mut weak, now, false, Some(30), 2.0, 4.0);
        assert!(!weak.slowed && !weak.was_slowed, "slow in front too");
        // A cap lowered while behind is what is expected from then on.
        let mut capped = Standing::default();
        let later = play(&mut capped, now, true, Some(60), 60.0, 3.0);
        play(&mut capped, later, false, Some(30), 30.0, 3.0);
        assert!(!capped.slowed, "30 frames per second under a cap of 30");
    }

    #[test]
    fn nothing_is_claimed_before_softlight_was_seen_in_front() {
        // Launched behind another program, on a card that draws slowly.
        let mut standing = Standing::default();
        play(&mut standing, 0.0, false, Some(30), 2.0, 5.0);
        assert!(!standing.in_front && !standing.slowed && !standing.was_slowed, "nothing to compare with: no alarm");
        // Without a cap, the pace it had in front is what counts.
        let mut uncapped = Standing::default();
        let now = play(&mut uncapped, 0.0, true, None, 144.0, 3.0);
        play(&mut uncapped, now, false, None, 48.0, 3.0);
        assert!(uncapped.slowed);
    }

    #[test]
    fn a_window_held_for_seconds_judges_nothing() {
        let mut standing = Standing::default();
        let now = play(&mut standing, 0.0, true, Some(60), 60.0, 3.0);
        // Behind, a file dialog holds the window for 8 s: one frame after.
        standing.note(false, Some(60), now + 0.01);
        standing.note(false, Some(60), now + 8.0);
        assert!(!standing.slowed && !standing.was_slowed, "a stall is not a pace");
        // The same in front does not become the pace to compare with.
        let mut held = Standing::default();
        let now = play(&mut held, 0.0, true, Some(60), 60.0, 3.0);
        held.note(true, Some(60), now + 8.0);
        play(&mut held, now + 8.0, false, Some(60), 55.0, 3.0);
        assert!(!held.slowed, "still compared with 60 frames per second");
        play(&mut held, now + 11.0, false, Some(60), 20.0, 3.0);
        assert!(held.slowed);
    }

    #[test]
    fn a_second_partly_in_front_judges_nothing() {
        let mut standing = Standing::default();
        let now = play(&mut standing, 0.0, true, Some(60), 60.0, 3.0);
        // Half a second behind and slow, then in front again.
        let now = play(&mut standing, now, false, Some(60), 20.0, 0.5);
        play(&mut standing, now, true, Some(60), 60.0, 3.0);
        assert!(!standing.slowed && !standing.was_slowed, "too short to tell");
    }

    #[test]
    fn softlight_is_in_front_when_one_of_its_windows_has_the_keyboard() {
        assert!(in_front([Some(false), Some(true)].into_iter()), "an output window has it");
        assert!(!in_front([Some(false), Some(false), None].into_iter()));
        assert!(in_front([None, None].into_iter()), "the system says nothing: no alarm");
        assert!(in_front(std::iter::empty()));
    }

    /// Frames released by a screen refreshing every `period`, with a
    /// work time shorter than that; returns the measured frame rate.
    fn rate_on_screen(period: f64, slot: f64, frames: usize) -> f64 {
        let (mut next, mut start) = (0.0, 0.0);
        let mut first = None;
        for _ in 0..frames {
            // The screen lets the frame in at its next refresh.
            let arrival = (start / period).ceil() * period + 1e-4;
            let decided = plan(arrival, next, slot);
            next = decided.next;
            let begin = arrival + decided.sleep;
            first.get_or_insert(begin);
            start = begin + 0.002;
        }
        let first = first.unwrap_or(0.0);
        #[allow(clippy::cast_precision_loss)]
        let rate = (frames - 1) as f64 / (start - 0.002 - first);
        rate
    }

    #[test]
    fn without_a_screen_the_cap_is_exact() {
        let (mut now, mut next) = (0.0, 0.0);
        for _ in 0..600 {
            let decided = plan(now, next, SLOT_60);
            next = decided.next;
            now += decided.sleep + 0.001; // 1 ms of work, then the next frame arrives
        }
        let rate = 600.0 / now;
        assert!((rate - 60.0).abs() < 0.5, "{rate}");
    }

    #[test]
    fn a_60_hz_screen_with_a_cap_of_60_is_never_halved() {
        for period in [1.0 / 60.0, 1.0 / 59.94, 1.0 / 60.05] {
            let rate = rate_on_screen(period, SLOT_60, 600);
            assert!(rate > 59.0, "period {period}: {rate}");
        }
    }

    #[test]
    fn a_144_hz_screen_with_a_cap_of_60_gives_about_60() {
        let rate = rate_on_screen(1.0 / 144.0, SLOT_60, 600);
        assert!((rate - 60.0).abs() < 2.0, "{rate}");
    }

    #[test]
    fn a_cap_above_the_screen_follows_the_screen() {
        let rate = rate_on_screen(1.0 / 60.0, 1.0 / 120.0, 600);
        assert!((rate - 60.0).abs() < 1.0, "{rate}");
    }

    #[test]
    fn no_cap_can_freeze_the_window() {
        let longest = 1.0 / f64::from(MIN_FPS);
        for limit in [0, 1, 5, MIN_FPS, 30, 240] {
            let slot = slot_of(limit);
            assert!(slot <= longest + 1e-12, "{limit} img/s: a slot of {slot} s");
            // Even a timetable far ahead never holds a frame longer.
            assert!(plan(0.0, 100.0, slot).sleep <= longest + 1e-12, "{limit} img/s");
        }
        for offered in crate::bars::FPS_LIMITS.into_iter().flatten() {
            assert!(offered >= MIN_FPS, "the menu offers {offered} img/s");
        }
    }

    #[test]
    fn a_late_frame_moves_the_timetable_and_never_sleeps_more_than_a_slot() {
        let late = plan(10.0, 1.0, SLOT_60);
        assert!(late.sleep.abs() < 1e-12);
        assert!(late.next > 10.0 && late.next <= 10.0 + SLOT_60);
        let early = plan(0.0, 5.0, SLOT_60);
        assert!(early.sleep <= SLOT_60 + 1e-12, "a lowered cap does not stall");
        let within = plan(1.0, 1.0 + SLOT_60 * 0.1, SLOT_60);
        assert!(within.sleep.abs() < 1e-12, "within the tolerance: no sleep");
        assert!((within.next - (1.0 + SLOT_60 * 1.1)).abs() < 1e-9, "the timetable keeps its step");
    }
}
