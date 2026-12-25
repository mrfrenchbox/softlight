//! The tempo: tapped (the Tap button, the T key, a MIDI pad), typed,
//! followed from a MIDI clock (`crate::midi`), or heard in the sound
//! (`crate::listen`, « Source du tempo »).
//!
//! Tap tempo (`TapTempo`, pure): the tempo is the average over the last
//! eight taps; a pause of more than two seconds starts again; a tap far
//! off the beat (an accidental double tap, a missed beat) is ignored.
//! The next tap, if it agrees with that one, counts: on the same tempo
//! (a missed beat) the average of the taps before is kept; on another
//! tempo the two start a new one. Every tap that counts
//! sets the downbeat: the first beat of the bar is the tap's moment
//! (`Show::tap` moves the beat clock to the nearest bar line there, and
//! the running timelines with it, so nothing jumps).
//!
//! A tempo heard in the sound (`Show::follow_heard`) comes with a moment
//! one of its beats fell: the beat clock is put on the nearest whole beat
//! there (never more than half a beat away), the running timelines with
//! it. The sound does not know where the bar starts: a tap does, and while
//! the sound sets the tempo a tap only puts the bar line, as with a MIDI
//! clock.
//!
//! `Show::tap` is called on the window's thread (the Tap button, T) and
//! by the tick that applies MIDI input, which knows the moment the pad
//! was hit even when its tick comes later.

use std::collections::VecDeque;

use super::*;

/// Slowest and fastest tempo, in beats per minute (typed or followed).
pub const BPM_RANGE: std::ops::RangeInclusive<f32> = 20.0..=300.0;
/// Taps the tempo is averaged over.
const TAPS: usize = 8;
/// A pause longer than this starts a new tempo, in seconds.
const PAUSE: f64 = 2.0;
/// Taps closer than this are one tap bounced (300 BPM).
const BOUNCE: f64 = 0.2;
/// A tap whose interval is further than this from the average (a share
/// of it) is off the beat.
const OFF_BEAT: f64 = 0.4;

/// What a tap did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tap {
    /// Nothing: a bounce, or far off the beat.
    Ignored,
    /// It counts: the tempo, once there are two taps.
    Counted(Option<f32>),
}

/// Tap tempo (see the module's header).
#[derive(Debug, Clone, Default)]
pub struct TapTempo {
    /// The moment of the last tap that counts, in seconds.
    last: Option<f64>,
    /// The intervals between the last taps that count (`TAPS - 1` at
    /// most), oldest first. Kept as intervals so that a missed beat does
    /// not count as one long beat.
    intervals: VecDeque<f64>,
    /// The moment of a tap just ignored as off the beat.
    odd: Option<f64>,
}

impl TapTempo {
    /// A tap at `at` (seconds; only differences matter).
    pub fn tap(&mut self, at: f64) -> Tap {
        let Some(last) = self.last else {
            return self.start(at);
        };
        let gap = at - last;
        if !(0.0..=PAUSE).contains(&gap) {
            return self.start(at);
        }
        if gap < BOUNCE {
            return Tap::Ignored;
        }
        if let Some(average) = self.interval()
            && self.intervals.len() > 1
            && !agrees(gap, average)
        {
            return self.off_beat(at, average);
        }
        self.odd = None;
        self.keep(at, gap);
        Tap::Counted(self.bpm())
    }

    /// The first tap of a new tempo.
    fn start(&mut self, at: f64) -> Tap {
        self.intervals.clear();
        self.odd = None;
        self.last = Some(at);
        Tap::Counted(None)
    }

    /// A tap that counts, `gap` after the one before it.
    fn keep(&mut self, at: f64, gap: f64) {
        self.last = Some(at);
        self.intervals.push_back(gap);
        while self.intervals.len() > TAPS - 1 {
            self.intervals.pop_front();
        }
    }

    /// A tap far off the beat. The next one, if it agrees with it, counts:
    /// at the same tempo it was a missed beat, and the taps before it
    /// still count; at another tempo, the two start a new one.
    fn off_beat(&mut self, at: f64, average: f64) -> Tap {
        match self.odd {
            Some(odd) if (BOUNCE..=PAUSE).contains(&(at - odd)) => {
                if !agrees(at - odd, average) {
                    self.start(odd);
                }
                self.odd = None;
                self.keep(at, at - odd);
                Tap::Counted(self.bpm())
            }
            _ => {
                self.odd = Some(at);
                Tap::Ignored
            }
        }
    }

    /// The average interval of the taps kept, if there are at least two.
    fn interval(&self) -> Option<f64> {
        // Seven intervals at most: exact as a float.
        #[allow(clippy::cast_precision_loss)]
        let count = self.intervals.len() as f64;
        (count > 0.0).then(|| self.intervals.iter().sum::<f64>() / count)
    }

