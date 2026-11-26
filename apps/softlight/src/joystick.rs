//! Moving the selected moving heads by hand, together: the rules shared by
//! the inspector's virtual joystick (`joystick/ui.rs`) and the gamepad's
//! sticks (`pads/actions.rs`).
//!
//! Positions are counted in degrees from the middle of each head's travel
//! (its pan and tilt travel from `motion/`: the GDTF file, the patch, or
//! the prudent defaults), so heads of different models move by the same
//! angle. A relative move (the default) moves every head by the same
//! angle from where it is, keeping the spread between them; it stops for
//! all of them when the first one reaches the end of its travel, so the
//! spread never changes on its own. An absolute move sends every head to
//! one point. On the screen's pad, right is more pan and down is more tilt
//! (the top of the pad is tilt 0, like the « Ciel » preset).
//!
//! The values are the channels' own (0..1). Nothing here limits speed:
//! the simulated motors of the plan (`motion/motors.rs`) show where each
//! head really is, and a stick moves no faster than the slowest selected
//! motor (`stick_step`).
//!
//! Pure functions, called on the window's thread (the pad, every frame)
//! and in the tick (a gamepad), under the application's lock.

pub mod ui;

use crate::fixtures::Attribute;
use crate::model::Show;
use crate::state::{Setting, Value};

/// The two axes, in the order of every `[pan, tilt]` here.
pub const AXES: [Attribute; 2] = [Attribute::Pan, Attribute::Tilt];
/// A fine move (Shift on the pad, the right stick) is this part of a
/// normal one.
pub const FINE: f32 = 0.1;

/// One axis of one head: where it is (0..1, before tempo effects), its
/// whole travel in degrees and its top speed in degrees per second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Travel {
    pub value: f32,
    pub degrees: f32,
    pub speed: f32,
}

impl Travel {
    /// Where it is, in degrees from the middle of its travel.
    #[must_use]
    pub fn angle(self) -> f32 {
        (self.value - 0.5) * self.degrees
    }
}

/// A selected fixture that turns: its pan and tilt (`None`: it lacks it).
#[derive(Debug, Clone, PartialEq)]
pub struct Head {
    pub fixture: usize,
    pub axes: [Option<Travel>; 2],
}

/// A value to give: an axis of a fixture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    pub fixture: usize,
    pub attribute: Attribute,
    pub value: f32,
}

/// The selected fixtures that have pan or tilt, in selection order.
#[must_use]
pub fn heads(show: &Show, selected: &[usize]) -> Vec<Head> {
    selected
        .iter()
        .filter_map(|&fixture| {
            let limits = show.motion_limits(fixture);
            let axes = AXES.map(|attribute| {
                let axis = limits.axis(attribute)?;
                show.has_attribute(fixture, attribute).then(|| Travel { value: base(show, fixture, attribute), degrees: axis.degrees, speed: axis.speed })
            });
            axes.iter().any(Option::is_some).then_some(Head { fixture, axes })
        })
        .collect()
}

/// Where an axis is before tempo effects move it: what a move starts from.
fn base(show: &Show, fixture: usize, attribute: Attribute) -> f32 {
    let value = show.base_number(Setting::Attr(fixture, attribute)).unwrap_or_else(|| show.attr_default(fixture, attribute));
    if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.5 }
}

/// The widest travel of each axis among `heads` (the pad's width and
/// height); the prudent default for an axis none of them has.
#[must_use]
pub fn spans(heads: &[Head]) -> [f32; 2] {
    let prudent = [crate::motion::limits::DEFAULT_PAN_DEGREES, crate::motion::limits::DEFAULT_TILT_DEGREES];
    [0, 1].map(|axis| heads.iter().filter_map(|h| h.axes[axis]).map(|t| t.degrees).reduce(f32::max).unwrap_or(prudent[axis]))
}

/// The slowest top speed of each axis among `heads`, in degrees per
/// second (`None` for an axis none of them has).
#[must_use]
pub fn slowest(heads: &[Head]) -> [Option<f32>; 2] {
    [0, 1].map(|axis| heads.iter().filter_map(|h| h.axes[axis]).map(|t| t.speed).reduce(f32::min))
}

/// The middle of the heads, in degrees, per axis.
#[must_use]
pub fn centre(heads: &[Head]) -> [Option<f32>; 2] {
    [0, 1].map(|axis| {
        let angles: Vec<f32> = heads.iter().filter_map(|h| h.axes[axis]).map(Travel::angle).collect();
        #[allow(clippy::cast_precision_loss)] // a few heads
        let count = angles.len() as f32;
        (!angles.is_empty()).then(|| angles.iter().sum::<f32>() / count)
    })
}

