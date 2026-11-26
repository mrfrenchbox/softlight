//! What a channel does along its course, as a GDTF file describes it: its
//! functions (a shutter channel is often « closed », « strobe », « open »),
//! each with its DMX range, its physical unit and range (« 0.3 to 20 Hz »),
//! the wheel it turns, and its named ranges (« Gobo 3 », « Reset »). And a
//! fixture type's wheels: their slots, each with its name, its colour and
//! sometimes its picture (the PNG of the GDTF file's `wheels/` folder).
//!
//! DMX values here are on the 16-bit scale (0..=65535) whatever the
//! channel's resolution, like resting values (`Home`): 255 on 8 bits is
//! 65535. Ranges are inclusive.
//!
//! Read by `sl-gdtf` (built from the file), `sl-store` (saved with the
//! show) and the application's inspector and DMX bridge (on the window's
//! thread and the playback thread, under the application's lock). Pure
//! data and small lookups: nothing here allocates per call but the
//! builders.

use std::sync::Arc;

/// The physical unit a function's values are given in (GDTF
/// `PhysicalUnit`), for what the screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Unit {
    /// No unit, or one softlight does not show.
    #[default]
    None,
    /// Percent.
    Percent,
    /// Degrees (pan, tilt, zoom, indexed gobo).
    Angle,
    /// Hertz: flashes per second (strobe).
    Frequency,
    /// Degrees per second, or turns (rotations): the sign gives the way.
    AngularSpeed,
    /// Seconds.
    Time,
    /// Kelvins (colour temperature).
    Temperature,
}

impl Unit {
    /// The unit from its GDTF name; unknown names give `None`.
    #[must_use]
    pub fn from_gdtf(name: &str) -> Self {
        match name {
            "Percent" => Self::Percent,
            "Angle" => Self::Angle,
            "Frequency" => Self::Frequency,
            "AngularSpeed" => Self::AngularSpeed,
            "Time" => Self::Time,
            "Temperature" | "ColorTemperature" => Self::Temperature,
            _ => Self::None,
        }
    }

    /// A stable name, as a show file stores it.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Percent => "percent",
            Self::Angle => "angle",
            Self::Frequency => "frequency",
            Self::AngularSpeed => "angular-speed",
            Self::Time => "time",
            Self::Temperature => "temperature",
        }
    }

    /// The unit of a stored name (`key`); unknown names give `None`.
    #[must_use]
    pub fn from_key(key: &str) -> Self {
        [Self::Percent, Self::Angle, Self::Frequency, Self::AngularSpeed, Self::Time, Self::Temperature].into_iter().find(|u| u.key() == key).unwrap_or(Self::None)
    }

    /// The symbol after a number on screen (« Hz », « ° »…), empty for none.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Percent => "%",
            Self::Angle => "°",
            Self::Frequency => "Hz",
            Self::AngularSpeed => "°/s",
            Self::Time => "s",
            Self::Temperature => "K",
        }
    }
}

/// A physical range: the value at the start of a DMX range and at its
/// end (a decreasing speed has `from` above `to`). Compared bit for bit,
/// so a type read back from a file is the same type.
#[derive(Debug, Clone, Copy)]
pub struct Span {
    /// At the range's first DMX value.
    pub from: f32,
    /// At its last.
    pub to: f32,
}

impl PartialEq for Span {
    fn eq(&self, other: &Self) -> bool {
        self.from.to_bits() == other.from.to_bits() && self.to.to_bits() == other.to.to_bits()
    }
}

impl Eq for Span {}

impl Span {
    /// Both ends, if they are numbers.
    #[must_use]
    pub fn new(from: f32, to: f32) -> Option<Self> {
        (from.is_finite() && to.is_finite()).then_some(Self { from, to })
    }

    /// Whether both ends are the same value (no physical course).
    #[must_use]
    pub fn flat(self) -> bool {
        (self.from - self.to).abs() <= f32::EPSILON * self.from.abs().max(1.0)
    }
}

/// A DMX range, both ends included, on the 16-bit scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    /// Its first value.
    pub from: u16,
    /// Its last value (never under `from`).
    pub to: u16,
}

impl Range {
    /// A range; the ends are put in order.
    #[must_use]
    pub fn new(a: u16, b: u16) -> Self {
        Self { from: a.min(b), to: a.max(b) }
    }

    /// Whether `raw` is in it.
    #[must_use]
    pub const fn contains(self, raw: u16) -> bool {
        self.from <= raw && raw <= self.to
    }

