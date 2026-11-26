//! A DMX channel's functions and named ranges (GDTF `ChannelFunction` and
//! `ChannelSet`): what each part of the channel's course does, its
//! physical unit and course, the wheel it turns, and the names of its
//! ranges (« Gobo 3 », « Open », « Reset »).
//!
//! A function runs from its `DMXFrom` to the next function's, less one
//! DMX step; a named range from its own `DMXFrom` to the next range's, or
//! to its function's end. Ranges without a name only bound their
//! neighbours. Functions that depend on another channel (`ModeMaster`) may
//! share a range: each keeps it, with the name of the channel it depends
//! on. Bounded: a file with absurd counts is read up to the bounds, with a
//! warning.
//!
//! Called by `description.rs` for every DMX channel of every mode read, on
//! the caller's thread.

use std::collections::HashMap;

use roxmltree::Node;
use sl_show::fixture_type::Resolution;
use sl_show::functions::{Function, Functions, NamedRange, Range, Span, Unit, Wheel};

use crate::description::parse_dmx_value;

/// Functions read per channel at most.
const MAX_FUNCTIONS: usize = 64;
/// Named ranges read per function at most.
const MAX_SETS: usize = 256;
/// One DMX step of an 8-bit channel on the 16-bit scale (255 × 257 = 65535).
const COARSE_STEP: u16 = 257;

/// What reading functions needs beyond one channel: the physical unit of
/// each attribute the file defines, and the wheels by name.
#[derive(Debug, Default)]
pub struct Context<'a> {
    /// `AttributeDefinitions`: attribute name → its unit.
    units: HashMap<&'a str, Unit>,
    /// Wheel name → its place in the type's wheels and its slot count (the
    /// first wheel of a name, when two share it).
    wheels: HashMap<String, (u16, usize)>,
}

impl<'a> Context<'a> {
    /// Reads the attribute definitions of a `FixtureType` element, and
    /// names the wheels already read.
    pub fn read(fixture: Node<'a, '_>, wheels: &[Wheel]) -> Self {
        let units = fixture
            .descendants()
            .filter(|n| n.has_tag_name("Attribute") && n.parent().is_some_and(|p| p.has_tag_name("Attributes")))
            .filter_map(|n| Some((n.attribute("Name")?, Unit::from_gdtf(n.attribute("PhysicalUnit").unwrap_or("None")))))
            .collect();
        let mut by_name = HashMap::new();
        for (w, i) in wheels.iter().zip(0u16..) {
            by_name.entry(w.name.clone()).or_insert((i, w.slots.len()));
        }
        Self { units, wheels: by_name }
    }

    /// The unit of an attribute: as the file defines it, else as its name
    /// says (a file may forget to define one).
    fn unit(&self, attribute: &str) -> Unit {
        match self.units.get(attribute) {
            Some(unit) if *unit != Unit::None => *unit,
            _ => guessed_unit(attribute),
        }
    }
}

/// The unit an attribute's name implies, for files that do not define it.
fn guessed_unit(attribute: &str) -> Unit {
    if attribute.contains("Strobe") || attribute.contains("Pulse") {
        Unit::Frequency
    } else if attribute.ends_with("Rotate") || attribute.ends_with("Spin") || attribute.ends_with("WheelSpin") {
        Unit::AngularSpeed
    } else if matches!(attribute, "Pan" | "Tilt" | "Zoom") || attribute.ends_with("Pos") {
        Unit::Angle
    } else if matches!(attribute, "CTO" | "CTC" | "CTB") {
        Unit::Temperature
    } else {
        Unit::None
    }
}

/// One function as the file writes it, before its end is known.
struct Read {
    /// The function, its range ending at its start for now.
    function: Function,
    /// Its named ranges' starts, names (maybe empty), physical courses
    /// and slots, in file order.
    sets: Vec<(u16, String, Option<Span>, Option<u16>)>,
}

/// The functions of one `DMXChannel`, in DMX order; empty when it has
/// none. `resolution` gives the size of one DMX step.
pub fn read(channel: Node<'_, '_>, resolution: Resolution, context: &Context<'_>, mode: &str, warnings: &mut Vec<String>) -> Functions {
    let step = match resolution {
        Resolution::Coarse => COARSE_STEP,
        Resolution::Fine => 1,
    };
    let mut read: Vec<Read> = Vec::new();
    let mut dropped = 0usize;
    for logical in channel.children().filter(|n| n.has_tag_name("LogicalChannel")) {
        let logical_attribute = logical.attribute("Attribute").unwrap_or("NoFeature");
        for node in logical.children().filter(|n| n.has_tag_name("ChannelFunction")) {
            if read.len() >= MAX_FUNCTIONS {
                dropped += 1;
                continue;
            }
            read.push(one_function(node, logical_attribute, context));
        }
    }
    if dropped > 0 {
        warnings.push(format!("mode « {mode} » : {dropped} fonction(s) de canal au-delà de {MAX_FUNCTIONS} ignorée(s)"));
    }
    Functions::new(with_ends(read, step))
}

