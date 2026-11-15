//! The show being worked on and its file. The show file changes only when
//! the user saves (Ctrl+S); meanwhile a recovery copy is written next to
//! it every minute, so an unexpected close loses at most a minute. The
//! copy is removed once the show is saved or closed on purpose.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use sl_show::Show;
use sl_store::StoreError;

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
    pub show: Show,
    path: Option<PathBuf>,
    /// The show's revision when it was last saved; `None`: never saved in
    /// this state (a recovered copy).
    saved_revision: Option<u64>,
    /// The revision last written to the recovery copy.
    recovery_revision: u64,
    last_recovery: Instant,
    /// Where the recovery copy of an untitled show goes.
    untitled_dir: PathBuf,
}

impl Session {
    /// An empty show, never saved.
    #[must_use]
    pub fn new(untitled_dir: &Path) -> Self {
        let show = Show::new();
        let revision = show.revision();
        Self { show, path: None, saved_revision: Some(revision), recovery_revision: revision, last_recovery: Instant::now(), untitled_dir: untitled_dir.to_path_buf() }
    }

    /// Opens a saved show.
    pub fn open(path: &Path, untitled_dir: &Path) -> Result<Self, StoreError> {
        let show = Show::from_data(sl_store::load(path)?);
        Ok(Self { path: Some(path.to_path_buf()), ..Self::with(show, untitled_dir) })
    }

    /// Opens a recovery copy in place of the show at `path` (`None`: an
    /// untitled show). It counts as unsaved until the user saves it.
    pub fn recover(copy: &Path, path: Option<&Path>, untitled_dir: &Path) -> Result<Self, StoreError> {
        let show = Show::from_data(sl_store::load(copy)?);
        Ok(Self { path: path.map(Path::to_path_buf), saved_revision: None, ..Self::with(show, untitled_dir) })
    }

    fn with(show: Show, untitled_dir: &Path) -> Self {
        let revision = show.revision();
        Self { show, path: None, saved_revision: Some(revision), recovery_revision: revision, last_recovery: Instant::now(), untitled_dir: untitled_dir.to_path_buf() }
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

    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.saved_revision != Some(self.show.revision())
    }

    /// Saves to the show's file. `Ok(false)`: the show has no file yet,
    /// ask where to save it ([`Session::save_as`]).
    pub fn save(&mut self) -> Result<bool, StoreError> {
        let Some(path) = self.path.clone() else { return Ok(false) };
        self.save_as(&path)?;
        Ok(true)
    }

    /// Saves to `path`, which becomes the show's file.
    pub fn save_as(&mut self, path: &Path) -> Result<(), StoreError> {
        sl_store::save(path, &self.show.data())?;
        let old_copy = self.recovery_path();
        self.path = Some(path.to_path_buf());
        self.saved_revision = Some(self.show.revision());
        // The show is saved; removing its copies is tidying only. A copy
        // left behind (file held by an antivirus…) is older than the show
        // just written, so it is never offered: no error to report.
        let _ = remove_if_present(&old_copy);
        let _ = remove_if_present(&self.recovery_path());
        Ok(())
    }

    /// Where this show's recovery copy goes.
    #[must_use]
    pub fn recovery_path(&self) -> PathBuf {
        self.path.as_deref().map_or_else(|| self.untitled_dir.join(UNTITLED_RECOVERY), recovery_of)
    }

    /// Writes the recovery copy if a minute has passed and something
    /// changed since the last one. Returns whether a copy was written.
    pub fn write_recovery_if_due(&mut self, now: Instant) -> Result<bool, StoreError> {
        let changed = self.show.revision() != self.recovery_revision && self.is_modified();
        if !changed || now.duration_since(self.last_recovery) < RECOVERY_EVERY {
            return Ok(false);
        }
        self.last_recovery = now;
        if let Some(dir) = self.recovery_path().parent() {
            std::fs::create_dir_all(dir)?;
        }
        sl_store::save(&self.recovery_path(), &self.show.data())?;
        self.recovery_revision = self.show.revision();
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

/// A recovery copy worth offering at launch: one left by an unexpected
/// close, newer than the saved show (or for a show never saved).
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

    #[test]
    fn a_new_show_is_unmodified_until_changed() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path());
        assert!(!session.is_modified());
        session.show.apply(Command::SetMaster(0.5)).unwrap();
        assert!(session.is_modified());
        assert!(!session.save().unwrap(), "no file yet: ask where");
    }

    #[test]
    fn saving_then_opening_gives_back_the_show() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let mut session = Session::new(dir.path());
        session.show.apply(Command::SetMaster(0.4)).unwrap();
        session.save_as(&path).unwrap();
        assert!(!session.is_modified());
        assert_eq!(session.title(), "concert");
        let opened = Session::open(&path, dir.path()).unwrap();
        assert!((opened.show.master() - 0.4).abs() < f32::EPSILON);
        assert!(!opened.is_modified());
    }

    #[test]
    fn the_recovery_copy_is_written_each_minute_only_when_something_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let mut session = Session::new(dir.path());
        session.save_as(&path).unwrap();
        assert!(!session.write_recovery_if_due(later()).unwrap(), "nothing changed");
        session.show.apply(Command::SetMaster(0.2)).unwrap();
        assert!(!session.write_recovery_if_due(Instant::now()).unwrap(), "not a minute yet");
        assert!(session.write_recovery_if_due(later()).unwrap());
        assert!(recovery_of(&path).exists());
        assert_eq!(pending_recovery(Some(&path), dir.path()), Some(recovery_of(&path)));
        session.save().unwrap();
        assert!(!recovery_of(&path).exists(), "saving removes the copy");
        assert_eq!(pending_recovery(Some(&path), dir.path()), None);
    }

    #[test]
    fn a_recovered_copy_opens_unsaved_with_its_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("concert.softlight");
        let mut session = Session::new(dir.path());
        session.save_as(&path).unwrap();
        session.show.apply(Command::SetMaster(0.2)).unwrap();
        session.write_recovery_if_due(later()).unwrap();
        // softlight closes unexpectedly here.
        let copy = pending_recovery(Some(&path), dir.path()).unwrap();
        let recovered = Session::recover(&copy, Some(&path), dir.path()).unwrap();
        assert!(recovered.is_modified());
        assert!((recovered.show.master() - 0.2).abs() < f32::EPSILON);
        assert_eq!(recovered.path(), Some(path.as_path()));
    }

    #[test]
    fn an_untitled_show_has_its_copy_in_the_application_folder() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(dir.path());
        session.show.apply(Command::SetMaster(0.2)).unwrap();
        session.write_recovery_if_due(later()).unwrap();
        assert_eq!(pending_recovery(None, dir.path()), Some(dir.path().join(UNTITLED_RECOVERY)));
        session.discard_recovery().unwrap();
        assert_eq!(pending_recovery(None, dir.path()), None);
    }
}
