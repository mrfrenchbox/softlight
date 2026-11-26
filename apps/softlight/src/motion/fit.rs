//! The rules of a tempo effect on pan or tilt against a fixture's motor,
//! as pure functions.
//!
//! An effect swings the attribute by its amplitude (`size`, a share of the
//! whole travel) over a cycle of a number of beats. The shortest cycle a
//! motor turning at `speed` degrees per second can follow, for a swing of
//! `A` degrees from end to end:
//! - sine: its fastest point moves at π·A per cycle, so π·A / speed;
//! - square and ramp: they jump by A; the jump must take at most a quarter
//!   of the cycle, so the head arrives and rests before the next one:
//!   4·A / speed (the ramp's slow rise is then well within the motor);
//! - random: a new level each cycle, at most A away; reached within half a
//!   cycle: 2·A / speed.
//!
//! With « Adapter à la lyre » on, a cycle shorter than that is lengthened
//! to the next power-of-two number of beats (1/4, 1/2, 1, 2, 4…), so it
//! stays on the tempo, cycles starting on the same beats as before.
//!
//! Called on every tick by `Show::update` (`show_ops.rs`), under the
//! application's lock, and by the inspector to say what it changed.

use crate::fixtures::Wave;

/// The cycle lengths the inspector offers, in beats.
pub const CYCLE_BEATS: [f32; 8] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0];
/// Beats in a bar: effects store their cycle in bars.
pub const BEATS_PER_BAR: f32 = 4.0;
/// The longest cycle adaptation goes to, in beats (64 bars): beyond, the
/// effect is too large for the motor whatever the tempo, and stays there.
pub const MAX_FITTED_BEATS: f32 = 256.0;
/// Below this, two numbers of beats are the same.
const SAME: f32 = 1e-4;

/// The cycle an effect asked for and the one it plays, in beats.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// The cycle chosen in the inspector.
    pub chosen: f32,
    /// The cycle played: `chosen`, or longer when adapted.
    pub beats: f32,
    /// The shortest cycle the motor follows at this tempo (0: any).
    pub needed: f32,
}

impl Fit {
    /// Whether adaptation lengthened the cycle.
    #[must_use]
    pub fn changed(&self) -> bool {
        self.beats > self.chosen + SAME
    }

    /// Whether the cycle played is still too fast for the motor (the
    /// adaptation is off, or even `MAX_FITTED_BEATS` is too short).
    #[must_use]
    pub fn too_fast(&self) -> bool {
        self.beats < self.needed - SAME
    }
}

/// The shortest cycle, in seconds, a motor of `speed` degrees per second
/// can follow for a `swing` of degrees from end to end (module doc).
#[must_use]
pub fn min_cycle_seconds(wave: Wave, swing: f32, speed: f32) -> f32 {
    if !(swing.is_finite() && swing > 0.0) {
        return 0.0;
    }
    let per_degree = match wave {
        Wave::Sine => std::f32::consts::PI,
        Wave::Square | Wave::Ramp => 4.0,
        Wave::Random => 2.0,
    };
    per_degree * swing / speed.max(f32::EPSILON)
}

/// The cycle to play: `chosen` beats when the motor follows it at `bpm`,
/// otherwise the next power-of-two number of beats that is long enough
/// (at most `MAX_FITTED_BEATS`, never shorter than `chosen`). `adapt`
/// false keeps `chosen`. A tempo at 0 (or not a number) plays nothing:
/// nothing to adapt.
#[must_use]
pub fn fit(chosen: f32, min_seconds: f32, bpm: f32, adapt: bool) -> Fit {
    if !(bpm.is_finite() && bpm > 0.0 && min_seconds.is_finite() && min_seconds > 0.0) {
        return Fit { chosen, beats: chosen, needed: 0.0 };
    }
    let needed = min_seconds * bpm / 60.0;
    let keep = Fit { chosen, beats: chosen, needed };
    if chosen >= needed - SAME || !adapt {
        return keep;
    }
    let mut beats = CYCLE_BEATS[0];
    while (beats < needed - SAME || beats < chosen - SAME) && beats < MAX_FITTED_BEATS {
        beats *= 2.0;
    }
    // Never shorter than asked, even past the longest adapted cycle.
    Fit { beats: beats.max(chosen), ..keep }
}

/// Half the cycle, not below the shortest offered (1/4 beat).
#[must_use]
pub fn halved(beats: f32) -> f32 {
    (beats / 2.0).max(CYCLE_BEATS[0])
}

/// Twice the cycle, not beyond the longest offered (32 beats).
#[must_use]
pub fn doubled(beats: f32) -> f32 {
    (beats * 2.0).min(CYCLE_BEATS[CYCLE_BEATS.len() - 1])
}

