//! What is done with the estimates (`detector.rs`): when a tempo is sure
//! enough to be given to the show, and when its beat is put back in place.
//! The rules of the script of 13 December 2026:
//! - an estimate counts only with some sound (a peak over 0.003) and a
//!   rhythm that repeats (confidence over 0.15); it is « steady » after
//!   five estimates in a row within 1.5 BPM of each other (2.5 s);
//! - the first tempo is taken once steady with a confidence over 0.2;
//!   another one, more than 0.8 BPM away from the one held, only after
//!   ten steady estimates (5 s) with a confidence over 0.25: a break or a
//!   fill does not move the tempo;
//! - with the tempo held, its beat is put back in place every 16 beats
//!   (the script: 64), with the tempo as heard then, so a tempo taken a
//!   little off is corrected;
//! - neither is done while the last 2 s are weak beside the window (a
//!   break with pads and no kick): their beat would be the earlier
//!   music's, and could put the show half a beat off.
//!
//! Silence or a sound without rhythm gives nothing: the show keeps the
//! last tempo. Pure: seconds are given by the caller (the listening
//! thread, `listener.rs`, with the time of the last sample heard).

use crate::Hearing;
use crate::detector::{Detector, Estimate};

/// The tempos looked for, in BPM (those of the script).
pub const MIN_BPM: f64 = 85.0;
pub const MAX_BPM: f64 = 205.0;
/// Below this peak the sound is silence.
const SILENT_PEAK: f32 = 0.003;
/// Below this confidence there is no clear rhythm.
const MIN_CONFIDENCE: f64 = 0.15;
/// Two estimates this close (BPM) are the same tempo.
const SAME_TEMPO: f64 = 1.5;
/// A tempo held moves only for one further away than this (BPM).
const NEW_TEMPO: f64 = 0.8;
/// Steady estimates, and confidence, needed for a first tempo…
const FIRST_STEADY: u32 = 5;
const FIRST_CONFIDENCE: f64 = 0.2;
/// …and for another one.
const CHANGE_STEADY: u32 = 10;
const CHANGE_CONFIDENCE: f64 = 0.25;
/// The beat is put back in place every so many beats.
const REALIGN_BEATS: f64 = 16.0;
/// Below this `Estimate::recent` the end of the window is a break: no
/// tempo nor beat is given.
const MIN_RECENT: f64 = 0.5;

/// A tempo for the show, with a moment one of its beats fell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// Beats per minute.
    pub bpm: f64,
    /// When a beat fell, in the caller's seconds.
    pub beat_at: f64,
}

/// The sound heard so far and what was made of it.
#[derive(Debug, Clone)]
pub struct Ears {
    detector: Detector,
    /// The loudest sample since the last `listen`.
    peak: f32,
    /// The tempo given to the show, if any.
    held: Option<f64>,
    /// The previous estimate's tempo, and how many in a row agreed.
    previous: f64,
    steady: u32,
    /// When a tempo or a beat was last given.
    last_given: f64,
}

impl Ears {
    /// Ears for a sound at `rate` samples per second.
    #[must_use]
    pub fn new(rate: u32) -> Self {
        Self { detector: Detector::new(rate), peak: 0.0, held: None, previous: 0.0, steady: 0, last_given: f64::NEG_INFINITY }
    }

    /// Adds samples (one channel, -1 to 1).
    pub fn hear(&mut self, samples: &[f32]) {
        for sample in samples.iter().filter(|s| s.is_finite()) {
            self.peak = self.peak.max(sample.abs());
        }
        self.detector.push(samples);
    }

    /// What the sound says now, `now` being the time of its last sample:
    /// how it is heard, and a tempo to give the show when there is one.
    pub fn listen(&mut self, now: f64) -> (Hearing, Option<Heard>) {
        let peak = std::mem::take(&mut self.peak);
        let estimate = self.detector.estimate(MIN_BPM, MAX_BPM).filter(|e| e.confidence > MIN_CONFIDENCE);
        let Some(estimate) = estimate.filter(|_| peak > SILENT_PEAK) else {
            self.steady = 0;
            let hearing = if peak <= SILENT_PEAK { Hearing::Silence } else { Hearing::NoRhythm };
            return (hearing, None);
        };
        let heard = self.follow(now, estimate);
        // A tempo heard far from the one held is said while it is checked.
        let hearing = match self.held {
            Some(held) if (estimate.bpm - held).abs() <= NEW_TEMPO => Hearing::Steady(to_f32(held)),
            _ => Hearing::Searching(to_f32(estimate.bpm)),
        };
        (hearing, heard)
    }

