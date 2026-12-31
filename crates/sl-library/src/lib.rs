//! softlight's fixture library: where fixture types come from besides the
//! show itself. One file per type, in GDTF (`sl-gdtf`), gathered in packs
//! (`pack.rs`: a folder or a zip with a card saying who made it, under
//! which licence, and whether it was tried on the real fixture); and the
//! sheets of two free libraries, read and turned into softlight's types:
//! the Open Fixture Library (`open_fixture_library.rs`) and QLC+
//! (`qlc.rs`). softlight ships none of their sheets.
//!
//! Called by the application's add dialog and fixture editor, away from
//! the window's thread (files may be slow), and by `sl-test`. Everything
//! read is bounded in size; a sheet that is odd gives warnings in French.

use std::path::Path;

use sl_show::fixture_type::Mode;
use sl_show::FixtureType;

/// What a channel does along its course.
pub mod course;
/// A type being made or corrected.
pub mod draft;
/// What channels are for, in French.
pub mod names;
/// The Open Fixture Library's sheets.
pub mod open_fixture_library;
/// Packs of types.
pub mod pack;
/// QLC+'s fixture definitions.
pub mod qlc;
/// Changing a channel's course.
pub mod ranges;

/// The maker's name when a sheet does not say.
pub const UNKNOWN_MAKER: &str = "Inconnu";
/// Largest sheet read, in bytes: the biggest known are ten times smaller.
const MAX_SHEET_BYTES: u64 = 8 * 1024 * 1024;

/// A fixture type read from a file, whatever its format.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub fixture_type: FixtureType,
    /// The sheet says it is a laser.
    pub laser: bool,
    /// How far and how fast it turns, when the file says.
    pub motion: sl_gdtf::motion::Motion,
    /// What was skipped or changed, in French, one line each.
    pub warnings: Vec<String>,
}

/// Why a file or a pack cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryError {
    /// The file or folder could not be read or written.
    Io(String),
    /// Its content is not what it should be, said in French.
    Unreadable(String),
    /// Not a kind of file softlight reads.
    UnknownFormat,
    /// Bigger than anything real.
    TooLarge,
}

impl std::fmt::Display for LibraryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "lecture ou écriture impossible : {e}"),
            Self::Unreadable(why) => write!(f, "{why}"),
            Self::UnknownFormat => write!(f, "ce n'est ni un fichier GDTF, ni une fiche Open Fixture Library (.json), ni une fiche QLC+ (.qxf)"),
            Self::TooLarge => write!(f, "fichier trop gros pour une fiche de projecteur"),
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<sl_gdtf::GdtfError> for LibraryError {
    fn from(e: sl_gdtf::GdtfError) -> Self {
        Self::Unreadable(e.to_string())
    }
}

/// The kinds of files a type can be read from, by their extension.
pub const EXTENSIONS: [&str; 3] = ["gdtf", "json", "qxf"];

/// Reads a fixture type from a GDTF file, an Open Fixture Library sheet or
/// a QLC+ definition.
pub fn read_file(path: &Path) -> Result<Sheet, LibraryError> {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    match extension.as_str() {
        "gdtf" => Ok(of_gdtf(sl_gdtf::read_file(path)?)),
        "json" => {
            // The library files each maker's sheets in a folder.
            let folder = path.parent().and_then(Path::file_name).and_then(|f| f.to_str());
            open_fixture_library::parse(&text(path)?, folder)
        }
        "qxf" => qlc::parse(&text(path)?),
        _ => Err(LibraryError::UnknownFormat),
    }
}

/// What a GDTF file gave, as a sheet.
#[must_use]
pub fn of_gdtf(read: sl_gdtf::Description) -> Sheet {
    Sheet { fixture_type: read.fixture_type, laser: read.laser, motion: read.motion, warnings: read.warnings }
}

