//! Tests of the courses of a type's channels (`courses.rs`), on the
//! user's Varytec Hero Spot 90 file and the BeskydBeam sample. The two
//! loaders are shared with the other tests of the inspector and the DMX.

use super::*;
use sl_show::FixtureType;
use std::path::Path;

/// The hand-written file of the user's Varytec Hero Spot 90 (in the
/// repository), modes « 16 canaux » then « 6 canaux ».
pub fn hero_spot() -> FixtureType {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gdtf-a-tester/Varytec@Hero Spot 90@softlight.gdtf");
    sl_gdtf::read_file(&path).unwrap().fixture_type
}

/// The BlenderDMX BeskydBeam sample (gobo pictures), when the samples are
/// there (they are not in the repository).
pub fn beskyd_beam() -> Option<FixtureType> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/gdtf-import/samples/blenderdmx/BlenderDMX@BeskydBeam@version10.gdtf");
    sl_gdtf::read_file(&path).ok().map(|d| d.fixture_type)
}

/// Another GDTF model, always there (written here): pan « Pan 1 » over
/// 360°, tilt « Tilt 1 » over 180°, focus without unit, gobos with other
/// names, a shutter. Its functions are named unlike the Hero Spot's.
pub fn other_head() -> FixtureType {
    let channel = |offset: u8, attribute: &str, functions: &str| format!(r#"<DMXChannel DMXBreak="1" Offset="{offset}"><LogicalChannel Attribute="{attribute}">{functions}</LogicalChannel></DMXChannel>"#);
    let xml = [
        channel(1, "Pan", r#"<ChannelFunction Name="Pan 1" Attribute="Pan" DMXFrom="0/1" PhysicalFrom="-180" PhysicalTo="180"/>"#),
        channel(2, "Tilt", r#"<ChannelFunction Name="Tilt 1" Attribute="Tilt" DMXFrom="0/1" PhysicalFrom="-90" PhysicalTo="90"/>"#),
        channel(3, "Dimmer", r#"<ChannelFunction Name="Dimmer" DMXFrom="0/1"/>"#),
        channel(4, "Focus1", r#"<ChannelFunction Name="Netteté" Attribute="Focus1" DMXFrom="0/1"/>"#),
        channel(5, "Gobo1", r#"<ChannelFunction Name="Gobos" Attribute="Gobo1" DMXFrom="0/1"><ChannelSet DMXFrom="0/1" Name="Open"/><ChannelSet DMXFrom="100/1" Name="Étoile"/></ChannelFunction>"#),
        channel(6, "Shutter1", r#"<ChannelFunction Name="Closed" DMXFrom="0/1"/><ChannelFunction Name="Open" DMXFrom="128/1"/>"#),
    ]
    .concat();
    let xml = format!(r#"<GDTF><FixtureType Name="Autre lyre" Manufacturer="Test"><DMXModes><DMXMode Name="Standard"><DMXChannels>{xml}</DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#);
    sl_gdtf::description::parse(&xml).unwrap().fixture_type
}

/// The courses of a type's first mode, for everything it is offered.
fn courses_of(fixture_type: &FixtureType) -> Courses {
    let mode = &fixture_type.modes[0];
    Courses::of(mode, &fixture_type.wheels, crate::patch_bridge::offered(mode))
}

#[test]
fn the_hero_spot_s_shutter_opens_closes_and_strobes_in_hertz() {
    let courses = courses_of(&hero_spot());
    let course = courses.get(Attribute::Strobe).unwrap();
    let shutter = course.shutter.clone().unwrap();
    let open = shutter.open_value().unwrap();
    assert_eq!(course.dmx(open), 253, "the middle of 251-255");
    assert_eq!(courses.shutter_open.map(unit), Some(open));
    assert_eq!(course.dmx(shutter.closed_value().unwrap()), 2);
    assert_eq!(shutter.strobe_span(course), Some((0.0, 20.0)));
    let ten = shutter.strobe_value(course, 10.0).unwrap();
    assert!((126..=129).contains(&course.dmx(ten)), "{}", course.dmx(ten));
    assert!(matches!(shutter.state(course, ten), ShutterState::Strobe(Some(hz)) if (hz - 10.0).abs() < 0.1));
    assert_eq!(shutter.state(course, open), ShutterState::Open);
    assert_eq!(shutter.state(course, 0.0), ShutterState::Closed);
    let fast = shutter.strobe_value(course, 99.0).unwrap();
    assert_eq!(course.dmx(fast), 250, "brought to what it can do");
}

#[test]
fn the_hero_spot_s_gobo_rotation_stops_and_turns_both_ways() {
    let courses = courses_of(&hero_spot());
    let course = courses.get(Attribute::Gobo1Rotation).unwrap();
    let rotation = course.rotation.unwrap();
    assert_eq!(course.dmx(unit(rotation.stop.unwrap())), 4, "the first stop, 0-9");
    let right_fast = rotation.value(Way::Right, 1.0).unwrap();
    let right_slow = rotation.value(Way::Right, 0.0).unwrap();
    assert_eq!((course.dmx(right_fast), course.dmx(right_slow)), (10, 129), "clockwise, decreasing speed");
    let left_fast = rotation.value(Way::Left, 1.0).unwrap();
    assert_eq!(course.dmx(left_fast), 255, "counter-clockwise, increasing speed");
    let (way, speed) = rotation.state(rotation.value(Way::Left, 0.5).unwrap());
    assert_eq!(way, Way::Left);
    assert!((speed - 0.5).abs() < 0.02);
    assert_eq!(rotation.state(0.0).0, Way::Stop);
}

#[test]
fn the_hero_spot_has_a_reset_command_and_wheel_colours() {
    let courses = courses_of(&hero_spot());
    let [reset] = courses.controls.as_slice() else { panic!("{:?}", courses.controls) };
    let commands: Vec<(String, f32)> = reset.commands.iter().map(|(n, v)| (n.clone(), unit(*v))).collect();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].0, "Reset");
    assert_eq!(reset.course.dmx(commands[0].1), 252);
    let colour = courses.get(Attribute::ColorWheel).unwrap();
    let wheel = colour.wheel(&colour.functions.all()[0]).unwrap();
    assert_eq!(wheel.slots.len(), 8);
    assert!(Rotation::of(colour).is_none() && colour.rotation.is_none(), "a wheel of colours is not a rotation");
}

#[test]
fn a_plain_channel_has_no_course_and_a_built_in_type_none_at_all() {
    let courses = courses_of(&hero_spot());
    assert!(courses.get(Attribute::Dimmer).is_none(), "the intensity stays a slider");
    let built_in = &sl_show::builtin::types()[sl_show::builtin::MOVING_HEAD];
    let plain = courses_of(built_in);
    assert_eq!(plain, Courses::default());
    assert_eq!(plain.shutter_open, None, "its shutter rests open by itself");
}

#[test]
fn the_beskyd_beam_s_gobo_position_is_not_read_as_a_rotation() {
    let Some(beam) = beskyd_beam() else { return };
    let courses = courses_of(&beam);
    let position = courses.get(Attribute::Gobo1Rotation).unwrap();
    assert!(position.rotation.is_none(), "its first function is an angle");
    assert!(position.functions.all().iter().all(|f| f.depends_on.is_some()));
    let shutter = courses.get(Attribute::Strobe).unwrap().shutter.clone().unwrap();
    assert!(shutter.open.is_some() && shutter.closed.is_some() && shutter.strobe.is_some());
}

#[test]
fn values_and_raw_values_go_back_and_forth() {
    assert_eq!(raw(1.0), u16::MAX);
    assert_eq!(raw(f32::NAN), 0);
    assert_eq!(raw(unit(12_345)), 12_345);
}
