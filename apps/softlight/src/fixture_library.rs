//! The fixture library as the application sees it: the types of the user's
//! `projecteurs` folder and of the packs that come with softlight
//! (`data_paths`), offered by the add dialog and the fixture editor.
//!
//! `FixtureLibrary` belongs to the fixture editor's state. Its files are
//! read in the background, the first time a view shows it and after each
//! change: a hundred GDTF files with their pictures take a while. What
//! changes it (importing, saving, exporting, taking a type out) is `Work`:
//! views leave it with `ask`, the application takes it at the end of the
//! frame (`DesignApp::collect_library_work`) and does it once the lock is
//! released (`deferred.rs`), since it may open a file dialog. All but the
//! reading is on the window's thread.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sl_gdtf::write::About;
use sl_library::Sheet;
use sl_library::pack::{self, Card, Existing, Found};
use sl_show::FixtureType;

use crate::deferred::Chooser;
use crate::export_3d::same_channels;
use crate::threads::{Worker, lock};

/// The types found, and what could not be read.
type Listed = (Vec<Found>, Vec<String>);

/// The library, as last read.
#[derive(Debug, Default)]
pub struct FixtureLibrary {
    found: Vec<Found>,
    /// Files that could not be read, in French.
    pub warnings: Vec<String>,
    /// Read once at least.
    known: bool,
    reading: Option<Reading>,
    /// What the views asked for this frame.
    asked: Vec<Work>,
}

#[derive(Debug)]
struct Reading {
    /// Dropped with the reading: closing waits a moment for it.
    worker: Worker,
    listed: Arc<Mutex<Option<Listed>>>,
}

/// Something to do with the library's files, the application's lock
/// released.
#[derive(Debug)]
pub enum Work {
    /// Ask for a file, and open its type in the editor.
    Open,
    /// Ask for packs and types, and put them in the library.
    Import,
    /// The same for a pack that is a folder.
    ImportFolder,
    /// Write a type in the library, in the place of `replaces` if it is
    /// there.
    Save { fixture_type: FixtureType, about: About, replaces: Option<PathBuf> },
    /// Ask where, and write a pack of these files there.
    Export { card: Card, files: Vec<PathBuf> },
    /// Keep a maker's GDTF file read for a show, as it is, unless the
    /// library has the same type already. Nothing for another program's
    /// sheet: it says nothing a show does not keep.
    Keep { path: PathBuf, fixture_type: FixtureType },
    /// Take a type out of the library (its file is kept aside).
    SetAside(PathBuf),
}

impl Work {
    /// Whether it opens a file dialog, which Live refuses.
    #[must_use]
    pub const fn asks(&self) -> bool {
        matches!(self, Self::Open | Self::Import | Self::ImportFolder | Self::Export { .. })
    }
}

/// What a `Work` gave.
#[derive(Debug)]
pub enum Done {
    /// The file picked for the editor.
    Opened { path: PathBuf, read: Result<Box<Sheet>, String> },
    /// The type was written in the library, there, or could not be.
    Saved(Result<PathBuf, String>),
    /// The library may have changed: a line for the user, and whether it
    /// is an error.
    Changed(String, bool),
}

/// The kinds of files a type or a pack can be read from.
const IMPORTS: [&str; 4] = ["zip", "gdtf", "json", "qxf"];
/// Warnings said at most in the status bar.
const SAID: usize = 2;

impl Work {
    /// Does it: the dialog if there is one, then the files, in `library`.
    /// `None` when the user cancelled.
    pub fn run(self, chooser: &mut dyn Chooser, library: &Path) -> Option<Done> {
        match self {
            Self::Open => {
                let path = chooser.open("Fiche de projecteur", &sl_library::EXTENSIONS)?;
                let read = sl_library::read_file(&path).map(Box::new).map_err(|e| e.to_string());
                Some(Done::Opened { path, read })
            }
            Self::Import => {
                let paths = chooser.open_several("Packs et projecteurs", &IMPORTS);
                (!paths.is_empty()).then(|| import(library, &paths))
            }
            Self::ImportFolder => chooser.folder("Dossier d'un pack de projecteurs").map(|folder| import(library, &[folder])),
            Self::Save { fixture_type, about, replaces } => Some(Done::Saved(save(library, &fixture_type, &about, replaces.as_deref()))),
            Self::Export { card, files } => {
                let path = chooser.save("Pack de projecteurs", &["zip"], &format!("{}.zip", pack::safe_name(&card.name)))?;
                let path = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) { path } else { path.with_extension("zip") };
                let written = pack::gather(&card, &files).and_then(|bytes| pack::write_whole(&path, &bytes));
                Some(match written {
                    Ok(()) => Done::Changed(format!("Pack « {} » enregistré : {}", card.name, path.display()), false),
                    Err(e) => Done::Changed(format!("pack non enregistré : {e}"), true),
                })
            }
            Self::Keep { path, fixture_type } => keep(library, &path, &fixture_type),
            Self::SetAside(path) => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                Some(match pack::set_aside(&path) {
                    Ok(kept) => Done::Changed(format!("« {name} » retiré de la bibliothèque ; son fichier est gardé : {}", kept.display()), false),
                    Err(e) => Done::Changed(format!("« {name} » non retiré : {e}"), true),
                })
            }
        }
    }
}

