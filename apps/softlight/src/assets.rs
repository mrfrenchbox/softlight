//! Image files and video players of the show. An image is read and decoded
//! once, as RGBA bytes ready for the graphics card. A video is played by
//! `sl-video` (softlight itself for HAP, `ffmpeg` for the rest), one player
//! per playhead (`video_play`): `videos.rs` keeps them, stops those nobody
//! asked for lately, and learns what each file is.
//!
//! Asked by `layers` inside `Layers::update`, on the window's thread, for
//! each picture it draws every frame. An image file is read and decoded on
//! that thread the first time it is asked for, which blocks it, then kept
//! for the show. A video never blocks it: its player works on threads of
//! its own and gives the best picture it has. `DesignApp::replace_show`
//! puts a fresh `Assets` in place when another show is opened, which stops
//! every player.

mod videos;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub use videos::{Stream, Videos};

/// Largest side images are kept at.
const IMAGE_MAX_SIDE: u32 = 2048;

/// One picture to upload: its pixels and a number that changes when they do.
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    /// RGBA, 8 bits per channel, top row first.
    pub rgba: &'a [u8],
    /// Width and height, in pixels.
    pub size: (u32, u32),
    /// Changes with the pixels: the texture is uploaded again only then.
    pub version: u64,
}

/// A decoded picture, kept between frames.
#[derive(Debug)]
struct Picture {
    rgba: Vec<u8>,
    size: (u32, u32),
    /// 1 for an image.
    version: u64,
}

/// Image files and video players of the show, by path. Owned by
/// `DesignApp`.
#[derive(Debug, Default)]
pub struct Assets {
    /// Decoded images; `None` when the file could not be read (not tried
    /// again until another show is opened).
    images: HashMap<PathBuf, Option<Picture>>,
    /// The video players.
    pub videos: Videos,
}

impl Assets {
    /// The decoded picture of an image file, read and decoded the first
    /// time (which blocks). Looked up by reference: `layers` asks for a
    /// still image every frame (to know whether its picture changed),
    /// which must not allocate.
    pub fn image(&mut self, path: &Path) -> Option<Frame<'_>> {
        if !self.images.contains_key(path) {
            self.images.insert(path.to_path_buf(), load_image(path));
        }
        let picture = self.images.get(path)?.as_ref()?;
        Some(Frame { rgba: &picture.rgba, size: picture.size, version: picture.version })
    }

    /// Notes this frame's time and stops the video players nobody asked
    /// for lately (`Videos::retire_idle`). Call once per frame, before
    /// asking for any picture.
    pub fn retire_idle(&mut self, now: f64) {
        self.videos.retire_idle(now);
    }

    /// Video players running now, for the Performances window.
    #[must_use]
    pub fn players(&self) -> usize {
        self.videos.players()
    }

    /// Why a video asked for lately cannot play, in a few French words
    /// (`None` while it starts or plays, and when `ffmpeg` is missing).
    #[must_use]
    pub fn video_error(&self, path: &Path) -> Option<String> {
        self.videos.error(path)
    }

    /// Whether the video at `path`, asked for lately, will give no picture.
    #[must_use]
    pub fn video_failed(&self, path: &Path) -> bool {
        self.videos.failed(path)
    }
}

/// Reads and decodes an image file, shrunk to `IMAGE_MAX_SIDE` at most.
/// Blocks the calling thread while it works.
fn load_image(path: &Path) -> Option<Picture> {
    let img = image::open(path).ok()?;
    let img = if img.width().max(img.height()) > IMAGE_MAX_SIDE {
        img.resize(IMAGE_MAX_SIDE, IMAGE_MAX_SIDE, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let size = rgba.dimensions();
    Some(Picture { rgba: rgba.into_raw(), size, version: 1 })
}

/// Whether videos other than HAP cannot play because `ffmpeg` is nowhere
/// to be found (the inspector says so instead of leaving a black surface).
#[must_use]
pub fn ffmpeg_missing() -> bool {
    ffmpeg().is_none()
}

/// The `ffmpeg` program, looked for once: `SOFTLIGHT_FFMPEG` when set,
/// else one placed next to softlight's own program (a portable copy can
/// carry it), else the one on the PATH, else (macOS) where Homebrew and
/// MacPorts put it (`sl_video::find_ffmpeg`).
#[must_use]
pub fn ffmpeg() -> Option<&'static Path> {
    static FOUND: std::sync::LazyLock<Option<PathBuf>> = std::sync::LazyLock::new(|| {
        let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
        sl_video::find_ffmpeg(std::env::var_os("SOFTLIGHT_FFMPEG"), beside, std::env::var_os("PATH"))
    });
    FOUND.as_deref()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_is_decoded_once_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vert.png");
        image::RgbaImage::from_pixel(8, 6, image::Rgba([20, 200, 60, 255])).save(&path).unwrap();
        let mut assets = Assets::default();
        let frame = assets.image(&path).unwrap();
        assert_eq!((frame.size, frame.version, &frame.rgba[..4]), ((8, 6), 1, &[20, 200, 60, 255][..]));
        std::fs::remove_file(&path).unwrap();
        assert!(assets.image(&path).is_some(), "kept for the show");
        assert!(assets.image(&dir.path().join("absente.png")).is_none());
    }

    #[test]
    fn a_large_image_is_shrunk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("grande.png");
        image::RgbaImage::new(4096, 1024).save(&path).unwrap();
        assert_eq!(Assets::default().image(&path).map(|f| f.size), Some((2048, 512)));
    }
}
