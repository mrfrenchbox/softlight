//! Making a HAP copy of a video, next to it: `clip.mp4` gives
//! `clip.hap.mov`. `ffmpeg` does the work in the background; it writes
//! under another name, which becomes the final one only once the copy is
//! complete, and an existing file is never replaced.
//!
//! Started and followed by `apps/softlight` (`video_convert.rs`): `poll`
//! once per frame on the window's thread, which never waits. Dropping a
//! conversion that is not over ends it and removes what it wrote.

use std::ffi::OsString;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use crate::ffmpeg::{pipe, program};

/// End of the name of the copy.
const ENDING: &str = "hap.mov";
/// End of its name while it is being written, before a number of its own
/// (`unfinished_path`).
const UNFINISHED: &str = "hap.mov.en-cours";
/// HAP pictures are made of blocks of this side.
const BLOCK: u32 = 4;

/// Where a conversion stands.
#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// Going on; how much is done, 0 to 1, when the length is known.
    Running(Option<f64>),
    /// The copy is there.
    Done(PathBuf),
    /// It could not be made: why, in French.
    Failed(String),
}

/// The file a HAP copy of `source` would be.
#[must_use]
pub fn hap_path(source: &Path) -> PathBuf {
    source.with_extension(ENDING)
}

/// The name `source`'s copy is written under: its own to this conversion
/// (this program's number, then a count), so that two conversions, even
/// by two softlights at once, never write the same file.
fn unfinished_path(source: &Path) -> PathBuf {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    source.with_extension(format!("{UNFINISHED}-{}-{count}", std::process::id()))
}

/// Why a HAP copy of `source` cannot be made, if it cannot: it is already
/// there, or `source` is not a file of this computer. Looks at the disk.
#[must_use]
pub fn refusal(source: &Path) -> Option<String> {
    if program::is_address(source) {
        return Some(program::NOT_A_LOCAL_FILE.to_owned());
    }
    let copy = hap_path(source);
    let name = copy.file_name().unwrap_or_default().to_string_lossy().into_owned();
    copy.exists().then(|| format!("« {name} » existe déjà à côté de la vidéo : rien n'est remplacé"))
}

/// A conversion going on.
#[derive(Debug)]
pub struct Conversion {
    child: Child,
    unfinished: PathBuf,
    copy: PathBuf,
    /// Seconds of video written so far.
    written: Arc<Mutex<f64>>,
    duration: Option<f64>,
    errors: Option<JoinHandle<Vec<String>>>,
    over: bool,
}

impl Conversion {
    /// Starts making a HAP copy of `source` (`alpha`: some of its pixels
    /// may be transparent; `duration`: its length in seconds, if known).
    /// Looks at the disk and starts a process: not under a lock.
    pub fn start(source: &Path, alpha: bool, duration: Option<f64>, ffmpeg: &Path) -> Result<Self, String> {
        if let Some(refusal) = refusal(source) {
            return Err(refusal);
        }
        let unfinished = unfinished_path(source);
        let args = arguments(source, &unfinished, alpha)?;
        let not_started = |e: std::io::Error| format!("ffmpeg n'a pas démarré ({e})");
        let mut child = program::command(ffmpeg).args(args).spawn().map_err(not_started)?;
        let pipes = (child.stdout.take(), child.stderr.take());
        let mut conversion = Self {
            child,
            unfinished,
            copy: hap_path(source),
            written: Arc::default(),
            duration,
            errors: None,
            over: false,
        };
        let (Some(progress), Some(messages)) = pipes else {
            return Err("ffmpeg n'a pas démarré".to_owned());
        };
        let written = Arc::clone(&conversion.written);
        spawn(move || {
            pipe::each_line(BufReader::new(progress), |line| {
                if let Some(seconds) = seconds_written(line) {
                    *written.lock().unwrap_or_else(PoisonError::into_inner) = seconds;
                }
            });
        })
        .map_err(not_started)?;
        let errors = spawn(move || pipe::first_lines(BufReader::new(messages)));
        conversion.errors = Some(errors.map_err(not_started)?);
        Ok(conversion)
    }

    /// The copy being made.
    #[must_use]
    pub fn copy(&self) -> &Path {
        &self.copy
    }

    /// Where it stands. Once it says `Done` or `Failed`, it is over.
    pub fn poll(&mut self) -> Progress {
        match self.child.try_wait() {
            Ok(None) => Progress::Running(self.share()),
            Ok(Some(status)) => self.finish(status.success()),
            Err(e) => self.give_up(format!("ffmpeg ne répond plus ({e})")),
        }
    }

    /// How much is done.
    fn share(&self) -> Option<f64> {
        let written = *self.written.lock().unwrap_or_else(PoisonError::into_inner);
        let duration = self.duration.filter(|d| *d > 0.0)?;
        Some((written / duration).clamp(0.0, 1.0))
    }

    /// The process has ended: the copy gets its name.
    fn finish(&mut self, success: bool) -> Progress {
        if !success {
            let errors = self.errors.take().map(|thread| thread.join().unwrap_or_default());
            return self.give_up(pipe::failure_reason(false, &errors.unwrap_or_default()));
        }
        if let Some(name) = self.copy.file_name().filter(|_| self.copy.exists()) {
            let name = name.to_string_lossy().into_owned();
            return self.give_up(format!("« {name} » est apparu entre-temps : rien n'est remplacé"));
        }
        match std::fs::rename(&self.unfinished, &self.copy) {
            Ok(()) => {
                self.over = true;
                Progress::Done(self.copy.clone())
            }
            Err(e) => self.give_up(format!("copie impossible à ranger ({e})")),
        }
    }

