//! Movements for a group of moving heads (the Palettes panel's Mouvement
//! tiles), as pure rules tested without a window: each movement is a pair
//! of tempo effects on pan and tilt (`AttributeEffect`, the same as the
//! inspector's), so they follow the tempo, are adapted to what each motor
//! can do (`motion/`: « Adapter à la lyre » stays on), are stored in
//! scenes and cues like any setting, and play around where each head is
//! set (a Position tile first, then a movement around it).
//!
//! - Cercle: pan and tilt sines a quarter of a cycle apart.
//! - Huit: pan a sine, tilt a sine twice as fast (`Wave::Double`).
//! - Vague pan, vague tilt: one axis only (the other's movement stops).
//! - Ballyhoo: big swoops, pan twice as fast as tilt (an upright eight).
//! - Aléatoire doux: each axis glides between random places
//!   (`Wave::Drift`), tilt on a cycle half as long again as pan's, so the
//!   two never repeat together.
//!
//! The size is in degrees, the same for every head: each gets its share of
//! its own travel. The speed is the length of one cycle, in beats. Spread
//! along the group's order: together, offset (each head a step later), or
//! symmetrical (the second half's pan mirrored).
//!
//! Called by `tiles/apply.rs` on a click or to draw a tile's badge, on
//! the window's thread.

use serde::{Deserialize, Serialize};

use crate::fixtures::{AttributeEffect, Wave};
use crate::motion::fit::BEATS_PER_BAR;

/// How much longer the tilt's cycle is than pan's in « aléatoire doux ».
const DRIFT_TILT_STRETCH: f32 = 1.5;

/// A movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pattern {
    /// A circle.
    Circle,
    /// A figure eight.
    Eight,
    /// Pan only.
    PanWave,
    /// Tilt only.
    TiltWave,
    /// Big swoops: an upright eight.
    Ballyhoo,
    /// Gliding between random places.
    Drift,
}

impl Pattern {
    /// Every movement, in the panel's order.
    pub const ALL: [Self; 6] = [Self::Circle, Self::Eight, Self::PanWave, Self::TiltWave, Self::Ballyhoo, Self::Drift];

    /// Its name on its tile.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Circle => "Cercle",
            Self::Eight => "Huit",
            Self::PanWave => "Vague pan",
            Self::TiltWave => "Vague tilt",
            Self::Ballyhoo => "Ballyhoo",
            Self::Drift => "Aléatoire doux",
        }
    }

    /// Its pan and tilt waves, each with its offset in the cycle; `None`
    /// for an axis it leaves still.
    const fn axes(self) -> [Option<(Wave, f32)>; 2] {
        match self {
            Self::Circle => [Some((Wave::Sine, 0.0)), Some((Wave::Sine, 0.25))],
            Self::Eight => [Some((Wave::Sine, 0.0)), Some((Wave::Double, 0.0))],
            Self::PanWave => [Some((Wave::Sine, 0.0)), None],
            Self::TiltWave => [None, Some((Wave::Sine, 0.0))],
            Self::Ballyhoo => [Some((Wave::Double, 0.0)), Some((Wave::Sine, 0.25))],
            Self::Drift => [Some((Wave::Drift, 0.0)), Some((Wave::Drift, 0.5))],
        }
    }

    /// The pan and tilt waves it plays, to tell it from the others.
    #[cfg(test)]
    #[must_use]
    pub fn waves(self) -> [Option<Wave>; 2] {
        self.axes().map(|axis| axis.map(|(wave, _)| wave))
    }
}

/// How a movement is spread along the group's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Spread {
    /// Every head the same.
    Together,
    /// Each head a step later in the cycle.
    #[default]
    Offset,
    /// The second half's pan mirrored.
    Mirror,
}

impl Spread {
    /// Every spread, in the panel's order.
    pub const ALL: [Self; 3] = [Self::Together, Self::Offset, Self::Mirror];

    /// Its name on the panel.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Together => "Ensemble",
            Self::Offset => "Décalé",
            Self::Mirror => "Symétrique",
        }
    }
}

/// How big and how fast a movement is, and how it is spread.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// From one end of the swing to the other, in degrees.
    pub degrees: f32,
    /// One cycle, in beats.
    pub beats: f32,
    /// Along the group.
    pub spread: Spread,
}

/// The pan and tilt effects of head `k` of a group of `count`, whose pan
/// and tilt travel `travel` degrees each; `None` for an axis the movement
/// leaves still.
#[must_use]
pub fn effects(pattern: Pattern, shape: Shape, (k, count): (usize, usize), travel: [f32; 2]) -> [Option<AttributeEffect>; 2] {
    #[allow(clippy::cast_precision_loss)] // a few heads
    let step = if shape.spread == Spread::Offset && count > 0 { k as f32 / count as f32 } else { 0.0 };
    let mirrored = shape.spread == Spread::Mirror && 2 * k + 1 > count;
    let bars = shape.beats.max(0.0) / BEATS_PER_BAR;
    let [pan, tilt] = pattern.axes();
    let pan = pan.map(|(wave, offset)| {
        let (wave, mirror) = if mirrored { mirrored_wave(wave) } else { (wave, 0.0) };
        effect(wave, bars, share(shape.degrees, travel[0]), offset + step + mirror)
    });
    let tilt_bars = if pattern == Pattern::Drift { bars * DRIFT_TILT_STRETCH } else { bars };
    let tilt = tilt.map(|(wave, offset)| effect(wave, tilt_bars, share(shape.degrees, travel[1]), offset + step));
    [pan, tilt]
}

