//! Live pictures of a camera or a capture card of this computer, read by the
//! `ffmpeg` program with what each system offers (`system`).
//!
//! A `LiveReader` keeps at it until it is dropped: it looks for the device by
//! its name, starts `ffmpeg` on it, and begins again when it is unplugged,
//! gives nothing for a while, or comes back. Only the newest picture is
//! kept: a late one is worth nothing here. The last picture stays when the
//! device goes; whoever shows it decides what to do with it (`status`).
//!
//! A device can only be read once at a time: one reader is shared by
//! everything that shows the camera (`apps/softlight`, `assets/cameras.rs`).
//! No call here waits: a reader has three threads of its own, one that
//! starts the process and reads its pictures, one that reads its messages,
//! one that ends a process gone silent.

mod system;

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::colors::{Matrix, YuvColors};
use crate::ffmpeg::pipe::{self, PictureReader, Wire};
use crate::ffmpeg::program;
use crate::picture::{Picture, Pixels, Pool};
use system::{Attempt, Reach, System};

pub use system::Device;

/// Between two looks for a device that is not there, or gives nothing.
const RETRY: Duration = Duration::from_secs(2);
/// Before a device whose pictures stopped is opened again.
const AGAIN: Duration = Duration::from_millis(300);
/// How long a device may take to give its first picture…
const FIRST_PICTURE: Duration = Duration::from_secs(6);
/// … and how long it may then stay silent before it is opened again.
const SILENCE: Duration = Duration::from_secs(3);
/// Between two looks at how long it has been silent.
const WATCH: Duration = Duration::from_millis(500);
/// Pictures are counted over at least this long.
const COUNTED: Duration = Duration::from_secs(1);
/// What `system::output` asks `ffmpeg` for, whatever the device gives.
const COLORS: YuvColors = YuvColors { matrix: Matrix::Bt709, full_range: false, left_sited: false };
/// What is said of a device that opens and shows nothing.
const NO_PICTURE: &str = "aucune image reçue : est-elle allumée, et quelque chose est-il branché dessus ?";

/// How live pictures reach softlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Way {
    /// A device of this computer, read here through `ffmpeg`.
    #[default]
    Plugged,
    /// A source of the network, read by `sl-share`.
    Ndi,
    /// A picture another program of this computer shares (Spout on Windows,
    /// Syphon on a Mac), read by `sl-share`.
    Local,
}

/// A device as a show names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Wanted {
    pub way: Way,
    /// Its name, as the system gives it.
    pub name: String,
    /// Where it is plugged in, as the system says it (`Device::place`): it
    /// tells apart two devices of the same name, nothing more.
    pub place: String,
    /// The size asked of it; `None`: chosen here. It may give another.
    pub size: Option<(u32, u32)>,
}

/// How a device is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveStatus {
    /// Looked for or started; no picture yet.
    Starting,
    /// Its pictures come.
    Playing,
    /// No device of that name on this computer, or no longer.
    Absent,
    /// It is there and gives nothing: why, in a few French words.
    Failed(String),
    /// There is no `ffmpeg` to read it.
    NoFfmpeg,
}

/// The cameras and capture cards of this computer. Waits for the system
/// (up to a second or so): never on the window's thread.
#[must_use]
pub fn devices(ffmpeg: Option<&Path>) -> Vec<Device> {
    match (System::here(), ffmpeg) {
        (Some(system), Some(program)) => system.devices(program),
        _ => Vec::new(),
    }
}

/// A camera being read.
#[derive(Debug)]
pub struct LiveReader {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    state: Mutex<State>,
    /// `stop` was set.
    stopped: Condvar,
}

#[derive(Debug)]
struct State {
    latest: Option<Arc<Picture>>,
    status: LiveStatus,
    /// Pictures per second, as counted lately.
    rate: f32,
    /// The process going on.
    child: Option<Child>,
    /// When it must have given a picture, or it is ended.
    due: Instant,
    stop: bool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits, unless the reader is dropped meanwhile: `true` then.
    fn wait(&self, time: Duration) -> bool {
        let state = self.lock();
        let (state, _) = self.stopped.wait_timeout_while(state, time, |s| !s.stop).unwrap_or_else(PoisonError::into_inner);
        state.stop
    }

