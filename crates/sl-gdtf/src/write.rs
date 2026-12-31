//! Writes a fixture type as a GDTF file: what the fixture editor saves and
//! what a pack holds. The format is the makers' own, so a type made here
//! opens in the other consoles too, and `read_bytes` gives it back.
//!
//! What a type does not say is not made up, with one exception: the shape
//! (`geometry_tree.rs`), which every GDTF file must have.
//!
//! Lost on the way, because softlight does not know it:
//! shortcut: a function that depends on another channel keeps that
//! channel's name but not the values it depends on (`ModeFrom`, `ModeTo`):
//! softlight never read them. A maker's own file stays the better source.
//!
//! Called by the application and by `sl-library`, on the caller's thread.
//! Everything is made in memory.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use sl_show::fixture_type::{Channel, Mode, Resolution};
use sl_show::functions::{Function, NamedRange, Span, Unit, Wheel};
use sl_show::{Attribute, FixtureType};

use crate::GdtfError;
use crate::attributes;
use crate::motion::Motion;

/// The shapes a mode's channels act on.
mod geometry_tree;

use geometry_tree::Tree;

/// What a file says beyond the type itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct About {
    /// A few words on the fixture or on where the file comes from.
    pub description: String,
    /// It is a laser: read back with `Description::laser`.
    pub laser: bool,
    /// How fast it turns, when known; how far is in its channels' courses.
    pub motion: Motion,
}

/// The GDTF file of `fixture_type`. Refused when a mode could not be read
/// back (`Mode::check`), or when there is none.
pub fn write(fixture_type: &FixtureType, about: &About) -> Result<Vec<u8>, GdtfError> {
    let broken: Vec<String> = fixture_type.modes.iter().filter_map(|m| Some(format!("mode « {} » : {}", m.name, m.check().err()?))).collect();
    if fixture_type.modes.is_empty() || !broken.is_empty() {
        return Err(GdtfError::NoModes(broken));
    }
    let failed = |e: &dyn std::fmt::Display| GdtfError::Archive(e.to_string());
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    archive.start_file("description.xml", options).map_err(|e| failed(&e))?;
    archive.write_all(description(fixture_type, about).as_bytes()).map_err(|e| failed(&e))?;
    for (w, wheel) in fixture_type.wheels.iter().enumerate() {
        for (s, slot) in wheel.slots.iter().enumerate() {
            let Some(image) = &slot.image else { continue };
            archive.start_file(format!("wheels/{}.png", picture(w, s)), options).map_err(|e| failed(&e))?;
            archive.write_all(&image.0).map_err(|e| failed(&e))?;
        }
    }
    Ok(archive.finish().map_err(|e| failed(&e))?.into_inner())
}

/// The file name of a slot's picture, without its extension.
fn picture(wheel: usize, slot: usize) -> String {
    format!("roue{}_{}", wheel + 1, slot + 1)
}

/// The text of `description.xml`.
fn description(fixture_type: &FixtureType, about: &About) -> String {
    let FixtureType { manufacturer, name, modes, wheels } = fixture_type;
    let wheel_names = unique(wheels.iter().map(|w| w.name.as_str()));
    let trees: Vec<Tree> = modes.iter().enumerate().map(|(i, m)| Tree::of(i + 1, m, about.laser)).collect();
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<GDTF DataVersion=\"1.2\">\n");
    let _ = writeln!(
        xml,
        "<FixtureType Name=\"{0}\" ShortName=\"{0}\" LongName=\"{0}\" Manufacturer=\"{1}\" Description=\"{2}\" FixtureTypeID=\"{3}\" Thumbnail=\"\" RefFT=\"\">",
        escaped(name),
        escaped(manufacturer),
        escaped(&about.description),
        stable_id(manufacturer, name)
    );
    definitions(&mut xml, modes);
    wheels_text(&mut xml, wheels, &wheel_names);
    xml.push_str("<PhysicalDescriptions/>\n");
    geometry_tree::write(&mut xml, &trees);
    xml.push_str("<DMXModes>\n");
    for ((mode, tree), mode_name) in modes.iter().zip(&trees).zip(mode_names(fixture_type)) {
        mode_text(&mut xml, mode, tree, &mode_name, (&wheel_names, about.motion));
    }
    xml.push_str("</DMXModes>\n<Revisions/>\n<FTPresets/>\n<Protocols/>\n</FixtureType>\n</GDTF>\n");
    xml
}

