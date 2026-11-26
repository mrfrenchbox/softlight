//! A rotation channel (gobo, prism): where it stops, and its two ways of
//! turning, each from slow to fast. Read once per type from the sign of
//! each function's physical speed, else from its name (`Rotation::of`,
//! when the mirror of the patch is rebuilt). A way of turning never holds
//! the stop value: turning left at the slowest speed still turns.

use sl_show::functions::{Function, Range, Unit};

use super::{Course, raw, unit};

/// Which way a rotation turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// Stopped.
    Stop,
    /// Counter-clockwise (« gauche »).
    Left,
    /// Clockwise (« droite »).
    Right,
}

/// One way of a rotation channel: its DMX values, and which end is fast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turn {
    /// Its values.
    pub range: Range,
    /// The fast end is the range's end (else its start).
    pub fast_at_end: bool,
}

impl Turn {
    /// The value at `speed` (0 slow, 1 fast), 0..1.
    #[must_use]
    pub fn value(self, speed: f32) -> f32 {
        let speed = speed.clamp(0.0, 1.0);
        unit(self.range.at(if self.fast_at_end { speed } else { 1.0 - speed }))
    }

    /// The speed (0 slow, 1 fast) of a raw value in it.
    #[must_use]
    pub fn speed(self, raw: u16) -> f32 {
        let at = self.range.fraction(raw);
        if self.fast_at_end { at } else { 1.0 - at }
    }
}

/// A rotation channel: stop, left and right, each way with its speeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rotation {
    /// Where it stops (16-bit scale).
    pub stop: Option<u16>,
    /// Turning left.
    pub left: Option<Turn>,
    /// Turning right.
    pub right: Option<Turn>,
}

impl Rotation {
    /// A course read as a rotation, when every function is one way of it
    /// (by its physical speed's sign, else by its name) and it turns at
    /// least one way.
    #[must_use]
    pub fn of(course: &Course) -> Option<Self> {
        let mut rotation = Self { stop: None, left: None, right: None };
        for function in course.functions.all() {
            rotation.add(function, course.step())?;
        }
        (rotation.left.is_some() || rotation.right.is_some()).then_some(rotation)
    }

    /// Adds one function; `None` when it is not a way of turning. `step`:
    /// one DMX step of the channel.
    fn add(&mut self, function: &Function, step: u16) -> Option<()> {
        if function.unit == Unit::Angle {
            return None; // An indexed position, not a way of turning.
        }
        match function.physical {
            Some(span) if span.flat() && span.from.abs() < f32::EPSILON => self.stop = self.stop.or(Some(function.range.middle())),
            Some(span) if span.from * span.to < 0.0 => {
                // Through zero: one way, a stop, the other way; each way
                // stops one DMX step short of the stop.
                let zero = function.raw_for(0.0)?;
                let low = Range::new(function.range.from, zero.saturating_sub(step).max(function.range.from));
                let high = Range::new(zero.saturating_add(step).min(function.range.to), function.range.to);
                let (left, right) = if span.from < 0.0 { (Turn { range: low, fast_at_end: false }, Turn { range: high, fast_at_end: true }) } else { (Turn { range: high, fast_at_end: true }, Turn { range: low, fast_at_end: false }) };
                self.stop = self.stop.or(Some(zero));
                self.left = self.left.or(Some(left));
                self.right = self.right.or(Some(right));
            }
            Some(span) if !span.flat() => {
                let turn = Turn { range: function.range, fast_at_end: span.to.abs() > span.from.abs() };
                let way = if span.from + span.to > 0.0 { &mut self.right } else { &mut self.left };
                *way = way.or(Some(turn));
            }
            _ => match way_named(&function.name)? {
                Way::Stop => self.stop = self.stop.or(Some(function.range.middle())),
                Way::Left => self.left = self.left.or(Some(Turn { range: function.range, fast_at_end: true })),
                Way::Right => self.right = self.right.or(Some(Turn { range: function.range, fast_at_end: true })),
            },
        }
        Some(())
    }

    /// The way and speed (0 slow, 1 fast) of a value.
    #[must_use]
    pub fn state(&self, value: f32) -> (Way, f32) {
        let raw = raw(value);
        for (way, turn) in [(Way::Left, self.left), (Way::Right, self.right)] {
            if let Some(turn) = turn.filter(|t| t.range.contains(raw) && Some(raw) != self.stop) {
                return (way, turn.speed(raw));
            }
        }
        (Way::Stop, 0.0)
    }

    /// The value turning `way` at `speed` (0 slow, 1 fast).
    #[must_use]
    pub fn value(&self, way: Way, speed: f32) -> Option<f32> {
        match way {
            Way::Stop => self.stop.map(unit),
            Way::Left => self.left.map(|t| t.value(speed)),
            Way::Right => self.right.map(|t| t.value(speed)),
        }
    }
}

/// The way a function's name says, in English or French.
fn way_named(name: &str) -> Option<Way> {
    let name = name.to_lowercase();
    if name.contains("stop") || name.contains("arrêt") || name.contains("arret") {
        Some(Way::Stop)
    } else if name.contains("ccw") || name.contains("counter") || name.contains("anti") || name.contains("gauche") || name.contains("left") {
        Some(Way::Left)
    } else if name.contains("cw") || name.contains("clockwise") || name.contains("horaire") || name.contains("droite") || name.contains("right") {
        Some(Way::Right)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_show::fixture_type::Resolution;
    use sl_show::functions::{Functions, Span};

    #[test]
    fn turning_slowly_through_zero_never_sends_the_stop() {
        let spin = Function {
            name: "Rotation".to_owned(),
            attribute: "Gobo1PosRotate".to_owned(),
            range: Range::new(0, u16::MAX),
            default: 0,
            physical: Span::new(-100.0, 100.0),
            unit: Unit::AngularSpeed,
            wheel: None,
            depends_on: None,
            sets: Vec::new(),
        };
        let course = Course { functions: Functions::new(vec![spin]), resolution: Resolution::Coarse, home: 0, wheels: std::sync::Arc::from(Vec::new()), shutter: None, rotation: None };
        let rotation = Rotation::of(&course).unwrap();
        let stop = rotation.stop.unwrap();
        for way in [Way::Left, Way::Right] {
            let slowest = raw(rotation.value(way, 0.0).unwrap());
            assert_ne!(course.dmx(unit(slowest)), course.dmx(unit(stop)), "{way:?} at speed 0");
            assert_eq!(rotation.state(unit(slowest)).0, way);
        }
    }
}
