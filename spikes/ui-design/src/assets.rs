//! Loads image files and plays video files for the mock-up, and turns any
//! library entry into a picture. Videos are decoded by the `ffmpeg` command
//! at a fixed size; the final software will use a native decoder.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::media::{Category, Generator, Media, Params, Source};
use crate::render::{self, Buffer};

/// Size videos are decoded at, and images loaded at.
const VIDEO_W: usize = 960;
const VIDEO_H: usize = 540;
const IMAGE_W: usize = 1920;
const IMAGE_H: usize = 1080;
/// Bytes in one decoded RGBA video frame.
const FRAME_BYTES: usize = VIDEO_W * VIDEO_H * 4;

#[derive(Debug)]
struct VideoPlayer {
    child: Child,
    latest: Arc<Mutex<Option<Vec<u8>>>>,
    last: Option<Buffer>,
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
    images: HashMap<PathBuf, Option<Buffer>>,
    videos: HashMap<PathBuf, Option<VideoPlayer>>,
}

impl Assets {
    /// A picture of `media` at the requested size, at time `t`.
    /// `params` are the media's settings as they are out now (a scene or a
    /// timeline may have changed them).
    pub fn render(
        &mut self,
        media: &Media,
        params: &Params,
        t: f64,
        bpm: f32,
        (w, h): (usize, usize),
    ) -> Buffer {
        match &media.source {
            Source::Generator(g) => render::generate(*g, params, t, bpm, w, h),
            Source::Live(l) => render::live(*l, params, t, w, h),
            Source::Effect(e) => {
                // Effects are previewed on a rainbow so their action is visible.
                let demo = render::generate(Generator::Rainbow, &Params::default(), t, bpm, w, h);
                render::apply(*e, params.amount, &demo, t, bpm)
            }
            Source::File(path) => {
                let frame = match media.category {
                    Category::Video => self.video_frame(path),
                    _ => self.image(path),
                };
                frame.map_or_else(|| missing(w, h), |b| b.resized(w, h))
            }
        }
    }

    fn image(&mut self, path: &Path) -> Option<&Buffer> {
        self.images
            .entry(path.to_path_buf())
            .or_insert_with(|| load_image(path))
            .as_ref()
    }

    fn video_frame(&mut self, path: &Path) -> Option<&Buffer> {
        let player = self
            .videos
            .entry(path.to_path_buf())
            .or_insert_with(|| start_video(path))
            .as_mut()?;
        let fresh = player.latest.lock().ok().and_then(|mut slot| slot.take());
        if let Some(bytes) = fresh {
            player.last = Some(Buffer::from_rgba(VIDEO_W, VIDEO_H, &bytes));
        }
        player.last.as_ref()
    }
}

fn load_image(path: &Path) -> Option<Buffer> {
    let img = image::open(path).ok()?.to_rgba8();
    let w = u32::try_from(IMAGE_W).ok()?;
    let h = u32::try_from(IMAGE_H).ok()?;
    let resized = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
    Some(Buffer::from_rgba(IMAGE_W, IMAGE_H, resized.as_raw()))
}

fn start_video(path: &Path) -> Option<VideoPlayer> {
    let size = format!("scale={VIDEO_W}:{VIDEO_H}");
    let mut child = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-re",
            "-stream_loop",
            "-1",
            "-i",
        ])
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
        let mut frame = vec![0u8; FRAME_BYTES];
        while stdout.read_exact(&mut frame).is_ok() {
            if let Ok(mut slot) = writer.lock() {
                *slot = Some(frame.clone());
            }
        }
    });
    Some(VideoPlayer {
        child,
        latest,
        last: None,
    })
}

/// A dim checker shown when a file cannot be read.
fn missing(w: usize, h: usize) -> Buffer {
    Buffer::from_fn(w, h, |u, v| {
        #[allow(clippy::cast_possible_truncation)] // small cell indices
        let on = ((u * 8.0) as i32 + (v * 5.0) as i32) % 2 == 0;
        if on {
            [0.25, 0.1, 0.1]
        } else {
            [0.1, 0.05, 0.05]
        }
    })
}
