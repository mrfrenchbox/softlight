//! softlight show files. A show is one SQLite file marked as softlight's
//! and carrying its format version: a file from a newer softlight is
//! refused with a clear message, a damaged or foreign one is refused,
//! never half-read. Saving writes a complete new file next to the old one,
//! then swaps them: after a crash or a full disk there is the old show or
//! the new one, never a half-written show.

mod file;
pub mod names;
mod read;
mod write;

use std::path::Path;

use sl_show::{Patch, Values};

/// Version of the file format this softlight writes and reads.
pub const SCHEMA_VERSION: i64 = 1;

/// Marks a SQLite file as a softlight show ("SLSH").
pub const APPLICATION_ID: i32 = 0x534C_5348;

/// Everything a show file holds (more will come: groups, scenes…).
#[derive(Debug, Clone, PartialEq)]
pub struct SavedShow {
    pub patch: Patch,
    pub values: Values,
    pub master: f32,
}

/// Why a show cannot be saved or opened.
#[derive(Debug)]
pub enum StoreError {
    /// Disk, lock or other database trouble.
    Sqlite(rusqlite::Error),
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
pub fn save(path: &Path, show: &SavedShow) -> Result<(), StoreError> {
    file::replace_with(path, |db| write::write(db, show))
}

/// Opens a show file.
pub fn load(path: &Path) -> Result<SavedShow, StoreError> {
    read::load(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use sl_show::{Address, Attribute, Fixture, FixtureId};

    fn show() -> SavedShow {
        let mut patch = Patch { types: sl_show::builtin::types(), fixtures: Vec::new() };
        patch.fixtures.push(Fixture { id: FixtureId(101), name: "Lyre jardin".to_owned(), fixture_type: sl_show::builtin::MOVING_HEAD, mode: 0, address: Some(Address { universe: 1, channel: 1 }) });
        patch.fixtures.push(Fixture { id: FixtureId(201), name: "Barre".to_owned(), fixture_type: sl_show::builtin::RGB, mode: 0, address: None });
        let mut values = Values::default();
        values.set(FixtureId(101), Attribute::Pan, Some(0.25));
        values.set(FixtureId(201), Attribute::Other("Blade1A".to_owned()), Some(1.0));
        SavedShow { patch, values, master: 0.8 }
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
        changed.master = 0.3;
        save(&path, &changed).unwrap();
        assert!((load(&path).unwrap().master - 0.3).abs() < f32::EPSILON);
        assert_eq!(files_in(dir.path()), 1);
    }

    #[test]
    fn a_failed_save_leaves_the_old_show_and_no_temporary() {
        let (dir, path) = saved_then("");
        let mut broken = show();
        broken.patch.fixtures.push(broken.patch.fixtures[0].clone()); // same number twice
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
            "UPDATE fixture_types SET id = 10 WHERE id = 1",
            "DELETE FROM channels WHERE type_id = 3 AND position = 0",
            "UPDATE channels SET offset = 0 WHERE type_id = 3 AND position = 1",
            "UPDATE fixtures SET universe = 'beaucoup' WHERE id = 101",
            "INSERT INTO fixture_values VALUES (999, 'dimmer', 1.0)",
            "DROP TABLE fixture_values",
            "PRAGMA user_version = -1",
        ] {
            let (_dir, path) = saved_then(edit);
            assert!(matches!(load(&path), Err(StoreError::Invalid(_))), "{edit}: {:?}", load(&path));
        }
    }

    #[test]
    fn a_path_without_a_file_name_is_refused() {
        assert!(save(Path::new(".."), &show()).is_err());
    }
}
