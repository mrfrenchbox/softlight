//! What softlight remembers between launches (for now, the last show),
//! in a small JSON file in the user's settings folder. A missing or
//! unreadable file simply means "nothing remembered".

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

const FILE: &str = "preferences.json";
const LAST_SHOW: &str = "dernier_show";

/// The folders softlight uses on this computer.
#[derive(Debug, Clone)]
pub struct Folders {
    /// Preferences.
    pub settings: PathBuf,
    /// Recovery copies of shows never saved.
    pub data: PathBuf,
}

impl Folders {
    /// The system's folders for softlight (`%APPDATA%\softlight` on
    /// Windows, `~/Library/Application Support/softlight` on macOS), or a
    /// `softlight` folder next to the program if the system gives none.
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preferences {
    pub last_show: Option<PathBuf>,
}

impl Preferences {
    #[must_use]
    pub fn load(folder: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(folder.join(FILE)) else { return Self::default() };
        let Ok(value) = serde_json::from_str::<Value>(&text) else { return Self::default() };
        Self { last_show: value.get(LAST_SHOW).and_then(Value::as_str).map(PathBuf::from) }
    }

    pub fn save(&self, folder: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(folder)?;
        let value = json!({ LAST_SHOW: self.last_show.as_ref().map(|p| p.to_string_lossy().into_owned()) });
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
        let prefs = Preferences { last_show: Some(PathBuf::from("C:/shows/concert.softlight")) };
        prefs.save(dir.path()).unwrap();
        assert_eq!(Preferences::load(dir.path()), prefs);
        std::fs::write(dir.path().join(FILE), "{ pas du json").unwrap();
        assert_eq!(Preferences::load(dir.path()), Preferences::default());
    }
}
