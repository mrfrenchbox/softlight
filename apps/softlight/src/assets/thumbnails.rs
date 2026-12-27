//! The pictures the library's thumbnails are drawn from (`layers`): a small
//! one per image or video file, made in the background (`reads.rs`).
//!
//! The library may hold a folder of hundreds of files and be opened during
//! a show. So `layers` asks only for the files on screen, no more than
//! `AT_ONCE` are read at once, and a picture is let go of as soon as its
//! thumbnail is drawn: nothing big stays in memory. A file whose tile left
//! the screen meanwhile is finished all the same, and its picture waits
//! here until it is drawn.
//!
//! An image is shrunk. A video gives its first picture, from a player of
//! its own that keeps to one core and is stopped at once: what is being
//! shown comes first. Asked on the window's thread, which never waits here.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sl_video::{Decoder, Mode, Options, Picture, Pixels, Player, Playhead, Span, Status, Want};

use super::images;
use super::reads::Reads;

/// Files read at once.
pub const AT_ONCE: usize = 4;
/// Largest picture asked for, twice a thumbnail each way and more.
pub const LARGEST: (u32, u32) = (480, 270);
/// How long a video may take to give its first picture.
const PATIENCE: Duration = Duration::from_secs(20);
/// Time between two looks at a video's player.
const LOOK_EVERY: Duration = Duration::from_millis(5);

/// The small pictures being made, or waiting to be drawn. Owned by `Assets`.
#[derive(Debug, Default)]
pub struct Thumbnails {
    files: Reads<Arc<Picture>>,
    /// The graphics card takes HAP's compressed textures.
    blocks: bool,
}

impl Thumbnails {
    /// Notes this frame's time and takes the pictures made since the last
    /// call (`Reads::collect`).
    pub fn collect(&mut self, now: f64) {
        self.files.collect(now);
    }

    /// Says whether the graphics card takes HAP's compressed textures, as
    /// `Videos::set_blocks`.
    pub const fn set_blocks(&mut self, blocks: bool) {
        self.blocks = blocks;
    }

    /// The small picture of the file at `path`, a `video` or an image, once
    /// made. The first call starts making it, or waits for its turn.
    pub fn picture(&mut self, path: &Path, video: bool) -> Option<Arc<Picture>> {
        if !self.files.is_ready(path) && self.files.reading() >= AT_ONCE {
            return None;
        }
        let blocks = self.blocks;
        self.files.get(path, move |path| if video { first_picture(path, blocks) } else { small_image(path) }).cloned()
    }

    /// Whether the picture of the file at `path` waits to be drawn.
    pub fn is_ready(&self, path: &Path) -> bool {
        self.files.is_ready(path)
    }

    /// The thumbnail of the file at `path` is drawn: its picture is let go
    /// of.
    pub fn drawn(&mut self, path: &Path) {
        self.files.forget(path);
    }

    /// Files being read now.
    #[must_use]
    pub fn making(&self) -> usize {
        self.files.reading()
    }
}

/// An image file, small. Blocks the calling thread while it works.
fn small_image(path: &Path) -> Option<Arc<Picture>> {
    let image = images::load(path, LARGEST)?;
    let size = image.dimensions();
    Some(Arc::new(Picture::new(size, Pixels::Rgba { data: image.into_raw(), opaque: false }, &Arc::default())))
}

/// The first picture of a video file; `None` when it cannot be read, or
/// gave nothing for `PATIENCE`. Blocks the calling thread meanwhile.
fn first_picture(path: &Path, blocks: bool) -> Option<Arc<Picture>> {
    let options = Options { ffmpeg: super::ffmpeg().map(Path::to_path_buf), blocks, one_core: true, card: false };
    let mut player = Player::open(path.to_path_buf(), options);
    let want = Want { head: Playhead::default(), span: Span::OPEN, mode: Mode::Loop, rate: 0.0, limit: LARGEST };
    let started = Instant::now();
    while started.elapsed() < PATIENCE {
        let picture = player.request(&want);
        if picture.is_some() || matches!(player.status(), Status::Failed(_)) {
            return picture;
        }
        std::thread::sleep(LOOK_EVERY);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::reads::tests::settle;
    use super::*;

    /// Image files of `size` pixels in a new folder.
    fn images<const N: usize>(size: (u32, u32)) -> (tempfile::TempDir, [std::path::PathBuf; N]) {
        let dir = tempfile::tempdir().unwrap();
        let paths = std::array::from_fn(|n| dir.path().join(format!("{n}.png")));
        for path in &paths {
            image::RgbaImage::from_pixel(size.0, size.1, image::Rgba([20, 200, 60, 255])).save(path).unwrap();
        }
        (dir, paths)
    }

    #[test]
    fn a_picture_is_made_small_then_let_go_of_once_drawn() {
        let (_dir, [photo]) = images((1920, 1440));
        let mut thumbnails = Thumbnails::default();
        assert!(thumbnails.picture(&photo, false).is_none(), "asked for, not waited for");
        assert_eq!((thumbnails.making(), thumbnails.is_ready(&photo)), (1, false));
        settle(&mut thumbnails.files, &photo, 0.0);
        assert!(thumbnails.is_ready(&photo), "it waits to be drawn");
        assert_eq!(thumbnails.picture(&photo, false).map(|p| p.size()), Some((360, 270)), "with its own shape");
        thumbnails.drawn(&photo);
        assert_eq!((thumbnails.making(), thumbnails.is_ready(&photo)), (0, false));
    }

    #[test]
    fn a_folder_full_of_files_is_read_a_few_at_a_time() {
        let (_dir, photos) = images::<{ AT_ONCE + 2 }>((8, 6));
        let mut thumbnails = Thumbnails::default();
        for photo in &photos {
            assert!(thumbnails.picture(photo, false).is_none());
        }
        assert_eq!(thumbnails.making(), AT_ONCE);
        for photo in &photos[..AT_ONCE] {
            settle(&mut thumbnails.files, photo, 0.0);
            assert!(thumbnails.picture(photo, false).is_some());
        }
        assert!(thumbnails.picture(&photos[AT_ONCE], false).is_none());
        assert_eq!(thumbnails.making(), 1, "there is room for the next ones");
    }

    #[test]
    fn a_hap_video_gives_its_first_picture_without_ffmpeg() {
        let clip = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/sl-hap/tests/data/hap-snappy.mov");
        assert!(first_picture(&clip, true).is_some_and(|p| matches!(p.pixels(), Pixels::Blocks(_))), "as the card takes it");
        assert!(first_picture(&clip, false).is_some_and(|p| matches!(p.pixels(), Pixels::Rgba { .. })));
        assert!(first_picture(Path::new("disparue.mov"), true).is_none(), "given up at once");
    }
}
