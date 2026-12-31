//! What a channel does along its course, as other programs' sheets tell it
//! (« 0 to 15: open, 16 to 255: strobe »), turned into softlight's
//! channels: the parts that do the same thing become one function with its
//! named ranges, a fine channel joins its coarse one wherever it sits, and
//! what is in no known place is kept as an unused slot, so the fixture's
//! channel count is always right.
//!
//! Used by the two importers (`open_fixture_library.rs`, `qlc.rs`), on the
//! caller's thread.

use std::collections::HashSet;

use sl_gdtf::attributes;
use sl_show::Attribute;
use sl_show::fixture_type::{Channel, Home, Resolution};
use sl_show::functions::{Function, Functions, NamedRange, Range, Span, Unit};

/// The GDTF name of a slot that does nothing.
pub const UNUSED: &str = "NoFeature";
/// Functions a channel can have, and named ranges a function can have, as
/// many as a show file holds (`sl-store`).
pub const MAX_FUNCTIONS: usize = 64;
pub const MAX_SETS: usize = 256;
/// Characters kept of a name.
pub const MAX_NAME: usize = 120;

/// One part of a channel's course.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// What it does, by its GDTF name.
    pub attribute: String,
    /// Its name for the user.
    pub name: String,
    /// Its DMX values, on 8 bits or 16 (`Values`).
    pub from: u32,
    pub to: u32,
    pub physical: Option<Span>,
    pub unit: Unit,
    /// The wheel it turns and the slot it shows, by their places.
    pub wheel: Option<u16>,
    pub slot: Option<u16>,
}

impl Part {
    /// A part of a course that only has a name.
    #[must_use]
    pub fn named(attribute: &str, name: &str, (from, to): (u32, u32)) -> Self {
        Self { attribute: attribute.to_owned(), name: short(name), from, to, physical: None, unit: Unit::None, wheel: None, slot: None }
    }

    /// Whether a value inside it does more or less of the same thing.
    fn is_course(&self) -> bool {
        self.physical.is_some_and(|s| !s.flat())
    }
}

/// How many bytes a sheet's DMX values are written on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Values(pub u32);

impl Values {
    /// A range of a sheet on the 16-bit scale, for a channel sent at
    /// `resolution`: from its first step to its last.
    fn range(self, (from, to): (u32, u32), resolution: Resolution) -> Range {
        let bits = 8 * self.0.clamp(1, 4);
        let most = u32::try_from((1u64 << bits) - 1).unwrap_or(u32::MAX);
        let (from, to) = (from.min(most), to.min(most));
        let raw = |v: u32, up: bool| -> u16 {
            let raw = match (resolution, bits) {
                (Resolution::Coarse, _) => (v >> (bits - 8)) * 257,
                (_, 8) if up => v * 256 + 255,
                (_, 8) => v * 256,
                _ => v >> (bits - 16),
            };
            u16::try_from(raw).unwrap_or(u16::MAX)
        };
        Range::new(raw(from, false), raw(to, true))
    }

    /// One value of a sheet on the 16-bit scale.
    #[must_use]
    pub fn home(self, value: u32) -> Home {
        let most = (1u64 << (8 * self.0.clamp(1, 4))) - 1;
        let raw = u64::from(value).min(most) * u64::from(u16::MAX) / most;
        Home::exact(u16::try_from(raw).unwrap_or(u16::MAX))
    }
}

/// One slot of a mode, as a sheet lists them.
#[derive(Debug, Clone, PartialEq)]
pub enum Slot {
    /// A channel, known to its fine ones as `key`.
    Main { key: String, cell: u16, course: Course },
    /// A finer byte of the channel `key`: 1 for the second one, 2…
    Finer { key: String, byte: usize },
    /// Nothing, or something the sheet does not say.
    Unused,
}

/// A whole channel's course, before its resolution is known.
#[derive(Debug, Clone, PartialEq)]
pub struct Course {
    /// The channel's name in the sheet.
    pub label: String,
    pub parts: Vec<Part>,
    pub values: Values,
    /// Where it rests; `None`: where the light gets through, else 0.
    pub home: Option<Home>,
}

