//! How far and how fast a moving head turns, as far as its GDTF file says:
//! the pan and tilt travel in degrees (`PhysicalFrom` / `PhysicalTo` of the
//! `Pan` and `Tilt` channel functions), the time a full travel takes
//! (`RealFade`, GDTF 1.1 and later, when above 0), and a movement speed
//! channel given in degrees per second (`PositionMSpeed` or `PanTiltSpeed`
//! whose attribute's `PhysicalUnit` is `AngularSpeed`). Most files give the
//! travel and leave the rest at 0: softlight then takes prudent defaults
//! (`apps/softlight/src/motion/limits.rs`).
//!
//! Every number is checked against bounds no real fixture passes, so a file
//! with odd values gives "unknown", never an absurd speed.
//!
//! Called by `description::parse` once per file, on the caller's thread.

use roxmltree::Node;

/// Smallest travel taken as real, in degrees.
const MIN_DEGREES: f32 = 1.0;
/// Largest travel taken as real (an endless pan is twenty turns at most).
const MAX_DEGREES: f32 = 7200.0;
/// Speeds outside this range (degrees per second) are taken as unknown.
const SPEED_RANGE: std::ops::RangeInclusive<f32> = 1.0..=3600.0;
/// Longest full travel taken as real, in seconds.
const MAX_FADE_SECONDS: f32 = 600.0;

/// One axis (pan or tilt), as far as the file says.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Axis {
    /// The whole travel, in degrees (540 for a pan from -270 to 270).
    pub degrees: Option<f32>,
    /// The fastest the head turns on this axis, in degrees per second.
    pub speed: Option<f32>,
}

/// What a GDTF file says of a moving head's movement.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Motion {
    /// The horizontal turn.
    pub pan: Axis,
    /// The vertical turn.
    pub tilt: Axis,
    /// Which end of the movement speed channel is the fastest (0 or 1),
    /// when the file says it in degrees per second or in seconds.
    pub speed_fast_end: Option<f32>,
}

impl Motion {
    /// Whether the file gave anything at all.
    #[must_use]
    pub fn is_known(&self) -> bool {
        *self != Self::default()
    }
}

/// Reads the movement of the `FixtureType` node: the first channel
/// function of each kind with readable values wins.
#[must_use]
pub fn read(fixture: Node<'_, '_>) -> Motion {
    let mut motion = Motion::default();
    let mut channel_speed = None;
    let functions = fixture.descendants().filter(|n| n.has_tag_name("ChannelFunction"));
    for function in functions {
        match function_attribute(function) {
            Some("Pan") => fill_axis(&mut motion.pan, function),
            Some("Tilt") => fill_axis(&mut motion.tilt, function),
            Some(name @ ("PositionMSpeed" | "PanTiltSpeed")) => read_speed_channel(&mut motion, &mut channel_speed, fixture, name, function),
            _ => {}
        }
    }
    // An axis's own full-travel time wins over the speed channel's.
    for axis in [&mut motion.pan, &mut motion.tilt] {
        axis.speed = axis.speed.or(channel_speed);
    }
    motion
}

/// The GDTF attribute a channel function drives: its own, else its
/// logical channel's.
fn function_attribute<'a>(function: Node<'a, '_>) -> Option<&'a str> {
    function.attribute("Attribute").or_else(|| function.parent().filter(|p| p.has_tag_name("LogicalChannel"))?.attribute("Attribute"))
}

