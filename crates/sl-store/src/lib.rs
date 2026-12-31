//! softlight show files. A show is one SQLite file marked as softlight's
//! and carrying its format version: a file from a newer softlight is
//! refused with a clear message, a damaged or foreign one is refused,
//! never half-read. Saving writes a complete new file next to the old one,
//! then swaps them: after a crash or a full disk there is the old show or
//! the new one, never a half-written show.
//!
//! Called by the window's session (`apps/softlight/src/session.rs`), on
//! the window's thread: `load` when a show or a recovery copy is opened,
//! `save` on Ctrl+S or "save as", and for the recovery copy (at most once
//! a minute when something changed, and at exit). A save blocks until the
//! new file is on the disk (full sync, F_FULLFSYNC on macOS), and up to
//! half a second more while another program holds the old file.

mod details;
mod file;
pub mod names;
mod read;
mod routes;
mod write;

use std::collections::BTreeMap;
use std::path::Path;

use sl_show::ShowData;

/// Everything a show file holds: the patch and its values, plus named
/// parts kept as text by the application (the canvas with its surfaces,
/// media and outputs…), each part versioned by whoever writes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShowFile {
    /// The patch, values, master and destinations (`sl-show`).
    pub data: ShowData,
    /// Text parts by name (the window's canvas is one): written as given,
    /// all read back.
    pub parts: BTreeMap<String, String>,
}

/// Version of the file format this softlight writes and reads.
/// 1: patch, values, network destinations, parts.
/// 2: adds the USB DMX destinations (`usb_routes`). Format 1 files still
/// open (they have no USB destination); an older softlight refuses format
/// 2 files instead of dropping their USB destinations on the next save.
/// 3: adds the cell (pixel) of each channel and of each value (`cell`
/// columns). Formats 1 and 2 still open, every channel and value on the
/// whole fixture (cell 0); an older softlight refuses format 3 files
/// instead of reading a pixel bar as one cell.
/// 4: adds what GDTF files say beyond the channels: each channel's
/// functions and named ranges, each type's wheels with their slots'
/// names, colours and pictures (`details.rs`). Formats 1 to 3 still open,
/// their types without them (they work as before); an older softlight
/// refuses format 4 files instead of dropping them on the next save.
pub const SCHEMA_VERSION: i64 = 5;

/// The first format with USB destinations.
pub(crate) const USB_ROUTES_SINCE: i64 = 2;

/// The first format with the cells of channels and values.
pub(crate) const CELLS_SINCE: i64 = 3;

/// The first format with channel functions and wheels.
pub(crate) const DETAILS_SINCE: i64 = 4;

/// The first format where a fine channel may sit apart from its coarse one.
pub(crate) const FINE_SLOTS_SINCE: i64 = 5;

/// Marks a SQLite file as a softlight show ("SLSH").
pub const APPLICATION_ID: i32 = 0x534C_5348;

