//! Packs: fixture types gathered to be shared, as a folder or a zip of
//! GDTF files with a card, `pack.json`, that says who made them, under
//! which licence, and whether they were tried on the real fixtures. The
//! user's library is such a folder too, holding loose files and packs.
//!
//! Files that come from elsewhere are only copied when softlight can read
//! them, under a name made here, never the archive's own path: a pack
//! cannot write outside its folder. Nothing is ever overwritten but on
//! request (`Existing::Replace`).
//!
//! Called by the application away from the window's thread (`deferred.rs`):
//! these functions read and write files, and block.

use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sl_show::FixtureType;

use crate::course::short;
use crate::{LibraryError, Sheet};

/// The card's file name in a pack.
pub const CARD: &str = "pack.json";
/// The card's format; a later one is read as far as it is understood.
const FORMAT: u32 = 1;
/// Types a pack can hold, and bytes of all its files together.
const MAX_TYPES: usize = 256;
const MAX_BYTES: u64 = 512 * 1024 * 1024;
/// Largest card, in bytes.
const MAX_CARD_BYTES: u64 = 64 * 1024;
/// Folders inside folders looked into.
const MAX_DEPTH: usize = 3;
/// Characters of a file's name, its extension aside.
const MAX_FILE_NAME: usize = 100;

/// Who made a pack, and what it is worth.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    /// The card's format (`FORMAT`).
    pub format: u32,
    pub name: String,
    pub author: String,
    /// « CC0-1.0 », « CC-BY-4.0 »…
    pub licence: String,
    pub description: String,
    /// Tried on the real fixtures.
    pub tested: bool,
}

/// A type of a pack or of the library, with its file as it was.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub sheet: Sheet,
    /// The GDTF file's bytes.
    pub file: Vec<u8>,
}

/// A pack read.
#[derive(Debug, Clone, PartialEq)]
pub struct Pack {
    pub card: Card,
    pub entries: Vec<Entry>,
    /// Files left out, in French, one line each.
    pub warnings: Vec<String>,
}

fn io(e: std::io::Error) -> LibraryError {
    LibraryError::Io(e.to_string())
}

fn zipped(e: impl std::fmt::Display) -> LibraryError {
    LibraryError::Unreadable(format!("ce n'est pas un pack valide (archive) : {e}"))
}

/// Reads a pack: a folder, or a zip.
pub fn read(path: &Path) -> Result<Pack, LibraryError> {
    let named = path.file_stem().and_then(|n| n.to_str()).unwrap_or("Pack").to_owned();
    let files = if path.is_dir() { folder_files(path)? } else { zip_files(path)? };
    let mut pack = Pack { card: Card { name: short(&named), ..Card::default() }, entries: Vec::new(), warnings: Vec::new() };
    for (name, bytes) in files {
        if name == CARD {
            match card(&bytes) {
                Ok(card) => pack.card = Card { name: if card.name.trim().is_empty() { pack.card.name } else { card.name }, ..card },
                Err(why) => pack.warnings.push(format!("carte du pack illisible : {why}")),
            }
            continue;
        }
        match sl_gdtf::read_bytes(&bytes) {
            Ok(read) => pack.entries.push(Entry { sheet: crate::of_gdtf(read), file: bytes }),
            Err(why) => pack.warnings.push(format!("« {name} » : {why}")),
        }
    }
    if pack.entries.is_empty() {
        let why = if pack.warnings.is_empty() { String::new() } else { format!(" ({})", pack.warnings.join(" ; ")) };
        return Err(LibraryError::Unreadable(format!("aucun projecteur (.gdtf) lisible dans ce pack{why}")));
    }
    Ok(pack)
}

/// The text fields of a card, brought to what a screen can hold.
fn card(bytes: &[u8]) -> Result<Card, serde_json::Error> {
    let read: Card = serde_json::from_slice(bytes)?;
    let long = |text: &str| text.trim().chars().take(1000).collect::<String>();
    Ok(Card { name: short(&read.name), author: short(&read.author), licence: short(&read.licence), description: long(&read.description), ..read })
}