/// Every head moved by `delta` degrees (`[pan, tilt]`), the same for all,
/// each axis held back so no head leaves its travel: the spread between
/// them stays as it is. Only the axes that move are given.
#[must_use]
pub fn relative(heads: &[Head], delta: [f32; 2]) -> Vec<Move> {
    let mut moves = Vec::new();
    for (axis, attribute) in AXES.into_iter().enumerate() {
        let travels: Vec<(usize, Travel)> = heads.iter().filter_map(|h| Some((h.fixture, h.axes[axis]?))).collect();
        let lowest = travels.iter().map(|(_, t)| -t.value * t.degrees).fold(f32::NEG_INFINITY, f32::max);
        let highest = travels.iter().map(|(_, t)| (1.0 - t.value) * t.degrees).fold(f32::INFINITY, f32::min);
        let wanted = if delta[axis].is_finite() { delta[axis] } else { 0.0 };
        let allowed = if travels.is_empty() { 0.0 } else { wanted.clamp(lowest.min(0.0), highest.max(0.0)) };
        if allowed.abs() <= f32::EPSILON {
            continue;
        }
        moves.extend(travels.into_iter().map(|(fixture, t)| Move { fixture, attribute, value: (t.value + allowed / t.degrees.max(f32::EPSILON)).clamp(0.0, 1.0) }));
    }
    moves
}

/// Every head sent to `point` (degrees from the middle, `[pan, tilt]`),
/// each within its own travel.
#[must_use]
pub fn absolute(heads: &[Head], point: [f32; 2]) -> Vec<Move> {
    let mut moves = Vec::new();
    for (axis, attribute) in AXES.into_iter().enumerate() {
        let wanted = if point[axis].is_finite() { point[axis] } else { 0.0 };
        moves.extend(heads.iter().filter_map(|h| {
            let t = h.axes[axis]?;
            Some(Move { fixture: h.fixture, attribute, value: (0.5 + wanted / t.degrees.max(f32::EPSILON)).clamp(0.0, 1.0) })
        }));
    }
    moves
}

/// « Centrer »: every head at the middle of its travel.
#[must_use]
pub fn centred(heads: &[Head]) -> Vec<Move> {
    absolute(heads, [0.0, 0.0])
}

/// A stick pushed `stick` (`[across, up]`, −1..1, past its dead zone)
/// for `seconds`: the move in degrees, `[pan, tilt]`. Full push turns at
/// `share` of the slowest selected motor (`speeds`); the course is
/// squared, so a small push is a slow, precise move. Up lifts the beam
/// (tilt toward 0, the top of the pad).
#[must_use]
pub fn stick_step(stick: [f32; 2], speeds: [Option<f32>; 2], share: f32, seconds: f32) -> [f32; 2] {
    let seconds = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
    let curve = |v: f32| if v.is_finite() { v.clamp(-1.0, 1.0) * v.abs().min(1.0) } else { 0.0 };
    let pan = curve(stick[0]) * speeds[0].unwrap_or(0.0) * share * seconds;
    let tilt = -curve(stick[1]) * speeds[1].unwrap_or(0.0) * share * seconds;
    [pan, tilt]
}

/// Gives `moves` by hand, as the inspector does: they pass over the cues
/// until released, and the gesture is a step of the undo history.
pub fn set_by_hand(show: &mut Show, moves: &[Move]) {
    for m in moves {
        show.set_by_hand(Setting::Attr(m.fixture, m.attribute), Value::Number(m.value));
    }
}

