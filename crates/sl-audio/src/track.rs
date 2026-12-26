//! A file's sound decoded ahead: `ffmpeg` writes samples to a pipe, a
//! thread copies them into a bounded queue the sound card's callback
//! empties (`mix`). A loop goes on in the same queue, cut to the sample,
//! so it has no gap; a short one is kept in memory instead of starting
//! `ffmpeg` at every turn.
//!
//! `start` is called by the speaker's thread; dropping the `Feed` ends the
//! thread and its process.

use std::ffi::OsString;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};
use sl_video::program;

/// Samples of a frame: left and right.
pub const CHANNELS: usize = 2;
/// Seconds decoded ahead.
const AHEAD: f64 = 1.5;
/// A loop up to this long, in seconds, is kept in memory.
const KEPT: f64 = 20.0;
/// Between two looks at a full queue.
const ROOM_EVERY: Duration = Duration::from_millis(15);
/// Frames copied at once.
const PIECE: usize = 1024;
/// Bytes of a frame down the pipe.
pub const FRAME_BYTES: usize = CHANNELS * size_of::<f32>();
/// Bytes of `ffmpeg`'s messages looked at.
const MESSAGES: u64 = 4096;

/// What a track plays: a part of a file, in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub path: PathBuf,
    pub start: f64,
    pub end: f64,
    pub looped: bool,
}

/// Where the frames of a track are in its file: `from` first, up to the
/// end of the part, then round and round.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Course {
    /// Frames per second.
    pub rate: f64,
    from: f64,
    start: f64,
    /// Frames of the first pass, from `from`; `None`: up to the file's end.
    first: Option<u64>,
    /// Frames of each turn after it; `None`: it plays once.
    turn: Option<u64>,
}

impl Course {
    /// The course of `part` played from `from`, at `rate` frames a second.
    pub fn of(part: &Part, from: f64, rate: u32) -> Self {
        let rate = f64::from(rate.max(1));
        let start = if part.start.is_finite() { part.start.max(0.0) } else { 0.0 };
        let known = part.end.is_finite() && part.end > start;
        let from = if from.is_finite() { from.clamp(start, if known { part.end } else { f64::MAX }) } else { start };
        let turn = (known && part.looped).then(|| frames(part.end - start, rate)).filter(|turn| *turn > 0);
        Self { rate, from, start, first: known.then(|| frames(part.end - from, rate)), turn }
    }

    /// The place in the file of frame `count` since the track's start.
    #[allow(clippy::cast_precision_loss)] // hours of sound fit an f64 exactly
    pub fn position(&self, count: u64) -> f64 {
        match (self.first, self.turn) {
            (Some(first), Some(turn)) if count >= first => self.start + ((count - first) % turn) as f64 / self.rate,
            _ => self.from + count as f64 / self.rate,
        }
    }

    /// Seconds of a turn, when it goes round.
    #[allow(clippy::cast_precision_loss)]
    pub fn turn_seconds(&self) -> Option<f64> {
        self.turn.map(|turn| turn as f64 / self.rate)
    }

