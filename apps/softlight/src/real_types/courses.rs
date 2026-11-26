//! What a patched type's channels do along their course, for the screen:
//! the functions and named ranges of each canvas attribute's channel (as
//! its GDTF file says), the type's wheels, its control channels (reset,
//! lamp…) and where its shutter is open. Built once per type when the
//! mirror of the patch is rebuilt (`RealType::of`), shared by every
//! fixture of the type, never saved.
//!
//! The values the canvas stores for these attributes stay the channel's
//! own (0..1 of its DMX course): what the inspector shows through these
//! courses is exactly what `patch_bridge::live_values` sends.
//!
//! Read by the inspector (`inspector_fixtures/course*.rs`), the plan
//! (strobe on the drawing), the palettes and the DMX bridge, on the
//! window's thread and the playback thread, under the application's lock.

use std::sync::Arc;

use sl_show::fixture_type::Resolution;
use sl_show::functions::{Function, Functions, Range, Unit, Wheel};
use sl_show::{Attribute as Real, Mode};

use crate::fixtures::Attribute;

/// One channel's course: its functions, its resolution and its resting
/// value (16-bit scale).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Course {
    /// Its functions, in DMX order (never empty here).
    pub functions: Functions,
    /// 8 or 16 bits: how fine one DMX step is.
    pub resolution: Resolution,
    /// Its resting value.
    pub home: u16,
    /// Its type's wheels, which its functions refer to by place (shared).
    pub wheels: Arc<[Wheel]>,
}

impl Course {
    /// The DMX value shown to the user for `value`: 0..255, or 0..65535
    /// for a 16-bit channel.
    #[must_use]
    pub fn dmx(&self, value: f32) -> u16 {
        match self.resolution {
            Resolution::Coarse => raw(value) / 257,
            Resolution::Fine => raw(value),
        }
    }

    /// The wheel a function turns.
    #[must_use]
    pub fn wheel(&self, function: &Function) -> Option<&Wheel> {
        function.wheel.and_then(|w| self.wheels.get(usize::from(w)))
    }
}

/// A control channel (reset, lamp on or off…): its name and course. Its
/// commands are the functions and named ranges away from its resting value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    /// The patch attribute the DMX bridge sets.
    pub attribute: Real,
    /// Its course.
    pub course: Course,
}

impl Control {
    /// The commands it offers: each named range, or each function without
    /// named ranges, that does not hold the resting value, by name, with
    /// the value it sends (0..1).
    #[must_use]
    pub fn commands(&self) -> Vec<(String, f32)> {
        let mut commands = Vec::new();
        for function in self.course.functions.all() {
            if function.sets.is_empty() {
                if !function.range.contains(self.course.home) {
                    commands.push((function.name.clone(), unit(function.range.middle())));
                }
                continue;
            }
            for set in function.sets.iter().filter(|s| !s.range.contains(self.course.home)) {
                commands.push((set.name.clone(), unit(set.range.middle())));
            }
        }
        commands
    }
}

/// Everything a type's channels say beyond plain sliders.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Courses {
    /// The course of each canvas attribute's channel, by
    /// `Attribute::index`, when the file describes it.
    by_attribute: [Option<Course>; 24],
    /// The type's wheels (shared with its courses).
    pub wheels: Arc<[Wheel]>,
    /// Its control channels.
    pub controls: Vec<Control>,
    /// Where its shutter is open (16-bit scale), when the file says.
    pub shutter_open: Option<u16>,
}

impl Courses {
    /// The courses of a mode's channels, for the canvas attributes it is
    /// offered (`attributes`), with its type's wheels.
    #[must_use]
    pub fn of(mode: &Mode, wheels: &[Wheel], attributes: crate::fixtures::AttrSet) -> Self {
        let wheels: Arc<[Wheel]> = wheels.into();
        let mut courses = Self { wheels: Arc::clone(&wheels), ..Self::default() };
        let extras = crate::patch_bridge::extra_channels(mode);
        for attribute in attributes.iter().filter(|a| *a != Attribute::Dimmer) {
            let course = crate::patch_bridge::real_of(attribute, &extras).and_then(|real| mode.channels.iter().find(|c| c.cell == 0 && c.attribute == real)).and_then(|c| course_of(c, &wheels));
            if let Some(slot) = courses.by_attribute.get_mut(attribute.index()) {
                *slot = course;
            }
        }
        courses.controls = mode.channels.iter().filter(|c| c.cell == 0 && c.attribute == Real::Control).filter_map(|c| Some(Control { attribute: c.attribute.clone(), course: course_of(c, &Arc::from(Vec::new()))? })).collect();
        courses.shutter_open = courses.get(Attribute::Strobe).and_then(open_value);
        courses
    }

    /// The course of an attribute's channel, when the file describes it.
    #[must_use]
    pub fn get(&self, attribute: Attribute) -> Option<&Course> {
        self.by_attribute.get(attribute.index()).and_then(Option::as_ref)
    }

}

/// A channel's course, when the file describes its functions.
fn course_of(channel: &sl_show::fixture_type::Channel, wheels: &Arc<[Wheel]>) -> Option<Course> {
    (!channel.functions.is_empty()).then(|| Course { functions: channel.functions.clone(), resolution: channel.resolution, home: channel.home.raw(), wheels: Arc::clone(wheels) })
}