/// Whether a file of a pack counts: its card, or a type.
fn wanted(name: &str) -> bool {
    name == CARD || (Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case("gdtf")) && !name.starts_with('.'))
}

/// Reads `source` whole, taking its bytes off what is left of `budget`.
fn taken(source: impl Read, name: &str, budget: &mut u64) -> Result<Vec<u8>, LibraryError> {
    let limit = if name == CARD { MAX_CARD_BYTES.min(*budget) } else { *budget };
    let mut bytes = Vec::new();
    source.take(limit + 1).read_to_end(&mut bytes).map_err(io)?;
    let count = bytes.len() as u64;
    if count > limit {
        return Err(LibraryError::TooLarge);
    }
    *budget -= count;
    Ok(bytes)
}

fn too_many() -> LibraryError {
    LibraryError::Unreadable(format!("plus de {MAX_TYPES} projecteurs dans ce pack"))
}

fn folder_files(folder: &Path) -> Result<Vec<(String, Vec<u8>)>, LibraryError> {
    let mut budget = MAX_BYTES;
    let mut files = Vec::new();
    for path in paths(folder, MAX_DEPTH)? {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
        // A pack inside this one keeps its card for itself.
        if name == CARD && path.parent() != Some(folder) {
            continue;
        }
        if files.len() > MAX_TYPES {
            return Err(too_many());
        }
        let bytes = taken(std::fs::File::open(&path).map_err(io)?, &name, &mut budget)?;
        files.push((name, bytes));
    }
    Ok(files)
}

/// The files that count in a folder and the folders inside it, by name.
/// Links are not followed.
fn paths(folder: &Path, depth: usize) -> Result<Vec<PathBuf>, LibraryError> {
    let mut entries: Vec<std::fs::DirEntry> = std::fs::read_dir(folder).map_err(io)?.filter_map(Result::ok).collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    let mut found = Vec::new();
    for entry in entries {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_file() && entry.file_name().to_str().is_some_and(wanted) {
            found.push(entry.path());
        } else if kind.is_dir() && depth > 0 {
            // A folder that cannot be opened hides no other.
            found.extend(paths(&entry.path(), depth - 1).unwrap_or_default());
        }
    }
    Ok(found)
}

fn zip_files(path: &Path) -> Result<Vec<(String, Vec<u8>)>, LibraryError> {
    if std::fs::metadata(path).map_err(io)?.len() > MAX_BYTES {
        return Err(LibraryError::TooLarge);
    }
    let bytes = std::fs::read(path).map_err(io)?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(zipped)?;
    let mut budget = MAX_BYTES;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(zipped)?;
        let whole = entry.name().map_err(zipped)?.replace('\\', "/");
        let name = whole.rsplit('/').next().unwrap_or_default().to_owned();
        // macOS adds a shadow of every file.
        let shadow = whole.starts_with("__MACOSX/");
        let second_card = name == CARD && files.iter().any(|(n, _)| n == CARD);
        if entry.is_dir() || shadow || second_card || !wanted(&name) {
            continue;
        }
        if files.len() > MAX_TYPES {
            return Err(too_many());
        }
        let bytes = taken(entry, &name, &mut budget)?;
        files.push((name, bytes));
    }
    Ok(files)
}

