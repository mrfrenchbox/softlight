//! softlight's GDTF reader, and writer (`write.rs`). A GDTF file is a zip archive whose
//! `description.xml` describes a fixture type; manufacturers publish them
//! for their fixtures (gdtf-share.com). This reader takes what softlight
//! needs (names, modes, channels, 8/16 bits, resting values, how far and
//! how fast a moving head turns: `motion.rs`) and is
//! tolerant of the older versions most files still use. `mvr.rs` writes a
//! whole plan of fixtures with their GDTF files, for 3D programs.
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
pub mod functions;
pub mod geometry;
pub mod motion;
pub mod mvr;
pub mod wheels;
pub mod write;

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
    let bytes = entry_bytes(&mut archive, &name, MAX_DESCRIPTION_BYTES)?.ok_or(GdtfError::TooLarge)?;
    let xml = String::from_utf8(bytes).map_err(|_| GdtfError::Xml("le texte n'est pas en UTF-8".to_owned()))?;
    // Wheel pictures, by path, whatever the case the archive uses.
    // The archive's names are mapped once, by their lower-case spelling.
    let names: std::collections::HashMap<String, String> = archive.file_names().filter_map(Result::ok).map(|n| (n.to_lowercase(), n.into_owned())).collect();
    let mut media = |path: &str| {
        let found = names.get(&path.to_lowercase())?;
        entry_bytes(&mut archive, found, wheels::MAX_IMAGE_BYTES as u64).ok().flatten()
    };
    // Some editors write a byte-order mark the XML parser does not expect.
    description::parse_with_media(xml.trim_start_matches('\u{feff}'), &mut media)
}

/// The bytes of an archive entry, `None` when it holds more than `limit`.
/// One byte more than allowed is read, which tells a too-big entry from
/// one that just fits, whatever size the archive claims.
fn entry_bytes(archive: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str, limit: u64) -> Result<Option<Vec<u8>>, GdtfError> {
    let entry = archive.by_name(name).map_err(|e| GdtfError::Archive(e.to_string()))?;
    if entry.size() > limit {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    entry.take(limit + 1).read_to_end(&mut bytes).map_err(|e| GdtfError::Archive(e.to_string()))?;
    Ok((bytes.len() as u64 <= limit).then_some(bytes))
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
    fn a_real_beam_gives_its_gobo_pictures_strobe_and_open_shutter() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/gdtf-import/samples/blenderdmx/BlenderDMX@BeskydBeam@version10.gdtf");
        let Ok(d) = read_file(&path) else { return }; // The samples are not in the repository.
        let wheels = &d.fixture_type.wheels;
        assert_eq!(wheels.len(), 2);
        assert_eq!(wheels[0].slots.len(), 12, "Open and 11 gobos");
        assert!(wheels[0].slots[0].image.is_none(), "Open has no picture");
        assert!(wheels[0].slots[1..].iter().all(|s| s.image.as_ref().is_some_and(|i| i.0.starts_with(b"\x89PNG"))), "the PNG files of wheels/");
        let mode = &d.fixture_type.modes[0];
        let gobo = mode.channel(&sl_show::Attribute::Gobo1).unwrap();
        let index = &gobo.functions.all()[0];
        assert_eq!((index.wheel, index.sets.len()), (Some(0), 12));
        assert_eq!((index.sets[3].name.as_str(), index.sets[3].slot), ("Gobo 3", Some(3)));
        let shutter = mode.channel(&sl_show::Attribute::Shutter).unwrap();
        let strobe = shutter.functions.all().iter().find(|f| f.attribute == "Shutter1Strobe").unwrap();
        assert_eq!((strobe.unit, strobe.physical), (sl_show::functions::Unit::Frequency, sl_show::functions::Span::new(0.3, 20.0)));
        assert!(shutter.functions.all().iter().flat_map(|f| &f.sets).any(|s| s.name == "Open"));
    }

    /// The hand-written file of the user's Varytec Hero Spot 90, in the
    /// repository.
    fn hero_spot() -> Description {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gdtf-a-tester/Varytec@Hero Spot 90@softlight.gdtf");
        read_file(&path).unwrap()
    }

    #[test]
    fn the_hero_spot_has_every_named_range_of_its_manual() {
        use sl_show::Attribute as A;
        let d = hero_spot();
        assert!(d.warnings.is_empty(), "{:?}", d.warnings);
        let mode = d.fixture_type.modes.iter().find(|m| m.name == "16 canaux").unwrap();
        let names = |attribute: A| -> Vec<String> { mode.channel(&attribute).unwrap().functions.all().iter().flat_map(|f| f.sets.iter().map(|s| s.name.clone())).collect() };
        let colours = names(A::ColorWheel);
        assert_eq!(&colours[..3], ["Blanc", "Blanc + rouge", "Rouge"]);
        assert!(colours.contains(&"Violet".to_owned()));
        assert_eq!(names(A::Gobo2).len(), 9, "open and 8 fixed gobos");
        assert_eq!(names(A::Gobo1).len(), 7, "open and 6 rotating gobos");
        let wheel = &d.fixture_type.wheels[0];
        let red = wheel.slots.iter().find(|s| s.name == "Rouge").and_then(|s| s.color).unwrap();
        assert!(red[0] > 200 && red[1] < 80, "{red:?}");
        let reset = mode.channel(&A::Control).unwrap().functions.all().iter().find(|f| f.name == "Reset").unwrap();
        assert_eq!((reset.range.from / 257, reset.range.to / 257), (250, 255));
        let strobe = mode.channel(&A::Shutter).unwrap().functions.all().iter().find(|f| f.attribute == "Shutter1Strobe").unwrap();
        assert_eq!((strobe.range.from / 257, strobe.range.to / 257, strobe.unit), (5, 250, sl_show::functions::Unit::Frequency));
    }

    #[test]
    fn something_that_is_not_gdtf_is_refused() {
        assert!(matches!(read_bytes(b"not a zip"), Err(GdtfError::Archive(_))));
    }
}
