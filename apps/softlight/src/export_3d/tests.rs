//! Tests of the 3D export: what goes in the file, and which GDTF file each
//! type gets. The format itself is tested in `sl_gdtf::mvr`.

use std::io::Read as _;

use sl_show::{Command, Fixture, Position, builtin};

use super::*;
use crate::fixture_library::{Done, Work};
use crate::model::{Bar, Mount};
use crate::patch_bridge::{GroupChoice, add};

/// Answers every dialog with one path.
struct Picks(PathBuf);

impl Chooser for Picks {
    fn open(&mut self, _: &str, _: &[&str]) -> Option<PathBuf> {
        Some(self.0.clone())
    }
    fn save(&mut self, _: &str, _: &[&str], _: &str) -> Option<PathBuf> {
        Some(self.0.clone())
    }
}

/// A maker's type: the built-in moving head under a name of its own.
fn lyre() -> FixtureType {
    FixtureType { manufacturer: "Marque".to_owned(), name: "Lyre".to_owned(), ..builtin::types()[builtin::MOVING_HEAD].clone() }
}

/// A bar, a maker's moving head and a fixture off the patch, on a stage of
/// 20 by 12 m.
fn rig() -> (Show, sl_show::Show) {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    patch.apply(Command::AddType(lyre())).unwrap();
    let own = patch.patch().types.len() - 1;
    let fixture = |id, fixture_type, channel| Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type, mode: 0, address: Some(Address { universe: 2, channel }), position: Position::default() };
    add(&mut show, &mut patch, vec![fixture(1, builtin::RGB, 1)], Kind::LedBar, &GroupChoice::Without).unwrap();
    add(&mut show, &mut patch, vec![fixture(2, own, 100)], Kind::MovingHead, &GroupChoice::Without).unwrap();
    show.stage = crate::model::Stage::new(20.0, 12.0);
    show.elements[0].pos = egui::Pos2::new(4.0, 12.0);
    show.elements[0].bar = Bar { reversed: true, ..Bar::DEFAULT.turned_to(30.0) };
    show.elements[0].mount = Mount { height: 0.5, standing: true, tilt: 20.0, turn: 99.0 };
    show.elements[1].pos = egui::Pos2::new(10.0, 2.0);
    show.elements[1].mount = Mount { height: 5.0, turn: 45.0, tilt: 99.0, standing: false };
    let loose = crate::model::Element { fixture: None, ..show.elements[0].clone() };
    show.elements.push(loose);
    crate::real_types::sync(&mut show, &patch);
    (show, patch)
}

/// The names in the zip at `path`, and its description.
fn opened(path: &Path) -> (Vec<String>, String) {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let names = archive.file_names().map(|name| name.unwrap().into_owned()).collect();
    let mut text = String::new();
    archive.by_name("GeneralSceneDescription.xml").unwrap().read_to_string(&mut text).unwrap();
    (names, text)
}

#[test]
fn a_place_is_counted_from_the_middle_of_the_front_edge() {
    let (show, patch) = rig();
    let plan = Plan::of(&show, patch.patch());
    assert_eq!((plan.fixtures.len(), plan.types.len(), plan.left_out), (2, 2, 1));
    assert_eq!(plan.fixtures[0].place, Place { x: -6.0, y: 0.0, height: 0.5, turn: 30.0, tilt: 20.0, standing: true, reversed: true }, "a bar turns as on the plan");
    assert_eq!(plan.fixtures[1].place, Place { x: 0.0, y: 10.0, height: 5.0, turn: 45.0, tilt: 0.0, standing: false, reversed: false }, "a head leans with its tilt");
}

#[test]
fn a_fixture_driven_twice_on_the_plan_is_there_once() {
    let (mut show, patch) = rig();
    show.elements.push(show.elements[0].clone());
    assert_eq!(Plan::of(&show, patch.patch()).fixtures.len(), 2);
}

#[test]
fn a_type_without_its_file_gets_a_simple_one_and_it_is_said() {
    let (show, patch) = rig();
    let dir = tempfile::tempdir().unwrap();
    let done = Plan::of(&show, patch.patch()).export(&mut Picks(dir.path().join("essai")), &[&dir.path().join("vide")]).unwrap();
    let (text, error) = message(&done);
    assert!(!error && text.contains("2 projecteurs") && text.contains("1 projecteur hors patch") && text.contains("Marque Lyre"), "{text}");
    let (names, scene) = opened(&dir.path().join("essai.mvr"));
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names.contains(&"Marque@Lyre.gdtf".to_owned()) && scene.contains("<GDTFSpec>Marque@Lyre.gdtf</GDTFSpec>"), "{scene}");
    assert!(scene.contains(">612<"), "universe 2, channel 100: {scene}");
}