/// Why a show cannot be saved or opened.
#[derive(Debug)]
pub enum StoreError {
    /// Disk, lock or other database trouble.
    Sqlite(rusqlite::Error),
    /// A file could not be renamed, removed or its folder made.
    Io(std::io::Error),
    /// Written by a newer softlight.
    TooNew(i64),
    /// Not a softlight show.
    NotAShow,
    /// A softlight show whose content is damaged or breaks the patch's
    /// rules (hand edits, a damaged disk).
    Invalid(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(e) => write!(f, "fichier de show inaccessible : {e}"),
            Self::Io(e) => write!(f, "écriture ou lecture impossible : {e}"),
            Self::TooNew(v) => write!(f, "ce show vient d'une version plus récente de softlight (format {v}) : mets softlight à jour pour l'ouvrir"),
            Self::NotAShow => write!(f, "ce fichier n'est pas un show softlight"),
            Self::Invalid(e) => write!(f, "show endommagé : {e}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Saves a show to `path`, replacing it only once the new file is complete.
/// Blocks until it is on the disk.
pub fn save(path: &Path, show: &ShowFile) -> Result<(), StoreError> {
    file::replace_with(path, |db| write::write(db, show))
}

/// Opens a show file.
pub fn load(path: &Path) -> Result<ShowFile, StoreError> {
    read::load(path)
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;
    use rusqlite::Connection;
    use sl_dmx::artnet::PortAddress;
    use sl_dmx::sacn::SacnUniverse;
    use sl_engine::{BoxId, Family, Route, Target, UsbRoute};
    use sl_show::{Address, Attribute, Fixture, FixtureId, OutputSettings, Patch, Position, Values};

    fn show() -> ShowFile {
        let parts = BTreeMap::from([("canevas".to_owned(), r#"{"format":1,"surfaces":["Mur « jardin »"]}"#.to_owned())]);
        ShowFile { data: data(), parts }
    }

    fn data() -> ShowData {
        let mut patch = Patch { types: sl_show::builtin::types(), fixtures: Vec::new() };
        let position = Position { x: -2.5, y: 1.25 };
        patch.fixtures.push(Fixture { id: FixtureId(101), name: "Lyre jardin".to_owned(), fixture_type: sl_show::builtin::MOVING_HEAD, mode: 0, address: Some(Address { universe: 1, channel: 1 }), position });
        patch.fixtures.push(Fixture { id: FixtureId(201), name: "Barre".to_owned(), fixture_type: sl_show::builtin::RGB, mode: 0, address: None, position: Position::default() });
        patch.fixtures.push(Fixture { id: FixtureId(301), name: "Pixels".to_owned(), fixture_type: sl_show::builtin::LED_BAR_RGB_8, mode: 1, address: None, position: Position::default() });
        let mut values = Values::default();
        values.set(FixtureId(101), Attribute::Pan, Some(0.25));
        values.set(FixtureId(201), Attribute::Other("Blade1A".to_owned()), Some(1.0));
        values.set_cell(FixtureId(301), 3, Attribute::Red, Some(0.5));
        let routes = vec![
            Route { universe: 1, target: Target::ArtNet { node: Ipv4Addr::new(2, 0, 0, 10), port: PortAddress::new(3).unwrap() } },
            Route { universe: 1, target: Target::Sacn { universe: SacnUniverse::new(1).unwrap(), unicast: None } },
            Route { universe: 2, target: Target::Sacn { universe: SacnUniverse::new(7).unwrap(), unicast: Some(Ipv4Addr::new(192, 168, 1, 50)) } },
        ];
        let enttec = BoxId { vendor: 0x0403, product: 0x6001, serial: "EN123456".to_owned() };
        let usb = vec![
            UsbRoute { universe: 1, device: enttec.clone(), family: Family::Pro, port: 0 },
            UsbRoute { universe: 2, device: BoxId { serial: String::new(), ..enttec }, family: Family::OpenDmx, port: 1 },
        ];
        let outputs = OutputSettings { interface: Some(Ipv4Addr::new(2, 0, 0, 1)), routes, usb };
        ShowData { patch, values, master: 0.8, outputs }
    }

    /// A saved show, then `edit` run on it as a hand edit would.
    fn saved_then(edit: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        save(&path, &show()).unwrap();
        if !edit.is_empty() {
            Connection::open(&path).unwrap().execute_batch(edit).unwrap();
        }
        (dir, path)
    }

    fn files_in(dir: &Path) -> usize {
        std::fs::read_dir(dir).unwrap().count()
    }

    #[test]
    fn a_saved_show_opens_exactly_as_it_was() {
        let (_dir, path) = saved_then("");
        assert_eq!(load(&path).unwrap(), show());
    }

    #[test]
    fn saving_again_replaces_the_file_and_leaves_nothing_else() {
        let (dir, path) = saved_then("");
        let mut changed = show();
        changed.data.master = 0.3;
        changed.parts.clear();
        save(&path, &changed).unwrap();
        let loaded = load(&path).unwrap();
        assert!((loaded.data.master - 0.3).abs() < f32::EPSILON);
        assert!(loaded.parts.is_empty(), "a part no longer written is gone");
        assert_eq!(files_in(dir.path()), 1);
    }

    #[test]
    fn a_failed_save_leaves_the_old_show_and_no_temporary() {
        let (dir, path) = saved_then("");
        let mut broken = show();
        broken.data.patch.fixtures.push(broken.data.patch.fixtures[0].clone()); // same number twice
        assert!(save(&path, &broken).is_err());
        assert_eq!(load(&path).unwrap(), show());
        assert_eq!(files_in(dir.path()), 1);
    }

    #[test]
    fn a_file_from_a_newer_softlight_is_refused() {
        let (_dir, path) = saved_then(&format!("PRAGMA user_version = {}", SCHEMA_VERSION + 1));
        assert!(matches!(load(&path), Err(StoreError::TooNew(v)) if v == SCHEMA_VERSION + 1));
    }

    #[test]
    fn other_files_are_not_shows() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("notes.softlight");
        std::fs::write(&text, "pas une base de données, juste du texte un peu long pour dépasser l'en-tête de cent octets de SQLite.").unwrap();
        assert!(matches!(load(&text), Err(StoreError::NotAShow)));
        let foreign = dir.path().join("autre.softlight");
        Connection::open(&foreign).unwrap().execute_batch("CREATE TABLE x (y); PRAGMA user_version = 7;").unwrap();
        assert!(matches!(load(&foreign), Err(StoreError::NotAShow)), "another program's version number is not ours");
    }

    #[test]
    fn hand_edits_that_break_the_show_are_refused() {
        for edit in [
            "UPDATE fixtures SET universe = 1, channel = 5 WHERE id = 201",
            "UPDATE fixtures SET channel = NULL WHERE id = 101",
            "UPDATE meta SET value = 'NaN' WHERE key = 'master'",
            "DELETE FROM meta",
            // A gap in the numbering, whatever the number of built-in types.
            "UPDATE fixture_types SET id = (SELECT MAX(id) + 1 FROM fixture_types) WHERE id = 1",
            "DELETE FROM channels WHERE type_id = 3 AND position = 0",
            "UPDATE channels SET offset = 0 WHERE type_id = 3 AND position = 1",
            "UPDATE fixtures SET universe = 'beaucoup' WHERE id = 101",
            "INSERT INTO fixture_values VALUES (999, 0, 'dimmer', 1.0)",
            "DROP TABLE fixture_values",
            "PRAGMA user_version = -1",
            "UPDATE fixtures SET x = 1e300 WHERE id = 101",
            "UPDATE routes SET kind = 'dmx-par-pigeon' WHERE position = 0",
            "UPDATE routes SET number = 40000 WHERE position = 0",
            "UPDATE routes SET address = '2.0.0.999' WHERE position = 0",
            "UPDATE routes SET universe = 0 WHERE position = 1",
            "UPDATE meta SET value = 'carte' WHERE key = 'interface'",
            "UPDATE usb_routes SET port = 9 WHERE position = 0",
            "UPDATE usb_routes SET universe = 0 WHERE position = 1",
            "UPDATE usb_routes SET vendor = 70000 WHERE position = 0",
            "UPDATE usb_routes SET port = 'deux' WHERE position = 0",
            "UPDATE usb_routes SET protocol = 'pigeon' WHERE position = 0",
            "DROP TABLE usb_routes",
            "UPDATE channels SET cell = 600 WHERE type_id = 4 AND mode = 0 AND position = 0",
            "UPDATE channels SET cell = -1 WHERE type_id = 4 AND mode = 0 AND position = 0",
            "UPDATE channels SET fine_slot = 9 WHERE fine = 0 AND type_id = 3 AND position = (SELECT MIN(position) FROM channels WHERE fine = 0 AND type_id = 3)",
            "UPDATE channels SET fine_slot = 70000 WHERE fine = 1 AND type_id = 3",
            "UPDATE fixture_values SET cell = 600 WHERE fixture_id = 301",
            "UPDATE fixture_values SET cell = 'trois' WHERE fixture_id = 301",
        ] {
            let (_dir, path) = saved_then(edit);
            assert!(matches!(load(&path), Err(StoreError::Invalid(_))), "{edit}: {:?}", load(&path));
        }
    }

    #[test]
    fn a_show_saved_before_usb_boxes_opens_without_usb_destinations() {
        // A format 1 file: no USB table at all.
        let (_dir, path) = saved_then("DROP TABLE usb_routes; PRAGMA user_version = 1;");
        let loaded = load(&path).unwrap();
        assert!(loaded.data.outputs.usb.is_empty());
        assert_eq!(loaded.data.outputs.routes, show().data.outputs.routes, "network destinations kept");
    }

    /// Turns a saved show into a format 2 file, as softlight wrote them
    /// before pixel cells: no `cell` column, values of whole fixtures only.
    const BACK_TO_FORMAT_2: &str = "
        ALTER TABLE channels DROP COLUMN cell;
        ALTER TABLE channels DROP COLUMN fine_slot;
        CREATE TABLE old_values (fixture_id INTEGER NOT NULL, attribute TEXT NOT NULL, value REAL NOT NULL, PRIMARY KEY (fixture_id, attribute));
        INSERT INTO old_values SELECT fixture_id, attribute, value FROM fixture_values WHERE cell = 0;
        DROP TABLE fixture_values;
        ALTER TABLE old_values RENAME TO fixture_values;
        PRAGMA user_version = 2;";

    #[test]
    fn a_show_saved_before_pixels_opens_and_sends_exactly_as_before() {
        // A show of that time: the older built-in types only.
        let mut old = show();
        old.data.patch.types.truncate(4);
        old.data.patch.fixtures.retain(|f| f.fixture_type < 4);
        old.data.values.clear(FixtureId(301));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ancien.softlight");
        save(&path, &old).unwrap();
        Connection::open(&path).unwrap().execute_batch(BACK_TO_FORMAT_2).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, old, "every channel and value on the whole fixture, as before");
        let render = |data: &ShowData| sl_show::render::render(&data.patch, &data.values, data.master);
        assert_eq!(render(&loaded.data), render(&old.data));
    }

    #[test]
    fn pixels_lose_their_cells_in_a_format_2_file_but_still_open() {
        // A file edited by hand into format 2 with a pixel bar in it.
        let (_dir, path) = saved_then(BACK_TO_FORMAT_2);
        let loaded = load(&path).unwrap();
        let bar = &loaded.data.patch.types[sl_show::builtin::LED_BAR_RGB_8].modes[0];
        assert!(bar.channels.iter().all(|c| c.cell == 0));
        assert_eq!(bar.footprint(), 24);
    }

    /// The show, with the user's Varytec Hero Spot 90 (named ranges,
    /// wheel colours) and a type whose gobo slots have pictures, patched.
    fn detailed() -> ShowFile {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gdtf-a-tester/Varytec@Hero Spot 90@softlight.gdtf");
        let mut hero = sl_gdtf::read_file(&root).unwrap().fixture_type;
        let picture = sl_show::functions::Image(std::sync::Arc::from(&b"\x89PNG faux"[..]));
        if let Some(slot) = hero.wheels.get_mut(1).and_then(|w| w.slots.get_mut(2)) {
            slot.image = Some(picture);
        }
        let mut file = show();
        file.data.patch.types.push(hero);
        let ty = file.data.patch.types.len() - 1;
        file.data.patch.fixtures.push(Fixture { id: FixtureId(401), name: "Hero".to_owned(), fixture_type: ty, mode: 0, address: Some(Address { universe: 3, channel: 1 }), position: Position::default() });
        file
    }

    #[test]
    fn named_ranges_wheels_and_pictures_come_back_exactly() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lyres.softlight");
        save(&path, &detailed()).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, detailed());
        let hero = loaded.data.patch.types.last().unwrap();
        assert!(hero.wheels[0].slots[1].color.is_some(), "the red filter's colour");
        assert!(hero.modes[0].channels.iter().any(|c| c.functions.is_rich()));
    }

    #[test]
    fn a_show_whose_types_have_endless_names_still_opens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("noms.softlight");
        let mut show = detailed();
        let hero = show.data.patch.types.last_mut().unwrap();
        hero.wheels[0].name = "é".repeat(5_000);
        hero.wheels[0].slots[0].name = "a".repeat(5_000);
        save(&path, &show).unwrap();
        let loaded = load(&path).unwrap();
        let name = &loaded.data.patch.types.last().unwrap().wheels[0].name;
        assert!(name.len() > 1_000 && show.data.patch.types.last().unwrap().wheels[0].name.starts_with(name.as_str()));
    }

    #[test]
    fn a_show_saved_before_named_ranges_opens_with_its_types_as_before() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("format3.softlight");
        save(&path, &detailed()).unwrap();
        Connection::open(&path).unwrap().execute_batch("DROP TABLE wheels; DROP TABLE wheel_slots; DROP TABLE channel_functions; DROP TABLE channel_sets; ALTER TABLE channels DROP COLUMN fine_slot; PRAGMA user_version = 3;").unwrap();
        let loaded = load(&path).unwrap();
        let hero = loaded.data.patch.types.last().unwrap();
        assert!(hero.wheels.is_empty() && hero.modes.iter().flat_map(|m| &m.channels).all(|c| c.functions.is_empty()));
        let render = |data: &ShowData| sl_show::render::render(&data.patch, &data.values, data.master);
        assert_eq!(render(&loaded.data), render(&detailed().data), "the same DMX");
    }

