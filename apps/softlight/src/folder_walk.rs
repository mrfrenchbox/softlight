//! The files of a folder and of the folders inside it, for what reads a
//! folder the user picked: the search for missing files
//! (`missing_files.rs`) and « Ajouter, un dossier… » (`media_add.rs`).
//!
//! Reads the disk, on the window's thread: only once the application's
//! lock is released (`deferred.rs`).

use std::path::{Path, PathBuf};

/// How many directory entries a picked folder is looked at for at most, so
/// that picking a whole disk cannot hold the window for long.
pub const MAX_ENTRIES: usize = 50_000;

/// What a folder holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Walk {
    /// Its files, level by level, by name in each folder. Hidden ones and
    /// links are left out.
    pub files: Vec<PathBuf>,
    /// There were more than `max_entries` entries: the rest was not read.
    pub cut: bool,
    /// How many folders the system would not read.
    pub unread: usize,
}

/// The files in `folder` and down to `depth` levels below it, looking at
/// `max_entries` directory entries at most.
#[must_use]
pub fn files_under(folder: &Path, depth: usize, max_entries: usize) -> Walk {
    let mut walk = Walk::default();
    let mut seen = 0;
    let mut level = vec![folder.to_path_buf()];
    for _ in 0..=depth {
        let mut next = Vec::new();
        for dir in &level {
            let Ok(entries) = std::fs::read_dir(dir) else {
                walk.unread += 1;
                continue;
            };
            let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                seen += 1;
                if seen > max_entries {
                    walk.cut = true;
                    return walk;
                }
                // The type of the entry itself: a link is neither a file
                // nor a folder.
                let Ok(kind) = entry.file_type() else { continue };
                if entry.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                if kind.is_dir() {
                    next.push(entry.path());
                } else if kind.is_file() {
                    walk.files.push(entry.path());
                }
            }
        }
        level = next;
    }
    walk
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder holding empty files at these places.
    fn folder(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        dir
    }

    fn names(dir: &Path, walk: &Walk) -> Vec<String> {
        walk.files.iter().map(|f| f.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/")).collect()
    }

    #[test]
    fn files_come_level_by_level_by_name_without_the_hidden_ones() {
        let dir = folder(&["b.mp4", "a.png", "z/1.mp4", "z/bas/2.mp4", ".cache/3.mp4", "z/._1.mp4"]);
        let walk = files_under(dir.path(), 4, MAX_ENTRIES);
        assert_eq!(names(dir.path(), &walk), ["a.png", "b.mp4", "z/1.mp4", "z/bas/2.mp4"]);
        assert!(!walk.cut);
        assert_eq!(walk.unread, 0);
        assert_eq!(names(dir.path(), &files_under(dir.path(), 0, MAX_ENTRIES)), ["a.png", "b.mp4"], "the folder alone");
        assert_eq!(names(dir.path(), &files_under(dir.path(), 1, MAX_ENTRIES)).len(), 3, "one level below");
    }

    #[test]
    fn a_folder_too_big_is_cut_and_says_so() {
        let dir = folder(&["1.mp4", "2.mp4", "3.mp4"]);
        let walk = files_under(dir.path(), 4, 2);
        assert!(walk.cut);
        assert_eq!(walk.files.len(), 2);
        assert!(!files_under(dir.path(), 4, 3).cut, "just as many: nothing left out");
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_counted() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(files_under(&dir.path().join("absent"), 4, MAX_ENTRIES), Walk { unread: 1, ..Walk::default() });
    }

    #[cfg(unix)]
    #[test]
    fn a_link_back_to_the_folder_does_not_turn_round() {
        let dir = folder(&["a/1.mp4"]);
        std::os::unix::fs::symlink(dir.path(), dir.path().join("a/boucle")).unwrap();
        assert_eq!(names(dir.path(), &files_under(dir.path(), 16, MAX_ENTRIES)), ["a/1.mp4"]);
    }
}