/// Gives `moves` as a controller does: held by hand, never a step of the
/// undo history.
pub fn set_from_controller(show: &mut Show, moves: &[Move]) {
    for m in moves {
        show.set_from_controller(Setting::Attr(m.fixture, m.attribute), Value::Number(m.value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{BAR, SPOT};
    use crate::motion::limits::{AxisLimits, Limits};

    fn travel(value: f32, degrees: f32) -> Option<Travel> {
        Some(Travel { value, degrees, speed: 100.0 })
    }

    fn head(fixture: usize, pan: f32, tilt: f32) -> Head {
        Head { fixture, axes: [travel(pan, 540.0), travel(tilt, 270.0)] }
    }

    fn value(moves: &[Move], fixture: usize, attribute: Attribute) -> Option<f32> {
        moves.iter().find(|m| m.fixture == fixture && m.attribute == attribute).map(|m| m.value)
    }

    #[test]
    fn a_relative_move_turns_every_head_by_the_same_angle() {
        let wide = Head { fixture: 1, axes: [travel(0.5, 360.0), None] };
        let moves = relative(&[head(0, 0.5, 0.5), wide], [54.0, 0.0]);
        assert!((value(&moves, 0, Attribute::Pan).unwrap() - 0.6).abs() < 1e-5, "54° of 540°");
        assert!((value(&moves, 1, Attribute::Pan).unwrap() - 0.65).abs() < 1e-5, "54° of 360°");
        assert_eq!(value(&moves, 0, Attribute::Tilt), None, "tilt did not move");
    }

    #[test]
    fn a_relative_move_stops_for_all_when_one_reaches_its_end() {
        let heads = [head(0, 0.9, 0.5), head(1, 0.5, 0.5)];
        let moves = relative(&heads, [108.0, 0.0]);
        assert!((value(&moves, 0, Attribute::Pan).unwrap() - 1.0).abs() < 1e-5);
        assert!((value(&moves, 1, Attribute::Pan).unwrap() - 0.6).abs() < 1e-5, "the spread is kept: 0.4 of the travel");
        let stuck = [head(0, 1.0, 0.5), head(1, 0.5, 0.5)];
        assert!(relative(&stuck, [10.0, 0.0]).is_empty(), "nobody moves past the end");
        assert_eq!(relative(&stuck, [-27.0, 0.0]).len(), 2, "back the other way is fine");
        assert!(relative(&stuck, [f32::NAN, 0.0]).is_empty());
    }

    #[test]
    fn an_absolute_move_sends_every_head_to_the_point() {
        let heads = [head(0, 0.1, 0.9), Head { fixture: 1, axes: [travel(0.3, 360.0), travel(0.3, 180.0)] }];
        let moves = absolute(&heads, [90.0, -45.0]);
        assert!((value(&moves, 0, Attribute::Pan).unwrap() - (0.5 + 90.0 / 540.0)).abs() < 1e-5);
        assert!((value(&moves, 1, Attribute::Pan).unwrap() - 0.75).abs() < 1e-5);
        assert!((value(&moves, 1, Attribute::Tilt).unwrap() - 0.25).abs() < 1e-5);
        let far = absolute(&heads, [1000.0, 0.0]);
        assert_eq!(value(&far, 1, Attribute::Pan), Some(1.0), "within its own travel");
        assert!(centred(&heads).iter().all(|m| (m.value - 0.5).abs() < 1e-6));
    }

    #[test]
    fn the_pad_spans_the_widest_travel_and_its_handle_is_the_middle() {
        let heads = [head(0, 0.5, 0.25), Head { fixture: 1, axes: [travel(0.75, 360.0), None] }];
        assert_eq!(spans(&heads), [540.0, 270.0]);
        assert_eq!(spans(&[]), [540.0, 270.0], "the prudent travel");
        let [pan, tilt] = centre(&heads);
        assert!((pan.unwrap() - 45.0).abs() < 1e-4, "0° and 90°");
        assert!((tilt.unwrap() + 67.5).abs() < 1e-4);
        assert_eq!(centre(&[]), [None, None]);
    }

    #[test]
    fn a_stick_turns_at_a_share_of_the_slowest_motor_squared() {
        let speeds = [Some(200.0), Some(100.0)];
        let [pan, tilt] = stick_step([1.0, 1.0], speeds, 0.5, 0.5);
        assert!((pan - 50.0).abs() < 1e-4, "full: half of 200 °/s for half a second");
        assert!((tilt + 25.0).abs() < 1e-4, "up lifts the beam: toward tilt 0");
        let [pan, _] = stick_step([-0.5, 0.0], speeds, 0.5, 1.0);
        assert!((pan + 25.0).abs() < 1e-4, "half a push, a quarter of the speed");
        assert_eq!(stick_step([1.0, 0.0], [None, None], 0.5, 1.0), [0.0, 0.0]);
        assert_eq!(stick_step([1.0, 1.0], speeds, 0.5, f32::NAN), [0.0, 0.0]);
        let slow = [head(0, 0.5, 0.5), Head { fixture: 1, axes: [Some(Travel { value: 0.5, degrees: 540.0, speed: 60.0 }), None] }];
        assert_eq!(slowest(&slow), [Some(60.0), Some(100.0)]);
    }

    #[test]
    fn heads_are_the_selected_fixtures_that_turn_with_their_own_travel() {
        let mut show = crate::motion::testing::show_of(&[SPOT, BAR, SPOT]);
        show.motion.set("", SPOT.name, Limits { pan: AxisLimits { degrees: 630.0, speed: 252.0 }, ..Limits::PRUDENT });
        show.set_by_hand(Setting::Attr(2, Attribute::Pan), Value::Number(0.75));
        let found = heads(&show, &[0, 1, 2]);
        assert_eq!(found.iter().map(|h| h.fixture).collect::<Vec<_>>(), vec![0, 2], "the bar does not turn");
        let pan = found[1].axes[0].unwrap();
        assert_eq!((pan.value, pan.degrees, pan.speed), (0.75, 630.0, 252.0));
    }

    #[test]
    fn moves_given_by_hand_are_held_and_a_controller_s_are_not_steps() {
        let mut show = crate::motion::testing::show_of(&[SPOT]);
        let heads = heads(&show, &[0]);
        set_by_hand(&mut show, &relative(&heads, [54.0, 27.0]));
        assert!(show.held_by_hand(Setting::Attr(0, Attribute::Pan)) && show.held_by_hand(Setting::Attr(0, Attribute::Tilt)));
        show.update(0.0);
        let pan = show.attr(0, Attribute::Pan);
        assert!((pan - (base_value(&heads) + 0.1)).abs() < 1e-5, "{pan}");
        set_from_controller(&mut show, &centred(&heads));
        assert!(show.take_played().settings.contains(&Setting::Attr(0, Attribute::Tilt)));
    }

    fn base_value(heads: &[Head]) -> f32 {
        heads[0].axes[0].unwrap().value
    }
}