/// The zip of a pack: its card, and each type's GDTF file.
pub fn zip(card: &Card, files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, LibraryError> {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let text = card_text(card)?;
    let mut names: Vec<String> = Vec::new();
    for (name, bytes) in std::iter::once((CARD.to_owned(), text.as_bytes())).chain(files.iter().map(|(n, b)| (n.clone(), b.as_slice()))) {
        let name = free_name(&name, |n| names.iter().any(|known| known.eq_ignore_ascii_case(n)));
        archive.start_file(name.as_str(), options).map_err(zipped)?;
        archive.write_all(bytes).map_err(io)?;
        names.push(name);
    }
    Ok(archive.finish().map_err(zipped)?.into_inner())
}

fn card_text(card: &Card) -> Result<String, LibraryError> {
    let text = serde_json::to_string_pretty(&Card { format: FORMAT, ..card.clone() }).map_err(|e| LibraryError::Io(e.to_string()))?;
    Ok(text + "\n")
}

/// Puts a pack in the library: a folder of its own, with its card and its
/// types. Returns that folder.
pub fn install(library: &Path, pack: &Pack) -> Result<PathBuf, LibraryError> {
    std::fs::create_dir_all(library).map_err(io)?;
    let folder = library.join(free_name(&safe_name(&pack.card.name), |n| library.join(n).exists()));
    std::fs::create_dir(&folder).map_err(io)?;
    write_whole(&folder.join(CARD), card_text(&pack.card)?.as_bytes())?;
    for entry in &pack.entries {
        save(&folder, &file_name(&entry.sheet.fixture_type), &entry.file, Existing::Keep)?;
    }
    Ok(folder)
}

/// What an import put in the library.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    /// The types, « Marque Modèle ».
    pub names: Vec<String>,
    /// What was skipped or changed, in French, one line each.
    pub warnings: Vec<String>,
}

/// Puts a file or a folder in the library: a pack (folder or zip), or one
/// type. A maker's GDTF file is kept as it is; a sheet of another program
/// is written in GDTF.
pub fn import(library: &Path, path: &Path) -> Result<Imported, LibraryError> {
    let named = |t: &FixtureType| format!("{} {}", t.manufacturer, t.name);
    if path.is_dir() || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        let pack = read(path)?;
        install(library, &pack)?;
        let odd = pack.entries.iter().flat_map(|e| e.sheet.warnings.iter().map(|w| format!("{} : {w}", named(&e.sheet.fixture_type))));
        return Ok(Imported { names: pack.entries.iter().map(|e| named(&e.sheet.fixture_type)).collect(), warnings: pack.warnings.iter().cloned().chain(odd).collect() });
    }
    let sheet = crate::read_file(path)?;
    let bytes = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gdtf")) {
        std::fs::read(path).map_err(io)?
    } else {
        sl_gdtf::write::write(&sheet.fixture_type, &sl_gdtf::write::About { laser: sheet.laser, motion: sheet.motion, ..Default::default() })?
    };
    save(library, &file_name(&sheet.fixture_type), &bytes, Existing::Keep)?;
    Ok(Imported { names: vec![named(&sheet.fixture_type)], warnings: sheet.warnings })
}

/// The zip of a pack made of files of the library.
pub fn gather(card: &Card, paths: &[PathBuf]) -> Result<Vec<u8>, LibraryError> {
    let named = |path: &PathBuf| Ok((path.file_name().and_then(|n| n.to_str()).unwrap_or("projecteur.gdtf").to_owned(), std::fs::read(path).map_err(io)?));
    zip(card, &paths.iter().map(named).collect::<Result<Vec<_>, LibraryError>>()?)
}

/// What to do with a file already there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Existing {
    /// Keep it: the new one gets a number (« Lyre (2).gdtf »).
    Keep,
    /// Replace it; the first one there was stays beside it (`set_aside`).
    Replace,
}

/// The end of a file kept but no longer read.
const ASIDE: &str = "ancien";

/// Where a type's file is kept once replaced or taken out of the library.
fn aside(path: &Path) -> PathBuf {
    path.with_extension(format!("gdtf.{ASIDE}"))
}

/// Takes a type's file out of the library: it stays in its folder under
/// another name, never read again. Returns where.
pub fn set_aside(path: &Path) -> Result<PathBuf, LibraryError> {
    let to = (1u32..).map(|n| if n == 1 { aside(path) } else { path.with_extension(format!("gdtf.{ASIDE}{n}")) }).find(|to| !to.exists());
    let to = to.unwrap_or_else(|| aside(path));
    std::fs::rename(path, &to).map_err(io)?;
    Ok(to)
}

