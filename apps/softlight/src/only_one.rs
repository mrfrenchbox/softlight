//! Says when softlight is already open on this computer: two copies would
//! fight over the same USB box, the same controllers and the same last
//! show. It is only said, never refused: a second copy may be wanted (to
//! look at another show), and a wrong refusal before a concert would be
//! worse than the conflict.
//!
//! A small file in softlight's data folder is locked for as long as the
//! program runs; the system lets it go by itself, even after a crash.
//! Called once at launch (`DesignApp::around`, through `Files`).

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

/// The file that is locked, in softlight's data folder.
const FILE: &str = "ouvert.verrou";

/// What the status bar says when another softlight has the lock.
pub const WARNING: &str = "softlight est déjà ouvert sur cet ordinateur : ferme l'autre avant un spectacle (boîtier DMX et contrôleurs ne se partagent pas)";

/// Whether this softlight is the only one.
#[derive(Debug, Default)]
pub enum Standing {
    /// It is, for as long as this file is kept open.
    Alone(#[allow(dead_code)] File),
    /// Another one is open.
    Second,
    /// The folder cannot be written, or the system has no locks: nothing
    /// is said.
    #[default]
    Unknown,
}

impl Standing {
    /// Takes the lock in `folder`, made if needed.
    #[must_use]
    pub fn take(folder: &Path) -> Self {
        if std::fs::create_dir_all(folder).is_err() {
            return Self::Unknown;
        }
        let Ok(file) = OpenOptions::new().create(true).truncate(false).write(true).open(folder.join(FILE)) else { return Self::Unknown };
        match file.try_lock() {
            Ok(()) => Self::Alone(file),
            Err(TryLockError::WouldBlock) => Self::Second,
            Err(TryLockError::Error(_)) => Self::Unknown,
        }
    }

    /// Whether another softlight was open at launch.
    #[must_use]
    pub const fn is_second(&self) -> bool {
        matches!(self, Self::Second)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_softlight_is_told_until_the_first_one_closes() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("pas/encore/là");
        let first = Standing::take(&folder);
        assert!(matches!(first, Standing::Alone(_)));
        assert!(Standing::take(&folder).is_second());
        drop(first);
        assert!(matches!(Standing::take(&folder), Standing::Alone(_)));
    }

    #[test]
    fn a_folder_that_cannot_be_made_says_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("fichier");
        std::fs::write(&file, "").unwrap();
        assert!(matches!(Standing::take(&file), Standing::Unknown));
    }
}
