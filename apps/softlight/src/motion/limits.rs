//! How far and how fast one fixture type turns: the travel of pan and tilt
//! in degrees, their top speed in degrees per second, and which end of the
//! « Vitesse P/T » channel is the fastest. From the GDTF file when it says
//! so (`sl_gdtf::motion`), else prudent defaults: a pan of 540° in 2.5 s
//! (216 °/s) and a tilt of 270° in 1.5 s (180 °/s), slower than most
//! moving heads, so an effect kept within them never outruns a real one.
//!
//! Pure values, read on every tick by the effects (`fit.rs`) and the
//! simulated motors (`motors.rs`), and edited in the inspector.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::fixtures::Attribute;

/// The pan travel taken when the file says nothing, in degrees.
pub const DEFAULT_PAN_DEGREES: f32 = 540.0;
/// The tilt travel taken when the file says nothing, in degrees.
pub const DEFAULT_TILT_DEGREES: f32 = 270.0;
/// The prudent pan speed: 540° in 2.5 s.
pub const DEFAULT_PAN_SPEED: f32 = 540.0 / 2.5;
/// The prudent tilt speed: 270° in 1.5 s.
pub const DEFAULT_TILT_SPEED: f32 = 270.0 / 1.5;
/// Travels a type may have, in degrees (an endless pan: twenty turns).
pub const DEGREES_RANGE: RangeInclusive<f32> = 1.0..=7200.0;
/// Speeds a type may have, in degrees per second.
pub const SPEED_RANGE: RangeInclusive<f32> = 1.0..=3600.0;

/// One axis: its whole travel and its top speed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AxisLimits {
    /// The whole travel, in degrees: what the channel's 0 to 100 % covers.
    pub degrees: f32,
    /// The fastest it turns, in degrees per second.
    pub speed: f32,
}

impl AxisLimits {
    /// How much of the channel (0..1) it covers in a second at full speed.
    #[must_use]
    pub fn units_per_second(self) -> f32 {
        self.speed / self.degrees.max(f32::EPSILON)
    }

    /// The time a whole travel takes at full speed, in seconds.
    #[must_use]
    pub fn full_travel_seconds(self) -> f32 {
        self.degrees / self.speed.max(f32::EPSILON)
    }

    /// The same axis with every number within the ranges; whether it had
    /// to change. A number that is not one takes `default`'s.
    #[must_use]
    pub fn repaired(self, default: Self) -> (Self, bool) {
        let fix = |v: f32, range: &RangeInclusive<f32>, fallback: f32| if v.is_finite() { v.clamp(*range.start(), *range.end()) } else { fallback };
        let repaired = Self { degrees: fix(self.degrees, &DEGREES_RANGE, default.degrees), speed: fix(self.speed, &SPEED_RANGE, default.speed) };
        (repaired, repaired != self)
    }
}

/// How a fixture type turns.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// The horizontal turn.
    pub pan: AxisLimits,
    /// The vertical turn.
    pub tilt: AxisLimits,
    /// The « Vitesse P/T » value (0..1) that turns fastest: 0 on almost
    /// every moving head, unless the GDTF file says otherwise.
    #[serde(default)]
    pub speed_fast_end: f32,
}

impl Default for Limits {
    fn default() -> Self {
        Self::PRUDENT
    }
}

impl Limits {
    /// The prudent defaults (see the module's doc).
    pub const PRUDENT: Self = Self {
        pan: AxisLimits { degrees: DEFAULT_PAN_DEGREES, speed: DEFAULT_PAN_SPEED },
        tilt: AxisLimits { degrees: DEFAULT_TILT_DEGREES, speed: DEFAULT_TILT_SPEED },
        // One convention with the canvas: « Vitesse P/T » rests at its fastest.
        speed_fast_end: Attribute::PanTiltSpeed.default_value(),
    };

