//! Replacing a show on disk without ever leaving a half-written one: the
//! new show is written in full to a temporary file next to it, closed,
//! then renamed over the old one. After a crash or a power cut there is
//! either the old show or the new one, never a mix.
//!
//! Used by `save` (`lib.rs`) only, on the caller's thread (the window's).
//! It waits for the disk (every commit is flushed) and, while another
//! program holds the old file, retries the swap for up to half a second.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use rusqlite::Connection;

use crate::StoreError;

/// Counts the saves started in this process, to give each its own
/// temporary file (an autosave and a manual save may overlap).
static NEXT_TEMPORARY: AtomicU32 = AtomicU32::new(0);

/// Attempts to swap the files while another program (antivirus, backup,
/// file preview) briefly holds the old show open.
const RENAME_ATTEMPTS: u32 = 10;
/// Pause between two attempts: all of them take under half a second.
const RENAME_PAUSE: Duration = Duration::from_millis(50);

/// Windows' "file in use" errors.
const ERROR_SHARING_VIOLATION: i32 = 32;
/// Windows' error for a file region locked by another program.
const ERROR_LOCK_VIOLATION: i32 = 33;

/// Files SQLite may create next to a database.
const SIDE_FILES: [&str; 3] = ["-journal", "-wal", "-shm"];

/// Writes a new database with `write`, then puts it in place of `path`.
pub fn replace_with(path: &Path, write: impl FnOnce(&mut Connection) -> Result<(), StoreError>) -> Result<(), StoreError> {
    let temporary = Temporary::next_to(path)?;
    let mut db = Connection::open(&temporary.path)?;
    // The default, stated: each commit reaches the disk before returning.
    db.pragma_update(None, "synchronous", "FULL")?;
    // On macOS a plain fsync leaves the data in the drive's own cache, lost
    // in a power cut: F_FULLFSYNC flushes it. Other systems ignore this.
    db.pragma_update(None, "fullfsync", "ON")?;
    write(&mut db)?;
    // Closed explicitly so a failure to close is seen, and SQLite's
    // journal is gone before the swap.
    db.close().map_err(|(_, e)| e)?;
    rename_patiently(&temporary.path, path)?;
    Ok(())
}

/// A temporary file removed (with SQLite's side files) unless it was
/// renamed into place.
struct Temporary {
    /// `<show file name>.enregistrement-<process id>-<n>`, in the show's
    /// folder so the final rename stays on one disk.
    path: PathBuf,
}

impl Temporary {
    /// A temporary path next to `path`, unique in this process; refused
    /// when `path` has no file name.
    fn next_to(path: &Path) -> Result<Self, StoreError> {
        let name = path.file_name().ok_or_else(|| StoreError::Invalid(format!("« {} » n'est pas un nom de fichier", path.display())))?;
        let mut temporary = name.to_os_string();
        let number = NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed);
        temporary.push(format!(".enregistrement-{}-{number}", std::process::id()));
        Ok(Self { path: path.with_file_name(temporary) })
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        // Cleaning up after a failed save: the error that matters has
        // already been returned, and a file that is not there is fine.
        let _ = std::fs::remove_file(&self.path);
        for suffix in SIDE_FILES {
            let mut side = self.path.clone().into_os_string();
            side.push(suffix);
            let _ = std::fs::remove_file(side);
        }
    }
}

/// Renames `from` over `to`, waiting a little while `to` is held open
/// elsewhere.
fn rename_patiently(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut attempt = 1;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if attempt < RENAME_ATTEMPTS && in_use(&e) => {
                attempt += 1;
                std::thread::sleep(RENAME_PAUSE);
            }
            result => return result,
        }
    }
}

/// Whether a rename failed because another program holds a file: access
/// denied, or a Windows sharing or lock violation.
fn in_use(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::PermissionDenied || matches!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION))
}
