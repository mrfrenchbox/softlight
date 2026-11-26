//! Dead zones: a stick at rest never reads exactly zero, a trigger let go
//! may read a few percent. Below the dead zone a stick or trigger reads
//! zero; beyond it the rest of the course is stretched back to the full
//! range, so the smallest push past it is a small value, not a jump.
//!
//! Pure functions, used by `PadState::stick` and `PadState::trigger`
//! wherever a pad's values are read (the application's tick, the
//! Interfaces view).

use crate::pad::{Axis, PadState, Stick, Trigger};

/// A stick's dead zone, as a part of its course (round, both axes
/// together, so a diagonal is not favoured).
pub const STICK: f32 = 0.12;
/// A trigger's dead zone.
pub const TRIGGER: f32 = 0.04;

/// A stick's position past its round dead zone `dead`, each axis −1..1.
#[must_use]
pub fn stick(x: f32, y: f32, dead: f32) -> [f32; 2] {
    let (x, y) = (finite(x), finite(y));
    let length = x.hypot(y);
    let dead = dead.clamp(0.0, 0.99);
    if length <= dead {
        return [0.0, 0.0];
    }
    let stretched = ((length - dead) / (1.0 - dead)).min(1.0);
    [(x / length * stretched).clamp(-1.0, 1.0), (y / length * stretched).clamp(-1.0, 1.0)]
}

/// A trigger's depth past its dead zone `dead`, 0..1.
#[must_use]
pub fn trigger(value: f32, dead: f32) -> f32 {
    let value = finite(value).clamp(0.0, 1.0);
    let dead = dead.clamp(0.0, 0.99);
    if value <= dead { 0.0 } else { (value - dead) / (1.0 - dead) }
}

fn finite(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

impl PadState {
    /// A stick past its dead zone (`STICK`): `[across, up]`, −1..1.
    #[must_use]
    pub fn stick(&self, which: Stick) -> [f32; 2] {
        let (x, y) = match which {
            Stick::Left => (Axis::LeftX, Axis::LeftY),
            Stick::Right => (Axis::RightX, Axis::RightY),
        };
        stick(self.axis(x), self.axis(y), STICK)
    }

    /// A trigger past its dead zone (`TRIGGER`), 0..1.
    #[must_use]
    pub fn trigger(&self, which: Trigger) -> f32 {
        let axis = match which {
            Trigger::L2 => Axis::L2,
            Trigger::R2 => Axis::R2,
        };
        trigger(self.axis(axis), TRIGGER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_at_rest_reads_zero() {
        assert_eq!(stick(0.05, -0.08, STICK), [0.0, 0.0]);
        assert_eq!(stick(f32::NAN, 0.0, STICK), [0.0, 0.0]);
    }

    #[test]
    fn past_the_dead_zone_the_course_starts_small_and_ends_full() {
        let [x, y] = stick(0.13, 0.0, STICK);
        assert!(x > 0.0 && x < 0.02, "{x}");
        assert_eq!(y, 0.0);
        let [x, _] = stick(1.0, 0.0, STICK);
        assert!((x - 1.0).abs() < 1e-6);
        // A corner of a square stick still reads at most 1 along the circle.
        let [x, y] = stick(1.0, 1.0, STICK);
        assert!((x.hypot(y) - 1.0).abs() < 1e-5);
        assert!((x - y).abs() < 1e-6, "the diagonal keeps its direction");
    }

    #[test]
    fn a_trigger_let_go_reads_zero_and_full_reads_one() {
        assert_eq!(trigger(0.03, TRIGGER), 0.0);
        assert!((trigger(1.0, TRIGGER) - 1.0).abs() < 1e-6);
        assert!((trigger(0.52, TRIGGER) - 0.5).abs() < 1e-6);
        assert_eq!(trigger(-2.0, TRIGGER), 0.0);
    }

    #[test]
    fn a_pad_s_sticks_and_triggers_read_through_their_dead_zones() {
        let mut state = PadState::default();
        state.set_axis(Axis::RightY, 1.0);
        state.set_axis(Axis::LeftX, 0.05);
        state.set_axis(Axis::R2, 1.0);
        assert_eq!(state.stick(Stick::Left), [0.0, 0.0]);
        assert!((state.stick(Stick::Right)[1] - 1.0).abs() < 1e-6);
        assert!((state.trigger(Trigger::R2) - 1.0).abs() < 1e-6);
        assert_eq!(state.trigger(Trigger::L2), 0.0);
    }
}