/// Writes a type's file in a folder of the library; returns its path.
pub fn save(folder: &Path, name: &str, bytes: &[u8], existing: Existing) -> Result<PathBuf, LibraryError> {
    std::fs::create_dir_all(folder).map_err(io)?;
    let path = match existing {
        Existing::Keep => folder.join(free_name(name, |n| folder.join(n).exists())),
        Existing::Replace => folder.join(name),
    };
    // The first one alone: the maker's own file, often, which the next
    // savings must not push out.
    if path.exists() && !aside(&path).exists() {
        std::fs::copy(&path, aside(&path)).map_err(io)?;
    }
    write_whole(&path, bytes)?;
    Ok(path)
}

/// Writes a file whole or not at all: beside it first, then in its place.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), LibraryError> {
    let beside = path.with_extension("ecriture");
    let written = std::fs::File::create(&beside).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    written.and_then(|()| std::fs::rename(&beside, path)).map_err(|e| {
        // Nothing else to do if the leftover cannot be removed either.
        let _ = std::fs::remove_file(&beside);
        io(e)
    })
}

/// A type found in the library.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    /// The card of its pack; `None` for a loose file.
    pub pack: Option<Card>,
    pub sheet: Sheet,
}

/// Every type of the library, by maker then name, and what could not be
/// read. A library that does not exist yet is empty.
pub fn list(library: &Path) -> (Vec<Found>, Vec<String>) {
    let mut found = Vec::new();
    let mut warnings = Vec::new();
    let paths = if library.is_dir() { paths(library, MAX_DEPTH) } else { Ok(Vec::new()) };
    let paths = paths.unwrap_or_else(|why| {
        warnings.push(why.to_string());
        Vec::new()
    });
    let cards: Vec<(PathBuf, Card)> = paths.iter().filter(|p| p.file_name().is_some_and(|n| n == CARD)).filter_map(|p| Some((p.parent()?.to_path_buf(), card(&std::fs::read(p).ok()?).ok()?))).collect();
    for path in paths.iter().filter(|p| p.file_name().is_some_and(|n| n != CARD)) {
        match sl_gdtf::read_file(path) {
            Ok(read) => {
                let pack = cards.iter().find(|(folder, _)| path.starts_with(folder)).map(|(_, card)| card.clone());
                found.push(Found { path: path.clone(), pack, sheet: crate::of_gdtf(read) });
            }
            Err(why) => warnings.push(format!("« {} » : {why}", path.file_name().and_then(|n| n.to_str()).unwrap_or_default())),
        }
    }
    let key = |f: &Found| (f.sheet.fixture_type.manufacturer.to_lowercase(), f.sheet.fixture_type.name.to_lowercase());
    found.sort_by_key(key);
    (found, warnings)
}

/// The usual name of a GDTF file: « Marque@Modèle.gdtf ».
#[must_use]
pub fn file_name(fixture_type: &FixtureType) -> String {
    format!("{}.gdtf", safe_name(&format!("{}@{}", fixture_type.manufacturer, fixture_type.name)))
}

/// A name every system accepts for a file or a folder.
#[must_use]
pub fn safe_name(name: &str) -> String {
    let kept: String = name.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c }).take(MAX_FILE_NAME).collect();
    let kept = kept.trim_matches(|c: char| c == '.' || c.is_whitespace());
    // Names Windows keeps for itself, whatever follows the dot.
    let start = kept.split('.').next().unwrap_or_default().to_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&start.as_str()) || (start.chars().count() == 4 && (start.starts_with("COM") || start.starts_with("LPT")));
    match kept {
        "" => "Sans nom".to_owned(),
        _ if reserved => format!("_{kept}"),
        _ => kept.to_owned(),
    }
}

/// `name`, or the same with a number when it is taken: « Lyre (2).gdtf ».
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case("gdtf") => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    let numbered = std::iter::once(name.to_owned()).chain((2u32..).map(|n| format!("{stem} ({n}){extension}")));
    numbered.into_iter().find(|n| !taken(n)).unwrap_or_else(|| name.to_owned())
}

#[cfg(test)]
mod tests;
