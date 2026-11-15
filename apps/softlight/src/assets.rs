//! Loads image files and plays video files for the mock-up, as RGBA bytes
//! ready to upload to the graphics card. Videos are decoded by the
//! `ffmpeg` command at a fixed size; the final software will use a native
//! decoder (HAP, H.264).

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// Size videos are decoded at.
const VIDEO_W: u32 = 1280;
const VIDEO_H: u32 = 720;
/// Largest side images are kept at.
const IMAGE_MAX_SIDE: u32 = 2048;
/// Bytes per RGBA pixel.
const BYTES_PER_PIXEL: usize = 4;

/// One picture to upload: its pixels and a number that changes when they do.
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    pub rgba: &'a [u8],
    pub size: (u32, u32),
    pub version: u64,
}

#[derive(Debug)]
struct Picture {
    rgba: Vec<u8>,
    size: (u32, u32),
    version: u64,
}

#[derive(Debug)]
struct VideoPlayer {
    child: Child,
    latest: Arc<Mutex<Option<Vec<u8>>>>,
    last: Option<Picture>,
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        // Best effort: the process may already have exited.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Debug, Default)]
pub struct Assets {
    images: HashMap<PathBuf, Option<Picture>>,
    videos: HashMap<PathBuf, Option<VideoPlayer>>,
}

impl Assets {
    /// The current picture of an image or video file, if it can be read.
    pub fn frame(&mut self, path: &Path, video: bool) -> Option<Frame<'_>> {
        let picture = if video { self.video_frame(path) } else { self.image(path) }?;
        Some(Frame { rgba: &picture.rgba, size: picture.size, version: picture.version })
    }

    fn image(&mut self, path: &Path) -> Option<&Picture> {
        self.images.entry(path.to_path_buf()).or_insert_with(|| load_image(path)).as_ref()
    }

    fn video_frame(&mut self, path: &Path) -> Option<&Picture> {
        let player = self.videos.entry(path.to_path_buf()).or_insert_with(|| start_video(path)).as_mut()?;
        let fresh = player.latest.lock().ok().and_then(|mut slot| slot.take());
        if let Some(rgba) = fresh {
            let version = player.last.as_ref().map_or(1, |p| p.version + 1);
            player.last = Some(Picture { rgba, size: (VIDEO_W, VIDEO_H), version });
        }
        player.last.as_ref()
    }
}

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

fn start_video(path: &Path) -> Option<VideoPlayer> {
    let size = format!("scale={VIDEO_W}:{VIDEO_H}");
    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-re", "-stream_loop", "-1", "-i"])
        .arg(path)
        .args(["-vf", &size, "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let latest = Arc::new(Mutex::new(None));
    let writer = Arc::clone(&latest);
    std::thread::spawn(move || {
        let bytes = VIDEO_W as usize * VIDEO_H as usize * BYTES_PER_PIXEL;
        let mut frame = vec![0u8; bytes];
        while stdout.read_exact(&mut frame).is_ok() {
            if let Ok(mut slot) = writer.lock() {
                *slot = Some(frame.clone());
            }
        }
    });
    Some(VideoPlayer { child, latest, last: None })
}