    /// Its middle, where a click on its name goes.
    #[must_use]
    pub const fn middle(self) -> u16 {
        // Both under 65536: the sum fits in u32, its half in u16.
        #[allow(clippy::cast_possible_truncation)]
        let middle = ((self.from as u32 + self.to as u32) / 2) as u16;
        middle
    }

    /// Where `raw` is in it, 0 at its start and 1 at its end (0 for a
    /// single value).
    #[must_use]
    pub fn fraction(self, raw: u16) -> f32 {
        let width = f32::from(self.to - self.from);
        if width <= 0.0 { 0.0 } else { (f32::from(raw.clamp(self.from, self.to) - self.from) / width).clamp(0.0, 1.0) }
    }

    /// The raw value at `fraction` (0..=1) of the range.
    #[must_use]
    pub fn at(self, fraction: f32) -> u16 {
        let fraction = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // within from..=to
        let raw = (f32::from(self.from) + fraction * f32::from(self.to - self.from)).round() as u16;
        raw.clamp(self.from, self.to)
    }
}

/// A named range of a function (GDTF `ChannelSet`): « Gobo 3 », « Open »,
/// « Reset ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedRange {
    /// Its name, as the file gives it (never empty).
    pub name: String,
    /// Its DMX values.
    pub range: Range,
    /// Its physical values, when the file gives them.
    pub physical: Option<Span>,
    /// The slot of the function's wheel it shows, counted from 0.
    pub slot: Option<u16>,
}

/// One function of a channel: a part of its course doing one thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// Its name (« Strobe », « Gobo tournant »).
    pub name: String,
    /// Its GDTF attribute (« Shutter1Strobe », « Gobo1PosRotate »): says
    /// what it does when the name does not.
    pub attribute: String,
    /// Its DMX values.
    pub range: Range,
    /// The value it takes by default.
    pub default: u16,
    /// Its physical course, when the file gives one.
    pub physical: Option<Span>,
    /// The unit of `physical`.
    pub unit: Unit,
    /// The wheel it turns, by its place in the type's wheels.
    pub wheel: Option<u16>,
    /// Another channel it depends on (GDTF `ModeMaster`), by name: the
    /// function is active only while that channel is in some range.
    pub depends_on: Option<String>,
    /// Its named ranges, in DMX order.
    pub sets: Vec<NamedRange>,
}

impl Function {
    /// The physical value at `raw`, when the function has a physical course
    /// and `raw` is in its range.
    #[must_use]
    pub fn physical_at(&self, raw: u16) -> Option<f32> {
        let span = self.physical.filter(|s| !s.flat())?;
        self.range.contains(raw).then(|| span.from + (span.to - span.from) * self.range.fraction(raw))
    }

    /// The raw value giving `physical` in this function, brought within its
    /// course; `None` without a physical course.
    #[must_use]
    pub fn raw_for(&self, physical: f32) -> Option<u16> {
        let span = self.physical.filter(|s| !s.flat())?;
        let fraction = (physical - span.from) / (span.to - span.from);
        Some(self.range.at(fraction))
    }

    /// The named range holding `raw`, if any.
    #[must_use]
    pub fn set_at(&self, raw: u16) -> Option<&NamedRange> {
        self.sets.iter().find(|s| s.range.contains(raw))
    }
}

/// The functions of one channel, in DMX order, shared by every copy of
/// the channel (a pixel bar repeats its cell's channels).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Functions(Arc<[Function]>);

impl Functions {
    /// The functions of a channel, put in DMX order.
    #[must_use]
    pub fn new(mut functions: Vec<Function>) -> Self {
        functions.sort_by_key(|f| f.range.from);
        Self(functions.into())
    }

    /// Every function, in DMX order.
    #[must_use]
    pub fn all(&self) -> &[Function] {
        &self.0
    }

    /// Whether the file said nothing about the channel's course.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The function holding `raw` (the first in DMX order when functions
    /// that depend on other channels share a range), with its place.
    #[must_use]
    pub fn at(&self, raw: u16) -> Option<(usize, &Function)> {
        self.0.iter().enumerate().find(|(_, f)| f.range.contains(raw))
    }

    /// Whether the channel has more to show than one plain course: several
    /// functions, named ranges, or a wheel.
    #[must_use]
    pub fn is_rich(&self) -> bool {
        self.0.len() > 1 || self.0.iter().any(|f| !f.sets.is_empty() || f.wheel.is_some())
    }
}

/// A slot of a wheel: an open hole, a colour filter, a gobo…
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    /// Its name (« Rouge », « Gobo 3 », « Open »).
    pub name: String,
    /// Its colour in sRGB, when the file gives one.
    pub color: Option<[u8; 3]>,
    /// Its picture: the PNG file's bytes, as the GDTF file holds them.
    pub image: Option<Image>,
}

