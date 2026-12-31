//! Writes a plan of fixtures as an MVR file (My Virtual Rig, DIN SPEC
//! 15801): the fixtures at their place, how each is hung, its DMX address,
//! and the GDTF file of each type inside. 3D programs open it (BlenderDMX,
//! consoles, drawing programs) and light it with the DMX softlight sends.
//!
//! The same zip-and-XML pair as GDTF, whose files it carries: that is why
//! it lives here. softlight only writes MVR, it does not read it.
//!
//! Places are the format's: millimetres, right-handed, Z up; X goes towards
//! stage left, Y upstage. A GDTF fixture is drawn hung, its light down.
//!
//! Called by the application's « Exporter en 3D » on the window's thread,
//! its lock released. Everything is made in memory.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use sl_show::Address;

use crate::GdtfError;
use crate::write::{escaped, stable_id};

/// The name the format gives to its description, at the zip's root.
const SCENE: &str = "GeneralSceneDescription.xml";
/// Millimetres in a metre.
const MILLIMETRES: f32 = 1000.0;

/// Where a fixture is and how it is fixed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Place {
    /// Metres towards stage left (the right, seen from the audience).
    pub x: f32,
    /// Metres upstage.
    pub y: f32,
    /// Metres above the floor.
    pub height: f32,
    /// Degrees around the vertical, clockwise seen from above.
    pub turn: f32,
    /// Degrees away from straight down (hung) or straight up (standing),
    /// towards the audience when `turn` is 0.
    pub tilt: f32,
    /// Standing, its light up, instead of hung.
    pub standing: bool,
    /// Its left end at the right: a bar whose first pixel is there.
    pub reversed: bool,
}

/// A fixture of the plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// Its number, unique in the plan.
    pub number: u32,
    pub name: String,
    /// The name of its GDTF file, one of those given to `write`.
    pub file: String,
    /// The name its mode has in that file.
    pub mode: String,
    /// Where it listens, if patched.
    pub address: Option<Address>,
    pub place: Place,
}