/// Reads `file` for a show with « Fichier… », as `gdtf_picked` asks to
/// keep it.
fn kept(library: &Path, file: &Path) -> Option<Done> {
    let fixture_type = sl_library::read_file(file).unwrap().fixture_type;
    Work::Keep { path: file.to_owned(), fixture_type }.run(&mut Picks(PathBuf::new()), library)
}

#[test]
fn the_maker_s_file_read_for_a_show_is_kept_and_goes_out_as_it_was() {
    let (show, patch) = rig();
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("projecteurs");
    let file = dir.path().join("telecharge.gdtf");
    let bytes = sl_gdtf::write::write(&lyre(), &About { description: "celui du fabricant".to_owned(), ..About::default() }).unwrap();
    std::fs::write(&file, &bytes).unwrap();
    assert!(matches!(kept(&library, &file), Some(Done::Changed(_, false))));
    assert!(kept(&library, &file).is_none(), "there already");
    let done = Plan::of(&show, patch.patch()).export(&mut Picks(dir.path().join("plan.mvr")), &[&library]).unwrap().unwrap();
    assert_eq!(done.simple.len(), 1, "the built-in bar only: {:?}", done.simple);
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&done.path).unwrap()).unwrap();
    let mut out = Vec::new();
    archive.by_name("Marque@Lyre.gdtf").unwrap().read_to_end(&mut out).unwrap();
    assert!(out == bytes, "byte for byte");
}

#[test]
fn a_file_whose_channels_are_not_the_show_s_is_not_used() {
    let (show, patch) = rig();
    let plan = Plan::of(&show, patch.patch());
    let kind = plan.types.iter().position(|t| t.fixture_type.name == "Lyre").unwrap();
    assert!(plan.is_served_by(kind, &lyre()));
    let mut other = lyre();
    other.modes[0].channels.swap(0, 1);
    assert!(!plan.is_served_by(kind, &other), "same name, other channels");
    let mut renamed = lyre();
    renamed.modes[0].name = "Autre".to_owned();
    assert!(!plan.is_served_by(kind, &renamed), "the mode is asked by its name");
}

#[test]
fn two_types_of_one_name_get_two_files() {
    let files = vec![("Marque@Lyre.gdtf".to_owned(), Vec::new())];
    assert_eq!(free_name(&files, &lyre()), "Marque@Lyre (2).gdtf");
    let accents = FixtureType { manufacturer: "Générique".to_owned(), name: "Écran 4×4".to_owned(), ..lyre() };
    assert_eq!(free_name(&files, &accents), "Generique@Ecran 4_4.gdtf");
}

#[test]
fn a_plan_that_cannot_be_written_says_why() {
    let (show, patch) = rig();
    let dir = tempfile::tempdir().unwrap();
    let nowhere = dir.path().join("absent").join("plan.mvr");
    let done = Plan::of(&show, patch.patch()).export(&mut Picks(nowhere), &[]).unwrap();
    assert!(message(&done).1);
}

/// Writes a plan for an independent reader (`docs/vagues/voir-en-3d.md`):
/// only when `SOFTLIGHT_MVR` says where.
#[test]
fn a_plan_for_another_program() {
    let Some(folder) = std::env::var_os("SOFTLIGHT_MVR") else { return };
    let (mut show, mut patch) = rig();
    // One of each built-in type, and the moving head of the packs.
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let hero = pack::list(&packs).0.into_iter().find(|f| f.sheet.fixture_type.name == "Hero Spot 90").unwrap();
    patch.apply(Command::AddType(hero.sheet.fixture_type)).unwrap();
    for fixture_type in 0..patch.patch().types.len() {
        let universe = 10 + u16::try_from(fixture_type).unwrap();
        let fixture = Fixture { id: FixtureId(u32::from(universe)), name: format!("Type {universe}"), fixture_type, mode: 0, address: Some(Address { universe, channel: 1 }), position: Position::default() };
        add(&mut show, &mut patch, vec![fixture], Kind::LedBar, &GroupChoice::Without).unwrap();
    }
    crate::real_types::sync(&mut show, &patch);
    let path = Path::new(&folder).join("plan.mvr");
    Plan::of(&show, patch.patch()).export(&mut Picks(path), &[&packs]).unwrap().unwrap();
}