/// Writes a type in the library: over `replaces` when that is one of its
/// files, else as a new file.
fn save(library: &Path, fixture_type: &FixtureType, about: &About, replaces: Option<&Path>) -> Result<PathBuf, String> {
    let bytes = sl_gdtf::write::write(fixture_type, about).map_err(|e| e.to_string())?;
    let known = replaces.filter(|p| p.starts_with(library) && p.is_file()).and_then(|p| Some((p.parent()?, p.file_name()?.to_str()?)));
    let saved = match known {
        Some((folder, name)) => pack::save(folder, name, &bytes, Existing::Replace),
        None => pack::save(library, &pack::file_name(fixture_type), &bytes, Existing::Keep),
    };
    saved.map_err(|e| e.to_string())
}

/// Keeps the maker's file of a type in the library. `None` when there is
/// nothing to do: another program's sheet, or a type already there.
fn keep(library: &Path, path: &Path, fixture_type: &FixtureType) -> Option<Done> {
    let is_gdtf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gdtf"));
    let there = |f: &Found| same(&f.sheet.fixture_type, fixture_type) && f.sheet.fixture_type.modes.len() == fixture_type.modes.len() && f.sheet.fixture_type.modes.iter().zip(&fixture_type.modes).all(|(a, b)| a.name == b.name && same_channels(a, b));
    if !is_gdtf || path.starts_with(library) || pack::list(library).0.iter().any(there) {
        return None;
    }
    Some(import(library, &[path.to_owned()]))
}

/// Puts packs and types in the library, and tells what came of it.
fn import(library: &Path, paths: &[PathBuf]) -> Done {
    let (mut names, mut troubles, mut failed) = (Vec::new(), Vec::new(), false);
    for path in paths {
        match pack::import(library, path) {
            Ok(imported) => {
                names.extend(imported.names);
                troubles.extend(imported.warnings);
            }
            Err(e) => {
                failed = true;
                troubles.push(format!("« {} » : {e}", path.file_name().unwrap_or_default().to_string_lossy()));
            }
        }
    }
    let mut text = match names.as_slice() {
        [] => "Aucun projecteur ajouté à la bibliothèque".to_owned(),
        [only] => format!("« {only} » ajouté à la bibliothèque"),
        many => format!("{} projecteurs ajoutés à la bibliothèque", many.len()),
    };
    for trouble in troubles.iter().take(SAID) {
        text += &format!(" ; {trouble}");
    }
    if troubles.len() > SAID {
        text += &format!(" ; et {} autres remarques", troubles.len() - SAID);
    }
    Done::Changed(text, failed)
}

/// Reads the user's library and the packs that come with softlight; a type
/// the user has hides the same one of a pack.
fn listed(own: &Path, shipped: &Path) -> Listed {
    let (mut found, mut warnings) = pack::list(own);
    let (packs, more) = pack::list(shipped);
    let known = |f: &Found| found.iter().any(|o| same(&o.sheet.fixture_type, &f.sheet.fixture_type));
    let new: Vec<Found> = packs.into_iter().filter(|f| !known(f)).collect();
    found.extend(new);
    warnings.extend(more);
    (found, warnings)
}

/// Whether two types are the same fixture, by maker and model.
#[must_use]
pub fn same(a: &FixtureType, b: &FixtureType) -> bool {
    a.manufacturer == b.manufacturer && a.name == b.name
}

impl FixtureLibrary {
    /// A library of these types, already read.
    #[cfg(test)]
    pub fn of(found: Vec<Found>) -> Self {
        Self { found, known: true, ..Self::default() }
    }

    /// Called by the views that show it, every frame: reads it the first
    /// time, and takes what the background has read.
    pub fn look(&mut self) {
        if let Some(reading) = &self.reading {
            let listed = lock(&reading.listed).take();
            if let Some((found, warnings)) = listed {
                (self.found, self.warnings) = (found, warnings);
                self.reading = None;
            } else if reading.worker.has_ended() {
                self.warnings = vec!["la bibliothèque n'a pas pu être lue".to_owned()];
                self.reading = None;
            }
        } else if !self.known {
            self.read_again();
        }
    }

    /// Reads it again in the background: its files changed.
    pub fn read_again(&mut self) {
        self.known = true;
        let listed_here: Arc<Mutex<Option<Listed>>> = Arc::default();
        let result = Arc::clone(&listed_here);
        let read = move |_: &std::sync::atomic::AtomicBool| {
            let read = listed(crate::data_paths::fixtures(), crate::data_paths::packs());
            *lock(&result) = Some(read);
        };
        match Worker::spawn("softlight projecteurs", read) {
            Ok(worker) => self.reading = Some(Reading { worker, listed: listed_here }),
            Err(e) => self.warnings = vec![format!("la bibliothèque n'a pas pu être lue ({e})")],
        }
    }

    /// Its types, by maker then name, the user's first.
    #[must_use]
    pub fn found(&self) -> &[Found] {
        &self.found
    }

