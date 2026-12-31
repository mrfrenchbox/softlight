use std::sync::Arc;

use sl_show::fixture_type::{Home, mode, pixel_mode};
use sl_show::functions::{Functions, Image, Range, Slot};

use super::*;
use crate::motion::Axis;
use crate::{Description, read_bytes};

fn again(fixture_type: &FixtureType) -> Description {
    read_bytes(&write(fixture_type, &About::default()).unwrap()).unwrap()
}

fn one_mode(mode: Mode) -> FixtureType {
    FixtureType { manufacturer: "Essai".to_owned(), name: "Type".to_owned(), modes: vec![mode], wheels: Vec::new() }
}

/// A channel without what its functions say.
fn bare(channel: &Channel) -> Channel {
    Channel { functions: Functions::default(), ..channel.clone() }
}

#[test]
fn every_built_in_type_comes_back_with_the_same_channels() {
    for made in sl_show::builtin::types() {
        let read = again(&made);
        assert!(read.warnings.iter().all(|w| w.contains("répètent un attribut")), "{} : {:?}", made.name, read.warnings);
        let back = read.fixture_type;
        assert_eq!((&back.manufacturer, &back.name), (&made.manufacturer, &made.name));
        assert_eq!(back.modes.len(), made.modes.len(), "{}", made.name);
        for (back, made) in back.modes.iter().zip(&made.modes) {
            assert_eq!(back.name, made.name);
            let (back, made): (Vec<_>, Vec<_>) = (back.channels.iter().map(bare).collect(), made.channels.iter().map(bare).collect());
            assert_eq!(back, made);
        }
    }
}

#[test]
fn a_real_moving_head_comes_back_whole() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gdtf-a-tester/Varytec@Hero Spot 90@softlight.gdtf");
    let made = crate::read_file(&path).unwrap();
    let back = again(&made.fixture_type);
    assert_eq!(back.warnings, Vec::<String>::new());
    // GDTF wants each function of a channel to have a name of its own.
    let text = |t: &FixtureType| format!("{t:?}").replace("Arrêt (2)", "Arrêt");
    assert_eq!(text(&back.fixture_type), text(&made.fixture_type), "names, ranges, units, wheels and colours");
    assert_eq!((back.motion.pan.degrees, back.motion.tilt.degrees), (made.motion.pan.degrees, made.motion.tilt.degrees));
}

/// Makers' files, on a computer that has them (they are not in the
/// repository): written then read, they say the same thing.
#[test]
fn makers_files_come_back_the_same() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/gdtf-import/samples");
    let files = ["blenderdmx", "capture-demo"].into_iter().filter_map(|d| std::fs::read_dir(root.join(d)).ok()).flatten().filter_map(Result::ok).map(|e| e.path());
    for path in files.filter(|p| p.extension().is_some_and(|e| e == "gdtf")) {
        let made = crate::read_file(&path).unwrap().fixture_type;
        let once = again(&made).fixture_type;
        for (back, made) in once.modes.iter().zip(&made.modes) {
            let (back, made): (Vec<_>, Vec<_>) = (back.channels.iter().map(bare).collect(), made.channels.iter().map(bare).collect());
            assert_eq!(back, made, "{}", path.display());
        }
        assert_eq!(again(&once).fixture_type, once, "{}: written twice, nothing more is lost", path.display());
    }
}

#[test]
fn cells_that_are_not_alike_keep_their_own_channels() {
    let (red, white) = ((Attribute::Red, Resolution::Coarse, Home::ZERO), (Attribute::White, Resolution::Fine, Home::FULL));
    let mut made = pixel_mode("Mixte", &[(Attribute::Dimmer, Resolution::Coarse, Home::ZERO)], std::slice::from_ref(&red), 3);
    let last = made.footprint();
    made.channels.push(Channel::plain(white.0, last, white.1, white.2, 4));
    let back = again(&one_mode(made.clone())).fixture_type;
    assert_eq!(back.modes[0].channels.iter().map(bare).collect::<Vec<_>>(), made.channels);
}