/// A number of the file, if it reads as a finite one.
fn number(node: Node<'_, '_>, name: &str) -> Option<f32> {
    node.attribute(name)?.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

/// The travel and full-travel time of a pan or tilt function, where the
/// axis does not have them yet.
fn fill_axis(axis: &mut Axis, function: Node<'_, '_>) {
    if axis.degrees.is_none() {
        let travel = number(function, "PhysicalFrom").zip(number(function, "PhysicalTo")).map(|(from, to)| (to - from).abs());
        axis.degrees = travel.filter(|d| (MIN_DEGREES..=MAX_DEGREES).contains(d));
    }
    if axis.speed.is_none() {
        let fade = number(function, "RealFade").filter(|s| *s > 0.0 && *s <= MAX_FADE_SECONDS);
        axis.speed = axis.degrees.zip(fade).map(|(degrees, seconds)| degrees / seconds).filter(|s| SPEED_RANGE.contains(s));
    }
}

/// A movement speed channel: in degrees per second, its fastest value goes
/// to `channel_speed` (for the axes that have no speed of their own); in
/// seconds, only which end is the fastest is kept.
fn read_speed_channel(motion: &mut Motion, channel_speed: &mut Option<f32>, fixture: Node<'_, '_>, name: &str, function: Node<'_, '_>) {
    let (Some(from), Some(to)) = (number(function, "PhysicalFrom"), number(function, "PhysicalTo")) else { return };
    if from == to {
        return;
    }
    match physical_unit(fixture, name) {
        Some("AngularSpeed") => {
            let fastest = from.abs().max(to.abs());
            if SPEED_RANGE.contains(&fastest) {
                *channel_speed = channel_speed.or(Some(fastest));
                motion.speed_fast_end = motion.speed_fast_end.or(Some(if to.abs() > from.abs() { 1.0 } else { 0.0 }));
            }
        }
        Some("Time") => motion.speed_fast_end = motion.speed_fast_end.or(Some(if to < from { 1.0 } else { 0.0 })),
        _ => {}
    }
}

/// The `PhysicalUnit` the file's attribute definitions give an attribute.
fn physical_unit<'a>(fixture: Node<'a, '_>, name: &str) -> Option<&'a str> {
    fixture.descendants().find(|n| n.has_tag_name("Attribute") && n.attribute("Name") == Some(name))?.attribute("PhysicalUnit")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixture type with the given attribute definitions and channel
    /// functions, read.
    fn motion_of(definitions: &str, functions: &str) -> Motion {
        let xml = format!(
            r#"<GDTF><FixtureType Name="X"><AttributeDefinitions><Attributes>{definitions}</Attributes></AttributeDefinitions>
            <DMXModes><DMXMode Name="M"><DMXChannels><DMXChannel DMXBreak="1" Offset="1">{functions}</DMXChannel></DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#
        );
        let document = roxmltree::Document::parse(&xml).unwrap();
        read(document.descendants().find(|n| n.has_tag_name("FixtureType")).unwrap())
    }

    #[test]
    fn the_travel_comes_from_the_physical_range() {
        let m = motion_of(
            "",
            r#"<LogicalChannel Attribute="Pan"><ChannelFunction Attribute="Pan" PhysicalFrom="-270" PhysicalTo="270" RealFade="0.000000"/></LogicalChannel>
               <LogicalChannel Attribute="Tilt"><ChannelFunction PhysicalFrom="135" PhysicalTo="-135"/></LogicalChannel>"#,
        );
        assert_eq!(m.pan, Axis { degrees: Some(540.0), speed: None }, "RealFade at 0 says nothing");
        assert_eq!(m.tilt.degrees, Some(270.0), "the logical channel names the attribute; the range may run backwards");
        assert!(m.is_known());
    }

    #[test]
    fn a_full_travel_time_gives_the_speed() {
        let m = motion_of("", r#"<LogicalChannel Attribute="Pan"><ChannelFunction Attribute="Pan" PhysicalFrom="0" PhysicalTo="540" RealFade="2"/></LogicalChannel>"#);
        assert_eq!(m.pan.speed, Some(270.0));
        assert_eq!(m.tilt, Axis::default());
    }

    #[test]
    fn a_speed_channel_in_degrees_per_second_sets_both_axes() {
        let m = motion_of(
            r#"<Attribute Name="PositionMSpeed" PhysicalUnit="AngularSpeed"/>"#,
            r#"<LogicalChannel Attribute="PositionMSpeed"><ChannelFunction Attribute="PositionMSpeed" PhysicalFrom="300" PhysicalTo="5"/></LogicalChannel>
               <LogicalChannel Attribute="Tilt"><ChannelFunction Attribute="Tilt" PhysicalFrom="0" PhysicalTo="200" RealFade="1"/></LogicalChannel>"#,
        );
        assert_eq!(m.pan.speed, Some(300.0));
        assert_eq!(m.tilt.speed, Some(200.0), "its own full-travel time wins");
        assert_eq!(m.speed_fast_end, Some(0.0), "300 °/s at DMX 0");
    }

    #[test]
    fn a_speed_channel_in_seconds_only_tells_its_fast_end() {
        let m = motion_of(
            r#"<Attribute Name="PositionMSpeed" PhysicalUnit="Time"/>"#,
            r#"<LogicalChannel Attribute="PositionMSpeed"><ChannelFunction Attribute="PositionMSpeed" PhysicalFrom="20" PhysicalTo="0.5"/></LogicalChannel>"#,
        );
        assert_eq!((m.pan.speed, m.speed_fast_end), (None, Some(1.0)), "0.5 s at the top");
    }

    #[test]
    fn odd_values_are_taken_as_unknown() {
        let m = motion_of(
            r#"<Attribute Name="PositionMSpeed" PhysicalUnit="AngularSpeed"/>"#,
            r#"<LogicalChannel Attribute="Pan"><ChannelFunction Attribute="Pan" PhysicalFrom="0" PhysicalTo="1e30" RealFade="NaN"/></LogicalChannel>
               <LogicalChannel Attribute="Tilt"><ChannelFunction Attribute="Tilt" PhysicalFrom="beaucoup" PhysicalTo="270" RealFade="-3"/></LogicalChannel>
               <LogicalChannel Attribute="PositionMSpeed"><ChannelFunction Attribute="PositionMSpeed" PhysicalFrom="0" PhysicalTo="99999"/></LogicalChannel>"#,
        );
        assert_eq!(m, Motion::default());
        assert!(!m.is_known());
    }

    #[test]
    fn the_hand_written_hero_spot_gives_its_travel() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gdtf-a-tester/Varytec@Hero_Spot_90@softlight/description.xml");
        let Ok(xml) = std::fs::read_to_string(path) else { return };
        let d = crate::description::parse(&xml).unwrap();
        assert_eq!(d.motion.pan.degrees, Some(540.0));
        assert_eq!(d.motion.tilt.degrees, Some(270.0));
        assert_eq!(d.motion.pan.speed, None, "the file gives no speed");
    }
}
