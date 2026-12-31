//! « Exporter en 3D (MVR)… »: the plan's fixtures, at their place and their
//! height (`model/mount.rs`), with their DMX address and the GDTF file of
//! each type, in one MVR file (`sl_gdtf::mvr`). BlenderDMX, among others,
//! opens it and lights it with the Art-Net or sACN softlight sends.
//!
//! A type's file is the maker's own when the fixture library has it: what
//! the add dialog's « Fichier… » reads is kept there (`gdtf_picked`,
//! `fixture_library::Work::Keep`). Otherwise softlight writes one, of a
//! simple shape, and says so.
//!
//! Left out: a fixture of the plan that is not in the patch (nothing says
//! what it is), surfaces and outputs.
//!
//! A view only asks (`export_with_dialog`). `Plan::of` takes what is needed
//! under the application's lock; `Plan::export` asks where and writes, the
//! lock released (`deferred.rs`), on the window's thread.

use std::path::{Path, PathBuf};

use sl_gdtf::mvr::{Place, Placed};
use sl_gdtf::write::{About, mode_names};
use sl_library::pack::{self, Found};
use sl_show::{Address, FixtureId, FixtureType, Mode, Patch};

use crate::deferred::Chooser;
use crate::fixture_library::same;
use crate::model::{Element, Kind, Show};

/// What the file is called by the dialog, and its extension.
const EXTENSION: &str = "mvr";
/// Types named at most in the message.
const NAMED: usize = 3;

/// The plan as it was when the export was asked.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    fixtures: Vec<OnPlan>,
    types: Vec<Kept>,
    /// Fixtures of the plan that are not in the patch.
    left_out: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct OnPlan {
    number: u32,
    name: String,
    /// Its type, by index in `Plan::types`, and its mode in that type.
    kind: usize,
    mode: usize,
    address: Option<Address>,
    place: Place,
}

/// A type of the plan.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    /// Its index in the patch.
    index: usize,
    fixture_type: FixtureType,
    laser: bool,
}

/// What an export wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exported {
    path: PathBuf,
    fixtures: usize,
    left_out: usize,
    /// Types whose shape softlight made up, « Marque Modèle ».
    simple: Vec<String>,
}

/// Asks where to write the plan: the dialog opens once this frame is drawn
/// (`deferred.rs`), and what happened goes to the status bar. Refused in
/// Live, as every file dialog.
pub fn export_with_dialog(ctx: &egui::Context) {
    crate::deferred::ask(ctx, crate::deferred::Ask::ExportPlan);
}

impl Plan {
    /// The show's fixtures now.
    #[must_use]
    pub fn of(show: &Show, patch: &Patch) -> Self {
        let mut plan = Self { fixtures: Vec::new(), types: Vec::new(), left_out: 0 };
        for (index, element) in show.elements.iter().enumerate() {
            let known = element.fixture.and_then(|id| patch.fixture(FixtureId(id)));
            let Some((fixture, fixture_type)) = known.and_then(|f| Some((f, patch.types.get(f.fixture_type)?))) else {
                plan.left_out += 1;
                continue;
            };
            // Several of the plan may drive one fixture: it is there once.
            if plan.fixtures.iter().any(|f| f.number == fixture.id.0) {
                continue;
            }
            let kind = plan.types.iter().position(|t| t.index == fixture.fixture_type).unwrap_or_else(|| {
                plan.types.push(Kept { index: fixture.fixture_type, fixture_type: fixture_type.clone(), laser: show.is_laser(index) });
                plan.types.len() - 1
            });
            plan.fixtures.push(OnPlan { number: fixture.id.0, name: element.name.clone(), kind, mode: fixture.mode, address: fixture.address, place: place(element, show.stage.size()) });
        }
        plan
    }