    fn give_up(&mut self, why: String) -> Progress {
        self.clean();
        Progress::Failed(why)
    }

    /// Ends the process and removes what it wrote. Best effort: either may
    /// already be gone.
    fn clean(&mut self) {
        if std::mem::replace(&mut self.over, true) {
            return;
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.unfinished);
    }
}

impl Drop for Conversion {
    fn drop(&mut self) {
        self.clean();
    }
}

fn spawn<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> std::io::Result<JoinHandle<T>> {
    std::thread::Builder::new().name("ffmpeg-conversion".to_owned()).spawn(work)
}

/// What `ffmpeg` is told: the first real video track, at its displayed
/// shape, sides rounded to whole blocks (HAP wants it), in HAP (HAP Alpha
/// for a video with transparency), with its progress on its output. The
/// file under the unfinished name is this conversion's own
/// (`unfinished_path`): `-y` only writes over one an earlier softlight
/// left with the same number.
fn arguments(source: &Path, unfinished: &Path, alpha: bool) -> Result<Vec<OsString>, String> {
    let before = ["-loglevel", "error", "-nostats", "-progress", "pipe:1", "-y"].map(OsString::from);
    let mut args = program::input(source, &before)?;
    let filter = format!(
        "scale=max({BLOCK}\\,round(iw*sar/{BLOCK})*{BLOCK}):max({BLOCK}\\,round(ih/{BLOCK})*{BLOCK}),setsar=1"
    );
    let format = if alpha { "hap_alpha" } else { "hap" };
    let after = ["-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &filter, "-c:v", "hap", "-format", format, "-f", "mov"];
    args.extend(after.map(OsString::from));
    let mut output = OsString::from("file:");
    output.push(unfinished.as_os_str());
    args.push(output);
    Ok(args)
}

/// A line of `-progress`: "out_time_us=1234567" in seconds.
fn seconds_written(line: &str) -> Option<f64> {
    let micros = line.strip_prefix("out_time_us=")?.trim().parse::<f64>().ok()?;
    (micros >= 0.0 && micros.is_finite()).then_some(micros / 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_is_beside_the_video_under_its_name() {
        assert_eq!(hap_path(Path::new("clips/boucle.mp4")), Path::new("clips/boucle.hap.mov"));
        assert_eq!(hap_path(Path::new("clips/v1.2.mov")), Path::new("clips/v1.2.hap.mov"));
    }

    #[test]
    fn an_existing_copy_is_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("boucle.mp4");
        assert_eq!(refusal(&source), None);
        std::fs::write(hap_path(&source), b"deja la").unwrap();
        assert!(refusal(&source).is_some_and(|why| why.contains("boucle.hap.mov")));
        let refused = Conversion::start(&source, false, None, Path::new("ffmpeg")).unwrap_err();
        assert!(refused.contains("existe déjà"), "{refused}");
        assert_eq!(std::fs::read(hap_path(&source)).unwrap(), b"deja la");
        assert!(refusal(Path::new("http://x/clip.mp4")).is_some());
    }

    #[test]
    fn ffmpeg_writes_under_another_name_first() {
        let args = arguments(Path::new("a.mp4"), Path::new("a.hap.mov.en-cours"), false).unwrap();
        let args: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args.last().unwrap(), "file:a.hap.mov.en-cours");
        let after = |option: &str| args[args.iter().position(|a| a == option).unwrap() + 1].clone();
        assert_eq!(after("-c:v"), "hap");
        assert_eq!(after("-format"), "hap");
        assert_eq!(after("-f"), "mov");
        assert!(after("-vf").contains("round(ih/4)*4"));
        let alpha = arguments(Path::new("a.mov"), Path::new("b"), true).unwrap();
        assert!(alpha.iter().any(|a| a == "hap_alpha"));
    }

    #[test]
    fn two_conversions_never_write_the_same_unfinished_file() {
        let first = unfinished_path(Path::new("clips/boucle.mp4"));
        let second = unfinished_path(Path::new("clips/boucle.mp4"));
        assert_ne!(first, second);
        for path in [&first, &second] {
            let name = path.file_name().unwrap().to_string_lossy();
            assert!(name.starts_with(&format!("boucle.hap.mov.en-cours-{}-", std::process::id())), "{name}");
            assert_eq!(path.parent(), Some(Path::new("clips")), "beside the video");
        }
    }

    #[test]
    fn progress_is_read_from_ffmpeg_s_lines() {
        assert_eq!(seconds_written("out_time_us=2500000"), Some(2.5));
        assert_eq!(seconds_written("out_time_us=N/A"), None);
        assert_eq!(seconds_written("out_time_us=-20"), None);
        assert_eq!(seconds_written("frame=12"), None);
    }

    #[test]
    fn a_program_that_does_not_start_is_said_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("boucle.mp4");
        std::fs::write(&source, b"video").unwrap();
        let program = dir.path().join("pas-de-ffmpeg");
        let failed = Conversion::start(&source, false, None, &program).unwrap_err();
        assert!(failed.starts_with("ffmpeg n'a pas démarré"), "{failed}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
