use sl_show::fixture_type::{Home, Resolution};
use sl_show::functions::Unit;
use sl_show::{Attribute as A, Mode};

use super::*;

/// A made-up moving head: fine channels away from their coarse ones, two
/// wheels, a shutter, a role that changes.
const HEAD: &str = r##"{
  "name": "Lyre  d'essai", "categories": ["Moving Head"], "manufacturerKey": "essai-lumiere",
  "wheels": {
    "Fixe": { "slots": [ { "type": "Open" }, { "type": "Gobo", "name": "Étoile" } ] },
    "Tournants": { "slots": [ { "type": "Open" }, { "type": "Gobo" }, { "type": "Gobo", "name": "Bulles" } ] },
    "Couleurs": { "slots": [ { "type": "Open" }, { "type": "Color", "name": "Rouge", "colors": ["#ff0000"] }, { "type": "Color", "colors": ["#ff0000", "#0000ff"] } ] }
  },
  "availableChannels": {
    "Pan": { "fineChannelAliases": ["Pan fine"], "capability": { "type": "Pan", "angleStart": "0deg", "angleEnd": "540deg" } },
    "Tilt": { "fineChannelAliases": ["Tilt fine"], "defaultValue": "25%", "capability": { "type": "Tilt", "angleStart": "0deg", "angleEnd": "270deg" } },
    "Shutter": { "capabilities": [
      { "dmxRange": [0, 7], "type": "ShutterStrobe", "shutterEffect": "Closed", "comment": "Blackout" },
      { "dmxRange": [8, 15], "type": "ShutterStrobe", "shutterEffect": "Open" },
      { "dmxRange": [16, 255], "type": "ShutterStrobe", "shutterEffect": "Strobe", "speedStart": "1Hz", "speedEnd": "20Hz" } ] },
    "Dimmer": { "fineChannelAliases": ["Dimmer fine"], "dmxValueResolution": "8bit", "capability": { "type": "Intensity" } },
    "Fixe": { "capabilities": [
      { "dmxRange": [0, 9], "type": "WheelSlot", "slotNumber": 1 },
      { "dmxRange": [10, 19], "type": "WheelSlot", "slotNumber": 2 },
      { "dmxRange": [20, 255], "type": "WheelRotation", "speedStart": "slow CW", "speedEnd": "fast CW" } ] },
    "Tournants": { "capabilities": [
      { "dmxRange": [0, 99], "type": "WheelSlot", "slotNumber": 1 },
      { "dmxRange": [100, 199], "type": "WheelSlot", "slotNumber": 2 },
      { "dmxRange": [200, 255], "type": "WheelSlot", "slotNumber": 2.5 } ] },
    "Rotation du gobo": { "capabilities": [
      { "dmxRange": [0, 127], "type": "WheelSlotRotation", "wheel": "Tournants", "angleStart": "0deg", "angleEnd": "360deg" },
      { "dmxRange": [128, 255], "type": "WheelSlotRotation", "wheel": "Tournants", "speedStart": "fast CCW", "speedEnd": "slow CCW" } ] },
    "Couleurs": { "capabilities": [
      { "dmxRange": [0, 99], "type": "WheelSlot", "slotNumber": 1 },
      { "dmxRange": [100, 199], "type": "WheelSlot", "slotNumber": 2 },
      { "dmxRange": [200, 255], "type": "WheelSlot", "slotNumber": 3 } ] },
    "Programme": { "defaultValue": 0, "capabilities": [
      { "dmxRange": [0, 127], "type": "NoFunction", "switchChannels": { "Vitesse ou micro": "Vitesse" } },
      { "dmxRange": [128, 255], "type": "Effect", "effectName": "Au son", "switchChannels": { "Vitesse ou micro": "Micro" } } ] },
    "Vitesse": { "capability": { "type": "EffectSpeed", "speedStart": "slow", "speedEnd": "fast" } },
    "Micro": { "capability": { "type": "SoundSensitivity", "soundSensitivityStart": "low", "soundSensitivityEnd": "high" } },
    "Reset": { "capabilities": [ { "dmxRange": [0, 249], "type": "NoFunction" }, { "dmxRange": [250, 255], "type": "Maintenance", "comment": "Reset", "hold": "3s" } ] }
  },
  "modes": [
    { "name": "Complet", "channels": ["Pan", "Tilt", "Pan fine", "Tilt fine", "Shutter", "Dimmer", "Dimmer fine", "Fixe", "Tournants", "Rotation du gobo", "Couleurs", "Programme", "Vitesse ou micro", null, "Reset"] },
    { "shortName": "4ch", "channels": ["Pan", "Tilt", "Dimmer", "Inconnu"] }
  ]
}"##;

fn head() -> Sheet {
    parse(HEAD, Some("dossier")).unwrap()
}