/// A picture's file, shared by every copy of its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image(pub Arc<[u8]>);

/// A wheel of colours, gobos, prisms or animation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wheel {
    /// Its name in the file (functions refer to it by its place).
    pub name: String,
    /// Its slots, in the file's order (GDTF counts them from 1).
    pub slots: Vec<Slot>,
}

/// The nearest slot to `color` (sRGB) among the wheel's slots that have
/// a colour: the decided rule for a fixture whose only colour is its wheel.
/// Distance in sRGB, weighted towards what the eye sees (red 2, green 4,
/// blue 3).
#[must_use]
pub fn nearest_slot(wheel: &Wheel, color: [u8; 3]) -> Option<usize> {
    let distance = |c: [u8; 3]| {
        let d = |i: usize, weight: i32| {
            let delta = i32::from(c.get(i).copied().unwrap_or(0)) - i32::from(color.get(i).copied().unwrap_or(0));
            weight * delta * delta
        };
        d(0, 2) + d(1, 4) + d(2, 3)
    };
    wheel.slots.iter().enumerate().filter_map(|(i, s)| s.color.map(|c| (i, distance(c)))).min_by_key(|(_, d)| *d).map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strobe() -> Function {
        Function {
            name: "Strobe".to_owned(),
            attribute: "Shutter1Strobe".to_owned(),
            range: Range::new(5 * 257, 250 * 257),
            default: 5 * 257,
            physical: Span::new(0.0, 20.0),
            unit: Unit::Frequency,
            wheel: None,
            depends_on: None,
            sets: Vec::new(),
        }
    }

    #[test]
    fn a_physical_value_goes_to_its_raw_value_and_back() {
        let f = strobe();
        let raw = f.raw_for(10.0).unwrap();
        assert!((f.physical_at(raw).unwrap() - 10.0).abs() < 0.01);
        assert_eq!(f.raw_for(50.0), Some(f.range.to), "beyond the course: its end");
        assert_eq!(f.physical_at(0), None, "outside the function");
    }

    #[test]
    fn a_range_s_middle_and_fractions_stay_inside() {
        let r = Range::new(250 * 257, 255 * 257);
        assert!(r.contains(r.middle()));
        assert_eq!(r.at(0.0), r.from);
        assert_eq!(r.at(1.0), r.to);
        assert_eq!(r.at(f32::NAN), r.from);
        assert_eq!(Range::new(9, 3), Range { from: 3, to: 9 }, "ends in order");
        assert!((Range::new(7, 7).fraction(7)).abs() < f32::EPSILON);
    }

    #[test]
    fn functions_are_found_in_dmx_order() {
        let closed = Function { name: "Fermé".to_owned(), range: Range::new(0, 4 * 257), physical: None, ..strobe() };
        let functions = Functions::new(vec![strobe(), closed]);
        assert_eq!(functions.all()[0].name, "Fermé");
        assert_eq!(functions.at(100 * 257).map(|(i, f)| (i, f.name.as_str())), Some((1, "Strobe")));
        assert!(functions.at(254 * 257).is_none());
        assert!(functions.is_rich());
        assert!(!Functions::new(vec![strobe()]).is_rich(), "one plain function");
    }

    #[test]
    fn the_nearest_slot_is_the_closest_colour() {
        let slot = |name: &str, color: Option<[u8; 3]>| Slot { name: name.to_owned(), color, image: None };
        let wheel = Wheel { name: "Couleurs".to_owned(), slots: vec![slot("Blanc", Some([255, 255, 255])), slot("Rouge", Some([255, 0, 0])), slot("Bleu", Some([0, 0, 255])), slot("Gobo", None)] };
        assert_eq!(nearest_slot(&wheel, [230, 20, 40]), Some(1));
        assert_eq!(nearest_slot(&wheel, [40, 60, 250]), Some(2));
        assert_eq!(nearest_slot(&wheel, [250, 250, 240]), Some(0));
        assert_eq!(nearest_slot(&Wheel { name: String::new(), slots: vec![slot("Gobo", None)] }, [0, 0, 0]), None);
    }

    #[test]
    fn spans_compare_bit_for_bit_and_refuse_nan() {
        assert_eq!(Span::new(0.3, 20.0), Span::new(0.3, 20.0));
        assert!(Span::new(f32::NAN, 1.0).is_none());
        assert!(Span::new(1.0, 1.0).unwrap().flat());
        assert_eq!(Unit::from_key(Unit::Frequency.key()), Unit::Frequency);
        assert_eq!(Unit::from_gdtf("Frequency").symbol(), "Hz");
    }
}
