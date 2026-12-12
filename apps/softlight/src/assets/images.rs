//! The image files of the show: each is read and decoded once, in the
//! background, then kept for the show as RGBA bytes ready for the graphics
//! card. A file that cannot be read is tried again every `RETRY_EVERY`
//! seconds while something asks for it, as a video is: an image on a drive
//! plugged in late comes by itself.
//!
//! Asked through `Assets` by `layers`, on the window's thread, which never
//! waits here: a big picture takes a good part of a second to decode, and
//! the window holds the application's lock, so the light would stop with
//! it. Each file is read on a short-lived thread of its own, so a drive
//! that does not answer holds nothing else up. Another show put in place,
//! a thread still reading ends by itself and its picture is dropped.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use super::Frame;

/// Largest side images are kept at.
const IMAGE_MAX_SIDE: u32 = 2048;
/// Seconds between two readings of a file that cannot be read and is still
/// asked for (as for a video, `videos::RETRY_EVERY`).
const RETRY_EVERY: f64 = 5.0;

/// A decoded picture, kept between frames.
#[derive(Debug)]
struct Picture {
    rgba: Vec<u8>,
    size: (u32, u32),
}

/// Where an image file stands.
#[derive(Debug)]
enum State {
    /// Being read by its thread.
    Reading,
    /// Decoded, kept for the show.
    Ready(Picture),
    /// It could not be read, as known at this time, in seconds.
    Failed(f64),
}

/// A file and what reading it gave (`None`: it cannot be read).
type Read = (PathBuf, Option<Picture>);

/// Every image file asked for, by path. Owned by `Assets`.
#[derive(Debug)]
pub struct Images {
    files: HashMap<PathBuf, State>,
    /// This frame's time, in seconds.
    now: f64,
    /// Where the reading threads leave what they read.
    done: (Sender<Read>, Receiver<Read>),
}

impl Default for Images {
    fn default() -> Self {
        Self { files: HashMap::new(), now: 0.0, done: channel() }
    }
}

impl Images {
    /// Notes this frame's time and takes what was read since the last call.
    /// Call once per frame, before asking for any picture.
    pub fn collect(&mut self, now: f64) {
        self.now = now;
        while let Ok((path, picture)) = self.done.1.try_recv() {
            self.files.insert(path, picture.map_or(State::Failed(now), State::Ready));
        }
    }

    /// The picture of the file at `path`, once decoded. The first call
    /// starts reading it, and so does one long enough after a failure.
    /// Looked up by reference: `layers` asks for a still image every frame
    /// (to know whether its picture changed), which must not allocate.
    pub fn picture(&mut self, path: &Path) -> Option<Frame<'_>> {
        let due = match self.files.get(path) {
            None => true,
            Some(State::Failed(at)) => !(0.0..RETRY_EVERY).contains(&(self.now - at)),
            Some(State::Reading | State::Ready(_)) => false,
        };
        if due {
            self.read(path.to_path_buf());
        }
        match self.files.get(path) {
            Some(State::Ready(picture)) => Some(Frame { rgba: &picture.rgba, size: picture.size, version: 1 }),
            _ => None,
        }
    }

    /// As `picture`, for a library thumbnail: starts reading a file only
    /// when no other is being read, so a library full of images is read one
    /// at a time.
    pub fn thumbnail(&mut self, path: &Path) -> Option<Frame<'_>> {
        let ready = matches!(self.files.get(path), Some(State::Ready(_)));
        if !ready && self.files.values().any(|state| matches!(state, State::Reading)) {
            return None;
        }
        self.picture(path)
    }

    /// Whether the file at `path`, asked for, is still being read.
    pub fn is_reading(&self, path: &Path) -> bool {
        matches!(self.files.get(path), Some(State::Reading))
    }

    /// Whether the last reading of the file at `path` failed.
    pub fn has_failed(&self, path: &Path) -> bool {
        matches!(self.files.get(path), Some(State::Failed(_)))
    }

    /// Starts the thread that reads `path`; a system that refuses one is a
    /// failure like another, tried again later.
    fn read(&mut self, path: PathBuf) {
        let (file, done) = (path.clone(), self.done.0.clone());
        let started = std::thread::Builder::new().name("softlight image".to_owned()).spawn(move || {
            // A damaged file that makes the decoder panic is one that
            // cannot be read, not one read for ever.
            let picture = std::panic::catch_unwind(|| load(&file)).unwrap_or(None);
            // Nobody listens any more: another show was put in place.
            let _ = done.send((file, picture));
        });
        self.files.insert(path, if started.is_ok() { State::Reading } else { State::Failed(self.now) });
    }
}