/// The channels of a mode from its slots, in order; every slot is taken
/// by one channel, so the footprint is the sheet's.
#[must_use]
pub fn channels(slots: &[Slot]) -> Vec<Channel> {
    let mut taken: HashSet<usize> = HashSet::new();
    let mut channels = Vec::with_capacity(slots.len());
    for (at, slot) in slots.iter().enumerate() {
        let Slot::Main { key, cell, course } = slot else { continue };
        let fine = slots.iter().enumerate().position(|(i, s)| !taken.contains(&i) && matches!(s, Slot::Finer { key: k, byte: 1 } if k == key));
        let resolution = match fine {
            None => Resolution::Coarse,
            Some(fine) if fine == at + 1 => Resolution::Fine,
            Some(fine) => Resolution::Split(offset(fine)),
        };
        taken.insert(at);
        taken.extend(fine);
        channels.push(channel(course, offset(at), resolution, *cell));
    }
    let left = (0..slots.len()).filter(|i| !taken.contains(i));
    channels.extend(left.map(|i| Channel::plain(Attribute::Other(UNUSED.to_owned()), offset(i), Resolution::Coarse, Home::ZERO, 0)));
    channels.sort_by_key(|c| c.offset);
    subtractive(&mut channels);
    tell_apart(&mut channels);
    channels
}

/// A place in a mode as an offset; past `u16`, the mode is refused by
/// `Mode::check` anyway.
fn offset(at: usize) -> u16 {
    u16::try_from(at).unwrap_or(u16::MAX)
}

fn channel(course: &Course, offset: u16, resolution: Resolution, cell: u16) -> Channel {
    let attribute = main_attribute(&course.parts);
    let functions = functions(course, &attribute, resolution);
    let home = course.home.unwrap_or_else(|| resting(&attribute, &functions));
    Channel { functions, ..Channel::plain(attribute, offset, resolution, home, cell) }
}

/// What the channel is for: the first thing it does that softlight has a
/// control for, else the first thing it does.
fn main_attribute(parts: &[Part]) -> Attribute {
    let does = || parts.iter().filter(|p| p.attribute != UNUSED).map(|p| attributes::attribute(&p.attribute));
    does().find(|a| !matches!(a, Attribute::Other(_))).or_else(|| does().next()).unwrap_or_else(|| Attribute::Other(UNUSED.to_owned()))
}

/// The functions of a course: neighbours that do the same thing, each at
/// one setting, are the named ranges of one function.
fn functions(course: &Course, attribute: &Attribute, resolution: Resolution) -> Functions {
    // One part from end to end says nothing a plain channel does not, but
    // its physical course, or its name when softlight has none for it.
    if let [only] = course.parts.as_slice()
        && !only.is_course()
        && only.slot.is_none()
        && (!matches!(attribute, Attribute::Other(_)) || only.attribute == UNUSED)
    {
        return Functions::default();
    }
    let mut functions: Vec<Function> = Vec::new();
    for part in &course.parts {
        let range = course.values.range((part.from, part.to), resolution);
        let set = NamedRange { name: part.name.clone(), range, physical: part.physical, slot: part.slot };
        if let Some(last) = functions.last_mut()
            && last.attribute == part.attribute
            && last.wheel == part.wheel
            && !last.sets.is_empty()
            && last.sets.len() < MAX_SETS
            && !part.is_course()
        {
            last.range = Range::new(last.range.from, range.to);
            last.sets.push(set);
            continue;
        }
        if functions.len() >= MAX_FUNCTIONS {
            break;
        }
        let sets = if part.is_course() || part.name.is_empty() { Vec::new() } else { vec![set] };
        functions.push(Function {
            name: if part.name.is_empty() { course.label.clone() } else { part.name.clone() },
            attribute: part.attribute.clone(),
            range,
            default: range.from,
            physical: part.physical.filter(|_| part.is_course()),
            unit: part.unit,
            wheel: part.wheel,
            depends_on: None,
            sets,
        });
    }
    let alone: HashSet<String> = functions.iter().filter(|f| f.sets.len() < 2).map(|f| f.name.clone()).collect();
    for function in &mut functions {
        match function.sets.as_slice() {
            // Alone, its name says it all; a wheel's slot is only said by
            // a named range.
            [only] if only.slot.is_none() => function.sets = Vec::new(),
            [_] | [] => {}
            // « Strobe », the channel, is not « Strobe », one of its parts.
            [first, second, ..] if alone.contains(&course.label) => function.name = short(&format!("{} / {}", first.name, second.name)),
            _ => function.name.clone_from(&course.label),
        }
    }
    Functions::new(functions)
}