/// A type's number, always the same for the same maker and name: a type
/// saved again stays the same fixture for the other consoles. Also the
/// numbers of an MVR plan (`mvr.rs`), from other pairs of names.
pub(crate) fn stable_id(manufacturer: &str, name: &str) -> String {
    // FNV-1a on 64 bits, twice with different starts: no secret here, only
    // a number that does not depend on the computer.
    let hash = |start: u64| manufacturer.bytes().chain([0]).chain(name.bytes()).fold(start, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    let bits = (u128::from(hash(0xcbf2_9ce4_8422_2325)) << 64) | u128::from(hash(0x8422_2325_cbf2_9ce4));
    let hex = format!("{bits:032X}");
    let part = |from: usize, to: usize| hex.get(from..to).unwrap_or_default().to_owned();
    // Marked as a version 5 GUID (a name turned into a number).
    format!("{}-{}-5{}-A{}-{}", part(0, 8), part(8, 12), part(13, 16), part(17, 20), part(20, 32))
}

/// Text in an XML attribute; characters XML cannot hold are left out.
pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

/// The names the file of `fixture_type` gives to its modes, in order: as
/// they are, with a number for one already given.
#[must_use]
pub fn mode_names(fixture_type: &FixtureType) -> Vec<String> {
    unique(fixture_type.modes.iter().map(|m| m.name.as_str()))
}

/// Each name, a number added to one already given: links go by name.
fn unique<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut given: Vec<String> = Vec::new();
    for name in names {
        let mut free = name.to_owned();
        let mut n = 2u32;
        while given.contains(&free) {
            free = format!("{name} ({n})");
            n += 1;
        }
        given.push(free);
    }
    given
}

/// The attribute a channel is written under: what its own functions say
/// when softlight reads it as the same thing (`ColorAdd_WW` stays a warm
/// white), else its usual name.
fn attribute_name(channel: &Channel) -> &str {
    let said = channel.functions.all().iter().map(|f| f.attribute.as_str()).find(|a| attributes::attribute(a) == channel.attribute);
    said.unwrap_or_else(|| attributes::name(&channel.attribute))
}

/// The attributes the modes use, with their feature and unit.
fn definitions(xml: &mut String, modes: &[Mode]) {
    let mut units: BTreeMap<&str, Unit> = BTreeMap::from([(NO_FEATURE, Unit::None)]);
    for channel in modes.iter().flat_map(|m| &m.channels) {
        units.entry(attribute_name(channel)).or_insert(Unit::None);
        for function in channel.functions.all() {
            let unit = units.entry(&function.attribute).or_insert(Unit::None);
            if *unit == Unit::None {
                *unit = function.unit;
            }
        }
    }
    xml.push_str("<AttributeDefinitions>\n<ActivationGroups><ActivationGroup Name=\"PanTilt\"/></ActivationGroups>\n<FeatureGroups>\n");
    for (group, features) in [("Dimmer", "Dimmer"), ("Position", "PanTilt"), ("Gobo", "Gobo"), ("Color", "Color RGB"), ("Beam", "Beam"), ("Focus", "Focus"), ("Control", "Control"), ("Shapers", "Shapers")] {
        let features: String = features.split(' ').map(|f| format!("<Feature Name=\"{f}\"/>")).collect();
        let _ = writeln!(xml, "<FeatureGroup Name=\"{group}\" Pretty=\"{group}\">{features}</FeatureGroup>");
    }
    xml.push_str("</FeatureGroups>\n<Attributes>\n");
    for (attribute, unit) in units {
        let feature = attributes::feature(attribute);
        let together = if feature == "Position.PanTilt" { " ActivationGroup=\"PanTilt\"" } else { "" };
        let _ = writeln!(xml, "<Attribute Name=\"{0}\" Pretty=\"{0}\"{together} Feature=\"{feature}\" PhysicalUnit=\"{1}\"/>", escaped(attribute), unit_name(unit));
    }
    xml.push_str("</Attributes>\n</AttributeDefinitions>\n");
}

/// The GDTF attribute of what does nothing.
const NO_FEATURE: &str = "NoFeature";

