//! The paired phones, kept on this computer in a small file of the
//! settings folder, apart from the preferences because it holds secrets
//! (what each phone proves itself with): on Linux and macOS only the user
//! can read it. A missing or unreadable file means no phone is paired.
//!
//! Read once at launch, written when a phone is paired, lent or removed
//! (`DesignApp::keep_phones`), on the window's thread.

use std::io::Write as _;
use std::path::Path;

use sl_remote::Phone;

/// The file's name, in the settings folder.
const FILE: &str = "telephones.json";

/// The phones `folder` remembers.
#[must_use]
pub fn load(folder: &Path) -> Vec<Phone> {
    std::fs::read_to_string(folder.join(FILE)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Writes the file in `folder`, whole before it takes the old one's place.
pub fn save(folder: &Path, phones: &[Phone]) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let fresh = folder.join(format!("{FILE}.nouveau"));
    // A copy left by a softlight that stopped here may be readable by all.
    match std::fs::remove_file(&fresh) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&fresh)?;
    file.write_all(serde_json::to_string(phones)?.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(fresh, folder.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_phones_are_read_back_and_only_by_the_user() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("reglages");
        assert!(load(&folder).is_empty(), "nothing yet");
        let phones = vec![Phone { id: 3, name: "Téléphone".to_owned(), token: "secret".to_owned(), guest: true }];
        save(&folder, &[]).unwrap();
        save(&folder, &phones).unwrap();
        assert_eq!(load(&folder), phones);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(std::fs::metadata(folder.join(FILE)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::write(folder.join(FILE), "pas du json").unwrap();
        assert!(load(&folder).is_empty());
    }
}
