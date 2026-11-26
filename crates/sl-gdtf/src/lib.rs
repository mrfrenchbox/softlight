//! softlight's GDTF reader. A GDTF file is a zip archive whose
//! `description.xml` describes a fixture type; manufacturers publish them
//! for their fixtures (gdtf-share.com). This reader takes what softlight
//! needs (names, modes, channels, 8/16 bits, resting values, how far and
//! how fast a moving head turns: `motion.rs`) and is
//! tolerant of the older versions most files still use.
//!
//! Called on the window's thread when the user picks a file with the add
//! dialog's GDTF button (`apps/softlight/src/add_fixtures.rs`,
//! `import_gdtf`), and by `sl-test lire-gdtf`. It blocks while it reads
//! the whole file into memory and unzips `description.xml`: a fraction of
//! a second for a usual file of a few megabytes; the size limits below
//! bound the worst case.

pub mod attributes;
pub mod cells;
pub mod description;
pub mod geometry;
pub mod motion;

use std::io::{Cursor, Read};
use std::path::Path;

pub use description::Description;

/// Largest description read, to refuse absurd files early.
const MAX_DESCRIPTION_BYTES: u64 = 16 * 1024 * 1024;
/// Largest GDTF file opened (3D models and pictures included; real files
/// are a few megabytes).
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// Reasons of refused modes a message shows at most.
const SHOWN_REASONS: usize = 3;

/// Why a GDTF file cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GdtfError {
    /// The file could not be read (missing, no access…).
    Io(String),
    /// Not a zip archive, or a damaged one.
    Archive(String),
    /// Bigger than any real fixture file.
    TooLarge,
    /// The archive holds no `description.xml`.
    NoDescription,
    /// `description.xml` is not valid UTF-8 XML.
    Xml(String),
    /// The XML has no `FixtureType` element.
    NoFixtureType,
    /// No DMX mode softlight can offer: none at all, or every one refused,
    /// with the reason of each.
    NoModes(Vec<String>),
}

impl std::fmt::Display for GdtfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "lecture impossible : {e}"),
            Self::Archive(e) => write!(f, "ce n'est pas un fichier GDTF valide (archive) : {e}"),
            Self::TooLarge => write!(f, "fichier trop gros pour être un fichier GDTF"),
            Self::NoDescription => write!(f, "le fichier GDTF ne contient pas de description.xml"),
            Self::Xml(e) => write!(f, "description.xml illisible : {e}"),
            Self::NoFixtureType => write!(f, "aucun type de projecteur dans le fichier"),
            Self::NoModes(refused) if refused.is_empty() => write!(f, "aucun mode DMX dans le fichier"),
            Self::NoModes(refused) => write!(f, "aucun mode DMX utilisable dans le fichier : {}", refused.iter().take(SHOWN_REASONS).cloned().collect::<Vec<_>>().join(" ; ")),
        }
    }
}

impl std::error::Error for GdtfError {}

/// Reads a GDTF file from disk, whole, then as [`read_bytes`] does.
pub fn read_file(path: &Path) -> Result<Description, GdtfError> {
    let size = std::fs::metadata(path).map_err(|e| GdtfError::Io(e.to_string()))?.len();
    if size > MAX_FILE_BYTES {
        return Err(GdtfError::TooLarge);
    }
    let bytes = std::fs::read(path).map_err(|e| GdtfError::Io(e.to_string()))?;
    read_bytes(&bytes)
}

/// Reads a GDTF file from its bytes.
pub fn read_bytes(bytes: &[u8]) -> Result<Description, GdtfError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| GdtfError::Archive(e.to_string()))?;
    let name = archive
        .file_names()
        .filter_map(Result::ok)
        .find(|n| n.eq_ignore_ascii_case("description.xml"))
        .map(std::borrow::Cow::into_owned)
        .ok_or(GdtfError::NoDescription)?;
    let entry = archive.by_name(&name).map_err(|e| GdtfError::Archive(e.to_string()))?;
    if entry.size() > MAX_DESCRIPTION_BYTES {
        return Err(GdtfError::TooLarge);
    }
    // One byte more than allowed tells a too-big entry from one that just
    // fits, whatever size the archive claims.
    let mut bytes = Vec::new();
    entry.take(MAX_DESCRIPTION_BYTES + 1).read_to_end(&mut bytes).map_err(|e| GdtfError::Archive(e.to_string()))?;
    if bytes.len() as u64 > MAX_DESCRIPTION_BYTES {
        return Err(GdtfError::TooLarge);
    }
    let xml = String::from_utf8(bytes).map_err(|_| GdtfError::Xml("le texte n'est pas en UTF-8".to_owned()))?;
    // Some editors write a byte-order mark the XML parser does not expect.
    description::parse(xml.trim_start_matches('\u{feff}'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Manufacturers' files gathered during the spikes: not in the
    /// repository (licences), read when present.
    fn sample_files() -> Vec<PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/gdtf-import");
        let mut files = vec![root.join("Generic@RGBW8@test.gdtf")];
        for dir in ["samples/blenderdmx", "samples/capture-demo"] {
            if let Ok(entries) = std::fs::read_dir(root.join(dir)) {
                files.extend(entries.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "gdtf")));
            }
        }
        files.into_iter().filter(|p| p.exists()).collect()
    }

    #[test]
    fn every_real_file_gathered_so_far_is_read() {
        let files = sample_files();
        assert!(!files.is_empty(), "the generic test file is in the repository");
        for file in files {
            let d = read_file(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            assert!(!d.fixture_type.modes.is_empty(), "{}", file.display());
            assert!(d.fixture_type.modes.iter().all(|m| m.footprint() > 0 && m.footprint() <= 512), "{}", file.display());
        }
    }

    #[test]
    fn the_generic_rgbw_file_gives_four_colour_channels() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/gdtf-import/Generic@RGBW8@test.gdtf");
        let d = read_file(&root).unwrap();
        let mode = &d.fixture_type.modes[0];
        assert_eq!(mode.footprint(), 4);
        assert!(mode.channel(&sl_show::Attribute::White).is_some());
    }

    #[test]
    fn something_that_is_not_gdtf_is_refused() {
        assert!(matches!(read_bytes(b"not a zip"), Err(GdtfError::Archive(_))));
    }
}