    /// What a GDTF file says, each missing number taken from the defaults.
    #[must_use]
    pub fn from_gdtf(motion: &sl_gdtf::motion::Motion) -> Self {
        let axis = |read: sl_gdtf::motion::Axis, default: AxisLimits| AxisLimits { degrees: read.degrees.unwrap_or(default.degrees), speed: read.speed.unwrap_or(default.speed) };
        let limits = Self { pan: axis(motion.pan, Self::PRUDENT.pan), tilt: axis(motion.tilt, Self::PRUDENT.tilt), speed_fast_end: motion.speed_fast_end.unwrap_or(Self::PRUDENT.speed_fast_end) };
        limits.repaired().0
    }

    /// The axis an attribute moves: pan or tilt, nothing for the others.
    #[must_use]
    pub const fn axis(&self, attribute: Attribute) -> Option<AxisLimits> {
        match attribute {
            Attribute::Pan => Some(self.pan),
            Attribute::Tilt => Some(self.tilt),
            _ => None,
        }
    }

    /// The same limits with every number within its range; whether any
    /// had to change (a file edited by hand).
    #[must_use]
    pub fn repaired(self) -> (Self, bool) {
        let (pan, pan_changed) = self.pan.repaired(Self::PRUDENT.pan);
        let (tilt, tilt_changed) = self.tilt.repaired(Self::PRUDENT.tilt);
        let fast_end = if self.speed_fast_end.is_finite() { self.speed_fast_end.clamp(0.0, 1.0) } else { 0.0 };
        let changed = pan_changed || tilt_changed || fast_end.to_bits() != self.speed_fast_end.to_bits();
        (Self { pan, tilt, speed_fast_end: fast_end }, changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_gdtf::motion::{Axis, Motion};

    #[test]
    fn the_prudent_defaults_are_540_in_2_5_s_and_270_in_1_5_s() {
        let limits = Limits::default();
        assert!((limits.pan.full_travel_seconds() - 2.5).abs() < 1e-4);
        assert!((limits.tilt.full_travel_seconds() - 1.5).abs() < 1e-4);
        assert!((limits.pan.units_per_second() - 0.4).abs() < 1e-4, "a whole pan in 2.5 s: 40 % a second");
        assert_eq!(limits.speed_fast_end, 0.0, "fast at 0, as the Hero Spot 90");
        assert_eq!(limits.speed_fast_end, Attribute::PanTiltSpeed.default_value(), "one convention with the canvas");
    }

    #[test]
    fn a_gdtf_file_fills_what_it_knows_and_defaults_do_the_rest() {
        let hero = Motion { pan: Axis { degrees: Some(540.0), speed: None }, tilt: Axis { degrees: Some(220.0), speed: Some(150.0) }, speed_fast_end: None };
        let limits = Limits::from_gdtf(&hero);
        assert_eq!(limits.pan, AxisLimits { degrees: 540.0, speed: DEFAULT_PAN_SPEED });
        assert_eq!(limits.tilt, AxisLimits { degrees: 220.0, speed: 150.0 });
        assert_eq!(Limits::from_gdtf(&Motion::default()), Limits::PRUDENT);
        let upside = Motion { speed_fast_end: Some(1.0), ..Motion::default() };
        assert_eq!(Limits::from_gdtf(&upside).speed_fast_end, 1.0);
    }

    #[test]
    fn only_pan_and_tilt_have_an_axis() {
        let limits = Limits::default();
        assert_eq!(limits.axis(Attribute::Tilt), Some(limits.tilt));
        assert_eq!(limits.axis(Attribute::Pan), Some(limits.pan));
        assert!(limits.axis(Attribute::Zoom).is_none());
    }

    #[test]
    fn impossible_numbers_are_put_back_within_range() {
        let broken = Limits { pan: AxisLimits { degrees: f32::NAN, speed: 1e9 }, tilt: AxisLimits { degrees: -5.0, speed: 0.0 }, speed_fast_end: 7.0 };
        let (fixed, changed) = broken.repaired();
        assert!(changed);
        assert_eq!(fixed.pan, AxisLimits { degrees: DEFAULT_PAN_DEGREES, speed: 3600.0 });
        assert_eq!(fixed.tilt, AxisLimits { degrees: 1.0, speed: 1.0 });
        assert_eq!(fixed.speed_fast_end, 1.0);
        assert_eq!(Limits::PRUDENT.repaired(), (Limits::PRUDENT, false));
    }
}
