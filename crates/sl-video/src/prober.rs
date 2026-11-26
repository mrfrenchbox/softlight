//! What the videos of a library are (`ClipInfo`), found in the background
//! before anyone plays them: the length of a video is then known when a
//! scene launches it, so its in point and its loop are right at once.
//!
//! One thread for all files, one file at a time (opening a HAP file is
//! quick; any other asks `ffmpeg`, about a tenth of a second). The window's
//! thread asks and collects, and never waits. The thread ends when the
//! `Prober` is dropped, after the file it is reading.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use crate::clip::ClipInfo;
use crate::decoder::{Failure, OpenError, Options};
use crate::ffmpeg::probe;
use crate::hap::HapDecoder;

/// A file looked at: what it is, or why it cannot be read.
pub type Found = (PathBuf, Result<ClipInfo, Failure>);

/// Looks at video files in the background.
#[derive(Debug)]
pub struct Prober {
    asked: Sender<PathBuf>,
    found: Receiver<Found>,
}

impl Prober {
    /// Starts the thread. Without it (the system refused one) nothing is
    /// ever found: each video is then described once it plays.
    #[must_use]
    pub fn start(options: Options) -> Self {
        let (asked, to_do) = channel::<PathBuf>();
        let (done, found) = channel();
        let work = move || {
            for path in to_do {
                let clip = clip_of(&path, &options);
                if done.send((path, clip)).is_err() {
                    return;
                }
            }
        };
        let named = std::thread::Builder::new().name("softlight vidéo infos".to_owned());
        // Refused: `asked` then has no listener, and `ask` does nothing.
        drop(named.spawn(work));
        Self { asked, found }
    }

    /// Asks for a file to be looked at.
    pub fn ask(&self, path: PathBuf) {
        // No listener: see `start`.
        let _ = self.asked.send(path);
    }

    /// A file that was looked at, if one is ready.
    #[must_use]
    pub fn take(&self) -> Option<Found> {
        self.found.try_recv().ok()
    }
}

/// What `path` is. Waits for the disk, and for `ffmpeg` when it is not HAP.
fn clip_of(path: &Path, options: &Options) -> Result<ClipInfo, Failure> {
    match HapDecoder::describe(path) {
        Ok(clip) => return Ok(clip),
        Err(OpenError::Failed(failure)) => return Err(failure),
        Err(OpenError::NotMine) => {}
    }
    let program = options.ffmpeg.as_deref().ok_or(Failure::NoFfmpeg)?;
    probe::describe(path, program).map(|described| described.clip)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn found(prober: &Prober) -> Found {
        let give_up = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(found) = prober.take() {
                return found;
            }
            assert!(Instant::now() < give_up, "nothing found");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn files_are_looked_at_in_the_background_one_after_the_other() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sl-hap/tests/data");
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("clip.mp4");
        std::fs::write(&other, b"pas une video").unwrap();
        let prober = Prober::start(Options::default());
        assert!(prober.take().is_none(), "nothing asked");
        prober.ask(data.join("hap-q.mov"));
        prober.ask(other.clone());
        prober.ask(dir.path().join("disparu.mov"));
        let (path, clip) = found(&prober);
        assert!(path.ends_with("hap-q.mov"));
        let clip = clip.unwrap();
        assert_eq!((clip.codec.as_str(), clip.size), ("HAP Q", (64, 48)));
        assert!((clip.duration.unwrap() - 0.4).abs() < 1e-6);
        assert_eq!(found(&prober), (other, Err(Failure::NoFfmpeg)));
        let missing = Failure::Because("fichier introuvable".to_owned());
        assert_eq!(found(&prober).1, Err(missing));
    }
}