/// Where a channel rests when the sheet does not say: in the middle for a
/// movement, where the light gets through for a shutter, else at 0.
#[must_use]
pub fn resting(attribute: &Attribute, functions: &Functions) -> Home {
    match attribute {
        Attribute::Pan | Attribute::Tilt => Home::HALF,
        Attribute::Shutter => {
            let open = |name: &str| {
                let name = name.to_lowercase();
                name.contains("open") || name.contains("ouvert")
            };
            let ranges = functions.all().iter().flat_map(|f| f.sets.iter().filter(|s| open(&s.name)).map(|s| s.range).chain((f.sets.is_empty() && open(&f.name)).then_some(f.range)));
            ranges.min_by_key(|r| r.from).map_or(Home::ZERO, |r| Home::exact(r.from))
        }
        // An iris shut at rest would be a fixture that never lights.
        Attribute::Iris => {
            let ends = functions.all().iter().filter(|f| f.attribute == "Iris").filter_map(|f| f.physical.map(|p| if p.to >= p.from { (p.to, f.range.to) } else { (p.from, f.range.from) }));
            ends.max_by(|a, b| a.0.total_cmp(&b.0)).map_or(Home::ZERO, |(_, raw)| Home::exact(raw))
        }
        _ => Home::ZERO,
    }
}

/// Cyan, magenta and yellow together, without red, are filters in front of
/// a white lamp, not lamps: the sheets do not tell them apart.
fn subtractive(channels: &mut [Channel]) {
    const FLAGS: [(&str, &str); 3] = [("ColorAdd_C", "ColorSub_C"), ("ColorAdd_M", "ColorSub_M"), ("ColorAdd_Y", "ColorSub_Y")];
    let is = |c: &Channel, name: &str| matches!(&c.attribute, Attribute::Other(n) if n == name);
    let filters = FLAGS.iter().all(|(lamp, _)| channels.iter().any(|c| is(c, lamp))) && !channels.iter().any(|c| c.attribute == Attribute::Red);
    if !filters {
        return;
    }
    for channel in channels {
        if let Some((lamp, filter)) = FLAGS.iter().find(|(lamp, _)| is(channel, lamp)) {
            rename(channel, lamp, filter);
        }
    }
}

/// Two channels of one cell that softlight has no control for, under the
/// same name, would move together: the next ones get a number of their
/// own (« Effects1 », « Effects2 »).
fn tell_apart(channels: &mut [Channel]) {
    let mut seen: HashSet<(u16, String)> = HashSet::new();
    for channel in channels {
        let Attribute::Other(name) = channel.attribute.clone() else { continue };
        if name == UNUSED {
            continue;
        }
        let mut wanted = name.clone();
        for number in 2.. {
            if seen.insert((channel.cell, wanted.clone())) {
                break;
            }
            wanted = numbered(&name, number);
        }
        if wanted != name {
            rename(channel, &name, &wanted);
        }
    }
}

/// « Effects1Rate » numbered 2: « Effects2Rate »; « Generic »: « Generic2 ».
fn numbered(name: &str, number: usize) -> String {
    match name.split_once('1') {
        Some((before, after)) => format!("{before}{number}{after}"),
        None => format!("{name}{number}"),
    }
}

/// Gives a channel another GDTF name, and its functions that had it too.
fn rename(channel: &mut Channel, from: &str, to: &str) {
    channel.attribute = Attribute::Other(to.to_owned());
    if channel.functions.all().iter().any(|f| f.attribute == from) {
        let functions = channel.functions.all().iter().cloned().map(|f| if f.attribute == from { Function { attribute: to.to_owned(), ..f } } else { f }).collect();
        channel.functions = Functions::new(functions);
    }
}

