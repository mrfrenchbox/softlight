use sl_show::fixture_type::{Home, Resolution};
use sl_show::functions::Unit;
use sl_show::{Attribute as A, Mode};

use super::*;

/// A made-up moving head: presets and groups mixed, as real sheets do.
const HEAD: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE FixtureDefinition>
<FixtureDefinition xmlns="http://www.qlcplus.org/FixtureDefinition">
 <Creator><Name>Essai</Name></Creator>
 <Manufacturer>Essai</Manufacturer><Model>Lyre 60</Model><Type>Moving Head</Type>
 <Channel Name="Pan" Default="127" Preset="PositionPan"/>
 <Channel Name="Pan fine" Preset="PositionPanFine"/>
 <Channel Name="Tilt"><Group Byte="0">Tilt</Group><Capability Min="0" Max="255">Tilt</Capability></Channel>
 <Channel Name="Tilt fine"><Group Byte="1">Tilt</Group><Capability Min="0" Max="255">Tilt fine</Capability></Channel>
 <Channel Name="Dimmer" Preset="IntensityMasterDimmer"/>
 <Channel Name="Strobe"><Group Byte="0">Shutter</Group>
  <Capability Min="0" Max="9" Preset="ShutterClose">Blackout</Capability>
  <Capability Min="10" Max="19" Preset="ShutterOpen">Open</Capability>
  <Capability Min="20" Max="255" Preset="StrobeFreqRange" Res1="1" Res2="25">Strobe</Capability></Channel>
 <Channel Name="Colour wheel"><Group Byte="0">Colour</Group>
  <Capability Min="0" Max="9" Preset="ColorMacro" Res1="#ffffff">White</Capability>
  <Capability Min="10" Max="19" Preset="ColorMacro" Res1="#ff0000">Red<Alias Mode="Court" Channel="Tilt" With="Dimmer"/></Capability>
  <Capability Min="20" Max="29" Preset="ColorDoubleMacro" Res1="#ff0000" Res2="#0000ff">Red + Blue</Capability>
  <Capability Min="30" Max="255" Preset="RotationClockwiseSlowToFast">Rainbow</Capability></Channel>
 <Channel Name="Gobos fixes"><Group Byte="0">Gobo</Group>
  <Capability Min="0" Max="127" Preset="GoboMacro" Res1="Others/open.svg">Open</Capability>
  <Capability Min="128" Max="255" Preset="GoboMacro" Res1="Others/gobo00001.svg">Star</Capability></Channel>
 <Channel Name="Rotating gobos"><Group Byte="0">Gobo</Group>
  <Capability Min="0" Max="127" Res="Others/open.svg">Open</Capability>
  <Capability Min="128" Max="255" Res="Others/gobo00002.svg">Dots</Capability></Channel>
 <Channel Name="Special"><Group Byte="0">Maintenance</Group>
  <Capability Min="0" Max="199">No function</Capability>
  <Capability Min="200" Max="255" Preset="ResetAll">Reset</Capability></Channel>
 <Mode Name="Long">
  <Channel Number="0">Pan</Channel><Channel Number="1">Tilt</Channel><Channel Number="2">Pan fine</Channel><Channel Number="3">Tilt fine</Channel>
  <Channel Number="4">Dimmer</Channel><Channel Number="5">Strobe</Channel><Channel Number="6">Colour wheel</Channel>
  <Channel Number="7">Gobos fixes</Channel><Channel Number="8">Rotating gobos</Channel><Channel Number="10">Special</Channel>
 </Mode>
 <Mode Name="Court"><Channel Number="0">Tilt fine</Channel><Channel Number="1">Dimmer</Channel></Mode>
</FixtureDefinition>"##;

fn names(mode: &Mode, attribute: &A) -> Vec<String> {
    mode.channel(attribute).unwrap().functions.all().iter().flat_map(|f| if f.sets.is_empty() { vec![f.name.clone()] } else { f.sets.iter().map(|s| s.name.clone()).collect() }).collect()
}

#[test]
fn a_moving_head_is_read_by_its_presets_and_its_groups() {
    let sheet = parse(HEAD).unwrap();
    let ty = &sheet.fixture_type;
    assert_eq!((ty.manufacturer.as_str(), ty.name.as_str(), ty.modes.len()), ("Essai", "Lyre 60", 2));
    let long = &ty.modes[0];
    assert_eq!(long.footprint(), 11, "the hole at 10 is kept");
    let place = |a: &A| long.channel(a).map(|c| (c.offset, c.resolution)).unwrap();
    assert_eq!((place(&A::Pan), place(&A::Tilt)), ((0, Resolution::Split(2)), (1, Resolution::Split(3))));
    assert_eq!(long.channel(&A::Pan).unwrap().home, Home::exact(127 * 257));
    let shutter = long.channel(&A::Shutter).unwrap();
    assert_eq!((names(long, &A::Shutter), shutter.home), (["Fermé (Blackout)", "Open", "Strobe"].map(str::to_owned).to_vec(), Home::exact(10 * 257)));
    let strobe = shutter.functions.all().last().unwrap();
    assert_eq!((strobe.unit, strobe.physical.map(|p| p.to)), (Unit::Frequency, Some(25.0)));
    assert_eq!(names(long, &A::ColorWheel), ["White", "Red", "Red + Blue", "Rainbow"]);
    assert_eq!(ty.wheels[0].slots.iter().take(3).map(|s| s.color).collect::<Vec<_>>(), [Some([255; 3]), Some([255, 0, 0]), None]);
    assert_eq!((names(long, &A::Gobo1), names(long, &A::Gobo2)), (vec!["Open".to_owned(), "Dots".to_owned()], vec!["Open".to_owned(), "Star".to_owned()]), "the wheel of rotating gobos is the first");
    assert_eq!(names(long, &A::Control), ["No function", "Reset"]);
    assert!(sheet.warnings.iter().any(|w| w.contains("Court") && w.contains("1 canal")), "a fine byte alone: {:?}", sheet.warnings);
    assert!(sheet.warnings.iter().any(|w| w.contains("rôle")), "{:?}", sheet.warnings);
}

