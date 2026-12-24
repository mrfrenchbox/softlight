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
//! - a tempo heard at twice or half the one held (or four times, a
//!   quarter…) is the same music counted otherwise: it is brought back to
//!   the one held, which never jumps to its double or its half by itself
//!   (seen at the party of 20 December 2026: 92.7, 185.4, 92.7). The hand
//!   chooses (`Ears::hold`, the ÷2 and ×2 buttons);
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
/// A tempo is twice, half… the one held when, once brought back, it is
/// this close to it (a share of it): a DJ moves the pitch by less.
const SAME_MUSIC: f64 = 0.04;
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
    /// When a beat of the tempo held last fell, as far as is known.
    last_beat: f64,
}

impl Ears {
    /// Ears for a sound at `rate` samples per second.
    #[must_use]
    pub fn new(rate: u32) -> Self {
        Self { detector: Detector::new(rate), peak: 0.0, held: None, previous: 0.0, steady: 0, last_given: f64::NEG_INFINITY, last_beat: 0.0 }
    }

    /// The hand's choice: the tempo held is `bpm` from now on, with a beat
    /// at `beat_at` (the caller's seconds). What is heard at its double or
    /// its half is then brought back to it.
    pub fn hold(&mut self, bpm: f64, beat_at: f64) {
        if bpm.is_finite() && bpm > 0.0 && beat_at.is_finite() {
            self.held = Some(bpm);
            self.last_beat = beat_at;
        }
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
        let estimate = self.as_held(now, estimate);
        let heard = self.follow(now, estimate);
        // A tempo heard far from the one held is said while it is checked.
        let hearing = match self.held {
            Some(held) if (estimate.bpm - held).abs() <= NEW_TEMPO => Hearing::Steady(to_f32(held)),
            _ => Hearing::Searching(to_f32(estimate.bpm)),
        };
        (hearing, heard)
    }

    /// The estimate, counted as the tempo held is when it is the same
    /// music at twice, half… its tempo; as it is otherwise.
    fn as_held(&self, now: f64, estimate: Estimate) -> Estimate {
        let Some(held) = self.held else { return estimate };
        // How many times faster it is heard: 2, 4, 1/2…
        let times = (estimate.bpm / held).log2().round().exp2();
        let bpm = estimate.bpm / times;
        #[allow(clippy::float_cmp)] // an exact power of two
        if times == 1.0 || (bpm - held).abs() > held * SAME_MUSIC {
            return estimate;
        }
        let mut since_beat = estimate.since_beat;
        if times > 1.0 {
            // Only one beat heard in `times` is a beat of the tempo held:
            // the one where its beats are expected.
            let beats = (now - since_beat - self.last_beat) * held / 60.0;
            let off = ((beats - beats.round()) * times).round() / times;
            since_beat += off * 60.0 / held;
        }
        Estimate { bpm, since_beat, ..estimate }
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
                Some(self.give(now, estimate.bpm, beat_at))
            }
            held => {
                let sure = if held.is_some() { self.steady >= CHANGE_STEADY && estimate.confidence > CHANGE_CONFIDENCE } else { estimate.confidence > FIRST_CONFIDENCE };
                if !sure {
                    return None;
                }
                Some(self.give(now, estimate.bpm, beat_at))
            }
        }
    }
    /// Holds a tempo and its beat, given to the show at `now`.
    fn give(&mut self, now: f64, bpm: f64, beat_at: f64) -> Heard {
        self.held = Some(bpm);
        self.last_given = now;
        self.last_beat = beat_at;
        Heard { bpm, beat_at }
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

    /// An estimate as sure as can be, its last beat at `beat_at`.
    fn sure(now: f64, bpm: f64, beat_at: f64) -> Estimate {
        Estimate { bpm, confidence: 0.9, since_beat: now - beat_at, recent: 1.0 }
    }

    #[test]
    fn a_tempo_heard_at_its_double_or_its_half_stays_the_one_held() {
        for (held, heard) in [(92.7, 185.4), (185.4, 92.7), (45.0, 180.0)] {
            let mut ears = Ears::new(48_000);
            ears.hold(held, 0.0);
            let mut given = Vec::new();
            for half_seconds in 1..120 {
                let now = f64::from(half_seconds) * 0.5;
                // The last beat heard: of the double, it may be between two
                // beats of the tempo held.
                let period = 60.0 / heard;
                let estimate = sure(now, heard, (now / period).floor() * period);
                let estimate = ears.as_held(now, estimate);
                given.extend(ears.follow(now, estimate));
            }
            assert!(given.len() > 2, "the beat is still put back in place: {given:?}");
            for heard in given {
                assert!((heard.bpm - held).abs() < 0.01, "{heard:?} instead of {held}");
                assert!(off_beat(heard.beat_at, held, 0.0) < 0.01, "{heard:?} is between two beats at {held}");
            }
        }
    }

    #[test]
    fn the_pitch_moved_while_heard_at_the_double_is_followed() {
        let mut ears = Ears::new(48_000);
        ears.hold(92.7, 0.0);
        let mut last = None;
        for half_seconds in 1..60 {
            let now = f64::from(half_seconds) * 0.5;
            let estimate = ears.as_held(now, sure(now, 189.0, now));
            last = ears.follow(now, estimate).or(last);
        }
        assert!(last.is_some_and(|h| (h.bpm - 94.5).abs() < 0.01), "{last:?}");
    }

    #[test]
    fn another_music_near_the_double_is_another_tempo() {
        let mut ears = Ears::new(48_000);
        ears.hold(92.7, 0.0);
        let heard = ears.as_held(10.0, sure(10.0, 174.0, 9.9));
        assert!((heard.bpm - 174.0).abs() < 1e-9, "{heard:?}");
    }

    #[test]
    fn the_hand_chooses_the_half_and_the_sound_keeps_it() {
        let mut ears = Ears::new(44_100);
        let sound = beat(174.0, 40.0, 44_100, 0.02);
        let (before, after) = sound.split_at(44_100 * 15);
        let (first, _) = run(&mut ears, before, 44_100, 0.0);
        let first = first.last().copied().unwrap_or_else(|| unreachable!("nothing heard"));
        assert!((first.bpm - 174.0).abs() < 1.0);
        ears.hold(first.bpm / 2.0, first.beat_at);
        let (given, hearing) = run(&mut ears, after, 44_100, 15.0);
        assert!(!given.is_empty());
        assert!(given.iter().all(|h| (h.bpm - 87.0).abs() < 0.5), "{given:?}");
        assert!(given.iter().all(|h| off_beat(h.beat_at, 87.0, first.beat_at) < 0.05), "{given:?}");
        assert!(matches!(hearing, Hearing::Steady(bpm) if (bpm - 87.0).abs() < 0.5), "{hearing:?}");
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