/// A value of the canvas (0..1) on the 16-bit scale.
#[must_use]
pub fn raw(value: f32) -> u16 {
    let value = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=65535
    let raw = (value * 65535.0).round() as u16;
    raw
}

/// A 16-bit value as a canvas value (0..1).
#[must_use]
pub fn unit(raw: u16) -> f32 {
    f32::from(raw) / 65535.0
}

/// Whether a name says « open » (in the languages GDTF files use).
fn says_open(name: &str) -> bool {
    let name = name.to_lowercase();
    (name.contains("open") || name.contains("ouvert")) && !name.contains("close") && !name.contains("fermé")
}

/// Whether a name says « closed ».
fn says_closed(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("close") || name.contains("fermé") || name.contains("ferme")
}

/// Whether a shutter function strobes (its GDTF attribute, else its name).
fn strobes(function: &Function) -> bool {
    function.attribute.contains("Strobe") || function.name.to_lowercase().contains("strob")
}

/// Where a shutter's course is open: a named range saying so, else a
/// function saying so (never a strobe), at its middle.
fn open_value(course: &Course) -> Option<u16> {
    let functions = course.functions.all();
    let set = functions.iter().filter(|f| !strobes(f)).flat_map(|f| &f.sets).find(|s| says_open(&s.name)).map(|s| s.range);
    set.or_else(|| functions.iter().find(|f| !strobes(f) && says_open(&f.name)).map(|f| f.range)).map(Range::middle)
}

/// What a shutter channel offers: closed, open, a strobe in flashes per
/// second, and its other modes (pulse, random…).
#[derive(Debug, Clone, PartialEq)]
pub struct Shutter {
    /// The value that closes it (0..1).
    pub closed: Option<f32>,
    /// The value that opens it (0..1).
    pub open: Option<f32>,
    /// The strobe function, by its place.
    pub strobe: Option<usize>,
    /// Its other functions, by their places.
    pub others: Vec<usize>,
}

/// The state a shutter's value puts it in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShutterState {
    /// Closed: no light.
    Closed,
    /// Open.
    Open,
    /// Strobing, at this many flashes per second when the file says.
    Strobe(Option<f32>),
    /// One of its other modes, by the function's place.
    Other(usize),
}

impl Shutter {
    /// The parts of a shutter course; `None` when it shows neither a strobe
    /// nor an open or closed position.
    #[must_use]
    pub fn of(course: &Course) -> Option<Self> {
        let functions = course.functions.all();
        let strobe = functions.iter().position(strobes);
        let named = |says: fn(&str) -> bool| {
            let set = functions.iter().filter(|f| !strobes(f)).flat_map(|f| &f.sets).find(|s| says(&s.name)).map(|s| s.range);
            set.or_else(|| functions.iter().find(|f| !strobes(f) && says(&f.name)).map(|f| f.range)).map(|r| unit(r.middle()))
        };
        let (open, closed) = (named(says_open), named(says_closed));
        let others = (0..functions.len())
            .filter(|i| Some(*i) != strobe)
            .filter(|i| functions.get(*i).is_some_and(|f| !says_open(&f.name) && !says_closed(&f.name) && !f.sets.iter().any(|s| says_open(&s.name) || says_closed(&s.name))))
            .collect();
        (strobe.is_some() || open.is_some() || closed.is_some()).then_some(Self { closed, open, strobe, others })
    }

    /// The state `value` puts the shutter in.
    #[must_use]
    pub fn state(&self, course: &Course, value: f32) -> ShutterState {
        let raw = raw(value);
        match course.functions.at(raw) {
            Some((i, f)) if Some(i) == self.strobe => ShutterState::Strobe(f.physical_at(raw)),
            Some((i, _)) if self.others.contains(&i) => ShutterState::Other(i),
            Some((_, f)) if f.set_at(raw).is_some_and(|s| says_closed(&s.name)) || (f.sets.is_empty() && says_closed(&f.name)) => ShutterState::Closed,
            _ => ShutterState::Open,
        }
    }

    /// The value strobing at `hz` flashes per second, brought to what the
    /// fixture can do; the function's middle when the file gives no speed.
    #[must_use]
    pub fn strobe_value(&self, course: &Course, hz: f32) -> Option<f32> {
        let function = course.functions.all().get(self.strobe?)?;
        Some(unit(function.raw_for(hz).unwrap_or_else(|| function.range.middle())))
    }

    /// The slowest and fastest flashes per second its strobe gives.
    #[must_use]
    pub fn strobe_span(&self, course: &Course) -> Option<(f32, f32)> {
        let span = course.functions.all().get(self.strobe?)?.physical.filter(|s| !s.flat())?;
        Some((span.from.min(span.to), span.from.max(span.to)))
    }
}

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
            rotation.add(function)?;
        }
        (rotation.left.is_some() || rotation.right.is_some()).then_some(rotation)
    }

    /// Adds one function; `None` when it is not a way of turning.
    fn add(&mut self, function: &Function) -> Option<()> {
        if function.unit == Unit::Angle {
            return None; // An indexed position, not a way of turning.
        }
        match function.physical {
            Some(span) if span.flat() && span.from.abs() < f32::EPSILON => self.stop = self.stop.or(Some(function.range.middle())),
            Some(span) if span.from * span.to < 0.0 => {
                // Through zero: one way, a stop, the other way.
                let zero = function.raw_for(0.0)?;
                let (low, high) = (Range::new(function.range.from, zero), Range::new(zero, function.range.to));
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
pub(crate) mod tests;
