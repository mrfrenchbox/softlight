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

/// The show as it is now: what is compared with the saved file and what
/// is written to it.
#[derive(Debug, Clone, Copy)]
pub struct Current<'a> {
    /// The canvas as text (`document.rs`).
    pub canvas: &'a str,
    /// The patch, with the network destinations.
    pub patch: &'a sl_show::Show,
}

impl Current<'_> {
    /// What tells two states apart: the canvas text and the patch's
    /// revision (unique to every change, see `sl_show::Show::revision`).
    fn key(&self) -> (String, u64) {
        (self.canvas.to_owned(), self.patch.revision())
    }

    /// Whether this is the state `key` describes (compared in place, no copy).
    fn is(&self, key: Option<&(String, u64)>) -> bool {
        key.is_some_and(|(canvas, revision)| canvas == self.canvas && *revision == self.patch.revision())
    }
}

#[derive(Debug)]
pub struct Session {
    path: Option<PathBuf>,
    /// Every part of the file as read: those this softlight does not
    /// write (from a newer one) are written back unchanged.
    parts: BTreeMap<String, String>,
    /// The state as last saved or opened; `None`: never saved in this
    /// state (a recovered copy, or not marked yet).
    saved: Option<(String, u64)>,
    /// The state as last written to the recovery copy.
    recovered: Option<(String, u64)>,
    last_recovery: Instant,
    /// Where the recovery copy of an untitled show goes.
    untitled_dir: PathBuf,
}

impl Session {
    /// A new show, never saved, in the state `now`.
    #[must_use]
    pub fn new(untitled_dir: &Path, now: Current<'_>) -> Self {
        Self { path: None, parts: BTreeMap::new(), saved: Some(now.key()), recovered: None, last_recovery: Instant::now(), untitled_dir: untitled_dir.to_path_buf() }
    }

    /// Reads a show file: the session, the canvas text to rebuild the
    /// canvas from (none for a file made before the canvas was saved) and
    /// the patch. Once both are rebuilt, [`Session::mark_saved`] says so.
    pub fn open(path: &Path, untitled_dir: &Path) -> Result<(Self, Option<String>, ShowData), StoreError> {
        let file = sl_store::load(path)?;
        let canvas = file.parts.get(document::PART).cloned();
        let session = Self { path: Some(path.to_path_buf()), parts: file.parts, saved: None, recovered: None, last_recovery: Instant::now(), untitled_dir: untitled_dir.to_path_buf() };
        Ok((session, canvas, file.data))
    }

    /// Opens a recovery copy in place of the show at `path` (`None`: an
    /// untitled show). It counts as unsaved until the user saves it.
    pub fn recover(copy: &Path, path: Option<&Path>, untitled_dir: &Path) -> Result<(Self, Option<String>, ShowData), StoreError> {
        let (mut session, canvas, data) = Self::open(copy, untitled_dir)?;
        session.path = path.map(Path::to_path_buf);
        Ok((session, canvas, data))
    }