/// Reads and decodes an image file, shrunk to `IMAGE_MAX_SIDE` at most.
/// Blocks the calling thread while it works.
fn load(path: &Path) -> Option<Picture> {
    let img = image::open(path).ok()?;
    let img = if img.width().max(img.height()) > IMAGE_MAX_SIDE {
        img.resize(IMAGE_MAX_SIDE, IMAGE_MAX_SIDE, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let size = rgba.dimensions();
    Some(Picture { rgba: rgba.into_raw(), size })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Collects at `now` until `path` is no longer being read.
    fn settle(images: &mut Images, path: &Path, now: f64) {
        let started = Instant::now();
        while images.is_reading(path) {
            assert!(started.elapsed() < Duration::from_secs(20), "never read");
            std::thread::sleep(Duration::from_millis(2));
            images.collect(now);
        }
    }

    fn save(path: &Path, (w, h): (u32, u32)) {
        image::RgbaImage::from_pixel(w, h, image::Rgba([20, 200, 60, 255])).save(path).unwrap();
    }

    #[test]
    fn an_image_is_read_in_the_background_once_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vert.png");
        save(&path, (8, 6));
        let mut images = Images::default();
        assert!(images.picture(&path).is_none(), "asked for, not waited for");
        assert!(images.is_reading(&path));
        settle(&mut images, &path, 0.0);
        let frame = images.picture(&path).unwrap();
        assert_eq!((frame.size, &frame.rgba[..4]), ((8, 6), &[20, 200, 60, 255][..]));
        std::fs::remove_file(&path).unwrap();
        images.collect(1000.0);
        assert!(images.picture(&path).is_some(), "kept for the show");
    }

    #[test]
    fn a_missing_image_comes_once_its_drive_is_plugged_in() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tard.png");
        let mut images = Images::default();
        assert!(images.picture(&path).is_none());
        settle(&mut images, &path, 10.0);
        save(&path, (4, 4));
        images.collect(10.0 + RETRY_EVERY - 0.1);
        assert!(images.picture(&path).is_none());
        assert!(!images.is_reading(&path) && images.has_failed(&path), "not at every frame");
        images.collect(10.0 + RETRY_EVERY);
        assert!(images.picture(&path).is_none());
        settle(&mut images, &path, 10.0 + RETRY_EVERY);
        assert!(images.picture(&path).is_some());
    }

    #[test]
    fn a_large_image_is_shrunk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("grande.png");
        save(&path, (4096, 1024));
        assert_eq!(load(&path).map(|p| p.size), Some((2048, 512)));
    }

    #[test]
    fn thumbnails_are_read_one_at_a_time_and_never_hold_a_surface_up() {
        let dir = tempfile::tempdir().unwrap();
        let [first, second, shown] = ["a.png", "b.png", "c.png"].map(|name| dir.path().join(name));
        for path in [&first, &second, &shown] {
            save(path, (8, 6));
        }
        let mut images = Images::default();
        assert!(images.thumbnail(&first).is_none() && images.thumbnail(&second).is_none());
        assert!(images.is_reading(&first) && !images.is_reading(&second));
        images.picture(&shown);
        assert!(images.is_reading(&shown), "a surface's image is read at once");
        settle(&mut images, &first, 0.0);
        settle(&mut images, &shown, 0.0);
        assert!(images.thumbnail(&first).is_some());
        images.thumbnail(&second);
        assert!(images.is_reading(&second));
    }
}