    /// The tempo of the taps kept, within `BPM_RANGE`.
    #[must_use]
    pub fn bpm(&self) -> Option<f32> {
        let interval = self.interval()?;
        if interval <= 0.0 {
            return None;
        }
        // A tempo within a few hundred beats per minute.
        #[allow(clippy::cast_possible_truncation)]
        let bpm = (60.0 / interval) as f32;
        Some(bpm.clamp(*BPM_RANGE.start(), *BPM_RANGE.end()))
    }
}

/// Whether an interval between two taps is on the beat of `average`.
fn agrees(gap: f64, average: f64) -> bool {
    (gap - average).abs() <= OFF_BEAT * average
}

/// The tempo's state beside `Show::bpm` itself. Never saved.
#[derive(Debug, Clone, Default)]
pub struct Tempo {
    /// The taps so far.
    pub taps: TapTempo,
    /// The tempo follows a running MIDI clock (`MidiMap::follow_clock`):
    /// a tap then only sets the downbeat.
    pub clock_followed: bool,
    /// The tempo follows the sound (`crate::listen`): a tap then only sets
    /// the downbeat, and the BPM is not typed.
    pub sound_followed: bool,
}

impl Show {
    /// A tap at `at` (the show's seconds, `Show::now`): the tempo follows
    /// the last taps (unless a MIDI clock sets it), and the downbeat is
    /// where the tap was.
    pub fn tap(&mut self, at: f64) {
        let Tap::Counted(bpm) = self.tempo.taps.tap(at) else { return };
        if let Some(bpm) = bpm.filter(|_| !self.tempo.clock_followed && !self.tempo.sound_followed) {
            self.bpm = bpm;
        }
        self.align_beat(at, f64::from(BAR));
        self.note_downbeat();
    }

    /// The first beat of the bar is at `at` (the show's seconds), as
    /// another program says (`crate::osc`): the bar line is put there,
    /// as a tap does, but the tempo and the taps are left alone and it is
    /// not counted as this show's own (`happened.rs`).
    pub fn downbeat_at(&mut self, at: f64) {
        if at.is_finite() {
            self.align_beat(at, f64::from(BAR));
        }
    }

    /// A tempo heard in the sound, `bpm`, with one of its beats at
    /// `beat_at` (the show's seconds, `Show::now`): the tempo is taken
    /// (within `BPM_RANGE`), and the beat clock put on the nearest whole
    /// beat there. Not a number changes nothing.
    pub fn follow_heard(&mut self, bpm: f32, beat_at: f64) {
        if !(bpm.is_finite() && beat_at.is_finite()) {
            return;
        }
        self.set_bpm(bpm);
        self.align_beat(beat_at, 1.0);
    }

    /// Puts the beat clock on the nearest multiple of `unit` beats at `at`
    /// (seconds; a bar line for a tap, a beat for the sound), moving the
    /// running scene's and cues' starts with it: the timelines go on
    /// without a jump, and so do the videos held to the tempo.
    fn align_beat(&mut self, at: f64, unit: f64) {
        let since = self.clock_time.map_or(0.0, |before| at - before);
        let bpm = if self.bpm.is_finite() { f64::from(self.bpm.max(0.0)) } else { 0.0 };
        let beats = self.beat_clock + since * bpm / 60.0;
        self.shift_beats((beats / unit).round() * unit - beats);
    }

    /// Moves the beat clock, and with it all that plays on it, so that
    /// nothing jumps.
    fn shift_beats(&mut self, shift: f64) {
        self.beat_clock += shift;
        self.scene_started += shift;
        for (_, started) in &mut self.active_cues {
            *started += shift;
        }
        self.shift_timeline(shift);
        self.videos.shift_beats(shift);
    }

    /// The tempo times `times` (0.5 or 2, the ÷2 and ×2 buttons): the same
    /// music counted otherwise, so a bar line of the slower tempo is one
    /// of the faster, and the timelines do not jump. The taps so far are
    /// forgotten. `false`, and nothing done, out of `BPM_RANGE`.
    pub fn scale_tempo(&mut self, times: f32) -> bool {
        let bpm = self.bpm * times;
        if !BPM_RANGE.contains(&bpm) {
            return false;
        }
        self.bpm = bpm;
        self.tempo.taps = TapTempo::default();
        let bar = f64::from(BAR);
        let ahead = (self.beat_clock * f64::from(times) - self.beat_clock).rem_euclid(bar);
        self.shift_beats(if ahead > bar / 2.0 { ahead - bar } else { ahead });
        true
    }

    /// The tempo typed, kept within `BPM_RANGE`; not a number is ignored.
    pub fn set_bpm(&mut self, bpm: f32) {
        if bpm.is_finite() {
            self.bpm = bpm.clamp(*BPM_RANGE.start(), *BPM_RANGE.end());
        }
    }

