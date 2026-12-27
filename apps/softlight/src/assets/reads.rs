//! Files read in the background: each once, on a short-lived thread of its
//! own, so a drive that does not answer holds nothing else up. What a file
//! gave is kept until it is let go of (`forget`). One that cannot be read
//! is tried again every `RETRY_EVERY` seconds while something asks for it:
//! a file on a drive plugged in late comes by itself.
//!
//! Used by `images.rs` (the images surfaces show) and `thumbnails.rs` (the
//! library's small pictures), on the window's thread, which never waits
//! here: a big image takes a good part of a second to decode, and the
//! window holds the application's lock, so the light would stop with it.
//! Another show put in place, a thread still reading ends by itself and
//! what it read is dropped.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

/// Seconds between two readings of a file that cannot be read and is still
/// asked for (as for a video that plays, `videos::RETRY_EVERY`).
pub const RETRY_EVERY: f64 = 5.0;

/// Where a file stands.
#[derive(Debug)]
enum State<T> {
    /// Being read by its thread.
    Reading,
    /// Read, kept until it is let go of.
    Ready(T),
    /// It could not be read, as known at this time, in seconds.
    Failed(f64),
}

/// A file and what reading it gave (`None`: it cannot be read).
type Read<T> = (PathBuf, Option<T>);

/// Every file asked for, by path.
#[derive(Debug)]
pub struct Reads<T> {
    files: HashMap<PathBuf, State<T>>,
    /// This frame's time, in seconds.
    now: f64,
    /// Where the reading threads leave what they read.
    done: (Sender<Read<T>>, Receiver<Read<T>>),
}

impl<T> Default for Reads<T> {
    fn default() -> Self {
        Self { files: HashMap::new(), now: 0.0, done: channel() }
    }
}

impl<T> Reads<T> {
    /// Notes this frame's time and takes what was read since the last call.
    /// Call once per frame, before asking for any file.
    pub fn collect(&mut self, now: f64) {
        self.now = now;
        while let Ok((path, read)) = self.done.1.try_recv() {
            self.files.insert(path, read.map_or(State::Failed(now), State::Ready));
        }
    }

    /// Whether the file at `path`, asked for, is still being read.
    pub fn is_reading(&self, path: &Path) -> bool {
        matches!(self.files.get(path), Some(State::Reading))
    }

    /// Whether the file at `path` was read, and not let go of.
    pub fn is_ready(&self, path: &Path) -> bool {
        matches!(self.files.get(path), Some(State::Ready(_)))
    }

    /// Files being read now.
    pub fn reading(&self) -> usize {
        self.files.values().filter(|state| matches!(state, State::Reading)).count()
    }

    /// Lets go of what the file at `path` gave: asked for again, it is read
    /// again.
    pub fn forget(&mut self, path: &Path) {
        self.files.remove(path);
    }
}

impl<T: Send + 'static> Reads<T> {
    /// What `read` gave for the file at `path`, once done. The first call
    /// starts it, and so does one long enough after a failure. Looked up by
    /// reference: `layers` asks for a still image every frame (to know
    /// whether its picture changed), which must not allocate.
    pub fn get(&mut self, path: &Path, read: impl FnOnce(&Path) -> Option<T> + Send + 'static) -> Option<&T> {
        let due = match self.files.get(path) {
            None => true,
            Some(State::Failed(at)) => !(0.0..RETRY_EVERY).contains(&(self.now - at)),
            Some(State::Reading | State::Ready(_)) => false,
        };
        if due {
            self.start(path.to_path_buf(), read);
        }
        match self.files.get(path) {
            Some(State::Ready(read)) => Some(read),
            _ => None,
        }
    }

    /// Starts the thread that reads `path`; a system that refuses one is a
    /// failure like another, tried again later.
    fn start(&mut self, path: PathBuf, read: impl FnOnce(&Path) -> Option<T> + Send + 'static) {
        let (file, done) = (path.clone(), self.done.0.clone());
        let started = std::thread::Builder::new().name("softlight fichier".to_owned()).spawn(move || {
            // A damaged file that makes a decoder panic is one that cannot
            // be read, not one read for ever.
            let given = catch_unwind(AssertUnwindSafe(|| read(&file))).unwrap_or(None);
            // Nobody listens any more: another show was put in place.
            let _ = done.send((file, given));
        });
        self.files.insert(path, if started.is_ok() { State::Reading } else { State::Failed(self.now) });
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Collects at `now` until `path` is no longer being read.
    pub fn settle<T>(reads: &mut Reads<T>, path: &Path, now: f64) {
        let started = Instant::now();
        while reads.is_reading(path) {
            assert!(started.elapsed() < Duration::from_secs(20), "never read");
            std::thread::sleep(Duration::from_millis(2));
            reads.collect(now);
        }
    }

    fn text(path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    #[test]
    fn a_file_is_read_in_the_background_once_and_kept_until_let_go() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mot.txt");
        std::fs::write(&path, "un").unwrap();
        let mut reads = Reads::default();
        assert!(reads.get(&path, text).is_none(), "asked for, not waited for");
        assert_eq!((reads.is_reading(&path), reads.reading()), (true, 1));
        settle(&mut reads, &path, 0.0);
        assert_eq!(reads.get(&path, text).map(String::as_str), Some("un"));
        std::fs::write(&path, "deux").unwrap();
        reads.collect(1000.0);
        assert_eq!(reads.get(&path, text).map(String::as_str), Some("un"), "kept");
        assert!(reads.is_ready(&path) && reads.reading() == 0);
        reads.forget(&path);
        assert!(reads.get(&path, text).is_none());
        settle(&mut reads, &path, 1000.0);
        assert_eq!(reads.get(&path, text).map(String::as_str), Some("deux"));
    }

    #[test]
    fn a_missing_file_comes_once_its_drive_is_plugged_in() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tard.txt");
        let mut reads = Reads::default();
        assert!(reads.get(&path, text).is_none());
        settle(&mut reads, &path, 10.0);
        std::fs::write(&path, "enfin").unwrap();
        reads.collect(10.0 + RETRY_EVERY - 0.1);
        assert!(reads.get(&path, text).is_none());
        assert!(!reads.is_reading(&path), "not at every frame");
        reads.collect(10.0 + RETRY_EVERY);
        assert!(reads.get(&path, text).is_none());
        settle(&mut reads, &path, 10.0 + RETRY_EVERY);
        assert_eq!(reads.get(&path, text).map(String::as_str), Some("enfin"));
    }

    #[test]
    fn a_file_that_makes_its_reader_panic_is_one_that_cannot_be_read() {
        let mut reads: Reads<()> = Reads::default();
        let path = Path::new("abîmé");
        reads.get(path, |_| panic!("un décodeur qui se trompe"));
        settle(&mut reads, path, 0.0);
        assert!(!reads.is_ready(path));
    }
}