/// A number of beats as the inspector writes it: « 1/4 », « 1/2 », « 8 »,
/// « 1,5 ».
#[must_use]
pub fn beats_label(beats: f32) -> String {
    let fractions = [(0.125, "1/8"), (0.25, "1/4"), (0.5, "1/2")];
    if let Some((_, label)) = fractions.iter().find(|(v, _)| (beats - v).abs() < SAME) {
        return (*label).to_owned();
    }
    if (beats - beats.round()).abs() < SAME {
        return format!("{beats:.0}");
    }
    format!("{beats:.2}").trim_end_matches('0').replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sine_needs_pi_times_its_swing_over_the_speed() {
        // A whole pan (540°) at the prudent 216 °/s: 7.85 s.
        let s = min_cycle_seconds(Wave::Sine, 540.0, 216.0);
        assert!((s - std::f32::consts::PI * 2.5).abs() < 1e-3, "{s}");
        assert!((min_cycle_seconds(Wave::Square, 100.0, 200.0) - 2.0).abs() < 1e-5, "the jump in a quarter of the cycle");
        assert!((min_cycle_seconds(Wave::Ramp, 100.0, 200.0) - 2.0).abs() < 1e-5);
        assert!((min_cycle_seconds(Wave::Random, 100.0, 200.0) - 1.0).abs() < 1e-5, "within half a step");
        assert_eq!(min_cycle_seconds(Wave::Sine, 0.0, 200.0), 0.0, "no swing, no limit");
        assert_eq!(min_cycle_seconds(Wave::Sine, f32::NAN, 200.0), 0.0);
    }

    #[test]
    fn an_effect_the_motor_follows_keeps_its_cycle() {
        // 4 beats at 120 BPM: 2 s, more than the 1.5 s needed.
        assert_eq!(fit(4.0, 1.5, 120.0, true), Fit { chosen: 4.0, beats: 4.0, needed: 3.0 });
        assert!(!fit(4.0, 1.5, 120.0, true).changed());
        assert_eq!(fit(4.0, 2.0, 120.0, true).beats, 4.0, "exactly enough");
    }

    #[test]
    fn a_too_fast_effect_goes_to_the_next_power_of_two_beats() {
        // 1 beat at 120 BPM is 0.5 s; 3 s are needed: 6 beats, so 8.
        let f = fit(1.0, 3.0, 120.0, true);
        assert_eq!((f.beats, f.too_fast()), (8.0, false));
        assert!(f.changed());
        // Fast tempo: twice the beats for the same time.
        assert_eq!(fit(1.0, 3.0, 240.0, true).beats, 16.0);
        // A quarter beat needing a little more: half a beat.
        assert_eq!(fit(0.25, 0.2, 120.0, true).beats, 0.5);
    }

    #[test]
    fn an_odd_chosen_cycle_still_lands_on_a_power_of_two() {
        // An old show's 3-beat cycle needing 3.5 beats: 4.
        assert_eq!(fit(3.0, 1.75, 120.0, true).beats, 4.0);
    }

    #[test]
    fn adaptation_off_keeps_the_cycle_and_says_it_is_too_fast() {
        let f = fit(1.0, 3.0, 120.0, false);
        assert_eq!((f.beats, f.too_fast()), (1.0, true));
        assert!(!f.changed());
    }

    #[test]
    fn adaptation_stops_at_its_longest_cycle() {
        let f = fit(1.0, 1e6, 120.0, true);
        assert_eq!((f.beats, f.too_fast()), (MAX_FITTED_BEATS, true));
        assert_eq!(fit(300.0, 1e6, 120.0, true).beats, 300.0, "never shorter than asked");
    }

    #[test]
    fn a_stopped_tempo_or_no_limit_changes_nothing() {
        for (min, bpm) in [(3.0, 0.0), (3.0, f32::NAN), (0.0, 120.0), (f32::INFINITY, 120.0)] {
            assert_eq!(fit(1.0, min, bpm, true), Fit { chosen: 1.0, beats: 1.0, needed: 0.0 }, "{min} {bpm}");
        }
    }

    #[test]
    fn halving_and_doubling_stay_within_the_offered_cycles() {
        assert_eq!(halved(1.0), 0.5);
        assert_eq!(halved(0.25), 0.25);
        assert_eq!(doubled(16.0), 32.0);
        assert_eq!(doubled(32.0), 32.0);
        let mut beats = 0.25;
        for expected in &CYCLE_BEATS[1..] {
            beats = doubled(beats);
            assert_eq!(beats, *expected);
        }
    }

    #[test]
    fn beats_are_written_as_on_a_console() {
        let labels: Vec<String> = CYCLE_BEATS.iter().map(|b| beats_label(*b)).collect();
        assert_eq!(labels, ["1/4", "1/2", "1", "2", "4", "8", "16", "32"]);
        assert_eq!(beats_label(1.5), "1,5");
        assert_eq!(beats_label(256.0), "256");
    }
}
