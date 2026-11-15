//! The show file being worked on. The file changes only when the user
//! saves (Ctrl+S); meanwhile a recovery copy is written next to it every
//! minute when something changed, so an unexpected close loses at most a
//! minute. The copy is removed once the show is saved or closed on purpose.
//!
//! The session works on the canvas as text (see `document.rs`): comparing
//! it with the text last saved tells whether there are unsaved changes.
//! The patch part of the file is kept as it was read, untouched, until the
//! real patch is wired (fusion step 4).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use sl_show::ShowData;
use sl_store::{ShowFile, StoreError};

use crate::document;

/// Time between two recovery copies.
pub const RECOVERY_EVERY: Duration = Duration::from_secs(60);
/// Added to a show's file name for its recovery copy.
const RECOVERY_SUFFIX: &str = ".secours";
/// Name of the recovery copy of a show never saved yet.
const UNTITLED_RECOVERY: &str = "sans-titre.softlight.secours";
/// Extension of show files.
pub const EXTENSION: &str = "softlight";

#[derive(Debug)]
pub struct Session {
    path: Option<PathBuf>,
    /// The patch part of the file, kept as read.
    data: ShowData,
    /// Every part of the file as read: those this softlight does not
    /// write (from a newer one) are written back unchanged.
    parts: BTreeMap<String, String>,
    /// The canvas as last saved or opened; `None`: never saved in this
    /// state (a recovered copy).
    saved: Option<String>,
    /// The canvas as last written to the recovery copy.
    recovered: Option<String>,
    last_recovery: Instant,
    /// Where the recovery copy of an untitled show goes.
    untitled_dir: PathBuf,
}

impl Session {
    /// A new show, never saved; `canvas` is its text now.
    #[must_use]
    pub fn new(untitled_dir: &Path, canvas: String) -> Self {
        Self {
            path: None,
            data: ShowData { master: 1.0, ..ShowData::default() },
            parts: BTreeMap::new(),
            saved: Some(canvas),
            recovered: None,
            last_recovery: Instant::now(),
            untitled_dir: untitled_dir.to_path_buf(),
        }
    }

    /// Reads a show file: the session, and the canvas text to rebuild the
    /// show from (empty for a file with no canvas yet, such as a patch
    /// made with the first stage 1 window).
    pub fn open(path: &Path, untitled_dir: &Path) -> Result<(Self, Option<String>), StoreError> {
        let file = sl_store::load(path)?;
        let canvas = file.parts.get(document::PART).cloned();
        let session = Self {
            path: Some(path.to_path_buf()),
            data: file.data,
            parts: file.parts,
            saved: canvas.clone(),
            recovered: None,
            last_recovery: Instant::now(),
            untitled_dir: untitled_dir.to_path_buf(),
        };
        Ok((session, canvas))
    }

    /// Opens a recovery copy in place of the show at `path` (`None`: an
    /// untitled show). It counts as unsaved until the user saves it.
    pub fn recover(copy: &Path, path: Option<&Path>, untitled_dir: &Path) -> Result<(Self, Option<String>), StoreError> {
        let (mut session, canvas) = Self::open(copy, untitled_dir)?;
        session.path = path.map(Path::to_path_buf);
        session.saved = None;
        Ok((session, canvas))
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The show's name for the title bar.
    #[must_use]
    pub fn title(&self) -> String {
        self.path.as_deref().and_then(Path::file_stem).map_or_else(|| "Sans titre".to_owned(), |s| s.to_string_lossy().into_owned())
    }

    /// Whether `canvas` differs from what was last saved.
    #[must_use]
    pub fn is_modified(&self, canvas: &str) -> bool {
        self.saved.as_deref() != Some(canvas)
    }

    /// Saves to the show's file. `Ok(false)`: the show has no file yet,
    /// ask where to save it ([`Session::save_as`]).
    pub fn save(&mut self, canvas: &str) -> Result<bool, StoreError> {
        let Some(path) = self.path.clone() else { return Ok(false) };
        self.save_as(&path, canvas)?;
        Ok(true)
    }

    /// Saves to `path`, which becomes the show's file.
    pub fn save_as(&mut self, path: &Path, canvas: &str) -> Result<(), StoreError> {
        sl_store::save(path, &self.file(canvas))?;
        let old_copy = self.recovery_path();
        self.path = Some(path.to_path_buf());
        self.saved = Some(canvas.to_owned());
        // The show is saved; removing its copies is tidying only. A copy
        // left behind (file held by an antivirus…) is older than the show
        // just written, so it is never offered: no error to report.
        let _ = remove_if_present(&old_copy);
        let _ = remove_if_present(&self.recovery_path());
        Ok(())
    }

    fn file(&self, canvas: &str) -> ShowFile {
        let mut parts = self.parts.clone();
        parts.insert(document::PART.to_owned(), canvas.to_owned());
        ShowFile { data: self.data.clone(), parts }
    }

    /// Where this show's recovery copy goes.
    #[must_use]
    pub fn recovery_path(&self) -> PathBuf {
        self.path.as_deref().map_or_else(|| self.untitled_dir.join(UNTITLED_RECOVERY), recovery_of)
    }

    /// Whether a recovery copy should be written now: a minute has passed
    /// and the canvas changed since the last copy.
    #[must_use]
    pub fn recovery_due(&self, canvas: &str, now: Instant) -> bool {
        self.recovered.as_deref() != Some(canvas) && self.is_modified(canvas) && now.duration_since(self.last_recovery) >= RECOVERY_EVERY
    }

    /// Writes the recovery copy if it is due. Returns whether it was written.
    pub fn write_recovery_if_due(&mut self, canvas: &str, now: Instant) -> Result<bool, StoreError> {
        if !self.recovery_due(canvas, now) {
            return Ok(false);
        }
        self.last_recovery = now;
        if let Some(dir) = self.recovery_path().parent() {
            std::fs::create_dir_all(dir)?;
        }
        sl_store::save(&self.recovery_path(), &self.file(canvas))?;
        self.recovered = Some(canvas.to_owned());
        Ok(true)
    }

    /// The show is closed on purpose: its recovery copy is no longer needed.
    pub fn discard_recovery(&self) -> Result<(), StoreError> {
        remove_if_present(&self.recovery_path())
    }
}

/// The recovery copy of the show at `path`.
#[must_use]
pub fn recovery_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(RECOVERY_SUFFIX);
    PathBuf::from(name)
}