    /// Counts an estimate; gives a tempo when it is taken, or its beat
    /// when it is time to put it back in place.
    fn follow(&mut self, now: f64, estimate: Estimate) -> Option<Heard> {
        self.steady = if (estimate.bpm - self.previous).abs() < SAME_TEMPO { self.steady + 1 } else { 0 };
        self.previous = estimate.bpm;
        if self.steady < FIRST_STEADY || estimate.recent < MIN_RECENT {
            return None;
        }
        let beat_at = now - estimate.since_beat;
        match self.held {
            Some(held) if (estimate.bpm - held).abs() <= NEW_TEMPO => {
                if now - self.last_given < REALIGN_BEATS * 60.0 / held {
                    return None;
                }
                self.held = Some(estimate.bpm);
                self.last_given = now;
                Some(Heard { bpm: estimate.bpm, beat_at })
            }
            held => {
                let sure = if held.is_some() { self.steady >= CHANGE_STEADY && estimate.confidence > CHANGE_CONFIDENCE } else { estimate.confidence > FIRST_CONFIDENCE };
                if !sure {
                    return None;
                }
                self.held = Some(estimate.bpm);
                self.last_given = now;
                Some(Heard { bpm: estimate.bpm, beat_at })
            }
        }
    }
}

/// A tempo as the interface shows it.
#[allow(clippy::cast_possible_truncation)] // a tempo between 85 and 205
fn to_f32(bpm: f64) -> f32 {
    bpm as f32
}

#[cfg(test)]
#[allow(clippy::cast_possible_truncation)] // made-up noise samples
mod tests {
    use super::*;
    use crate::detector::tests::{beat, music};

    /// Feeds `samples` in 10 ms pieces from `start` seconds, listening
    /// every half second; returns what was given and the last hearing.
    fn run(ears: &mut Ears, samples: &[f32], rate: u32, start: f64) -> (Vec<Heard>, Hearing) {
        let piece = (rate / 100) as usize;
        let mut given = Vec::new();
        let mut hearing = Hearing::Silence;
        for (i, chunk) in samples.chunks(piece).enumerate() {
            ears.hear(chunk);
            let done = (i + 1) * piece;
            if done.is_multiple_of(rate as usize / 2) {
                let now = start + done as f64 / f64::from(rate);
                let (h, heard) = ears.listen(now);
                hearing = h;
                given.extend(heard);
            }
        }
        (given, hearing)
    }

    /// How far `at` is from a beat of a sound at `bpm` that started on a
    /// beat at `start`, in seconds.
    fn off_beat(at: f64, bpm: f64, start: f64) -> f64 {
        let period = 60.0 / bpm;
        let off = (at - start).rem_euclid(period);
        off.min(period - off)
    }

    #[test]
    fn a_steady_beat_gives_its_tempo_once_then_puts_the_beat_back_every_64_beats() {
        let mut ears = Ears::new(48_000);
        let (given, hearing) = run(&mut ears, &beat(128.0, 50.0, 48_000, 0.02), 48_000, 0.0);
        assert!(!given.is_empty(), "nothing given");
        assert!(matches!(hearing, Hearing::Steady(bpm) if (bpm - 128.0).abs() < 1.0), "{hearing:?}");
        for heard in &given {
            assert!((heard.bpm - 128.0).abs() < 1.0, "{heard:?}");
            assert!(off_beat(heard.beat_at, 128.0, 0.0) < 0.03, "{heard:?}");
        }
        // Taken after 8.5 s at the latest (6 s of sound and 2.5 s steady),
        // then once per 16 beats (7.5 s at 128 BPM): six in 50 s.
        assert!(given[0].beat_at < 8.5, "{given:?}");
        assert_eq!(given.len(), 6, "{given:?}");
        assert!(given.windows(2).all(|w| w[1].beat_at - w[0].beat_at >= 16.0 * 60.0 / 128.0 - 0.6), "{given:?}");
    }