    /// Being read for the first time: what it shows is not all of it.
    #[must_use]
    pub fn is_reading(&self) -> bool {
        self.reading.is_some() && self.found.is_empty()
    }

    /// Asks for some work on its files, done after this frame.
    pub fn ask(&mut self, work: Work) {
        self.asked.push(work);
    }

    /// What was asked since the last call.
    pub fn take_asked(&mut self) -> Vec<Work> {
        std::mem::take(&mut self.asked)
    }
}

#[cfg(test)]
mod tests {
    use sl_show::builtin;

    use super::*;

    /// Answers every dialog with the same paths.
    struct Picks(Vec<PathBuf>);

    impl Chooser for Picks {
        fn open(&mut self, _: &str, _: &[&str]) -> Option<PathBuf> {
            self.0.first().cloned()
        }
        fn open_several(&mut self, _: &str, _: &[&str]) -> Vec<PathBuf> {
            self.0.clone()
        }
        fn save(&mut self, _: &str, _: &[&str], _: &str) -> Option<PathBuf> {
            self.0.first().cloned()
        }
    }

    fn save_new(library: &Path, fixture_type: &FixtureType, replaces: Option<PathBuf>) -> PathBuf {
        let work = Work::Save { fixture_type: fixture_type.clone(), about: About::default(), replaces };
        match work.run(&mut Picks(Vec::new()), library) {
            Some(Done::Saved(Ok(path))) => path,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_type_saved_again_replaces_its_own_file_only() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("projecteurs");
        let par = builtin::types()[builtin::RGB].clone();
        let first = save_new(&library, &par, None);
        assert_eq!(save_new(&library, &par, Some(first.clone())), first);
        assert_ne!(save_new(&library, &par, None), first, "a new one beside it");
        // A file opened from elsewhere is never written over.
        let elsewhere = dir.path().join("fabricant.gdtf");
        std::fs::write(&elsewhere, b"le sien").unwrap();
        assert!(save_new(&library, &par, Some(elsewhere.clone())).starts_with(&library));
        assert_eq!(std::fs::read(&elsewhere).unwrap(), b"le sien");
    }

    #[test]
    fn the_packs_that_come_with_softlight_are_sound() {
        let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
        let folders: Vec<PathBuf> = std::fs::read_dir(&packs).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()).collect();
        assert!(!folders.is_empty());
        for folder in &folders {
            assert!(folder.join(pack::CARD).is_file(), "{} : pas de carte", folder.display());
            let read = pack::read(folder).unwrap();
            assert!(read.warnings.is_empty(), "{} : {:?}", folder.display(), read.warnings);
            assert!(!read.card.author.is_empty() && !read.card.licence.is_empty(), "{} : carte incomplète", folder.display());
        }
        let (found, warnings) = pack::list(&packs);
        assert!(warnings.is_empty(), "{warnings:?}");
        for (n, one) in found.iter().enumerate() {
            let twice = found.iter().skip(n + 1).any(|o| same(&o.sheet.fixture_type, &one.sheet.fixture_type));
            assert!(!twice, "deux fois {} {}", one.sheet.fixture_type.manufacturer, one.sheet.fixture_type.name);
        }
        // The hand-written sheet is one file in two places: the same.
        let hero = "Varytec@Hero Spot 90@softlight.gdtf";
        let source = packs.join("../gdtf-a-tester").join(hero);
        assert!(std::fs::read(packs.join("softlight").join(hero)).unwrap() == std::fs::read(source).unwrap(), "copies différentes");
    }

    #[test]
    fn a_pack_goes_out_and_comes_back_in() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("projecteurs");
        let types = builtin::types();
        let files = vec![save_new(&library, &types[builtin::RGB], None), save_new(&library, &types[builtin::DIMMER], None)];
        let sent = dir.path().join("envoi");
        let card = Card { name: "Mes pars".to_owned(), ..Card::default() };
        let done = Work::Export { card, files: files.clone() }.run(&mut Picks(vec![sent.clone()]), &library);
        assert!(matches!(done, Some(Done::Changed(_, false))), "{done:?}");
        let other = dir.path().join("ailleurs");
        let done = Work::Import.run(&mut Picks(vec![sent.with_extension("zip"), dir.path().join("absent.zip")]), &other);
        let Some(Done::Changed(text, true)) = done else { panic!("{done:?}") };
        assert!(text.starts_with("2 projecteurs ajoutés") && text.contains("absent.zip"), "{text}");
        // One of them is the user's: the pack's is not shown twice.
        let (found, warnings) = listed(&library, &other);
        assert_eq!((found.len(), warnings.len()), (2, 0));
        assert!(matches!(Work::SetAside(files[0].clone()).run(&mut Picks(Vec::new()), &library), Some(Done::Changed(_, false))));
        let (found, _) = listed(&library, &other);
        assert_eq!(found.iter().filter(|f| f.pack.is_some()).count(), 1, "the pack's one shows again");
        assert!(Work::Import.run(&mut Picks(Vec::new()), &library).is_none(), "cancelled");
    }
}