/// A recovery copy worth offering: one left by an unexpected close, newer
/// than the saved show (or for a show never saved).
#[must_use]
pub fn pending_recovery(show: Option<&Path>, untitled_dir: &Path) -> Option<PathBuf> {
    let copy = show.map_or_else(|| untitled_dir.join(UNTITLED_RECOVERY), recovery_of);
    let copy_time = modified(&copy)?;
    match show.and_then(modified) {
        Some(show_time) if show_time >= copy_time => None,
        _ => Some(copy),
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn remove_if_present(path: &Path) -> Result<(), StoreError> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(StoreError::Io(e)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn later() -> Instant {
        Instant::now() + RECOVERY_EVERY + Duration::from_secs(1)
    }

    #[test]
    fn a_new_show_is_unmodified_until_its_canvas_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path(), "vide".to_owned());
        assert!(!session.is_modified("vide"));
        assert!(session.is_modified("une surface"));
        assert!(!session.save("une surface").unwrap(), "no file yet: ask where");
    }

    #[test]
    fn saving_then_opening_gives_back_the_canvas() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let mut session = Session::new(dir.path(), "vide".to_owned());
        session.save_as(&path, "une surface").unwrap();
        assert!(!session.is_modified("une surface"));
        assert_eq!(session.title(), "concert");
        let (opened, canvas) = Session::open(&path, dir.path()).unwrap();
        assert_eq!(canvas.as_deref(), Some("une surface"));
        assert!(!opened.is_modified("une surface"));
    }

    #[test]
    fn the_recovery_copy_is_written_each_minute_only_when_something_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let mut session = Session::new(dir.path(), "a".to_owned());
        session.save_as(&path, "a").unwrap();
        assert!(!session.write_recovery_if_due("a", later()).unwrap(), "nothing changed");
        assert!(!session.write_recovery_if_due("b", Instant::now()).unwrap(), "not a minute yet");
        assert!(session.write_recovery_if_due("b", later()).unwrap());
        assert_eq!(pending_recovery(Some(&path), dir.path()), Some(recovery_of(&path)));
        session.save("b").unwrap();
        assert!(!recovery_of(&path).exists(), "saving removes the copy");
        assert_eq!(pending_recovery(Some(&path), dir.path()), None);
    }

    #[test]
    fn a_recovered_copy_opens_unsaved_with_its_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let mut session = Session::new(dir.path(), "a".to_owned());
        session.save_as(&path, "a").unwrap();
        session.write_recovery_if_due("b", later()).unwrap();
        // softlight closes unexpectedly here.
        let copy = pending_recovery(Some(&path), dir.path()).unwrap();
        let (recovered, canvas) = Session::recover(&copy, Some(&path), dir.path()).unwrap();
        assert_eq!(canvas.as_deref(), Some("b"));
        assert!(recovered.is_modified("b"));
        assert_eq!(recovered.path(), Some(path.as_path()));
    }

    #[test]
    fn the_demo_show_goes_through_a_real_file_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.softlight");
        let materials = Path::new("pas-de-materiaux");
        let show = crate::model::Show::demo(Path::new("pas-de-medias"), materials);
        let text = document::to_text(&show, &[]).unwrap();
        Session::new(dir.path(), String::new()).save_as(&path, &text).unwrap();
        let (session, canvas) = Session::open(&path, dir.path()).unwrap();
        let (back, warnings) = document::from_text(&canvas.unwrap(), materials, &[]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let again = document::to_text(&back, &[]).unwrap();
        assert!(!session.is_modified(&again), "reopened exactly as saved");
    }

    #[test]
    fn an_untitled_show_has_its_copy_in_the_application_folder() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path(), "a".to_owned());
        session.write_recovery_if_due("b", later()).unwrap();
        assert_eq!(pending_recovery(None, dir.path()), Some(dir.path().join(UNTITLED_RECOVERY)));
        session.discard_recovery().unwrap();
        assert_eq!(pending_recovery(None, dir.path()), None);
    }
}