    #[test]
    fn a_fine_channel_apart_from_its_coarse_one_comes_back_where_it_was() {
        use sl_show::fixture_type::{Channel, FixtureType, Home, Mode, Resolution};
        let split = |attribute, offset, fine| Channel::plain(attribute, offset, Resolution::Split(fine), Home::HALF, 0);
        let mode = Mode { name: "M".to_owned(), channels: vec![split(Attribute::Pan, 0, 2), split(Attribute::Tilt, 1, 3)] };
        let mut file = show();
        file.data.patch.types.push(FixtureType { manufacturer: "Essai".to_owned(), name: "Lyre".to_owned(), modes: vec![mode], wheels: Vec::new() });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lyre.softlight");
        save(&path, &file).unwrap();
        assert_eq!(load(&path).unwrap(), file);
    }

    #[test]
    fn a_format_4_show_opens_and_sends_exactly_as_before() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("format4.softlight");
        save(&path, &detailed()).unwrap();
        Connection::open(&path).unwrap().execute_batch("ALTER TABLE channels DROP COLUMN fine_slot; PRAGMA user_version = 4;").unwrap();
        assert_eq!(load(&path).unwrap(), detailed());
    }

    #[test]
    fn hand_edits_that_break_named_ranges_are_refused() {
        let hero = i64::try_from(detailed().data.patch.types.len() - 1).unwrap();
        for edit in [
            format!("UPDATE channel_functions SET wheel = 9 WHERE type_id = {hero} AND wheel = 0"),
            format!("UPDATE channel_functions SET position = 7 WHERE type_id = {hero} AND position = 1"),
            format!("UPDATE channel_sets SET position = 40 WHERE type_id = {hero} AND position = 2"),
            format!("UPDATE wheel_slots SET red = NULL WHERE type_id = {hero} AND wheel = 0 AND position = 1"),
            format!("UPDATE wheel_slots SET image = zeroblob(3000000) WHERE type_id = {hero} AND wheel = 1 AND position = 2"),
            format!("UPDATE channel_functions SET physical_to = NULL WHERE type_id = {hero} AND physical_from IS NOT NULL"),
            format!("UPDATE channel_functions SET channel = 99 WHERE type_id = {hero} AND mode = 0 AND channel = 0"),
            format!("UPDATE wheels SET position = 5 WHERE type_id = {hero} AND position = 2"),
            format!("UPDATE wheels SET name = hex(zeroblob(2000)) WHERE type_id = {hero} AND position = 0"),
            format!("UPDATE channel_sets SET slot = 50 WHERE type_id = {hero} AND slot IS NOT NULL"),
            format!("UPDATE channel_sets SET slot = 0 WHERE type_id = {hero} AND name = 'Show auto 1'"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("abime.softlight");
            save(&path, &detailed()).unwrap();
            Connection::open(&path).unwrap().execute_batch(&edit).unwrap();
            assert!(matches!(load(&path), Err(StoreError::Invalid(_))), "{edit}: {:?}", load(&path));
        }
    }

    #[test]
    fn a_path_without_a_file_name_is_refused() {
        assert!(save(Path::new(".."), &show()).is_err());
    }
}
