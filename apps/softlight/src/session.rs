//! The show file being worked on. The file changes only when the user
//! saves (Ctrl+S); meanwhile a recovery copy is written next to it every
//! minute when something changed, so an unexpected close loses at most a
//! minute. The copy is removed once the show is saved or closed on purpose.
//! A show never saved has its copy in softlight's data folder.
//!
//! A file holds the patch (`sl_show::Show`, as the file's data) and named
//! parts: the canvas as text (`document.rs`), the copy of the user's
//! materials (`material_copies.rs`, set before each write by
//! `set_materials`), and any part a newer softlight wrote, kept as read
//! and written back unchanged. Comparing the
//! canvas text and the patch's revision with those last saved tells
//! whether there are unsaved changes.
//!
//! Used by `files.rs`, on the window's thread. Opening reads the whole
//! file (`sl_store`, SQLite) while the window waits, under the
//! application's lock. Saving and the recovery copy are split so the disk
//! is never waited for under that lock: `prepare` makes a `Snapshot` under
//! it, the snapshot is written outside it (`deferred.rs`), then `saved_to`
//! or `recovery_written` notes it. Only the recovery copy written as
//! softlight ends (`write_recovery_now`) is written in one go.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use sl_show::ShowData;
use sl_store::{ShowFile, StoreError};

use crate::{document, material_copies};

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

/// One state of the show, ready to be written to a file with nothing else
/// needed: made under the application's lock (`Session::prepare`), written
/// outside it, so the playback thread keeps the light going while the disk
/// works (a save waits until the file is truly on the disk).
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// What the file will hold.
    file: ShowFile,
    /// What tells this state from another (`Current::key`).
    key: (String, u64),
    /// The session that made it (`Session::id`): by the time it is
    /// written, another show may be in place.
    session: u64,
}

impl Snapshot {
    /// Writes the show file at `path` (the old file is replaced only once
    /// the new one is whole). Blocks while the disk works.
    pub fn write_to(&self, path: &Path) -> Result<(), StoreError> {
        sl_store::save(path, &self.file)
    }

    /// Writes it as a recovery copy at `path`, making its folder if needed.
    pub fn write_recovery_to(&self, path: &Path) -> Result<(), StoreError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        self.write_to(path)
    }
}

/// The show file being worked on, and its recovery copy.
#[derive(Debug)]
pub struct Session {
    /// The show's file; `None` until it is first saved.
    path: Option<PathBuf>,
    /// Every part of the file as read: those this softlight does not
    /// write (from a newer one) are written back unchanged.
    parts: BTreeMap<String, String>,
    /// The state as last saved or opened; `None`: never saved in this
    /// state (a recovered copy, or not marked yet).
    saved: Option<(String, u64)>,
    /// The state as last written to the recovery copy.
    recovered: Option<(String, u64)>,
    /// When the recovery copy was last written, or the session began: the
    /// next copy waits `RECOVERY_EVERY` from here.
    last_recovery: Instant,
    /// Where the recovery copy of an untitled show goes.
    untitled_dir: PathBuf,
    /// Tells this session from every other one of this run: two untitled
    /// shows keep their recovery copy at the same place.
    id: u64,
}