#[test]
fn a_fine_channel_apart_from_its_coarse_one_is_written_where_it_sits() {
    let split = |attribute, offset, fine, cell| Channel::plain(attribute, offset, Resolution::Split(fine), Home::HALF, cell);
    // Two heads: pan, tilt, then their fine bytes, each.
    let head = |cell: u16| [split(Attribute::Pan, 4 * cell - 4, 4 * cell - 2, cell), split(Attribute::Tilt, 4 * cell - 3, 4 * cell - 1, cell)];
    let made = Mode { name: "M".to_owned(), channels: head(1).into_iter().chain(head(2)).collect() };
    let xml = description(&one_mode(made.clone()), &About::default());
    assert!(xml.contains("Offset=\"1,3\"") && xml.contains("Offset=\"2,4\""), "{xml}");
    let back = again(&one_mode(made.clone())).fixture_type;
    assert_eq!(back.modes[0].channels.iter().map(bare).collect::<Vec<_>>(), made.channels);
}

#[test]
fn channels_doing_the_same_thing_and_unused_places_are_kept() {
    let other = |name: &str| Attribute::Other(name.to_owned());
    let mut made = mode("M", &[(Attribute::Dimmer, Resolution::Coarse, Home::ZERO), (other(NO_FEATURE), Resolution::Coarse, Home::ZERO), (other(NO_FEATURE), Resolution::Coarse, Home::HALF), (Attribute::Dimmer, Resolution::Coarse, Home::FULL)]);
    made.channels[3].offset = 9;
    let xml = description(&one_mode(made.clone()), &About::default());
    assert!(xml.contains("Geometry=\"Beam1x2\"") && xml.contains("<Geometry Name=\"Beam1x2\""), "each channel has a name of its own");
    let back = again(&one_mode(made.clone())).fixture_type;
    assert_eq!(back.modes[0].channels.iter().map(bare).collect::<Vec<_>>(), made.channels);
}

fn function(name: &str, attribute: &str, (from, to): (u16, u16)) -> Function {
    Function { name: name.to_owned(), attribute: attribute.to_owned(), range: Range::new(from * 257, to * 257), default: from * 257, physical: None, unit: Unit::None, wheel: None, depends_on: None, sets: Vec::new() }
}

#[test]
fn a_hole_between_two_functions_or_two_names_stays_a_hole() {
    let name = |name: &str, from: u16, to: u16| NamedRange { name: name.to_owned(), range: Range::new(from * 257, to * 257), physical: None, slot: None };
    let strobe = Function { sets: vec![name("Lent", 100, 109), name("Vite", 200, 209)], ..function("Strobe", "Shutter1Strobe", (100, 219)) };
    let mut made = mode("M", &[(Attribute::Shutter, Resolution::Coarse, Home::exact(230 * 257))]);
    made.channels[0].functions = Functions::new(vec![strobe.clone(), function("Ouvert", "Shutter1", (230, 255))]);
    let back = again(&one_mode(made)).fixture_type.modes.remove(0).channels.remove(0);
    assert_eq!((&back.attribute, back.home), (&Attribute::Shutter, Home::exact(230 * 257)));
    let read = back.functions.all().iter().find(|f| f.name == "Strobe").unwrap();
    assert_eq!((read.range, &read.sets), (strobe.range, &strobe.sets));
    let doing_nothing: Vec<Range> = back.functions.all().iter().filter(|f| f.attribute == NO_FEATURE).map(|f| f.range).collect();
    assert_eq!(doing_nothing, [Range::new(0, 99 * 257), Range::new(220 * 257, 229 * 257)]);
}

#[test]
fn a_function_names_the_channel_it_depends_on_as_this_file_does() {
    let mut made = mode("M", &[(Attribute::Gobo1, Resolution::Coarse, Home::ZERO), (Attribute::Gobo1Rotation, Resolution::Coarse, Home::ZERO)]);
    let depending = |master: &str| Functions::new(vec![Function { depends_on: Some(master.to_owned()), ..function("Index", "Gobo1Pos", (0, 255)) }]);
    made.channels[1].functions = depending("Head_Gobo1");
    let back = again(&one_mode(made.clone())).fixture_type;
    assert_eq!(back.modes[0].channels[1].functions.all()[0].depends_on.as_deref(), Some("Beam1_Gobo1"));
    made.channels[1].functions = depending("Head_Iris");
    assert_eq!(again(&one_mode(made)).fixture_type.modes[0].channels[1].functions.all()[0].depends_on, None, "a channel the mode does not have");
}