    #[test]
    fn a_new_tempo_is_taken_only_once_it_holds() {
        let mut ears = Ears::new(44_100);
        let (first, _) = run(&mut ears, &beat(120.0, 20.0, 44_100, 0.02), 44_100, 0.0);
        assert!(first.iter().all(|h| (h.bpm - 120.0).abs() < 1.0));
        // The new tempo fills the 16 s heard after 16 s; ten steady
        // estimates later it is taken.
        let (second, _) = run(&mut ears, &music(174.0, 30.0, 44_100), 44_100, 20.0);
        let taken = second.iter().find(|h| (h.bpm - 174.0).abs() < 1.0).unwrap_or_else(|| unreachable!("{second:?}"));
        assert!(off_beat(taken.beat_at, 174.0, 20.0) < 0.03, "{taken:?}");
    }

    #[test]
    fn silence_and_noise_give_nothing_and_say_so() {
        let mut ears = Ears::new(44_100);
        let (given, hearing) = run(&mut ears, &vec![0.0; 44_100 * 10], 44_100, 0.0);
        assert!(given.is_empty());
        assert_eq!(hearing, Hearing::Silence);
        let mut random = crate::detector::tests::Noise::new(3);
        let noise: Vec<f32> = (0..44_100 * 10).map(|_| (0.3 * random.next()) as f32).collect();
        let (given, hearing) = run(&mut ears, &noise, 44_100, 10.0);
        assert!(given.is_empty(), "{given:?}");
        assert_eq!(hearing, Hearing::NoRhythm);
    }

    #[test]
    fn nothing_is_given_during_a_break_without_kick() {
        let mut ears = Ears::new(44_100);
        let (before, _) = run(&mut ears, &beat(128.0, 20.0, 44_100, 0.02), 44_100, 0.0);
        assert!(!before.is_empty());
        // 6 s of a held chord: the window is still mostly beat, the next
        // beat to put back in place is due, but the end is weak.
        let mut random = crate::detector::tests::Noise::new(5);
        let pads: Vec<f32> = (0..44_100 * 6)
            .map(|i| {
                let t = f64::from(i) / 44_100.0;
                (0.1 * (std::f64::consts::TAU * 220.0 * t).sin() + 0.01 * random.next()) as f32
            })
            .collect();
        let (during, _) = run(&mut ears, &pads, 44_100, 20.0);
        assert!(during.is_empty(), "{during:?}");
    }

    #[test]
    fn a_new_tempo_is_said_while_it_is_checked() {
        let mut ears = Ears::new(44_100);
        run(&mut ears, &beat(120.0, 12.0, 44_100, 0.02), 44_100, 0.0);
        let (_, hearing) = run(&mut ears, &beat(150.0, 17.0, 44_100, 0.02), 44_100, 12.0);
        assert!(matches!(hearing, Hearing::Searching(bpm) | Hearing::Steady(bpm) if (bpm - 150.0).abs() < 1.0), "{hearing:?}");
    }

    #[test]
    fn the_tempo_held_survives_a_break() {
        let mut ears = Ears::new(44_100);
        run(&mut ears, &beat(128.0, 15.0, 44_100, 0.02), 44_100, 0.0);
        let (given, hearing) = run(&mut ears, &vec![0.0; 44_100 * 5], 44_100, 15.0);
        assert!(given.is_empty());
        assert_eq!(hearing, Hearing::Silence);
        // The music comes back at the same tempo: no new tempo, the hearing
        // says the one held.
        let (_, hearing) = run(&mut ears, &beat(128.0, 4.0, 44_100, 0.02), 44_100, 20.0);
        assert!(matches!(hearing, Hearing::Steady(bpm) if (bpm - 128.0).abs() < 1.0), "{hearing:?}");
    }
}