/// The GDTF name of a unit.
const fn unit_name(unit: Unit) -> &'static str {
    match unit {
        Unit::None => "None",
        Unit::Percent => "Percent",
        Unit::Angle => "Angle",
        Unit::Frequency => "Frequency",
        Unit::AngularSpeed => "AngularSpeed",
        Unit::Time => "Time",
        Unit::Temperature => "Temperature",
    }
}

fn wheels_text(xml: &mut String, wheels: &[Wheel], names: &[String]) {
    xml.push_str("<Wheels>\n");
    for ((w, wheel), name) in wheels.iter().enumerate().zip(names) {
        let _ = writeln!(xml, "<Wheel Name=\"{}\">", escaped(name));
        for (s, slot) in wheel.slots.iter().enumerate() {
            let color = slot.color.and_then(crate::wheels::srgb_to_xyy).map_or_else(String::new, |c| format!(" Color=\"{c}\""));
            let media = if slot.image.is_some() { format!(" MediaFileName=\"{}\"", picture(w, s)) } else { String::new() };
            let _ = writeln!(xml, "<Slot Name=\"{}\"{color}{media}/>", escaped(&slot.name));
        }
        xml.push_str("</Wheel>\n");
    }
    xml.push_str("</Wheels>\n");
}

/// One mode: the whole fixture's channels, then those of each kind of cell
/// once, which the mode's geometry places again.
fn mode_text(xml: &mut String, mode: &Mode, tree: &Tree, name: &str, (wheels, motion): (&[String], Motion)) {
    let _ = writeln!(xml, "<DMXMode Name=\"{}\" Description=\"\" Geometry=\"{}\">\n<DMXChannels>", escaped(name), tree.root());
    let placed = tree.channels(mode);
    // Channels others may depend on, by attribute, on their shape.
    let on: HashMap<&str, &str> = placed.iter().map(|p| (attribute_name(p.channel), p.geometry.as_str())).collect();
    for place in &placed {
        let on_break = if place.in_cell { "Overwrite" } else { "1" };
        let offsets = place.slots.iter().map(|slot| (slot + 1).to_string()).collect::<Vec<_>>().join(",");
        let attribute = escaped(attribute_name(place.channel));
        let functions = functions_of(place.channel);
        let initial = functions.iter().position(|f| f.default == place.channel.home.raw()).unwrap_or(0);
        let names = unique(functions.iter().map(|f| f.name.as_str()));
        let initial = names.get(initial).map(|n| escaped(n)).unwrap_or_default();
        let _ = writeln!(
            xml,
            "<DMXChannel DMXBreak=\"{on_break}\" Offset=\"{offsets}\" InitialFunction=\"{geometry}_{attribute}.{attribute}.{initial}\" Highlight=\"None\" Geometry=\"{geometry}\">\n<LogicalChannel Attribute=\"{attribute}\" Snap=\"No\" Master=\"{master}\" MibFade=\"0\" DMXChangeTimeLimit=\"0\">",
            geometry = place.geometry,
            master = if place.channel.attribute == Attribute::Dimmer { "Grand" } else { "None" },
        );
        for (function, name) in functions.iter().zip(&names) {
            function_text(xml, function, (name, full_course_seconds(function, motion)), place.channel.resolution, wheels, &on);
        }
        xml.push_str("</LogicalChannel>\n</DMXChannel>\n");
    }
    xml.push_str("</DMXChannels>\n<Relations/>\n<FTMacros/>\n</DMXMode>\n");
}

/// A channel's functions as they are written: at least one, one of them
/// resting where the channel rests, and none missing on the way (a hole in
/// the course would be taken by the function before it).
fn functions_of(channel: &Channel) -> Vec<Function> {
    let home = channel.home.raw();
    let plain = |name: &str, from: u16| Function { name: name.to_owned(), attribute: name.to_owned(), range: sl_show::functions::Range::new(from, u16::MAX), default: from, physical: None, unit: Unit::None, wheel: None, depends_on: None, sets: Vec::new() };
    let known = channel.functions.all();
    if known.is_empty() {
        return vec![Function { default: home, ..plain(attribute_name(channel), 0) }];
    }
    let step = channel.resolution.step();
    let mut functions: Vec<Function> = Vec::with_capacity(known.len());
    let mut next_free = Some(0u16);
    for function in known {
        if let Some(hole) = next_free.filter(|n| *n < function.range.from) {
            functions.push(plain(NO_FEATURE, hole));
        }
        next_free = after(function.range.to, step).map(|n| n.max(next_free.unwrap_or(0)));
        functions.push(function.clone());
    }
    if let Some(hole) = next_free {
        functions.push(plain(NO_FEATURE, hole));
    }
    if !functions.iter().any(|f| f.default == home) {
        let resting = functions.iter().position(|f| f.range.contains(home)).unwrap_or(0);
        if let Some(function) = functions.get_mut(resting) {
            function.default = home;
        }
    }
    functions
}