    /// Whether there is nothing to export.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fixtures.is_empty()
    }

    /// Asks where, and writes the file there, with the types' own files
    /// from the `libraries` (the user's first). `None` when the user
    /// cancelled.
    // shortcut: every file of the libraries is read, at each export. Fine
    // for a few dozen; past a few hundred, look at the names first.
    pub fn export(&self, chooser: &mut dyn Chooser, libraries: &[&Path]) -> Option<Result<Exported, String>> {
        let path = chooser.save("Plan 3D (MVR)", &[EXTENSION], &format!("plan.{EXTENSION}"))?;
        let path = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION)) { path } else { path.with_extension(EXTENSION) };
        let found: Vec<Found> = libraries.iter().flat_map(|library| pack::list(library).0).collect();
        Some(self.write(&path, &found))
    }

    fn write(&self, path: &Path, found: &[Found]) -> Result<Exported, String> {
        let (bytes, simple) = self.bytes(found)?;
        pack::write_whole(path, &bytes).map_err(|e| e.to_string())?;
        Ok(Exported { path: path.to_owned(), fixtures: self.fixtures.len(), left_out: self.left_out, simple })
    }

    /// The MVR file, and the types whose shape softlight made up.
    fn bytes(&self, found: &[Found]) -> Result<(Vec<u8>, Vec<String>), String> {
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        // The names each type's modes have in its file.
        let mut modes: Vec<Vec<String>> = Vec::new();
        let mut simple = Vec::new();
        for (kind, kept) in self.types.iter().enumerate() {
            let own = found.iter().filter(|f| self.is_served_by(kind, &f.sheet.fixture_type)).find_map(|f| std::fs::read(&f.path).ok());
            if let Some(bytes) = own {
                files.push((free_name(&files, &kept.fixture_type), bytes));
                modes.push(kept.fixture_type.modes.iter().map(|m| m.name.clone()).collect());
            } else {
                let about = About { laser: kept.laser, ..About::default() };
                let bytes = sl_gdtf::write::write(&kept.fixture_type, &about).map_err(|e| e.to_string())?;
                files.push((free_name(&files, &kept.fixture_type), bytes));
                modes.push(mode_names(&kept.fixture_type));
                simple.push(format!("{} {}", kept.fixture_type.manufacturer, kept.fixture_type.name).trim().to_owned());
            }
        }
        let placed: Vec<Placed> = self
            .fixtures
            .iter()
            .filter_map(|f| {
                let (file, mode) = (files.get(f.kind)?.0.clone(), modes.get(f.kind)?.get(f.mode)?.clone());
                Some(Placed { number: f.number, name: f.name.clone(), file, mode, address: f.address, place: f.place })
            })
            .collect();
        let bytes = sl_gdtf::mvr::write(&placed, &files).map_err(|e| e.to_string())?;
        Ok((bytes, simple))
    }

    /// Whether a library's type can stand for the plan's type `kind`: the
    /// same fixture, with every mode the plan uses, channel for channel. A
    /// type corrected in the show would otherwise be lit wrong.
    fn is_served_by(&self, kind: usize, other: &FixtureType) -> bool {
        self.types.get(kind).is_some_and(|kept| {
            let mut used = self.fixtures.iter().filter(|f| f.kind == kind).filter_map(|f| kept.fixture_type.modes.get(f.mode));
            same(&kept.fixture_type, other) && used.all(|mode| other.modes.iter().find(|m| m.name == mode.name).is_some_and(|m| same_channels(m, mode)))
        })
    }
}

/// Whether two modes put the same channels at the same places.
#[must_use]
pub fn same_channels(a: &Mode, b: &Mode) -> bool {
    a.channels.len() == b.channels.len() && a.channels.iter().zip(&b.channels).all(|(a, b)| (&a.attribute, a.offset, a.resolution, a.cell) == (&b.attribute, b.offset, b.resolution, b.cell))
}

/// `name` in plain letters: some programs, BlenderDMX among them, do not
/// find a file of the zip whose name has an accent.
fn plain(name: &str) -> String {
    let letter = |c: char| match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => 'a',
        'ç' => 'c',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' | 'ì' => 'i',
        'ñ' => 'n',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' | 'ø' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        c if c.is_ascii() => c,
        _ => '_',
    };
    let one = |c: char| if c.is_uppercase() && !c.is_ascii() { c.to_lowercase().map(letter).map(|l| l.to_ascii_uppercase()).collect::<String>() } else { letter(c).to_string() };
    name.chars().map(one).collect()
}

/// The usual name of a type's file, a number added if `files` has it.
fn free_name(files: &[(String, Vec<u8>)], fixture_type: &FixtureType) -> String {
    let name = plain(&pack::file_name(fixture_type));
    let taken = |name: &str| files.iter().any(|(n, _)| n.eq_ignore_ascii_case(name));
    let stem = name.strip_suffix(".gdtf").unwrap_or(&name).to_owned();
    std::iter::once(name).chain((2u32..).map(|n| format!("{stem} ({n}).gdtf"))).find(|name| !taken(name)).unwrap_or_default()
}

/// Where a fixture of the plan is in the room: counted from the middle of
/// the front edge of a stage of `stage` metres, on the floor. The 3D view
/// places them the same way (`view_3d/room.rs`).
pub fn place(element: &Element, stage: egui::Vec2) -> Place {
    let (mount, fixed) = (element.mount.repaired(), element.kind == Kind::LedBar);
    Place {
        x: element.pos.x - stage.x / 2.0,
        y: stage.y - element.pos.y,
        height: mount.height,
        turn: if fixed { element.bar.angle } else { mount.turn },
        tilt: if fixed { mount.tilt } else { 0.0 },
        standing: mount.standing,
        reversed: fixed && element.bar.reversed,
    }
}

/// What the status bar says of an export, and whether it is an error.
#[must_use]
pub fn message(exported: &Result<Exported, String>) -> (String, bool) {
    let done = match exported {
        Ok(done) => done,
        Err(e) => return (format!("plan 3D non enregistré : {e}"), true),
    };
    let mut text = format!("Plan 3D enregistré ({}) : {}", counted(done.fixtures), done.path.display());
    if done.left_out > 0 {
        text += &format!(" ; {} hors patch, pas dans le fichier", counted(done.left_out));
    }
    if !done.simple.is_empty() {
        let more = done.simple.len().saturating_sub(NAMED);
        let more = if more > 0 { format!(" et {more} autre(s)") } else { String::new() };
        let named: Vec<&str> = done.simple.iter().take(NAMED).map(String::as_str).collect();
        text += &format!(" ; forme simple pour {}{more} : pour la vraie, mets le GDTF du fabricant dans la bibliothèque de projecteurs", named.join(", "));
    }
    (text, false)
}

fn counted(fixtures: usize) -> String {
    if fixtures == 1 { "1 projecteur".to_owned() } else { format!("{fixtures} projecteurs") }
}

#[cfg(test)]
mod tests;
