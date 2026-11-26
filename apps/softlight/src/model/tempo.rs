//! The tempo: tapped (the Tap button, the T key, a MIDI pad), typed, or
//! followed from a MIDI clock (`crate::midi`).
//!
//! Tap tempo (`TapTempo`, pure): the tempo is the average over the last
//! eight taps; a pause of more than two seconds starts again; a tap far
//! off the beat (an accidental double tap, a missed beat) is ignored,
//! and two off taps that agree start a new tempo. Every tap that counts
//! sets the downbeat: the first beat of the bar is the tap's moment
//! (`Show::tap` moves the beat clock to the nearest bar line there, and
//! the running timelines with it, so nothing jumps).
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
    /// Moments of the last taps that count, in seconds, oldest first.
    taps: VecDeque<f64>,
    /// The moment of a tap just ignored as off the beat.
    odd: Option<f64>,
}

impl TapTempo {
    /// A tap at `at` (seconds; only differences matter).
    pub fn tap(&mut self, at: f64) -> Tap {
        let Some(last) = self.taps.back().copied() else {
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
            && self.taps.len() > 2
            && (gap - average).abs() > OFF_BEAT * average
        {
            return self.off_beat(at);
        }
        self.odd = None;
        self.keep(at);
        Tap::Counted(self.bpm())
    }

    /// The first tap of a new tempo.
    fn start(&mut self, at: f64) -> Tap {
        self.taps.clear();
        self.odd = None;
        self.keep(at);
        Tap::Counted(None)
    }

    fn keep(&mut self, at: f64) {
        self.taps.push_back(at);
        while self.taps.len() > TAPS {
            self.taps.pop_front();
        }
    }

    /// A tap far off the beat. Two in a row that agree with each other
    /// are a new tempo.
    fn off_beat(&mut self, at: f64) -> Tap {
        match self.odd {
            Some(odd) if (BOUNCE..=PAUSE).contains(&(at - odd)) => {
                self.start(odd);
                self.keep(at);
                Tap::Counted(self.bpm())
            }
            _ => {
                self.odd = Some(at);
                Tap::Ignored
            }
        }
    }

    /// The average time between the taps kept, if there are at least two.
    fn interval(&self) -> Option<f64> {
        let (first, last) = (self.taps.front()?, self.taps.back()?);
        let gaps = self.taps.len().checked_sub(1)?;
        // Eight taps at most: exact as a float.
        #[allow(clippy::cast_precision_loss)]
        let gaps = gaps as f64;
        (gaps > 0.0).then(|| (last - first) / gaps)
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

/// The tempo's state beside `Show::bpm` itself. Never saved.
#[derive(Debug, Clone, Default)]
pub struct Tempo {
    /// The taps so far.
    pub taps: TapTempo,
    /// The tempo follows a running MIDI clock (`MidiMap::follow_clock`):
    /// a tap then only sets the downbeat.
    pub clock_followed: bool,
}

impl Show {
    /// A tap at `at` (the show's seconds, `Show::now`): the tempo follows
    /// the last taps (unless a MIDI clock sets it), and the downbeat is
    /// where the tap was.
    pub fn tap(&mut self, at: f64) {
        let Tap::Counted(bpm) = self.tempo.taps.tap(at) else { return };
        if let Some(bpm) = bpm.filter(|_| !self.tempo.clock_followed) {
            self.bpm = bpm;
        }
        self.align_downbeat(at);
    }

    /// Puts the beat clock on the nearest bar line at `at` (seconds),
    /// moving the running scene's and cues' starts with it: the
    /// timelines go on without a jump, and so do the videos held to the
    /// tempo.
    fn align_downbeat(&mut self, at: f64) {
        let since = self.clock_time.map_or(0.0, |before| at - before);
        let bpm = if self.bpm.is_finite() { f64::from(self.bpm.max(0.0)) } else { 0.0 };
        let beats = self.beat_clock + since * bpm / 60.0;
        let shift = (beats / f64::from(BAR)).round() * f64::from(BAR) - beats;
        self.beat_clock += shift;
        self.scene_started += shift;
        for (_, started) in &mut self.active_cues {
            *started += shift;
        }
        self.videos.shift_beats(shift);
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
