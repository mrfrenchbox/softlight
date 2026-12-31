use sl_gdtf::write::{About, write};
use sl_show::fixture_type::{Home, Resolution, mode};
use sl_show::{Attribute, FixtureType};

use super::*;

fn par(name: &str) -> FixtureType {
    FixtureType { manufacturer: "Essai / Lumière".to_owned(), name: name.to_owned(), modes: vec![mode("Simple", &[(Attribute::Dimmer, Resolution::Coarse, Home::ZERO)])], wheels: Vec::new() }
}

fn file(name: &str) -> Vec<u8> {
    write(&par(name), &About::default()).unwrap()
}

fn my_card() -> Card {
    Card { format: FORMAT, name: "Mes PAR".to_owned(), author: "Quelqu'un".to_owned(), licence: "CC0-1.0".to_owned(), description: "Deux PAR.\nEssayés.".to_owned(), tested: true }
}

/// A zip of files as they are named, for the ones a pack should not have.
fn raw_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        archive.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        archive.write_all(bytes).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_pack_made_here_is_read_installed_and_listed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("envoi.zip");
    let (a, b) = (file("PAR A"), file("PAR B"));
    std::fs::write(&path, zip(&my_card(), &[(file_name(&par("PAR A")), a.clone()), (file_name(&par("PAR A")), b)]).unwrap()).unwrap();
    let pack = read(&path).unwrap();
    assert_eq!((pack.card.clone(), pack.entries.len(), pack.warnings.len()), (my_card(), 2, 0));
    assert_eq!(pack.entries[0].file, a, "the file as it was");
    let library = dir.path().join("projecteurs");
    let folder = install(&library, &pack).unwrap();
    assert_eq!(names(&folder), ["Essai - Lumière@PAR A.gdtf", "Essai - Lumière@PAR B.gdtf", "pack.json"]);
    assert_eq!(install(&library, &pack).unwrap(), library.join("Mes PAR (2)"), "a second time beside the first");
    save(&library, "seul.gdtf", &file("Autre"), Existing::Keep).unwrap();
    std::fs::write(library.join("abime.gdtf"), b"rien").unwrap();
    let (found, warnings) = list(&library);
    assert_eq!(found.iter().map(|f| (f.sheet.fixture_type.name.as_str(), f.pack.is_some())).collect::<Vec<_>>(), [("Autre", false), ("PAR A", true), ("PAR A", true), ("PAR B", true), ("PAR B", true)]);
    assert!(warnings.len() == 1 && warnings[0].contains("abime.gdtf"), "{warnings:?}");
    // The installed folder is a pack too.
    assert_eq!(read(&folder).unwrap().card, my_card());
    assert_eq!(list(&dir.path().join("absent")), (Vec::new(), Vec::new()));
}

#[test]
fn a_pack_from_elsewhere_never_writes_outside_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Piège.zip");
    let par = file("../../PAR");
    let bytes = raw_zip(&[("../../../evade.gdtf", &par), ("__MACOSX/._x.gdtf", b"x"), ("dossier/lisez.txt", b"x"), ("dossier\\abime.GDTF", b"x"), ("pack.json", br#"{"name": "../../../ailleurs", "tested": "oui"}"#)]);
    std::fs::write(&path, bytes).unwrap();
    let pack = read(&path).unwrap();
    assert_eq!((pack.card.name.as_str(), pack.entries.len(), pack.warnings.len()), ("Piège", 1, 2), "{:?}", pack.warnings);
    let library = dir.path().join("a/b/projecteurs");
    let evil = Pack { card: Card { name: "../../../ailleurs".to_owned(), ..Card::default() }, ..pack };
    let folder = install(&library, &evil).unwrap();
    assert_eq!(folder.parent(), Some(library.as_path()));
    assert_eq!(names(&folder), ["Essai - Lumière@..-..-PAR.gdtf", "pack.json"]);
    assert_eq!(names(dir.path()), ["Piège.zip", "a"]);
}

#[test]
fn packs_without_a_readable_type_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vide.zip");
    for bytes in [raw_zip(&[]), raw_zip(&[("a.gdtf", b"rien")]), b"pas un zip".to_vec()] {
        std::fs::write(&path, bytes).unwrap();
        assert!(matches!(read(&path), Err(LibraryError::Unreadable(_))));
    }
    assert!(matches!(read(&dir.path().join("absent.zip")), Err(LibraryError::Io(_))));
}

#[test]
fn a_replaced_type_leaves_the_one_before_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let first = save(dir.path(), "PAR.gdtf", b"un", Existing::Keep).unwrap();
    assert_eq!(save(dir.path(), "PAR.gdtf", b"deux", Existing::Keep).unwrap(), dir.path().join("PAR (2).gdtf"));
    assert_eq!(save(dir.path(), "PAR.gdtf", b"trois", Existing::Replace).unwrap(), first);
    let kept = || std::fs::read(dir.path().join("PAR.gdtf.ancien")).unwrap();
    assert_eq!((std::fs::read(&first).unwrap(), kept()), (b"trois".to_vec(), b"un".to_vec()));
    save(dir.path(), "PAR.gdtf", b"quatre", Existing::Replace).unwrap();
    assert_eq!(kept(), b"un", "the very first stays");
    // Taken out of the library: beside them, under a free name.
    assert_eq!(set_aside(&first).unwrap(), dir.path().join("PAR.gdtf.ancien2"));
    assert_eq!(names(dir.path()), ["PAR (2).gdtf", "PAR.gdtf.ancien", "PAR.gdtf.ancien2"]);
}

#[test]
fn packs_files_and_other_programs_sheets_join_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("projecteurs");
    let one = dir.path().join("fabricant.gdtf");
    std::fs::write(&one, file("PAR A")).unwrap();
    assert_eq!(import(&library, &one).unwrap().names, ["Essai / Lumière PAR A"]);
    let kept = library.join("Essai - Lumière@PAR A.gdtf");
    assert_eq!(std::fs::read(&kept).unwrap(), file("PAR A"), "the maker's file as it is");
    let sheet = dir.path().join("par.qxf");
    std::fs::write(&sheet, r#"<FixtureDefinition><Manufacturer>Autre</Manufacturer><Model>PAR B</Model><Channel Name="Rouge" Preset="IntensityRed"/><Mode Name="1"><Channel Number="0">Rouge</Channel></Mode></FixtureDefinition>"#).unwrap();
    assert_eq!(import(&library, &sheet).unwrap().names, ["Autre PAR B"]);
    // Both sent to somebody, and put in another library.
    let zip = dir.path().join("envoi.zip");
    std::fs::write(&zip, gather(&my_card(), &[kept, library.join("Autre@PAR B.gdtf")]).unwrap()).unwrap();
    let other = dir.path().join("ailleurs");
    assert_eq!(import(&other, &zip).unwrap().names.len(), 2);
    assert_eq!(import(&other, &library).unwrap().names.len(), 2, "a folder without a card is a pack too");
    assert_eq!((list(&other).0.len(), names(&other)), (4, vec!["Mes PAR".to_owned(), "projecteurs".to_owned()]));
}

#[test]
fn file_names_suit_every_system() {
    let names = ["", " .. ", "a/b:c", "nul", "COM1.x", "Lyre", "é\u{7}"].map(safe_name);
    assert_eq!(names, ["Sans nom", "Sans nom", "a-b-c", "_nul", "_COM1.x", "Lyre", "é-"]);
}