/// The value one step after `raw`, if the course goes that far.
fn after(raw: u16, step: u16) -> Option<u16> {
    raw.checked_add(step)
}

/// How long pan or tilt takes over the whole of this function
/// (`RealFade`); 0 when that is not known, as for every other function.
fn full_course_seconds(function: &Function, motion: Motion) -> f32 {
    let axis = match function.attribute.as_str() {
        "Pan" => motion.pan,
        "Tilt" => motion.tilt,
        _ => return 0.0,
    };
    match (function.physical, axis.speed) {
        (Some(course), Some(speed)) if speed > 0.0 => (course.to - course.from).abs() / speed,
        _ => 0.0,
    }
}

fn function_text(xml: &mut String, function: &Function, (name, seconds): (&str, f32), resolution: Resolution, wheels: &[String], on: &HashMap<&str, &str>) {
    let wheel = function.wheel.and_then(|w| wheels.get(usize::from(w))).map_or_else(String::new, |w| format!(" Wheel=\"{}\"", escaped(w)));
    let master = function.depends_on.as_deref().and_then(|m| master(m, on)).map_or_else(String::new, |m| format!(" ModeMaster=\"{}\"", escaped(&m)));
    let _ = writeln!(
        xml,
        "<ChannelFunction Name=\"{}\" Attribute=\"{}\" OriginalAttribute=\"\" DMXFrom=\"{}\" Default=\"{}\"{}{wheel}{master} RealFade=\"{seconds}\">",
        escaped(name),
        escaped(&function.attribute),
        dmx(function.range.from, resolution),
        dmx(function.default, resolution),
        physical(function.physical)
    );
    let mut sets: Vec<&NamedRange> = function.sets.iter().collect();
    sets.sort_by_key(|s| s.range.from);
    for (i, set) in sets.iter().enumerate() {
        let slot = set.slot.map_or_else(String::new, |s| format!(" WheelSlotIndex=\"{}\"", u32::from(s) + 1));
        let _ = writeln!(xml, "<ChannelSet Name=\"{}\" DMXFrom=\"{}\"{}{slot}/>", escaped(&set.name), dmx(set.range.from, resolution), physical(set.physical));
        // A range without a name where nothing is named.
        let next = sets.get(i + 1).map(|n| n.range.from);
        if let Some(end) = after(set.range.to, resolution.step()).filter(|end| next.map_or(*end <= function.range.to, |n| *end < n)) {
            let _ = writeln!(xml, "<ChannelSet Name=\"\" DMXFrom=\"{}\"/>", dmx(end, resolution));
        }
    }
    xml.push_str("</ChannelFunction>\n");
}

/// The channel a function depends on, as this file names it: `known` is
/// the name it had (« Head_Gobo1 »), of which the shape has changed.
fn master(known: &str, on: &HashMap<&str, &str>) -> Option<String> {
    let known = known.split('.').next().unwrap_or(known);
    let (attribute, geometry) = on.iter().filter(|(a, _)| known.strip_suffix(**a).is_some_and(|shape| shape.ends_with('_'))).max_by_key(|(a, _)| a.len())?;
    Some(format!("{geometry}_{attribute}"))
}

/// A value of the 16-bit scale: « 128/1 » on 8 bits, « 32768/2 » when it
/// falls between two steps or on 16 bits.
fn dmx(raw: u16, resolution: Resolution) -> String {
    match resolution {
        Resolution::Coarse if raw.is_multiple_of(257) => format!("{}/1", raw / 257),
        _ => format!("{raw}/2"),
    }
}

fn physical(span: Option<Span>) -> String {
    span.map_or_else(String::new, |s| format!(" PhysicalFrom=\"{}\" PhysicalTo=\"{}\"", s.from, s.to))
}

#[cfg(test)]
mod tests;