/// The MVR file of these fixtures, with their GDTF `files` (name, bytes).
pub fn write(fixtures: &[Placed], files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, GdtfError> {
    let failed = |e: &dyn std::fmt::Display| GdtfError::Archive(e.to_string());
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let scene = scene(fixtures).into_bytes();
    for (name, bytes) in std::iter::once((SCENE, &scene)).chain(files.iter().map(|(name, bytes)| (name.as_str(), bytes))) {
        archive.start_file(name, options).map_err(|e| failed(&e))?;
        archive.write_all(bytes).map_err(|e| failed(&e))?;
    }
    Ok(archive.finish().map_err(|e| failed(&e))?.into_inner())
}

/// The text of the description.
fn scene(fixtures: &[Placed]) -> String {
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n");
    let _ = writeln!(xml, "<GeneralSceneDescription verMajor=\"1\" verMinor=\"6\" provider=\"softlight\" providerVersion=\"{}\">", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(xml, "<Scene>\n<Layers>\n<Layer uuid=\"{}\" name=\"softlight\">\n<ChildList>", stable_id("softlight", "plan"));
    for fixture in fixtures {
        fixture_text(&mut xml, fixture);
    }
    xml.push_str("</ChildList>\n</Layer>\n</Layers>\n</Scene>\n</GeneralSceneDescription>\n");
    xml
}

/// One fixture, its parts in the order the format wants.
fn fixture_text(xml: &mut String, fixture: &Placed) {
    let number = fixture.number;
    // From its number alone: a plan exported again finds its fixtures,
    // moved or renamed, in the program that has the first one.
    let id = stable_id("softlight projecteur", &number.to_string());
    let _ = writeln!(xml, "<Fixture uuid=\"{id}\" name=\"{}\">", escaped(&fixture.name));
    let _ = writeln!(xml, "<Matrix>{}</Matrix>", matrix(fixture.place));
    let _ = writeln!(xml, "<GDTFSpec>{}</GDTFSpec>\n<GDTFMode>{}</GDTFMode>", escaped(&fixture.file), escaped(&fixture.mode));
    let _ = writeln!(xml, "<FixtureID>{number}</FixtureID>\n<FixtureIDNumeric>{number}</FixtureIDNumeric>\n<UnitNumber>0</UnitNumber>");
    if let Some(address) = fixture.address.filter(|a| a.universe > 0) {
        let _ = writeln!(xml, "<Addresses><Address break=\"0\">{}</Address></Addresses>", absolute(address));
    }
    xml.push_str("</Fixture>\n");
}

/// An address counted from the first channel of universe 1.
fn absolute(address: Address) -> u32 {
    (u32::from(address.universe) - 1) * u32::from(sl_dmx::DMX_SLOT_COUNT) + u32::from(address.channel)
}

impl Place {
    /// The fixture's own axes in the room (left to right, front to back, up
    /// when hung), each a unit vector: its light goes away from the third.
    #[must_use]
    pub fn axes(self) -> [[f32; 3]; 3] {
        axes(self)
    }
}

fn axes(place: Place) -> [[f32; 3]; 3] {
    // Clockwise seen from above is the other way round for the format.
    let (turn_sin, turn_cos) = (-place.turn).to_radians().sin_cos();
    let (tilt_sin, tilt_cos) = place.tilt.to_radians().sin_cos();
    // The way opposite to the light, before turning.
    let up = [0.0, tilt_sin, if place.standing { -tilt_cos } else { tilt_cos }];
    let side = if place.reversed { -1.0 } else { 1.0 };
    let along = [side, 0.0, 0.0];
    // up × along: the third axis of a right-handed set.
    let back = [0.0, up[2] * side, -up[1] * side];
    [along, back, up].map(|[x, y, z]| [x * turn_cos - y * turn_sin, x * turn_sin + y * turn_cos, z])
}

/// The matrix of a place, as the format writes it: the three axes, then
/// the point, in millimetres.
fn matrix(place: Place) -> String {
    let at = [place.x, place.y, place.height].map(|v| v * MILLIMETRES);
    axes(place).into_iter().chain([at]).map(|[x, y, z]| format!("{{{},{},{}}}", number(x), number(y), number(z))).collect()
}

/// A number as text, without the dust of the calculations (`-0`, `1e-8`).
fn number(value: f32) -> String {
    let rounded = (f64::from(value) * 1e6).round() / 1e6;
    if rounded == 0.0 { "0".to_owned() } else { rounded.to_string() }
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
    }

    /// Where the light goes: away from the fixture's « up ».
    fn light(place: Place) -> [f32; 3] {
        axes(place)[2].map(|v| -v)
    }

    #[test]
    fn a_hung_fixture_lights_down_and_a_standing_one_up() {
        assert_eq!(matrix(Place::default()), "{1,0,0}{0,1,0}{0,0,1}{0,0,0}", "as GDTF draws it");
        assert!(close(light(Place::default()), [0.0, 0.0, -1.0]));
        assert!(close(light(Place { standing: true, ..Place::default() }), [0.0, 0.0, 1.0]));
        assert!(matrix(Place { x: 1.5, y: -2.0, height: 4.25, ..Place::default() }).ends_with("{1500,-2000,4250}"));
    }

    #[test]
    fn tilting_goes_towards_the_audience_then_turns_with_the_fixture() {
        for standing in [false, true] {
            let level = Place { tilt: 90.0, standing, ..Place::default() };
            assert!(close(light(level), [0.0, -1.0, 0.0]), "{standing}");
            // A quarter turn clockwise from above: the audience's side
            // becomes stage right.
            assert!(close(light(Place { turn: 90.0, ..level }), [-1.0, 0.0, 0.0]), "{standing}");
        }
    }

    #[test]
    fn a_bar_keeps_its_first_pixel_where_the_plan_has_it() {
        // Turned by 90° on the plan, its right end goes to the audience.
        let turned = Place { turn: 90.0, ..Place::default() };
        assert!(close(axes(turned)[0], [0.0, -1.0, 0.0]));
        assert!(close(axes(Place { standing: true, ..Place::default() })[0], [1.0, 0.0, 0.0]), "standing up does not swap its ends");
        assert!(close(axes(Place { reversed: true, ..Place::default() })[0], [-1.0, 0.0, 0.0]));
    }

    #[test]
    fn every_place_is_a_true_rotation() {
        for (n, turn) in [-170.0, -45.0, 0.0, 30.0, 180.0].into_iter().enumerate() {
            for tilt in [-90.0, 0.0, 20.0, 135.0] {
                let place = Place { turn, tilt, standing: n % 2 == 0, reversed: n % 3 == 0, ..Place::default() };
                let [a, b, c] = axes(place);
                let cross = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
                assert!(close(cross, c), "not mirrored: {place:?}");
                assert!((a.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn the_file_holds_the_plan_and_every_type() {
        let fixture = Placed {
            number: 12,
            name: "Lyre « cour » <1> & 2".to_owned(),
            file: "Marque@Lyre.gdtf".to_owned(),
            mode: "16 canaux".to_owned(),
            address: Some(Address { universe: 2, channel: 17 }),
            place: Place::default(),
        };
        let loose = Placed { number: 13, address: None, ..fixture.clone() };
        let bytes = write(&[fixture, loose], &[("Marque@Lyre.gdtf".to_owned(), b"tel quel".to_vec())]).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut kept = Vec::new();
        archive.by_name("Marque@Lyre.gdtf").unwrap().read_to_end(&mut kept).unwrap();
        assert_eq!(kept, b"tel quel", "the type's file is carried as it was");
        let mut text = String::new();
        archive.by_name(SCENE).unwrap().read_to_string(&mut text).unwrap();
        let read = roxmltree::Document::parse(&text).unwrap();
        let fixtures: Vec<_> = read.descendants().filter(|n| n.has_tag_name("Fixture")).collect();
        let part = |n: usize, tag: &str| fixtures[n].descendants().find(|c| c.has_tag_name(tag)).and_then(|c| c.text()).map(str::to_owned);
        assert_eq!(fixtures[0].attribute("name"), Some("Lyre « cour » <1> & 2"));
        assert_eq!(part(0, "GDTFMode").as_deref(), Some("16 canaux"));
        assert_eq!(part(0, "Address").as_deref(), Some("529"), "universe 2, channel 17");
        assert_eq!(part(1, "Address"), None);
        assert_ne!(fixtures[0].attribute("uuid"), fixtures[1].attribute("uuid"));
    }
}
