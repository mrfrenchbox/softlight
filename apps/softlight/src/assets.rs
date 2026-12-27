//! Image files, video players and cameras of the show. An image is read and
//! decoded once, in the background (`images.rs`), as RGBA bytes ready for
//! the graphics card. A video is played by `sl-video` (softlight itself for
//! HAP, `ffmpeg` for the rest), one player per playhead (`video_play`):
//! `videos.rs` keeps them, stops those nobody asked for lately, and learns
//! what each file is. A camera is read once for all (`cameras.rs`). The
//! library's thumbnails have small pictures of their own (`thumbnails.rs`).
//!
//! Asked by `layers` inside `Layers::update`, on the window's thread, for
//! each picture it draws every frame. Neither blocks it: an image comes
//! once its file is decoded, then is kept for the show; a video's player
//! works on threads of its own and gives the best picture it has, and so
//! does a camera's reader. `DesignApp::replace_show` puts a fresh `Assets`
//! in place when another show is opened, which stops every one of them.

pub mod cameras;
mod images;
mod reads;
mod thumbnails;
mod videos;

use std::path::{Path, PathBuf};

use cameras::Cameras;
use images::Images;
use thumbnails::Thumbnails;
pub use videos::{Stream, Videos};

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

/// Image files and video players of the show, by path. Owned by
/// `DesignApp`.
#[derive(Debug, Default)]
pub struct Assets {
    /// The image files.
    images: Images,
    /// The library's small pictures.
    pub thumbnails: Thumbnails,
    /// The video players.
    pub videos: Videos,
    /// The cameras being read.
    pub cameras: Cameras,
}

impl Assets {
    /// The decoded picture of an image file: read in the background from
    /// the first time it is asked for (`Images::picture`).
    pub fn image(&mut self, path: &Path) -> Option<Frame<'_>> {
        self.images.picture(path)
    }

    /// Asks for an image file, and says whether it is still being read.
    pub fn image_waits(&mut self, path: &Path) -> bool {
        self.image(path).is_none() && self.images.is_reading(path)
    }

    /// Says whether the graphics card takes HAP's compressed textures: the
    /// videos opened from now on hand them over as they are.
    pub const fn set_blocks(&mut self, blocks: bool) {
        self.videos.set_blocks(blocks);
        self.thumbnails.set_blocks(blocks);
    }

    /// Notes this frame's time, takes the images read since the last call
    /// and stops the video players and the cameras nobody asked for lately
    /// (`Videos::retire_idle`, `Cameras::retire_idle`). Call once per
    /// frame, before asking for any picture.
    pub fn retire_idle(&mut self, now: f64) {
        self.images.collect(now);
        self.thumbnails.collect(now);
        self.videos.retire_idle(now);
        self.cameras.retire_idle(now);
    }

    /// Video players and cameras running now, and thumbnails being made,
    /// for the Performances window.
    #[must_use]
    pub fn players(&self) -> usize {
        self.videos.players() + self.cameras.count() + self.thumbnails.making()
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