fn names(mode: &Mode, attribute: &A) -> Vec<String> {
    mode.channel(attribute).unwrap().functions.all().iter().flat_map(|f| if f.sets.is_empty() { vec![f.name.clone()] } else { f.sets.iter().map(|s| s.name.clone()).collect() }).collect()
}

#[test]
fn a_moving_head_keeps_every_channel_at_its_place() {
    let sheet = head();
    let ty = &sheet.fixture_type;
    assert_eq!((ty.manufacturer.as_str(), ty.name.as_str(), sheet.laser), ("Essai Lumiere", "Lyre d'essai", false));
    let full = &ty.modes[0];
    assert_eq!((full.name.as_str(), full.footprint()), ("Complet", 15));
    let pan = full.channel(&A::Pan).unwrap();
    assert_eq!((pan.offset, pan.resolution, pan.home), (0, Resolution::Split(2), Home::HALF));
    assert_eq!(full.channel(&A::Dimmer).unwrap().resolution, Resolution::Fine);
    assert_eq!(full.channel(&A::Tilt).unwrap().home, Home::exact(16384), "a quarter of its course");
    let small = &ty.modes[1];
    assert_eq!((small.name.as_str(), small.footprint(), small.channel(&A::Dimmer).unwrap().resolution), ("4ch", 4, Resolution::Coarse));
    assert!(sheet.warnings.iter().any(|w| w.contains("4ch") && w.contains("Inconnu")), "{:?}", sheet.warnings);
    assert!(sheet.warnings.iter().any(|w| w.contains("Complet") && w.contains("rôle")), "{:?}", sheet.warnings);
}

#[test]
fn its_shutter_wheels_and_commands_say_what_they_do() {
    let sheet = head();
    let full = &sheet.fixture_type.modes[0];
    let shutter = full.channel(&A::Shutter).unwrap();
    assert_eq!((names(full, &A::Shutter), shutter.home), (vec!["Fermé (Blackout)".to_owned(), "Ouvert".to_owned(), "Strobe".to_owned()], Home::exact(8 * 257)));
    let strobe = shutter.functions.all().iter().find(|f| f.attribute == "Shutter1Strobe").unwrap();
    assert_eq!((strobe.unit, strobe.physical.map(|p| (p.from, p.to))), (Unit::Frequency, Some((1.0, 20.0))));
    // The gobos that turn are on the first wheel, whatever the order.
    assert_eq!(names(full, &A::Gobo1), ["Ouvert", "Gobo 1", "Entre 2 et 3"]);
    assert_eq!(names(full, &A::Gobo2), ["Ouvert", "Étoile", "Rotation à droite"]);
    assert_eq!(names(full, &A::Gobo1Rotation), ["Orientation", "Rotation à gauche"]);
    let colours = &sheet.fixture_type.wheels[2];
    assert_eq!(colours.slots.iter().map(|s| s.color.map(|c| c[1])).collect::<Vec<_>>(), [Some(255), Some(0), None], "two colours in one filter: none to show");
    assert_eq!(names(full, &A::Control), ["Sans effet", "Reset"]);
    // The role it has while the programme rests.
    assert!(full.channel(&A::Other("Effects1Rate".to_owned())).is_some_and(|c| c.offset == 12));
}

/// A made-up bar of 4 pixels, by pixel then by colour, with a master.
const BAR: &str = r##"{
  "name": "Barre", "categories": ["Pixel Bar"],
  "matrix": { "pixelCount": [4, 1, 1], "pixelGroups": { "Zone B": ["3", "4"], "Zone A": ["1", "2"], "Tout": "all" } },
  "availableChannels": { "Master": { "capability": { "type": "Intensity" } }, "Green 2": { "defaultValue": 255, "capability": { "type": "ColorIntensity", "color": "Green" } } },
  "templateChannels": {
    "Red $pixelKey": { "fineChannelAliases": ["Red $pixelKey fine"], "capability": { "type": "ColorIntensity", "color": "Red" } },
    "Green $pixelKey": { "capability": { "type": "ColorIntensity", "color": "Green" } }
  },
  "modes": [
    { "name": "Pixels", "channels": ["Master", { "insert": "matrixChannels", "repeatFor": "eachPixelXYZ", "channelOrder": "perPixel", "templateChannels": ["Red $pixelKey", "Red $pixelKey fine", "Green $pixelKey", null] }] },
    { "name": "Couleurs", "channels": [{ "insert": "matrixChannels", "repeatFor": "eachPixelABC", "channelOrder": "perChannel", "templateChannels": ["Red $pixelKey", "Green $pixelKey"] }] },
    { "name": "Zones", "channels": [{ "insert": "matrixChannels", "repeatFor": "eachPixelGroup", "channelOrder": "perPixel", "templateChannels": ["Red $pixelKey"] }] }
  ]
}"##;