    /// Ends the process if it is silent for too long, until the reader is
    /// dropped. Some systems say nothing when a device is unplugged.
    fn watch(&self) {
        while !self.wait(WATCH) {
            let mut state = self.lock();
            if state.due < Instant::now()
                && let Some(child) = &mut state.child
            {
                // Its reading thread sees the stream end. Best effort: it
                // may just have ended by itself.
                let _ = child.kill();
            }
        }
    }
}

impl Drop for LiveReader {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.stop = true;
        if let Some(child) = &mut state.child {
            // Its reading thread then waits for it and ends.
            let _ = child.kill();
        }
        drop(state);
        self.shared.stopped.notify_all();
    }
}

impl LiveReader {
    /// Starts reading `wanted` with the program `ffmpeg`.
    #[must_use]
    pub fn open(wanted: Wanted, ffmpeg: Option<PathBuf>) -> Self {
        match (System::here(), ffmpeg) {
            (Some(system), Some(program)) => Self::open_with(wanted, program, system),
            (None, _) => Self::still(LiveStatus::Failed("les caméras ne sont pas lues sur ce système".to_owned())),
            (_, None) => Self::still(LiveStatus::NoFfmpeg),
        }
    }

    fn open_with(wanted: Wanted, program: PathBuf, reach: impl Reach) -> Self {
        let reader = Self::still(LiveStatus::Starting);
        let reading = Reading { wanted, program, reach, shared: Arc::clone(&reader.shared), pool: Arc::default() };
        let watched = Arc::clone(&reader.shared);
        let started = spawn("softlight caméra", move || reading.run()).and_then(|()| spawn("caméra-veille", move || watched.watch()));
        if let Err(e) = started {
            let mut state = reader.shared.lock();
            state.status = LiveStatus::Failed(format!("la caméra n'a pas démarré ({e})"));
            // One without the other is of no use.
            state.stop = true;
        }
        reader
    }

    /// A reader that reads nothing.
    fn still(status: LiveStatus) -> Self {
        let state = State { latest: None, status, rate: 0.0, child: None, due: Instant::now(), stop: false };
        Self { shared: Arc::new(Shared { state: Mutex::new(state), stopped: Condvar::new() }) }
    }

    /// The newest picture, also once the device is gone; `None` until the
    /// first one.
    #[must_use]
    pub fn latest(&self) -> Option<Arc<Picture>> {
        self.shared.lock().latest.clone()
    }

    /// How the device is doing.
    #[must_use]
    pub fn status(&self) -> LiveStatus {
        self.shared.lock().status.clone()
    }

    /// Pictures per second, as counted lately; 0 when none come.
    #[must_use]
    pub fn rate(&self) -> f32 {
        self.shared.lock().rate
    }
}

/// Starts a named thread that ends by itself.
fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    std::thread::Builder::new().name(name.to_owned()).spawn(work).map(drop)
}

/// How a process ended.
#[derive(Debug, PartialEq, Eq)]
enum Ended {
    /// The reader was dropped.
    Stopped,
    /// It gave pictures, then no more.
    AfterPictures,
    /// It never gave one: why, in French.
    Without(String),
}

/// The thread that starts the processes and reads their pictures.
struct Reading<R> {
    wanted: Wanted,
    program: PathBuf,
    reach: R,
    shared: Arc<Shared>,
    pool: Arc<Pool>,
}

impl<R: Reach> Reading<R> {
    /// Reads the device each time it is there, until the reader is dropped.
    fn run(self) {
        // The way of opening it that worked last.
        let mut known: Option<Attempt> = None;
        loop {
            let wait = match system::pick(self.reach.devices(&self.program), &self.wanted) {
                None => {
                    self.trouble(LiveStatus::Absent);
                    RETRY
                }
                Some(device) => match self.try_all(&device, known) {
                    Ok(worked) => {
                        known = Some(worked);
                        AGAIN
                    }
                    Err(Some(why)) => {
                        self.trouble(LiveStatus::Failed(why));
                        RETRY
                    }
                    Err(None) => return,
                },
            };
            if self.shared.wait(wait) {
                return;
            }
        }
    }