/// Two heads of three colours behind one dimmer.
const HEADS: &str = r##"<FixtureDefinition><Manufacturer>Essai</Manufacturer><Model>Duo</Model><Type>LED Bar (Pixels)</Type>
 <Channel Name="Master" Preset="IntensityDimmer"/>
 <Channel Name="R1" Preset="IntensityRed"/><Channel Name="R2"><Group Byte="0">Intensity</Group><Colour>Red</Colour></Channel>
 <Channel Name="C" Preset="IntensityCyan"/><Channel Name="M" Preset="IntensityMagenta"/><Channel Name="Y" Preset="IntensityYellow"/>
 <Mode Name="Têtes"><Channel Number="0">Master</Channel><Channel Number="1">R1</Channel><Channel Number="2">R2</Channel>
  <Head><Channel>0</Channel><Channel>1</Channel></Head><Head><Channel>0</Channel><Channel>2</Channel></Head></Mode>
 <Mode Name="CMY"><Channel Number="0">C</Channel><Channel Number="1">M</Channel><Channel Number="2">Y</Channel></Mode>
</FixtureDefinition>"##;

#[test]
fn heads_are_pixels_and_filters_are_not_lamps() {
    let ty = parse(HEADS).unwrap().fixture_type;
    let of = |mode: &Mode| mode.channels.iter().map(|c| (c.cell, sl_gdtf::attributes::name(&c.attribute).to_owned())).collect::<Vec<_>>();
    assert_eq!(of(&ty.modes[0]), [(0, "Dimmer".to_owned()), (1, "ColorAdd_R".to_owned()), (2, "ColorAdd_R".to_owned())], "the dimmer of both heads is the whole fixture's");
    assert_eq!(of(&ty.modes[1]), ["ColorSub_C", "ColorSub_M", "ColorSub_Y"].map(|n| (0, n.to_owned())));
}

#[test]
fn channels_marked_fine_by_mistake_are_channels_of_their_own() {
    let text = r##"<FixtureDefinition><Manufacturer>Essai</Manufacturer><Model>Spot</Model><Type>Moving Head</Type>
     <Channel Name="Strobe"><Group Byte="1">Shutter</Group><Capability Min="0" Max="9">Open</Capability><Capability Min="10" Max="255">Strobe</Capability></Channel>
     <Channel Name="Colours"><Group Byte="0">Colour</Group><Capability Min="0" Max="99" Preset="ColorMacro" Res1="#fff">White</Capability><Capability Min="100" Max="255" Preset="ColorMacro" Res1="#f00">Red</Capability></Channel>
     <Channel Name="Gobo 1 Rotation"><Group Byte="0">Gobo</Group><Capability Min="0" Max="255">Index</Capability></Channel>
     <Channel Name="Gobo 2 Rotation"><Group Byte="0">Gobo</Group><Capability Min="0" Max="255">Index</Capability></Channel>
     <Channel Name="Gobo 2 Fine Rotation" Preset="GoboIndexFine"/>
     <Mode Name="M"><Channel Number="0">Strobe</Channel><Channel Number="1">Colours</Channel><Channel Number="2">Gobo 1 Rotation</Channel><Channel Number="3">Gobo 2 Rotation</Channel><Channel Number="4">Gobo 2 Fine Rotation</Channel></Mode>
    </FixtureDefinition>"##;
    let sheet = parse(text).unwrap();
    let mode = &sheet.fixture_type.modes[0];
    assert_eq!(names(mode, &A::Shutter), ["Open", "Strobe"]);
    assert_eq!(names(mode, &A::ColorWheel), ["White", "Red"], "without lamps to mix, colours are a wheel's");
    let second = mode.channel(&A::Other("Gobo2Pos".to_owned())).unwrap();
    assert_eq!((second.offset, second.resolution), (3, Resolution::Fine));
    assert!(sheet.warnings.is_empty(), "{:?}", sheet.warnings);
}

#[test]
fn what_is_not_a_definition_is_refused() {
    for text in ["", "<html/>", "<FixtureDefinition/>", "{}"] {
        assert!(matches!(parse(text), Err(LibraryError::Unreadable(_))), "{text}");
    }
}

/// Every definition of a copy of QLC+'s library, when one is given (see
/// `open_fixture_library/tests.rs`).
#[test]
#[ignore = "needs a copy of the library, which is not in the repository"]
fn every_definition_of_the_library() {
    crate::trial::every_sheet("qxf");
}

#[test]
fn a_sheet_that_unfolds_is_refused_and_the_usual_document_type_is_not() {
    let sheet = |head: &str| format!("<?xml version=\"1.0\"?>{head}<FixtureDefinition><Manufacturer>M</Manufacturer><Model>P</Model><Type>Dimmer</Type><Channel Name=\"Dimmer\" Preset=\"IntensityDimmer\"/><Mode Name=\"1\"><Channel Number=\"0\">Dimmer</Channel></Mode></FixtureDefinition>");
    assert!(parse(&sheet("<!DOCTYPE FixtureDefinition>")).is_ok());
    let why = parse(&sheet("<!DOCTYPE FixtureDefinition [<!ENTITY a \"aaaa\">]>")).unwrap_err();
    assert!(why.to_string().contains("entités"), "{why}");
}