/// One `ChannelFunction`, its range ending at its start until `with_ends`.
fn one_function(node: Node<'_, '_>, logical_attribute: &str, context: &Context<'_>) -> Read {
    let attribute = node.attribute("Attribute").filter(|a| !a.is_empty()).unwrap_or(logical_attribute).to_owned();
    let from = node.attribute("DMXFrom").and_then(parse_dmx_value).map_or(0, sl_show::fixture_type::Home::raw);
    let default = node.attribute("Default").and_then(parse_dmx_value).map_or(from, sl_show::fixture_type::Home::raw);
    let name = node.attribute("Name").filter(|n| !n.trim().is_empty()).map_or_else(|| attribute.clone(), |n| n.trim().to_owned());
    let wheel = node.attribute("Wheel").and_then(|w| context.wheels.get(w).copied());
    let sets = node
        .children()
        .filter(|n| n.has_tag_name("ChannelSet"))
        .take(MAX_SETS)
        .map(|set| {
            let from = set.attribute("DMXFrom").and_then(parse_dmx_value).map_or(from, sl_show::fixture_type::Home::raw);
            // A slot only of the function's own wheel, and one it has.
            let slot = set.attribute("WheelSlotIndex").and_then(|s| s.trim().parse::<u16>().ok()).and_then(|s| s.checked_sub(1)).filter(|s| wheel.is_some_and(|(_, slots)| usize::from(*s) < slots));
            (from, set.attribute("Name").unwrap_or("").trim().to_owned(), physical(set), slot)
        })
        .collect();
    let function = Function {
        name,
        unit: context.unit(&attribute),
        range: Range::new(from, from),
        default,
        physical: physical(node),
        wheel: wheel.map(|(index, _)| index),
        depends_on: node.attribute("ModeMaster").filter(|m| !m.is_empty()).map(str::to_owned),
        sets: Vec::new(),
        attribute,
    };
    Read { function, sets }
}

/// `PhysicalFrom` and `PhysicalTo` of a node, when both are numbers.
fn physical(node: Node<'_, '_>) -> Option<Span> {
    let number = |name: &str| node.attribute(name).and_then(|v| v.trim().parse::<f32>().ok());
    Span::new(number("PhysicalFrom")?, number("PhysicalTo")?)
}

/// Each function's end: one step before the next start above its own
/// (functions sharing a start share their range), else the channel's end;
/// then its named ranges' ends, the same way within it.
fn with_ends(mut read: Vec<Read>, step: u16) -> Vec<Function> {
    read.sort_by_key(|r| r.function.range.from);
    let starts: Vec<u16> = read.iter().map(|r| r.function.range.from).collect();
    read.into_iter()
        .map(|Read { mut function, sets }| {
            let from = function.range.from;
            let to = end_before(&starts, from, u16::MAX, step);
            function.range = Range::new(from, to);
            function.sets = named_ranges(sets, function.range, step);
            function
        })
        .collect()
}

/// One step before the first of `starts` above `from`, else `last`.
fn end_before(starts: &[u16], from: u16, last: u16, step: u16) -> u16 {
    starts.iter().copied().filter(|s| *s > from).min().map_or(last, |next| next.saturating_sub(step).max(from))
}