#[test]
fn any_name_can_be_written() {
    let mut made = one_mode(mode("1 <canal> & \"plus\"", &[(Attribute::Other("Ventilo é 🌀".to_owned()), Resolution::Coarse, Home::ZERO)]));
    made.manufacturer = "Fée & Cie\u{1}".to_owned();
    made.modes.push(made.modes[0].clone());
    let back = again(&made).fixture_type;
    assert_eq!(back.manufacturer, "Fée & Cie");
    assert_eq!(back.modes[0].name, made.modes[0].name);
    assert_eq!(back.modes[1].name, format!("{} (2)", made.modes[0].name), "two modes never share a name");
    assert_eq!(back.modes[0].channels[0].attribute, made.modes[0].channels[0].attribute);
}

#[test]
fn wheels_keep_their_colours_and_pictures() {
    let slot = |name: &str, color, image: Option<&[u8]>| Slot { name: name.to_owned(), color, image: image.map(|i| Image(Arc::from(i))) };
    let mut made = one_mode(mode("M", &[(Attribute::ColorWheel, Resolution::Coarse, Home::ZERO)]));
    made.wheels = vec![Wheel { name: "Roue".to_owned(), slots: vec![slot("Rouge", Some([255, 0, 0]), None), slot("Rose", Some([255, 105, 180]), None), slot("Étoile", None, Some(b"\x89PNG"))] }];
    assert_eq!(again(&made).fixture_type.wheels, made.wheels);
}

#[test]
fn a_laser_is_read_back_as_one() {
    let made = one_mode(mode("M", &[(Attribute::Dimmer, Resolution::Coarse, Home::ZERO)]));
    assert!(read_bytes(&write(&made, &About { laser: true, ..About::default() }).unwrap()).unwrap().laser);
    assert!(!again(&made).laser);
}

#[test]
fn how_far_and_how_fast_it_turns_is_kept() {
    let turn = |attribute: &str, degrees: f32| Function { name: attribute.to_owned(), attribute: attribute.to_owned(), range: Range::new(0, u16::MAX), default: 0x8000, physical: Span::new(-degrees / 2.0, degrees / 2.0), unit: Unit::Angle, wheel: None, depends_on: None, sets: Vec::new() };
    let mut made = one_mode(mode("M", &[(Attribute::Pan, Resolution::Fine, Home::HALF), (Attribute::Tilt, Resolution::Fine, Home::HALF)]));
    for (channel, function) in made.modes[0].channels.iter_mut().zip([turn("Pan", 540.0), turn("Tilt", 270.0)]) {
        channel.functions = Functions::new(vec![function]);
    }
    let motion = Motion { pan: Axis { degrees: Some(540.0), speed: Some(180.0) }, tilt: Axis { degrees: Some(270.0), speed: None }, speed_fast_end: None };
    let read = read_bytes(&write(&made, &About { motion, ..About::default() }).unwrap()).unwrap();
    assert_eq!(read.motion, motion);
}

#[test]
fn a_type_that_could_not_be_read_back_is_refused() {
    let mut made = one_mode(mode("M", &[(Attribute::Dimmer, Resolution::Coarse, Home::ZERO)]));
    let same = made.modes[0].channels[0].clone();
    made.modes[0].channels.push(same);
    assert!(matches!(write(&made, &About::default()), Err(GdtfError::NoModes(why)) if why[0].contains("deux canaux")));
    made.modes.clear();
    assert!(write(&made, &About::default()).is_err());
}

#[test]
fn a_type_keeps_its_number() {
    let number = stable_id("Varytec", "Hero Spot 90");
    assert_eq!(number, stable_id("Varytec", "Hero Spot 90"));
    assert_ne!(number, stable_id("Varytec", "Hero Spot 91"));
    assert_eq!(number.split('-').map(str::len).collect::<Vec<_>>(), [8, 4, 4, 4, 12]);
}