/// A number no other session of this run has.
fn next_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Session {
    /// A new show, never saved, in the state `now`.
    #[must_use]
    pub fn new(untitled_dir: &Path, now: Current<'_>) -> Self {
        Self { path: None, parts: BTreeMap::new(), saved: Some(now.key()), recovered: None, last_recovery: Instant::now(), untitled_dir: untitled_dir.to_path_buf(), id: next_id() }
    }

    /// Reads a show file: the session, the canvas text to rebuild the
    /// canvas from (none for a file made before the canvas was saved) and
    /// the patch. Once both are rebuilt, [`Session::mark_saved`] says so.
    pub fn open(path: &Path, untitled_dir: &Path) -> Result<(Self, Option<String>, ShowData), StoreError> {
        let file = sl_store::load(path)?;
        let canvas = file.parts.get(document::PART).cloned();
        let session = Self { path: Some(path.to_path_buf()), parts: file.parts, saved: None, recovered: None, last_recovery: Instant::now(), untitled_dir: untitled_dir.to_path_buf(), id: next_id() };
        Ok((session, canvas, file.data))
    }

    /// Opens a recovery copy in place of the show at `path` (`None`: an
    /// untitled show). It counts as unsaved until the user saves it.
    pub fn recover(copy: &Path, path: Option<&Path>, untitled_dir: &Path) -> Result<(Self, Option<String>, ShowData), StoreError> {
        let (mut session, canvas, data) = Self::open(copy, untitled_dir)?;
        session.path = path.map(Path::to_path_buf);
        Ok((session, canvas, data))
    }

    /// The copy of the user's materials the file carried, as text
    /// (`material_copies.rs`): none for a show saved before it existed.
    #[must_use]
    pub fn materials_text(&self) -> Option<&str> {
        self.parts.get(material_copies::PART).map(String::as_str)
    }

    /// The copy of the user's materials the next write holds (`None`: no
    /// copy to keep; a stale one is then dropped). Under the application's
    /// lock, just before `prepare` or a write of the recovery copy.
    pub fn set_materials(&mut self, text: Option<String>) {
        match text {
            Some(text) => self.parts.insert(material_copies::PART.to_owned(), text),
            None => self.parts.remove(material_copies::PART),
        };
    }

    /// The show just opened is the one in the file.
    pub fn mark_saved(&mut self, now: Current<'_>) {
        self.saved = Some(now.key());
    }

    /// The show's file, if it was ever saved or opened from one.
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
    #[cfg(test)]
    pub fn save(&mut self, now: Current<'_>) -> Result<bool, StoreError> {
        let Some(path) = self.path.clone() else { return Ok(false) };
        self.save_as(&path, now)?;
        Ok(true)
    }

    /// Saves to `path`, which becomes the show's file: the three steps the
    /// window takes apart (`prepare`, `Snapshot::write_to`, `saved_to`),
    /// in one go.
    #[cfg(test)]
    pub fn save_as(&mut self, path: &Path, now: Current<'_>) -> Result<(), StoreError> {
        let snapshot = self.prepare(now);
        snapshot.write_to(path)?;
        self.saved_to(path, &snapshot);
        Ok(())
    }

    /// The show as it is `now`, ready to be written to a file: the first
    /// step of a save, done under the application's lock. The writing
    /// itself (`Snapshot::write_to`, which waits for the disk) is done
    /// outside it, then `saved_to` or `recovery_written` says it is done.
    #[must_use]
    pub fn prepare(&self, now: Current<'_>) -> Snapshot {
        Snapshot { file: self.file(now), key: now.key(), session: self.id }
    }

    /// `snapshot` was written to `path`, which becomes the show's file.
    pub fn saved_to(&mut self, path: &Path, snapshot: &Snapshot) {
        let old_copy = self.recovery_path();
        self.path = Some(path.to_path_buf());
        self.saved = Some(snapshot.key.clone());
        // The show is saved; removing its copies is tidying only. A copy
        // left behind (file held by an antivirus…) is older than the show
        // just written, so it is never offered: no error to report.
        let _ = remove_if_present(&old_copy);
        let _ = remove_if_present(&self.recovery_path());
    }

    /// What is written: the patch, and every part with the canvas replaced.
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
    #[cfg(test)]
    pub fn write_recovery_if_due(&mut self, now: Current<'_>, at: Instant) -> Result<bool, StoreError> {
        let Some((path, snapshot)) = self.prepare_recovery(now, at) else { return Ok(false) };
        snapshot.write_recovery_to(&path)?;
        self.recovery_written(&snapshot);
        Ok(true)
    }

    /// The recovery copy to write if one is due at `at`: where, and the
    /// show as it is `now`. The minute until the next copy counts from
    /// here, written or not (a disk that refuses is not asked again every
    /// two seconds). Under the application's lock; the writing is done
    /// outside it (`Snapshot::write_recovery_to`), then `recovery_written`.
    pub fn prepare_recovery(&mut self, now: Current<'_>, at: Instant) -> Option<(PathBuf, Snapshot)> {
        if !self.recovery_due(now, at) {
            return None;
        }
        self.last_recovery = at;
        Some((self.recovery_path(), self.prepare(now)))
    }

    /// `snapshot` is now in the recovery copy.
    pub fn recovery_written(&mut self, snapshot: &Snapshot) {
        self.recovered = Some(snapshot.key.clone());
    }

    /// `snapshot` was written as a recovery copy at `path`, outside the
    /// application's lock: noted (`true`) if it is this session's, that is
    /// still where this show keeps its copy, and the copy holds something
    /// the show's file does not. Otherwise nothing is noted (`false`) and
    /// the copy is stale: while it was being written the show was saved
    /// (under another name, or in this very state), or another show was
    /// put in place (maybe an untitled one, whose copy goes to the same
    /// place). A stale copy is to be removed (`discard_copy`): left
    /// behind, it would be offered at a later launch for nothing.
    pub fn recovery_written_at(&mut self, path: &Path, snapshot: &Snapshot) -> bool {
        let ours = snapshot.session == self.id && path == self.recovery_path();
        if !ours || self.saved.as_ref() == Some(&snapshot.key) {
            return false;
        }
        self.recovery_written(snapshot);
        true
    }

    /// Writes the recovery copy at once, whatever the minute, if the show
    /// has changes that neither its file nor a copy holds: for softlight
    /// ending without the close question (⌘Q on a Mac, a logout, a
    /// shutdown), so the next launch offers them. Returns whether it wrote.
    pub fn write_recovery_now(&mut self, now: Current<'_>) -> Result<bool, StoreError> {
        if now.is(self.recovered.as_ref()) || !self.is_modified(now) {
            return Ok(false);
        }
        self.write_recovery(now, Instant::now()).map(|()| true)
    }

    fn write_recovery(&mut self, now: Current<'_>, at: Instant) -> Result<(), StoreError> {
        self.last_recovery = at;
        let snapshot = self.prepare(now);
        snapshot.write_recovery_to(&self.recovery_path())?;
        self.recovery_written(&snapshot);
        Ok(())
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

/// Removes a recovery copy that is nobody's any more
/// (`Session::recovery_written_at`); one already gone is no error. Waits
/// for the disk: call it without the application's lock.
pub fn discard_copy(path: &Path) -> Result<(), StoreError> {
    remove_if_present(path)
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
    fn changes_go_into_the_recovery_copy_at_once_when_softlight_ends_without_asking() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let patch = sl_show::Show::new();
        let mut session = Session::new(dir.path(), at("a", &patch));
        session.save_as(&path, at("a", &patch)).unwrap();
        assert!(!session.write_recovery_now(at("a", &patch)).unwrap(), "nothing changed: no copy");
        assert!(session.write_recovery_now(at("b", &patch)).unwrap(), "changed a second ago: written all the same");
        assert_eq!(pending_recovery(Some(&path), dir.path()), Some(recovery_of(&path)));
        assert!(!session.write_recovery_now(at("b", &patch)).unwrap(), "already in the copy");
    }

    #[test]
    fn a_recovery_copy_is_noted_only_while_it_is_still_this_show_s() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let patch = sl_show::Show::new();
        let mut session = Session::new(dir.path(), at("a", &patch));
        session.save_as(&path, at("a", &patch)).unwrap();
        // The usual case: written where the session keeps its copy.
        let (copy, snapshot) = session.prepare_recovery(at("b", &patch), later()).unwrap();
        assert!(session.recovery_written_at(&copy, &snapshot));
        assert!(!session.recovery_due(at("b", &patch), later() + RECOVERY_EVERY), "noted: not written again for the same state");
        // Saved under another name while the copy was being written: the
        // copy next to the old file is nobody's any more.
        let (copy, snapshot) = session.prepare_recovery(at("c", &patch), later() + RECOVERY_EVERY).unwrap();
        session.save_as(&dir.path().join("tournée.softlight"), at("c", &patch)).unwrap();
        assert!(!session.recovery_written_at(&copy, &snapshot));
        // Another show's session never notes it either.
        let mut other = Session::new(dir.path(), at("vide", &patch));
        assert!(!other.recovery_written_at(&copy, &snapshot));
        assert!(other.recovery_due(at("d", &patch), later()), "nothing was noted on it");
        // Two untitled shows keep their copy at the same place: the copy
        // of the first is still not the second's.
        let mut first = Session::new(dir.path(), at("vide", &patch));
        let (copy, snapshot) = first.prepare_recovery(at("e", &patch), later()).unwrap();
        let mut second = Session::new(dir.path(), at("vide", &patch));
        assert_eq!(second.recovery_path(), copy);
        assert!(!second.recovery_written_at(&copy, &snapshot));
        assert!(first.recovery_written_at(&copy, &snapshot));
    }

    #[test]
    fn a_recovery_copy_of_the_very_state_just_saved_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let patch = sl_show::Show::new();
        let mut session = Session::new(dir.path(), at("a", &patch));
        session.save_as(&path, at("a", &patch)).unwrap();
        // The copy fell due in the very frame the user saved: same state,
        // same place, written just after the show's file.
        let (copy, snapshot) = session.prepare_recovery(at("b", &patch), later()).unwrap();
        session.save(at("b", &patch)).unwrap();
        assert!(!session.recovery_written_at(&copy, &snapshot), "the file holds it all: the copy would be offered for nothing");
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
        // The same demo on a 60 × 40 m stage, grown around the axe.
        let mut big = crate::model::Show::demo(Path::new("pas-de-medias"), materials);
        big.resize_stage(crate::model::Stage::new(60.0, 40.0), crate::model::Anchor::default()).unwrap();
        for show in [show, big] {
            let text = document::to_text(&show, &[]).unwrap();
            let patch = sl_show::Show::new();
            Session::new(dir.path(), at("", &patch)).save_as(&path, at(&text, &patch)).unwrap();
            let (_, canvas, _) = Session::open(&path, dir.path()).unwrap();
            let (back, warnings) = document::from_text(&canvas.unwrap(), materials, &[]).unwrap();
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(document::to_text(&back, &[]).unwrap(), text, "reopened exactly as saved");
            assert_eq!(back.stage, show.stage);
        }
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