    /// The show just opened is the one in the file.
    pub fn mark_saved(&mut self, now: Current<'_>) {
        self.saved = Some(now.key());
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

    /// Whether the show differs from what was last saved.
    #[must_use]
    pub fn is_modified(&self, now: Current<'_>) -> bool {
        !now.is(self.saved.as_ref())
    }

    /// Saves to the show's file. `Ok(false)`: the show has no file yet,
    /// ask where to save it ([`Session::save_as`]).
    pub fn save(&mut self, now: Current<'_>) -> Result<bool, StoreError> {
        let Some(path) = self.path.clone() else { return Ok(false) };
        self.save_as(&path, now)?;
        Ok(true)
    }

    /// Saves to `path`, which becomes the show's file.
    pub fn save_as(&mut self, path: &Path, now: Current<'_>) -> Result<(), StoreError> {
        sl_store::save(path, &self.file(now))?;
        let old_copy = self.recovery_path();
        self.path = Some(path.to_path_buf());
        self.saved = Some(now.key());
        // The show is saved; removing its copies is tidying only. A copy
        // left behind (file held by an antivirus…) is older than the show
        // just written, so it is never offered: no error to report.
        let _ = remove_if_present(&old_copy);
        let _ = remove_if_present(&self.recovery_path());
        Ok(())
    }

    fn file(&self, now: Current<'_>) -> ShowFile {
        let mut parts = self.parts.clone();
        parts.insert(document::PART.to_owned(), now.canvas.to_owned());
        ShowFile { data: now.patch.data(), parts }
    }

    /// Where this show's recovery copy goes.
    #[must_use]
    pub fn recovery_path(&self) -> PathBuf {
        self.path.as_deref().map_or_else(|| self.untitled_dir.join(UNTITLED_RECOVERY), recovery_of)
    }

    /// Whether a recovery copy should be written now: a minute has passed
    /// and the show changed since the last copy.
    #[must_use]
    pub fn recovery_due(&self, now: Current<'_>, at: Instant) -> bool {
        !now.is(self.recovered.as_ref()) && self.is_modified(now) && at.duration_since(self.last_recovery) >= RECOVERY_EVERY
    }

    /// Writes the recovery copy if it is due. Returns whether it was written.
    pub fn write_recovery_if_due(&mut self, now: Current<'_>, at: Instant) -> Result<bool, StoreError> {
        if !self.recovery_due(now, at) {
            return Ok(false);
        }
        self.last_recovery = at;
        if let Some(dir) = self.recovery_path().parent() {
            std::fs::create_dir_all(dir)?;
        }
        sl_store::save(&self.recovery_path(), &self.file(now))?;
        self.recovered = Some(now.key());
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
    use sl_show::Command;

    fn later() -> Instant {
        Instant::now() + RECOVERY_EVERY + Duration::from_secs(1)
    }

    fn at<'a>(canvas: &'a str, patch: &'a sl_show::Show) -> Current<'a> {
        Current { canvas, patch }
    }

    #[test]
    fn a_new_show_is_unmodified_until_its_canvas_or_patch_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut patch = sl_show::Show::new();
        let mut session = Session::new(dir.path(), at("vide", &patch));
        assert!(!session.is_modified(at("vide", &patch)));
        assert!(session.is_modified(at("une surface", &patch)));
        patch.apply(Command::SetMaster(0.5)).unwrap();
        assert!(session.is_modified(at("vide", &patch)), "a patch change counts too");
        assert!(!session.save(at("vide", &patch)).unwrap(), "no file yet: ask where");
    }

    #[test]
    fn saving_then_opening_gives_back_canvas_and_patch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let mut patch = sl_show::Show::new();
        let mut session = Session::new(dir.path(), at("vide", &patch));
        patch.apply(Command::SetMaster(0.4)).unwrap();
        session.save_as(&path, at("une surface", &patch)).unwrap();
        assert!(!session.is_modified(at("une surface", &patch)));
        assert_eq!(session.title(), "concert");
        let (mut opened, canvas, data) = Session::open(&path, dir.path()).unwrap();
        assert_eq!(canvas.as_deref(), Some("une surface"));
        assert!((data.master - 0.4).abs() < f32::EPSILON);
        let reopened = sl_show::Show::from_data(data);
        opened.mark_saved(at("une surface", &reopened));
        assert!(!opened.is_modified(at("une surface", &reopened)));
    }

    #[test]
    fn the_recovery_copy_is_written_each_minute_only_when_something_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let patch = sl_show::Show::new();
        let mut session = Session::new(dir.path(), at("a", &patch));
        session.save_as(&path, at("a", &patch)).unwrap();
        assert!(!session.write_recovery_if_due(at("a", &patch), later()).unwrap(), "nothing changed");
        assert!(!session.write_recovery_if_due(at("b", &patch), Instant::now()).unwrap(), "not a minute yet");
        assert!(session.write_recovery_if_due(at("b", &patch), later()).unwrap());
        assert_eq!(pending_recovery(Some(&path), dir.path()), Some(recovery_of(&path)));
        session.save(at("b", &patch)).unwrap();
        assert!(!recovery_of(&path).exists(), "saving removes the copy");
        assert_eq!(pending_recovery(Some(&path), dir.path()), None);
    }

    #[test]
    fn a_recovered_copy_opens_unsaved_with_its_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let patch = sl_show::Show::new();
        let mut session = Session::new(dir.path(), at("a", &patch));
        session.save_as(&path, at("a", &patch)).unwrap();
        session.write_recovery_if_due(at("b", &patch), later()).unwrap();
        // softlight closes unexpectedly here.
        let copy = pending_recovery(Some(&path), dir.path()).unwrap();
        let (recovered, canvas, _) = Session::recover(&copy, Some(&path), dir.path()).unwrap();
        assert_eq!(canvas.as_deref(), Some("b"));
        assert!(recovered.is_modified(at("b", &patch)));
        assert_eq!(recovered.path(), Some(path.as_path()));
    }

    #[test]
    fn the_demo_show_goes_through_a_real_file_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.softlight");
        let materials = Path::new("pas-de-materiaux");
        let show = crate::model::Show::demo(Path::new("pas-de-medias"), materials);
        let text = document::to_text(&show, &[]).unwrap();
        let patch = sl_show::Show::new();
        Session::new(dir.path(), at("", &patch)).save_as(&path, at(&text, &patch)).unwrap();
        let (_, canvas, _) = Session::open(&path, dir.path()).unwrap();
        let (back, warnings) = document::from_text(&canvas.unwrap(), materials, &[]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(document::to_text(&back, &[]).unwrap(), text, "reopened exactly as saved");
    }

    #[test]
    fn an_untitled_show_has_its_copy_in_the_application_folder() {
        let dir = tempfile::tempdir().unwrap();
        let patch = sl_show::Show::new();
        let mut session = Session::new(dir.path(), at("a", &patch));
        session.write_recovery_if_due(at("b", &patch), later()).unwrap();
        assert_eq!(pending_recovery(None, dir.path()), Some(dir.path().join(UNTITLED_RECOVERY)));
        session.discard_recovery().unwrap();
        assert_eq!(pending_recovery(None, dir.path()), None);
    }
}