    /// Whether a scene is fading in.
    #[must_use]
    pub const fn fading(&self) -> bool {
        self.fade.is_some()
    }
}

/// Beats in a bar.
const BAR: u8 = 4;

#[cfg(test)]
mod tests {
    use super::*;

    /// Taps at `interval` seconds, `count` of them, from `start`; the
    /// last tempo given.
    fn tap_steadily(tempo: &mut TapTempo, start: f64, interval: f64, count: u32) -> Option<f32> {
        let mut bpm = None;
        for n in 0..count {
            if let Tap::Counted(Some(found)) = tempo.tap(start + interval * f64::from(n)) {
                bpm = Some(found);
            }
        }
        bpm
    }

    #[test]
    fn the_tempo_is_the_average_of_the_last_eight_taps() {
        let mut tempo = TapTempo::default();
        assert_eq!(tempo.tap(0.0), Tap::Counted(None), "one tap says no tempo");
        let bpm = tap_steadily(&mut tempo, 0.5, 0.5, 7).unwrap();
        assert!((bpm - 120.0).abs() < 0.05, "{bpm}");
        // A slow drift of the hand: only the last eight taps count.
        let bpm = tap_steadily(&mut tempo, 4.0, 0.55, 30).unwrap();
        assert!((bpm - 60.0 / 0.55).abs() < 0.5, "{bpm}");
    }

    #[test]
    fn a_pause_starts_again() {
        let mut tempo = TapTempo::default();
        tap_steadily(&mut tempo, 0.0, 0.5, 8);
        assert_eq!(tempo.tap(10.0), Tap::Counted(None), "a new first tap");
        let bpm = tap_steadily(&mut tempo, 10.75, 0.75, 4).unwrap();
        assert!((bpm - 80.0).abs() < 0.05, "{bpm}");
    }

    #[test]
    fn a_tap_off_the_beat_is_ignored() {
        let mut tempo = TapTempo::default();
        tap_steadily(&mut tempo, 0.0, 0.5, 5);
        // A bounce of the last tap, then an accidental one in between:
        // neither counts…
        assert_eq!(tempo.tap(2.1), Tap::Ignored);
        assert_eq!(tempo.tap(2.25), Tap::Ignored);
        // …and the next tap on the beat carries on at the same tempo.
        let Tap::Counted(Some(bpm)) = tempo.tap(2.5) else { panic!("counted") };
        assert!((bpm - 120.0).abs() < 1.0, "{bpm}");
    }

    #[test]
    fn a_missed_beat_does_not_halve_the_tempo() {
        let mut tempo = TapTempo::default();
        tap_steadily(&mut tempo, 0.0, 0.5, 6);
        assert_eq!(tempo.tap(3.5), Tap::Ignored, "a beat was missed: twice the interval");
        // Tapping on at the same pace from there: the first one after the
        // miss is off too, but agrees with it: a new tempo, same beat.
        let Tap::Counted(Some(bpm)) = tempo.tap(4.0) else { panic!("counted") };
        assert!((bpm - 120.0).abs() < 0.1, "{bpm}");
    }

    #[test]
    fn a_missed_beat_keeps_the_average_of_the_taps_before_it() {
        let mut tempo = TapTempo::default();
        tap_steadily(&mut tempo, 0.0, 0.5, 8);
        assert_eq!(tempo.tap(4.5), Tap::Ignored, "a beat missed");
        // The hand comes back a little slow: the seven intervals before
        // the miss still count, not only the last two taps (111 BPM).
        let Tap::Counted(Some(bpm)) = tempo.tap(5.04) else { panic!("counted") };
        let kept = 60.0 / ((0.5 * 6.0 + 0.54) / 7.0);
        assert!((f64::from(bpm) - kept).abs() < 0.1, "{bpm} instead of {kept}");
    }

    #[test]
    fn a_new_tempo_is_taken_after_two_agreeing_taps() {
        let mut tempo = TapTempo::default();
        tap_steadily(&mut tempo, 0.0, 0.5, 8);
        // Suddenly 80 BPM: the first is off, the second agrees with it.
        assert_eq!(tempo.tap(3.5 + 0.75), Tap::Ignored);
        let Tap::Counted(Some(bpm)) = tempo.tap(3.5 + 1.5) else { panic!("counted") };
        assert!((bpm - 80.0).abs() < 0.1, "{bpm}");
    }

    #[test]
    fn the_tempo_stays_within_its_range() {
        let mut tempo = TapTempo::default();
        assert_eq!(tap_steadily(&mut tempo, 0.0, 1.9, 3).map(|bpm| bpm >= 20.0), Some(true));
        assert_eq!(tempo.tap(0.0), Tap::Counted(None), "going backwards starts again");
    }