fn cells(mode: &Mode, attribute: &A) -> Vec<(u16, u16)> {
    mode.channels.iter().filter(|c| &c.attribute == attribute).map(|c| (c.cell, c.offset)).collect()
}

#[test]
fn a_bar_s_pixels_are_repeated_in_the_order_asked() {
    let sheet = parse(BAR, None).unwrap();
    let [pixels, colours, zones] = sheet.fixture_type.modes.as_slice() else { panic!("{:?}", sheet.fixture_type.modes) };
    assert_eq!(sheet.fixture_type.manufacturer, crate::UNKNOWN_MAKER);
    assert_eq!((pixels.footprint(), pixels.cells()), (17, 4));
    assert_eq!(cells(pixels, &A::Red), [(1, 1), (2, 5), (3, 9), (4, 13)]);
    assert!(pixels.channels.iter().filter(|c| c.attribute == A::Red).all(|c| c.resolution == Resolution::Fine));
    assert_eq!(cells(colours, &A::Green), [(1, 4), (2, 5), (3, 6), (4, 7)]);
    let second = pixels.channels.iter().find(|c| c.attribute == A::Green && c.cell == 2).unwrap();
    assert_eq!(second.home, Home::FULL, "described on its own, it replaces the template");
    assert_eq!(cells(zones, &A::Red), [(0, 2), (1, 0), (2, 1)], "the group of all is the whole fixture");
}

#[test]
fn grids_and_named_pixels_are_ordered() {
    let grid = |matrix: &str, order: &str| -> Vec<String> {
        let matrix: Matrix = serde_json::from_str(matrix).unwrap();
        let block = serde_json::json!({ "repeatFor": order, "templateChannels": ["$pixelKey"] });
        matrix.repeated(block.as_object().unwrap()).into_iter().flatten().collect()
    };
    let two = r#"{ "pixelCount": [2, 2, 1] }"#;
    assert_eq!(grid(two, "eachPixelXYZ"), ["(1, 1)", "(2, 1)", "(1, 2)", "(2, 2)"]);
    assert_eq!(grid(two, "eachPixelYXZ"), ["(1, 1)", "(1, 2)", "(2, 1)", "(2, 2)"]);
    let named = r#"{ "pixelKeys": [[[null, "Tête 10"], ["Tête 2", "A"]]] }"#;
    assert_eq!(grid(named, "eachPixelXYZ"), ["Tête 10", "Tête 2", "A"]);
    assert_eq!(grid(named, "eachPixelABC"), ["A", "Tête 2", "Tête 10"]);
}

#[test]
fn sheets_that_say_nothing_usable_are_refused_with_a_reason() {
    let refused = |text: &str| parse(text, None).unwrap_err().to_string();
    assert!(refused("pas du json").contains("Open Fixture Library"));
    assert!(refused(r#"{ "name": "X", "redirectTo": "marque/modele" }"#).contains("marque/modele"));
    assert!(refused(r#"{ "name": "X" }"#).contains("aucun mode"));
    let long: Vec<String> = (0..600).map(|_| "null".to_owned()).collect();
    assert!(refused(&format!(r#"{{ "name": "X", "modes": [{{ "name": "Long", "channels": [{}] }}] }}"#, long.join(","))).contains("512"));
}

/// Every sheet of a copy of the library, when one is given:
/// `SOFTLIGHT_FICHES=<folder>/fixtures cargo test -p sl-library -- --ignored --nocapture`.
#[test]
#[ignore = "needs a copy of the library, which is not in the repository"]
fn every_sheet_of_the_library() {
    crate::trial::every_sheet("json");
}

/// Sheets come from strangers: a few bytes must not hold softlight.
#[test]
fn a_matrix_that_counts_its_pixels_in_billions_is_read_at_once() {
    for count in ["[0, 4000000000000, 4000000000000]", "[4000000000000, 1, 1]", "[1, 1, 4000000000000]"] {
        let sheet = format!(
            r#"{{ "name": "Piège", "categories": ["Pixel Bar"], "matrix": {{ "pixelCount": {count} }},
              "templateChannels": {{ "Rouge $pixelKey": {{ "capability": {{ "type": "ColorIntensity", "color": "Red" }} }} }},
              "modes": [ {{ "name": "Tout", "channels": [ {{ "insert": "matrixChannels", "repeatFor": "eachPixelXYZ", "channelOrder": "perPixel", "templateChannels": ["Rouge $pixelKey"] }} ] }} ] }}"#
        );
        let began = std::time::Instant::now();
        // Refused or cut, whichever: what counts is the answer.
        let _ = parse(&sheet, None);
        assert!(began.elapsed() < std::time::Duration::from_secs(5), "{count}");
    }
}
