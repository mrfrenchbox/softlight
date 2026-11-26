//! What a patched type's channels do along their course, for the screen:
//! the functions and named ranges of each canvas attribute's channel (as
//! its GDTF file says), the type's wheels, its control channels (reset,
//! lamp…) and where its shutter is open. Everything is worked out once
//! per type when the mirror of the patch is rebuilt (`RealType::of`): the
//! shutter's parts, the rotations, the control commands; nothing reads a
//! name again per frame. Shared by every fixture of the type, never saved.
//!
//! The values the canvas stores for these attributes stay the channel's
//! own (0..1 of its DMX course): what the inspector shows through these
//! courses is exactly what `patch_bridge::live_values` sends.
//!
//! Control channels are the momentary commands (`is_command`: GDTF
//! `Control1`, and any name saying reset, lamp or calibration): they only
//! ever go through the confirmed, held path (`Control`), never as a row
//! of their own, a scene value or an effect target. Two channels with the
//! same attribute cannot be told apart in DMX: such control channels are
//! not offered.
//!
//! Read by the inspector (`inspector_fixtures/course*.rs`), the plan
//! (strobe on the drawing), the palettes and the DMX bridge, on the
//! window's thread and the playback thread, under the application's lock.

use std::sync::Arc;

use sl_show::fixture_type::Resolution;
use sl_show::functions::{Function, Functions, Wheel};
use sl_show::{Attribute as Real, Mode};

use crate::fixtures::Attribute;

/// Closed, open, strobe: what a shutter channel offers.
mod shutter;
/// Stop, left, right: what a rotation channel offers.
mod rotation;

pub use rotation::{Rotation, Way};
pub use shutter::{Shutter, ShutterState};

/// One channel's course: its functions, its resolution and its resting
/// value (16-bit scale), and what the screen makes of it.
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
    /// Its shutter parts, for the Strobe attribute's channel.
    pub shutter: Option<Shutter>,
    /// Its ways of turning, for a rotation attribute's channel.
    pub rotation: Option<Rotation>,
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

    /// One DMX step on the 16-bit scale.
    #[must_use]
    pub const fn step(&self) -> u16 {
        match self.resolution {
            Resolution::Coarse => 257,
            Resolution::Fine => 1,
        }
    }

    /// The wheel a function turns.
    #[must_use]
    pub fn wheel(&self, function: &Function) -> Option<&Wheel> {
        function.wheel.and_then(|w| self.wheels.get(usize::from(w)))
    }
}

/// A control channel (reset, lamp on or off…) and its commands: each named
/// range, or each function without named ranges, that does not hold the
/// resting value, by name, with the value it sends (16-bit scale).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    /// The patch attribute of that channel alone: the DMX bridge sets it.
    pub attribute: Real,
    /// Its course.
    pub course: Course,
    /// Its commands.
    pub commands: Vec<(String, u16)>,
}

impl Control {
    /// The control channel of `channel`, when it describes commands.
    fn of(channel: &sl_show::fixture_type::Channel) -> Option<Self> {
        let course = course_of(channel, &Arc::from(Vec::new()), None)?;
        let mut commands = Vec::new();
        for function in course.functions.all() {
            if function.sets.is_empty() {
                if !function.range.contains(course.home) {
                    commands.push((function.name.clone(), function.range.middle()));
                }
                continue;
            }
            commands.extend(function.sets.iter().filter(|s| !s.range.contains(course.home)).map(|s| (s.name.clone(), s.range.middle())));
        }
        (!commands.is_empty()).then(|| Self { attribute: channel.attribute.clone(), course, commands })
    }
}

/// Whether a channel's patch attribute is a momentary command: GDTF's
/// `Control1` (`Real::Control`), or a name saying reset, lamp or
/// calibration (`FixtureGlobalReset`, `LampControl`, `Control2`…).
#[must_use]
pub fn is_command(attribute: &Real) -> bool {
    match attribute {
        Real::Control => true,
        Real::Other(name) => {
            let name = name.to_lowercase();
            name.starts_with("control") || ["reset", "lamp", "calibration"].iter().any(|w| name.contains(w))
        }
        _ => false,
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
    /// Where its shutter is closed (16-bit scale), when the file says.
    pub shutter_closed: Option<u16>,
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
            let channel = crate::patch_bridge::real_of(attribute, &extras).and_then(|real| mode.channels.iter().find(|c| c.cell == 0 && c.attribute == real));
            if let Some(slot) = courses.by_attribute.get_mut(attribute.index()) {
                *slot = channel.and_then(|c| course_of(c, &wheels, Some(attribute)));
            }
        }
        let whole: Vec<&sl_show::fixture_type::Channel> = mode.channels.iter().filter(|c| c.cell == 0).collect();
        let alone = |c: &&&sl_show::fixture_type::Channel| whole.iter().filter(|o| o.attribute == c.attribute).count() == 1;
        courses.controls = whole.iter().filter(|c| is_command(&c.attribute)).filter(alone).filter_map(|c| Control::of(c)).collect();
        let shutter = courses.get(Attribute::Strobe).and_then(|c| c.shutter.as_ref());
        let (open, closed) = (shutter.and_then(|s| s.open).map(sl_show::functions::Range::middle), shutter.and_then(|s| s.closed).map(sl_show::functions::Range::middle));
        (courses.shutter_open, courses.shutter_closed) = (open, closed);
        courses
    }

    /// The course of an attribute's channel, when the file describes it.
    #[must_use]
    pub fn get(&self, attribute: Attribute) -> Option<&Course> {
        self.by_attribute.get(attribute.index()).and_then(Option::as_ref)
    }
}

/// A channel's course, when the file describes its functions, read for
/// the canvas attribute it serves (the shutter, a rotation).
fn course_of(channel: &sl_show::fixture_type::Channel, wheels: &Arc<[Wheel]>, attribute: Option<Attribute>) -> Option<Course> {
    if channel.functions.is_empty() {
        return None;
    }
    let mut course = Course { functions: channel.functions.clone(), resolution: channel.resolution, home: channel.home.raw(), wheels: Arc::clone(wheels), shutter: None, rotation: None };
    match attribute {
        Some(Attribute::Strobe) => course.shutter = Shutter::of(&course),
        Some(Attribute::Gobo1Rotation | Attribute::PrismRotation) => course.rotation = Rotation::of(&course),
        _ => {}
    }
    Some(course)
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

#[cfg(test)]
pub(crate) mod tests;