    /// Where it ends when it plays once.
    #[allow(clippy::cast_precision_loss)]
    pub fn end(&self) -> Option<f64> {
        if self.turn.is_some() { None } else { self.first.map(|first| self.from + first as f64 / self.rate) }
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // rounded, never negative
fn frames(seconds: f64, rate: f64) -> u64 {
    (seconds * rate).round().max(0.0) as u64
}

/// Why a track gives no sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The file has no sound: nothing to say.
    NoSound,
    /// A short reason in French.
    Because(String),
}

/// A track being decoded; dropping it ends it.
#[derive(Debug)]
pub struct Feed {
    stop: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<Failure>>>,
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Feed {
    /// Why it gives nothing, once known.
    pub fn failure(&self) -> Option<Failure> {
        self.failure.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// Starts decoding `part` from `from` with the program `ffmpeg`, at `rate`
/// frames a second.
pub fn start(ffmpeg: &Path, part: &Part, from: f64, rate: u32) -> std::io::Result<(Feed, Consumer<f32>, Course)> {
    let course = Course::of(part, from, rate);
    let ffmpeg = ffmpeg.to_path_buf();
    let path = part.path.clone();
    let (feed, samples) = spawn(course, move |at, length| open(&ffmpeg, &path, at, length, rate))?;
    Ok((feed, samples, course))
}

/// The same with pieces of the file given by `open` (from, seconds).
fn spawn<R: Source>(course: Course, open: impl FnMut(f64, Option<f64>) -> Result<R, Failure> + Send + 'static) -> std::io::Result<(Feed, Consumer<f32>)> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a second and a half
    let room = (AHEAD * course.rate) as usize * CHANNELS;
    let (samples_in, samples) = RingBuffer::new(room.max(PIECE * CHANNELS));
    let feed = Feed { stop: Arc::new(AtomicBool::new(false)), failure: Arc::new(Mutex::new(None)) };
    let (stop, failure) = (Arc::clone(&feed.stop), Arc::clone(&feed.failure));
    std::thread::Builder::new().name("softlight son décodage".to_owned()).spawn(move || {
        let mut out = Out { samples: samples_in, stop };
        if let Err(Ended::Failed(why)) = feed_all(course, open, &mut out) {
            *failure.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
        }
    })?;
    Ok((feed, samples))
}

/// Why a feed is over.
enum Ended {
    /// Nobody listens any more.
    Stopped,
    Failed(Failure),
}

/// The queue towards the sound card, waited for when full.
struct Out {
    samples: Producer<f32>,
    stop: Arc<AtomicBool>,
}

impl Out {
    fn write(&mut self, mut piece: &[f32]) -> Result<(), Ended> {
        while !piece.is_empty() {
            if self.stop.load(Ordering::Relaxed) || self.samples.is_abandoned() {
                return Err(Ended::Stopped);
            }
            // Whole frames only: left and right never change places.
            let count = piece.len().min(self.samples.slots() / CHANNELS * CHANNELS);
            if count == 0 {
                std::thread::sleep(ROOM_EVERY);
                continue;
            }
            let (now, later) = piece.split_at(count);
            if let Ok(chunk) = self.samples.write_chunk_uninit(count) {
                chunk.fill_from_iter(now.iter().copied());
            }
            piece = later;
        }
        Ok(())
    }

    fn silence(&mut self, mut frames: u64) -> Result<(), Ended> {
        const QUIET: [f32; PIECE * CHANNELS] = [0.0; PIECE * CHANNELS];
        while frames > 0 {
            let now = usize::try_from(frames).unwrap_or(PIECE).min(PIECE);
            self.write(&QUIET[..now * CHANNELS])?;
            frames -= now as u64;
        }
        Ok(())
    }
}

/// Samples of a file, and why they stopped short.
pub trait Source: Read + Send {
    /// What went wrong, asked once nothing more comes.
    fn trouble(&mut self) -> Option<Failure>;
}

/// The first pass, then the turns of a loop.
fn feed_all<R: Source>(course: Course, mut open: impl FnMut(f64, Option<f64>) -> Result<R, Failure>, out: &mut Out) -> Result<(), Ended> {
    #[allow(clippy::cast_precision_loss)]
    let seconds = |frames: Option<u64>| frames.map(|n| n as f64 / course.rate);
    let first = match course.first {
        Some(0) => 0,
        first => pass(&mut open(course.from, seconds(first)).map_err(Ended::Failed)?, first, out, None)?,
    };
    let Some(turn) = course.turn else { return Ok(()) };
    let mut sounded = first > 0;
    let short = course.turn_seconds().is_some_and(|s| s <= KEPT);
    loop {
        let mut kept = short.then(Vec::new);
        let read = pass(&mut open(course.start, seconds(course.turn)).map_err(Ended::Failed)?, Some(turn), out, kept.as_mut())?;
        sounded |= read > 0;
        if let Some(kept) = kept {
            loop {
                out.write(&kept)?;
            }
        }
        // A part of the file past the end of its sound: silence, which
        // costs no process.
        if !sounded {
            loop {
                out.silence(turn)?;
            }
        }
    }
}

/// Copies `frames` frames (all there are when `None`) from `source`, with
/// silence after a sound shorter than the picture; keeps a copy in `kept`.
/// Returns the frames really read.
fn pass<R: Source>(source: &mut R, frames: Option<u64>, out: &mut Out, mut kept: Option<&mut Vec<f32>>) -> Result<u64, Ended> {
    let mut bytes = [0_u8; PIECE * FRAME_BYTES];
    let mut piece = [0.0_f32; PIECE * CHANNELS];
    let mut done: u64 = 0;
    while frames.is_none_or(|frames| done < frames) {
        let left = frames.map_or(PIECE, |frames| usize::try_from(frames - done).unwrap_or(PIECE).min(PIECE));
        let read = read_frames(source, &mut bytes[..left * FRAME_BYTES]);
        if read == 0 {
            break;
        }
        for (sample, raw) in piece.iter_mut().zip(bytes[..read * FRAME_BYTES].as_chunks::<4>().0) {
            let value = f32::from_le_bytes(*raw);
            *sample = if value.is_finite() { value.clamp(-1.0, 1.0) } else { 0.0 };
        }
        let samples = &piece[..read * CHANNELS];
        if let Some(kept) = kept.as_deref_mut() {
            kept.extend_from_slice(samples);
        }
        out.write(samples)?;
        done += read as u64;
    }
    if done == 0
        && let Some(why) = source.trouble()
    {
        return Err(Ended::Failed(why));
    }
    if let Some(frames) = frames {
        let missing = frames - done;
        if let Some(kept) = kept {
            let missing = usize::try_from(missing).unwrap_or(0);
            kept.resize(kept.len() + missing * CHANNELS, 0.0);
        }
        out.silence(missing)?;
    }
    Ok(done)
}

/// Fills `bytes` as far as the source goes; gives the whole frames read.
pub fn read_frames(source: &mut impl Read, bytes: &mut [u8]) -> usize {
    let mut filled = 0;
    while filled < bytes.len() {
        match source.read(&mut bytes[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    filled / FRAME_BYTES
}

/// A running `ffmpeg` and its samples; dropping it ends the process.
#[derive(Debug)]
pub struct Process {
    child: std::process::Child,
    samples: BufReader<std::process::ChildStdout>,
}

impl Drop for Process {
    fn drop(&mut self) {
        // Best effort: it may already have ended.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Read for Process {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        self.samples.read(bytes)
    }
}

impl Source for Process {
    fn trouble(&mut self) -> Option<Failure> {
        let mut said = Vec::new();
        self.child.stderr.take()?.take(MESSAGES).read_to_end(&mut said).ok()?;
        reason(&String::from_utf8_lossy(&said))
    }
}

/// What `ffmpeg`'s messages mean for the user; `None`: nothing went wrong
/// (the part asked for is past the end of the sound).
fn reason(said: &str) -> Option<Failure> {
    if said.contains("matches no streams") {
        return Some(Failure::NoSound);
    }
    let known = [("No such file", "fichier introuvable"), ("Invalid data", "fichier abîmé ou format inconnu"), ("Permission denied", "lecture refusée par le système")];
    if let Some((_, reason)) = known.iter().find(|(message, _)| said.contains(message)) {
        return Some(Failure::Because((*reason).to_owned()));
    }
    said.lines().next().filter(|line| !line.trim().is_empty()).map(|_| Failure::Because("son illisible".to_owned()))
}

/// Starts `ffmpeg` on the sound of `path`, from `at` for `length` seconds.
pub fn open(ffmpeg: &Path, path: &Path, at: f64, length: Option<f64>, rate: u32) -> Result<Process, Failure> {
    let args = args(path, at, length, rate).map_err(Failure::Because)?;
    let not_started = |e: &dyn std::fmt::Display| Failure::Because(format!("ffmpeg n'a pas démarré ({e})"));
    let mut child = program::command(ffmpeg).args(args).spawn().map_err(|e| not_started(&e))?;
    let Some(samples) = child.stdout.take() else { return Err(not_started(&"aucune sortie")) };
    Ok(Process { child, samples: BufReader::with_capacity(PIECE * FRAME_BYTES, samples) })
}

/// What `ffmpeg` is told: the first sound of a local file, as raw stereo
/// samples. Only errors are written, so its messages never fill their pipe.
fn args(path: &Path, at: f64, length: Option<f64>, rate: u32) -> Result<Vec<OsString>, String> {
    let mut args = program::input(path, &["-loglevel".into(), "error".into(), "-ss".into(), format!("{at:.6}").into()])?;
    if let Some(length) = length {
        args.extend(["-t".into(), OsString::from(format!("{length:.6}"))]);
    }
    let rate = rate.to_string();
    args.extend(["-map", "0:a:0", "-vn", "-sn", "-dn", "-ac", "2", "-ar", rate.as_str(), "-c:a", "pcm_f32le", "-f", "f32le", "pipe:1"].map(OsString::from));
    Ok(args)
}

#[cfg(test)]
mod tests;