    /// Opens `device` in every way until one gives pictures, `known` first,
    /// and reads them to their end. That way; else why none did, or nothing
    /// when the reader was dropped.
    fn try_all(&self, device: &Device, known: Option<Attempt>) -> Result<Attempt, Option<String>> {
        let others = self.reach.attempts().iter().copied().filter(|a| Some(*a) != known);
        let mut why = None;
        for attempt in known.into_iter().chain(others) {
            match self.play(device, attempt) {
                Ended::Stopped => return Err(None),
                Ended::AfterPictures => return Ok(attempt),
                Ended::Without(reason) => {
                    if reason == NO_PICTURE {
                        // It opened, and took its time: worth saying now.
                        self.trouble(LiveStatus::Failed(reason.clone()));
                    }
                    why = Some(reason);
                }
            }
        }
        Err(Some(why.unwrap_or_else(|| NO_PICTURE.to_owned())))
    }

    fn trouble(&self, status: LiveStatus) {
        let mut state = self.shared.lock();
        (state.status, state.rate) = (status, 0.0);
    }

    /// One process, from its start to its end.
    fn play(&self, device: &Device, attempt: Attempt) -> Ended {
        let args = self.reach.input(device, attempt, self.wanted.size).into_iter().chain(system::output());
        let mut child = match program::command(&self.program).args(args).spawn() {
            Ok(child) => child,
            Err(e) => return Ended::Without(format!("ffmpeg n'a pas démarré ({e})")),
        };
        let pipes = (child.stdout.take(), child.stderr.take());
        {
            let mut state = self.shared.lock();
            state.due = Instant::now() + FIRST_PICTURE;
            if state.stop {
                let _ = child.kill();
            }
            state.child = Some(child);
        }
        let (Some(pictures), Some(messages)) = pipes else {
            return self.ended(false, &[]);
        };
        let errors = std::thread::Builder::new().name("caméra-messages".to_owned()).spawn(move || pipe::first_lines(BufReader::new(messages)));
        let gave = self.read(BufReader::new(pictures));
        // The stream may have broken with the process still there.
        if let Some(child) = &mut self.shared.lock().child {
            let _ = child.kill();
        }
        let errors = errors.map(|thread| thread.join().unwrap_or_default()).unwrap_or_default();
        self.ended(gave, &errors)
    }

    /// Reads pictures until there are no more; whether there was one.
    fn read(&self, pictures: impl std::io::BufRead) -> bool {
        let mut reader = PictureReader::new(pictures, Wire::Yuv, COLORS);
        let mut count = Count::default();
        loop {
            let mut data = self.pool.take_bytes();
            let Ok(size) = reader.next_into(&mut data) else { return count.any };
            let picture = Picture::new(size, Pixels::Yuv420 { data, colors: reader.colors() }, &self.pool);
            let now = Instant::now();
            count.add(now);
            let mut state = self.shared.lock();
            let before = state.latest.replace(Arc::new(picture));
            state.status = LiveStatus::Playing;
            state.rate = count.rate;
            state.due = now + SILENCE;
            drop(state);
            // Gives its buffer back without the lock.
            drop(before);
        }
    }

    /// Waits for the process to be over, and says how it went.
    fn ended(&self, gave: bool, errors: &[String]) -> Ended {
        let (child, stop, late) = {
            let mut state = self.shared.lock();
            state.rate = 0.0;
            (state.child.take(), state.stop, state.due < Instant::now())
        };
        if let Some(mut child) = child {
            // It was ended, or ended by itself.
            let _ = child.wait();
        }
        match (stop, gave) {
            (true, _) => Ended::Stopped,
            (false, true) => Ended::AfterPictures,
            (false, false) if late => Ended::Without(NO_PICTURE.to_owned()),
            (false, false) => Ended::Without(system::reason(errors)),
        }
    }
}

/// Counts live pictures as they come; also those of `sl-share`.
#[derive(Debug, Default)]
pub struct Count {
    since: Option<Instant>,
    pictures: u16,
    /// Pictures per second, as counted lately.
    pub rate: f32,
    any: bool,
}

impl Count {
    /// One more picture, at `now`.
    pub fn add(&mut self, now: Instant) {
        self.any = true;
        let Some(since) = self.since else {
            self.since = Some(now);
            return;
        };
        self.pictures = self.pictures.saturating_add(1);
        let time = now.duration_since(since);
        if time >= COUNTED {
            self.rate = f32::from(self.pictures) / time.as_secs_f32();
            (self.since, self.pictures) = (Some(now), 0);
        }
    }
}

#[cfg(test)]
mod tests;