/// The named ranges of a function: each from its start to one step before
/// the next, within the function; those without a name are dropped once
/// they have bounded their neighbours.
fn named_ranges(mut sets: Vec<(u16, String, Option<Span>, Option<u16>)>, within: Range, step: u16) -> Vec<NamedRange> {
    for set in &mut sets {
        set.0 = set.0.clamp(within.from, within.to);
    }
    sets.sort_by_key(|s| s.0);
    let starts: Vec<u16> = sets.iter().map(|s| s.0).collect();
    sets.into_iter()
        .filter(|(_, name, ..)| !name.is_empty())
        .map(|(from, name, physical, slot)| NamedRange { name, range: Range::new(from, end_before(&starts, from, within.to, step)), physical, slot })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn functions_of(channel: &str, resolution: Resolution) -> (Functions, Vec<String>) {
        let xml = format!(
            r#"<FixtureType><AttributeDefinitions><Attributes><Attribute Name="Shutter1Strobe" PhysicalUnit="Frequency"/></Attributes></AttributeDefinitions>{channel}</FixtureType>"#
        );
        let document = roxmltree::Document::parse(&xml).unwrap();
        let fixture = document.root_element();
        let slot = |name: &str| sl_show::functions::Slot { name: name.to_owned(), color: None, image: None };
        // Two wheels of the same name: functions find the first, of 3 slots.
        let wheels = [Wheel { name: "Couleurs".to_owned(), slots: vec![slot("Blanc"), slot("Rouge"), slot("Orange")] }, Wheel { name: "Couleurs".to_owned(), slots: Vec::new() }];
        let context = Context::read(fixture, &wheels);
        let node = fixture.children().find(|n| n.has_tag_name("DMXChannel")).unwrap();
        let mut warnings = Vec::new();
        (read(node, resolution, &context, "M", &mut warnings), warnings)
    }

    const SHUTTER: &str = r#"<DMXChannel><LogicalChannel Attribute="Shutter1">
        <ChannelFunction Name="Fermé" Attribute="Shutter1" DMXFrom="0/1"/>
        <ChannelFunction Name="Strobe" Attribute="Shutter1Strobe" DMXFrom="5/1" PhysicalFrom="0" PhysicalTo="20"/>
        <ChannelFunction Name="Ouvert" Attribute="Shutter1" DMXFrom="251/1" Default="255/1"/>
    </LogicalChannel></DMXChannel>"#;

    #[test]
    fn each_function_runs_to_the_next_one() {
        let (functions, warnings) = functions_of(SHUTTER, Resolution::Coarse);
        assert!(warnings.is_empty());
        let ranges: Vec<(&str, u16, u16)> = functions.all().iter().map(|f| (f.name.as_str(), f.range.from / 257, f.range.to / 257)).collect();
        assert_eq!(ranges, [("Fermé", 0, 4), ("Strobe", 5, 250), ("Ouvert", 251, 255)]);
        let strobe = &functions.all()[1];
        assert_eq!(strobe.unit, Unit::Frequency, "from the attribute definitions");
        assert_eq!(strobe.physical, Span::new(0.0, 20.0));
        assert_eq!(functions.all()[2].default, u16::MAX);
    }

    #[test]
    fn named_ranges_run_to_the_next_one_and_unnamed_ones_only_bound_them() {
        let wheel = r#"<DMXChannel><LogicalChannel Attribute="Color1">
            <ChannelFunction Name="Couleur" Attribute="Color1" DMXFrom="0/1" Wheel="Couleurs">
              <ChannelSet DMXFrom="0/1" Name="Blanc" WheelSlotIndex="1"/>
              <ChannelSet DMXFrom="14/1" Name="Rouge" WheelSlotIndex="2"/>
              <ChannelSet DMXFrom="23/1" Name=""/>
              <ChannelSet DMXFrom="32/1" Name="Orange" WheelSlotIndex="3"/>
              <ChannelSet DMXFrom="40/1" Name="Hors roue" WheelSlotIndex="9"/>
            </ChannelFunction>
            <ChannelFunction Name="Arc-en-ciel" Attribute="Color1WheelSpin" DMXFrom="140/1"/>
        </LogicalChannel></DMXChannel>"#;
        let (functions, _) = functions_of(wheel, Resolution::Coarse);
        let colours = &functions.all()[0];
        assert_eq!(colours.wheel, Some(0));
        let sets: Vec<(&str, u16, u16, Option<u16>)> = colours.sets.iter().map(|s| (s.name.as_str(), s.range.from / 257, s.range.to / 257, s.slot)).collect();
        assert_eq!(sets, [("Blanc", 0, 13, Some(0)), ("Rouge", 14, 22, Some(1)), ("Orange", 32, 39, Some(2)), ("Hors roue", 40, 139, None)], "a slot the wheel lacks is dropped");
        assert_eq!(functions.all()[1].unit, Unit::AngularSpeed, "guessed from its name");
    }

    #[test]
    fn functions_of_another_channel_s_mode_share_their_range() {
        let pos = r#"<DMXChannel><LogicalChannel Attribute="Gobo1Pos">
            <ChannelFunction Name="Index" Attribute="Gobo1Pos" DMXFrom="0/1" ModeMaster="Beam_Gobo1" PhysicalFrom="-180" PhysicalTo="180"/>
            <ChannelFunction Name="Rotation" Attribute="Gobo1PosRotate" DMXFrom="0/1" ModeMaster="Beam_Gobo1"/>
        </LogicalChannel></DMXChannel>"#;
        let (functions, _) = functions_of(pos, Resolution::Coarse);
        assert!(functions.all().iter().all(|f| f.range == Range::new(0, u16::MAX)));
        assert_eq!(functions.all()[0].depends_on.as_deref(), Some("Beam_Gobo1"));
    }

    #[test]
    fn a_fine_channel_steps_by_one() {
        let pan = r#"<DMXChannel><LogicalChannel Attribute="Pan">
            <ChannelFunction Name="Pan" DMXFrom="0/2"><ChannelSet DMXFrom="0/2" Name=""/><ChannelSet DMXFrom="32768/2" Name="Home"/><ChannelSet DMXFrom="32769/2" Name=""/></ChannelFunction>
        </LogicalChannel></DMXChannel>"#;
        let (functions, _) = functions_of(pan, Resolution::Fine);
        let home = &functions.all()[0].sets[0];
        assert_eq!((home.name.as_str(), home.range), ("Home", Range::new(32768, 32768)));
        assert_eq!(functions.all()[0].attribute, "Pan", "the logical channel's attribute");
    }

    #[test]
    fn too_many_functions_are_cut_with_a_warning() {
        let many: String = (0..100).map(|i| format!(r#"<ChannelFunction Name="F{i}" DMXFrom="{i}/1"/>"#)).collect();
        let (functions, warnings) = functions_of(&format!(r#"<DMXChannel><LogicalChannel Attribute="Gobo1">{many}</LogicalChannel></DMXChannel>"#), Resolution::Coarse);
        assert_eq!(functions.all().len(), MAX_FUNCTIONS);
        assert_eq!(warnings.len(), 1);
    }
}