    #[test]
    fn a_tap_sets_the_tempo_and_the_downbeat_without_moving_timelines() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.bpm = 120.0;
        show.store_scene();
        show.launch_scene(0);
        show.update(0.0);
        show.update(3.3); // 6.6 beats gone by at 120 BPM: between two beats.
        let timeline_before = show.clip_elapsed_beats().unwrap();
        show.tap(3.3);
        show.tap(3.8);
        show.update(3.8);
        let bar = show.beat_clock / 4.0;
        assert!((bar - bar.round()).abs() < 1e-6, "the last tap is a bar line: {}", show.beat_clock);
        // At 120 BPM, half a second is one beat.
        let timeline = show.clip_elapsed_beats().unwrap();
        assert!((timeline - (timeline_before + 1.0)).abs() < 1e-3, "the scene's timeline went on without a jump: {timeline}");
    }

    #[test]
    fn a_followed_clock_keeps_its_tempo_the_tap_only_sets_the_downbeat() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.bpm = 100.0;
        show.tempo.clock_followed = true;
        show.tap(0.0);
        show.tap(0.5);
        show.tap(1.0);
        assert!((show.bpm - 100.0).abs() < 1e-6, "{}", show.bpm);
        show.tempo.clock_followed = false;
        show.tap(1.5);
        assert!((show.bpm - 120.0).abs() < 0.1, "the tap takes over: {}", show.bpm);
    }

    #[test]
    fn a_heard_tempo_is_taken_and_its_beat_put_on_the_nearest_whole_beat() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.bpm = 120.0;
        show.store_scene();
        show.launch_scene(0);
        show.update(0.0);
        show.update(10.1); // 20.2 beats at 120 BPM.
        let timeline_before = show.clip_elapsed_beats().unwrap();
        // A beat heard 0.15 s ago, at 128 BPM.
        show.follow_heard(128.0, 9.95);
        assert!((show.bpm - 128.0).abs() < 1e-6);
        // At 9.95 s the clock is on a whole beat: 0.15 s later, 0.32 beat on.
        let at_beat = show.beat_clock - 0.15 * 128.0 / 60.0;
        assert!((at_beat - at_beat.round()).abs() < 1e-6, "{}", show.beat_clock);
        let moved = show.clip_elapsed_beats().unwrap() - timeline_before;
        assert!(moved.abs() < 1e-3, "the scene's timeline did not jump: {moved}");
        // Never more than half a beat away.
        let before = show.beat_clock;
        show.follow_heard(128.0, 10.1 - 0.2 * 60.0 / 128.0);
        assert!((show.beat_clock - before).abs() <= 0.5 + 1e-9);
        show.follow_heard(f32::NAN, 10.0);
        show.follow_heard(128.0, f64::INFINITY);
        assert!((show.bpm - 128.0).abs() < 1e-6, "not a number changes nothing");
    }

    #[test]
    fn while_the_sound_sets_the_tempo_a_tap_only_sets_the_downbeat() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.bpm = 128.0;
        show.tempo.sound_followed = true;
        show.update(0.0);
        show.tap(0.0);
        show.tap(0.5);
        show.tap(1.0);
        assert!((show.bpm - 128.0).abs() < 1e-6, "{}", show.bpm);
        show.update(1.0);
        let bar = show.beat_clock / 4.0;
        assert!((bar - bar.round()).abs() < 1e-6, "the last tap is a bar line: {}", show.beat_clock);
    }

    #[test]
    fn twice_the_tempo_keeps_the_bar_line_and_the_timelines() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.bpm = 90.0;
        show.store_scene();
        show.launch_scene(0);
        show.update(0.0);
        show.update(4.5); // 6.75 beats: 2.75 beats into the second bar.
        let timeline = show.clip_elapsed_beats().unwrap();
        assert!(show.scale_tempo(2.0));
        assert!((show.bpm - 180.0).abs() < 1e-3);
        // 5.5 beats into it at twice the tempo: 1.5 beats after a bar line.
        assert!((show.beat_clock.rem_euclid(4.0) - 1.5).abs() < 1e-6, "{}", show.beat_clock);
        assert!((show.clip_elapsed_beats().unwrap() - timeline).abs() < 1e-3, "no jump");
        assert!(!show.scale_tempo(2.0), "360 BPM is too fast");
        assert!((show.bpm - 180.0).abs() < 1e-3);
    }

    #[test]
    fn a_typed_tempo_is_kept_in_range() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.set_bpm(128.5);
        assert!((show.bpm - 128.5).abs() < 1e-6);
        show.set_bpm(1000.0);
        assert!((show.bpm - 300.0).abs() < 1e-6);
        show.set_bpm(1.0);
        assert!((show.bpm - 20.0).abs() < 1e-6);
        show.set_bpm(f32::NAN);
        assert!((show.bpm - 20.0).abs() < 1e-6, "not a number changes nothing");
    }
}
