//! What softlight remembers between launches on this computer (the last
//! show, whether to ask before deleting fixtures), in a small JSON file in
//! the user's settings folder. A missing or unreadable file simply means
//! "nothing remembered".
//!
//! Read once at launch (`Files::new`) and written each time a show is
//! opened or saved and when the question is turned off or on (`files.rs`),
//! on the window's thread.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// The file's name, in the settings folder.
const FILE: &str = "preferences.json";
/// The key of the last show's path in that file.
const LAST_SHOW: &str = "dernier_show";
/// The key of « Ne plus demander » for deleting fixtures.
const DELETE_WITHOUT_ASKING: &str = "supprimer_sans_demander";

/// The folders softlight uses on this computer.
#[derive(Debug, Clone)]
pub struct Folders {
    /// Preferences.
    pub settings: PathBuf,
    /// Recovery copies of shows never saved.
    pub data: PathBuf,
}

impl Folders {
    /// The system's folders for softlight (on Windows `%APPDATA%\softlight`,
    /// with `config` for the settings and `data` for the copies; on macOS
    /// both are `~/Library/Application Support/softlight`), or a
    /// `softlight` folder in the current folder if the system gives none.
    #[must_use]
    pub fn of_this_computer() -> Self {
        directories::ProjectDirs::from("", "", "softlight").map_or_else(
            || {
                let here = PathBuf::from("softlight");
                Self { settings: here.clone(), data: here }
            },
            |dirs| Self { settings: dirs.config_dir().to_path_buf(), data: dirs.data_dir().to_path_buf() },
        )
    }
}

/// What is remembered between launches.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preferences {
    /// The show opened at the next launch.
    pub last_show: Option<PathBuf>,
    /// « Ne plus demander » was ticked: fixtures are deleted without the
    /// question (`fixture_delete`). Off unless the file says so.
    pub delete_without_asking: bool,
}

impl Preferences {
    /// What `folder` remembers; nothing if its file is missing or unreadable.
    #[must_use]
    pub fn load(folder: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(folder.join(FILE)) else { return Self::default() };
        let Ok(value) = serde_json::from_str::<Value>(&text) else { return Self::default() };
        Self {
            last_show: value.get(LAST_SHOW).and_then(Value::as_str).map(PathBuf::from),
            delete_without_asking: value.get(DELETE_WITHOUT_ASKING).and_then(Value::as_bool).unwrap_or(false),
        }
    }

    /// Writes the file in `folder`, creating the folder if needed.
    pub fn save(&self, folder: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(folder)?;
        let value = json!({
            LAST_SHOW: self.last_show.as_ref().map(|p| p.to_string_lossy().into_owned()),
            DELETE_WITHOUT_ASKING: self.delete_without_asking,
        });
        std::fs::write(folder.join(FILE), value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_read_back_and_bad_files_mean_nothing_remembered() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Preferences::load(dir.path()), Preferences::default());
        let prefs = Preferences { last_show: Some(PathBuf::from("C:/shows/concert.softlight")), delete_without_asking: false };
        prefs.save(dir.path()).unwrap();
        assert_eq!(Preferences::load(dir.path()), prefs);
        let quiet = Preferences { delete_without_asking: true, ..prefs };
        quiet.save(dir.path()).unwrap();
        assert_eq!(Preferences::load(dir.path()), quiet, "« Ne plus demander » is remembered");
        std::fs::write(dir.path().join(FILE), r#"{"dernier_show": null}"#).unwrap();
        assert!(!Preferences::load(dir.path()).delete_without_asking, "a file from before asks");
        std::fs::write(dir.path().join(FILE), "{ pas du json").unwrap();
        assert_eq!(Preferences::load(dir.path()), Preferences::default());
    }
}
