//! Video input for the spike: an `ffmpeg` process decodes a file to raw
//! RGBA at canvas size, and a reader thread keeps only the newest frame.
//! This tests the upload and sampling path; the final decoder is still open.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::gpu::{CANVAS_HEIGHT, CANVAS_WIDTH};

/// Size of one decoded RGBA frame.
const FRAME_BYTES: usize = (CANVAS_WIDTH as usize) * (CANVAS_HEIGHT as usize) * 4;

#[derive(Debug, Default)]
struct Shared {
    latest: Mutex<Option<Vec<u8>>>,
    decoded: AtomicU64,
}

#[derive(Debug)]
pub struct VideoInput {
    child: Child,
    shared: Arc<Shared>,
}

impl VideoInput {
    /// Starts decoding `path` in a loop, paced at the file's frame rate.
    pub fn start(path: &Path) -> std::io::Result<Self> {
        let size = format!("{CANVAS_WIDTH}x{CANVAS_HEIGHT}");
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
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("ffmpeg has no stdout"))?;
        let shared = Arc::new(Shared::default());
        let writer = Arc::clone(&shared);
        std::thread::spawn(move || {
            let mut frame = vec![0u8; FRAME_BYTES];
            while stdout.read_exact(&mut frame).is_ok() {
                writer.decoded.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut slot) = writer.latest.lock() {
                    *slot = Some(frame.clone());
                }
            }
        });
        Ok(Self { child, shared })
    }

    /// Takes the newest decoded frame, if one arrived since the last call.
    pub fn take_frame(&self) -> Option<Vec<u8>> {
        self.shared
            .latest
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    /// Frames decoded since start.
    pub fn decoded_frames(&self) -> u64 {
        self.shared.decoded.load(Ordering::Relaxed)
    }
}

impl Drop for VideoInput {
    fn drop(&mut self) {
        // Best effort: the process may already have exited.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