/// A wave upside down: a sine half its period further, the drift
/// inverted (it has no period to shift by).
fn mirrored_wave(wave: Wave) -> (Wave, f32) {
    match wave {
        Wave::Double => (wave, 0.25),
        Wave::Drift => (Wave::DriftInverted, 0.0),
        Wave::DriftInverted => (Wave::Drift, 0.0),
        _ => (wave, 0.5),
    }
}

/// One axis's effect, adapted to the motor.
fn effect(wave: Wave, bars: f32, size: f32, phase: f32) -> AttributeEffect {
    AttributeEffect { wave, bars, size, phase: phase.rem_euclid(1.0), adapt: true }
}

/// The share of a travel of `travel` degrees that `degrees` is (0..1).
fn share(degrees: f32, travel: f32) -> f32 {
    if !(degrees.is_finite() && travel.is_finite() && travel > 0.0) {
        return 0.0;
    }
    (degrees / travel).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Shape = Shape { degrees: 54.0, beats: 8.0, spread: Spread::Together };
    const HERO: [f32; 2] = [540.0, 270.0];

    #[test]
    fn a_circle_is_two_sines_a_quarter_apart_sized_by_each_travel() {
        let [pan, tilt] = effects(Pattern::Circle, SHAPE, (0, 1), HERO);
        let (pan, tilt) = (pan.unwrap(), tilt.unwrap());
        assert_eq!((pan.wave, tilt.wave), (Wave::Sine, Wave::Sine));
        assert!((tilt.phase - pan.phase - 0.25).abs() < 1e-6);
        assert!((pan.size - 0.1).abs() < 1e-6 && (tilt.size - 0.2).abs() < 1e-6, "54° of 540° and of 270°");
        assert!((pan.bars - 2.0).abs() < 1e-6 && pan.adapt, "8 beats, adapted to the motor");
    }

    #[test]
    fn waves_move_one_axis_and_stop_the_other() {
        assert!(matches!(effects(Pattern::PanWave, SHAPE, (0, 1), HERO), [Some(_), None]));
        assert!(matches!(effects(Pattern::TiltWave, SHAPE, (0, 1), HERO), [None, Some(_)]));
    }

    #[test]
    fn offset_heads_follow_each_other_along_the_group() {
        let shape = Shape { spread: Spread::Offset, ..SHAPE };
        let phases: Vec<f32> = (0..4).map(|k| effects(Pattern::PanWave, shape, (k, 4), HERO)[0].unwrap().phase).collect();
        assert_eq!(phases, [0.0, 0.25, 0.5, 0.75]);
    }

    #[test]
    fn symmetrical_mirrors_the_second_halfs_pan_only() {
        let shape = Shape { spread: Spread::Mirror, ..SHAPE };
        let at = |pattern, k| effects(pattern, shape, (k, 3), HERO);
        for pattern in [Pattern::Circle, Pattern::Eight, Pattern::Ballyhoo, Pattern::Drift] {
            let (first, last) = (at(pattern, 0), at(pattern, 2));
            let middle = at(pattern, 1);
            for beat in [0.3, 1.1, 2.7, 5.0] {
                let value = |fx: Option<AttributeEffect>| fx.unwrap().apply(0.5, beat);
                assert!((value(first[0]) - 0.5 + value(last[0]) - 0.5).abs() < 1e-4, "{pattern:?}: pan mirrored at {beat}");
                assert!((value(first[1]) - value(last[1])).abs() < 1e-5, "{pattern:?}: tilt the same");
                assert!((value(first[0]) - value(middle[0])).abs() < 1e-5, "{pattern:?}: the middle head is not mirrored");
            }
        }
    }

    #[test]
    fn the_drifts_tilt_runs_on_a_longer_cycle() {
        let [pan, tilt] = effects(Pattern::Drift, SHAPE, (0, 1), HERO);
        assert!((tilt.unwrap().bars / pan.unwrap().bars - DRIFT_TILT_STRETCH).abs() < 1e-6);
    }

    #[test]
    fn sizes_stay_within_the_travel_and_nonsense_is_still() {
        let huge = Shape { degrees: 10_000.0, ..SHAPE };
        assert!((effects(Pattern::Circle, huge, (0, 1), HERO)[0].unwrap().size - 1.0).abs() < 1e-6);
        let odd = Shape { degrees: f32::NAN, ..SHAPE };
        assert!(effects(Pattern::Circle, odd, (0, 1), [0.0, f32::NAN]).iter().all(|fx| fx.unwrap().size == 0.0));
        assert!(Pattern::ALL.iter().all(|p| p.waves() != [None, None]));
    }
}