fn text(path: &Path) -> Result<String, LibraryError> {
    use std::io::Read;
    let io = |e: std::io::Error| LibraryError::Io(e.to_string());
    let mut bytes = Vec::new();
    std::fs::File::open(path).map_err(io)?.take(MAX_SHEET_BYTES + 1).read_to_end(&mut bytes).map_err(io)?;
    if bytes.len() as u64 > MAX_SHEET_BYTES {
        return Err(LibraryError::TooLarge);
    }
    String::from_utf8(bytes).map_err(|_| LibraryError::Unreadable("le texte de la fiche n'est pas en UTF-8".to_owned()))
}

/// Keeps a mode read from a sheet if softlight can offer it; else says why
/// not.
fn keep_mode(mode: Mode, modes: &mut Vec<Mode>, warnings: &mut Vec<String>) {
    let why = if mode.channels.is_empty() { Some("aucun canal".to_owned()) } else { mode.check().err().map(|e| e.to_string()) };
    match why {
        None => modes.push(mode),
        Some(why) => warnings.push(format!("mode « {} » : {why}, mode non proposé", mode.name)),
    }
}

/// The sheet of a type read from another program's file. It is written in
/// GDTF and read back, so what the user tries is what the library keeps.
fn finish(fixture_type: FixtureType, laser: bool, mut warnings: Vec<String>) -> Result<Sheet, LibraryError> {
    if fixture_type.modes.is_empty() {
        let why = if warnings.is_empty() { "aucun mode DMX".to_owned() } else { warnings.join(" ; ") };
        return Err(LibraryError::Unreadable(format!("aucun mode utilisable dans la fiche : {why}")));
    }
    let written = sl_gdtf::write::write(&fixture_type, &sl_gdtf::write::About { laser, ..Default::default() })?;
    let read = sl_gdtf::read_bytes(&written)?;
    warnings.extend(read.warnings);
    Ok(Sheet { fixture_type: read.fixture_type, laser: read.laser, motion: read.motion, warnings })
}

/// « Lyre (3 modes, de 9 à 16 canaux) »: what a list says of a type.
#[must_use]
pub fn summary(fixture_type: &FixtureType) -> String {
    let counts = || fixture_type.modes.iter().map(Mode::footprint);
    let (least, most) = (counts().min().unwrap_or(0), counts().max().unwrap_or(0));
    let channels = if least == most { format!("{most} canaux") } else { format!("de {least} à {most} canaux") };
    match fixture_type.modes.len() {
        1 => channels,
        n => format!("{n} modes, {channels}"),
    }
}

/// « #ff8000 », « ff8000 » or « #f80 » as a colour.
#[must_use]
pub fn hex_color(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().trim_start_matches('#');
    let digit = |i: usize| digits.chars().nth(i)?.to_digit(16);
    let byte = |high: usize, low: usize| u8::try_from(digit(high)? * 16 + digit(low)?).ok();
    match digits.chars().count() {
        3 => Some([byte(0, 0)?, byte(1, 1)?, byte(2, 2)?]),
        6 => Some([byte(0, 1)?, byte(2, 3)?, byte(4, 5)?]),
        // Qt writes the transparency first.
        8 => Some([byte(2, 3)?, byte(4, 5)?, byte(6, 7)?]),
        _ => None,
    }
}


#[cfg(test)]
mod trial;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_in_every_way_they_are_written() {
        assert_eq!(hex_color("#ff8000"), Some([255, 128, 0]));
        assert_eq!((hex_color("f80"), hex_color("#80ff8000")), (Some([255, 136, 0]), Some([255, 128, 0])));
        assert_eq!((hex_color("rouge"), hex_color("#ff80"), hex_color("")), (None, None, None));
    }

    #[test]
    fn files_of_other_kinds_are_refused_by_name() {
        assert_eq!(read_file(Path::new("/nulle/part/photo.png")), Err(LibraryError::UnknownFormat));
        assert!(matches!(read_file(Path::new("/nulle/part/lyre.qxf")), Err(LibraryError::Io(_))));
    }
}