/// A name brought to what a screen and a show file can hold.
#[must_use]
pub fn short(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NAME).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn main(key: &str, attribute: &str) -> Slot {
        Slot::Main { key: key.to_owned(), cell: 0, course: course(vec![Part::named(attribute, "", (0, 255))]) }
    }

    fn finer(key: &str, byte: usize) -> Slot {
        Slot::Finer { key: key.to_owned(), byte }
    }

    fn course(parts: Vec<Part>) -> Course {
        Course { label: "Canal".to_owned(), parts, values: Values(1), home: None }
    }

    #[test]
    fn every_slot_is_kept_and_fine_bytes_join_their_channel() {
        let made = channels(&[main("P", "Pan"), main("T", "Tilt"), finer("P", 1), finer("T", 1), Slot::Unused, main("D", "Dimmer"), finer("D", 1), finer("D", 2), finer("absent", 1)]);
        let slots: Vec<Vec<u16>> = made.iter().map(|c| c.slots().collect()).collect();
        assert_eq!(slots, [vec![0, 2], vec![1, 3], vec![4], vec![5, 6], vec![7], vec![8]]);
        assert_eq!((made[0].home, made[3].resolution), (Home::HALF, Resolution::Fine));
        assert!(made[4..].iter().filter(|c| c.offset != 5).all(|c| c.attribute == Attribute::Other(UNUSED.to_owned())));
    }

    #[test]
    fn parts_doing_the_same_thing_are_one_function_with_named_ranges() {
        let strobe = Part { physical: Span::new(1.0, 20.0), unit: Unit::Frequency, ..Part::named("Shutter1Strobe", "Strobe", (16, 200)) };
        let made = channel(&course(vec![Part::named("Shutter1", "Fermé", (0, 7)), Part::named("Shutter1", "Ouvert", (8, 15)), strobe, Part::named("Shutter1", "Ouvert", (201, 255))]), 0, Resolution::Coarse, 0);
        let functions = made.functions.all();
        assert_eq!(functions.iter().map(|f| (f.name.as_str(), f.sets.len(), f.range.from / 257, f.range.to / 257)).collect::<Vec<_>>(), [("Canal", 2, 0, 15), ("Strobe", 0, 16, 200), ("Ouvert", 0, 201, 255)]);
        assert_eq!(made.home, Home::exact(8 * 257), "rests open");
    }

    #[test]
    fn values_are_read_on_the_scale_they_are_written_on() {
        assert_eq!(Values(1).range((16, 31), Resolution::Coarse), Range::new(16 * 257, 31 * 257));
        assert_eq!(Values(1).range((16, 255), Resolution::Fine), Range::new(16 * 256, u16::MAX));
        assert_eq!(Values(2).range((256, 65535), Resolution::Coarse), Range::new(257, u16::MAX));
        assert_eq!(Values(2).range((300, 70000), Resolution::Fine), Range::new(300, u16::MAX));
        assert_eq!((Values(1).home(128), Values(2).home(33000), Values(3).home(u32::MAX)), (Home::exact(128 * 257), Home::exact(33000), Home::FULL));
    }

    #[test]
    fn filters_and_channels_of_the_same_name_are_told_apart() {
        let names = |slots: &[&str]| channels(&slots.iter().map(|s| main(s, s)).collect::<Vec<_>>()).iter().map(|c| sl_gdtf::attributes::name(&c.attribute).to_owned()).collect::<Vec<_>>();
        assert_eq!(names(&["ColorAdd_C", "ColorAdd_M", "ColorAdd_Y"]), ["ColorSub_C", "ColorSub_M", "ColorSub_Y"]);
        assert_eq!(names(&["ColorAdd_R", "ColorAdd_C", "ColorAdd_M", "ColorAdd_Y"])[1], "ColorAdd_C");
        assert_eq!(names(&["Effects1Rate", "Effects1Rate", "Generic", "Generic"]), ["Effects1Rate", "Effects2Rate", "Generic", "Generic2"]);
    }
}
