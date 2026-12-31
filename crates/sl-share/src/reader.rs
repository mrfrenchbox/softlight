//! A source of another program, read like a camera: `ShareReader` keeps the
//! newest picture and says how the source is doing, as `sl_video`'s
//! `LiveReader` does for a camera.
//!
//! A reader has a thread of its own, on an `Inlet`, until it is dropped. A
//! source that goes is waited for: its `Inlet` finds it again by its name.
//! NDI missing, it is looked for again now and then: it may be installed
//! meanwhile.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sl_video::{LiveCount, LiveStatus, Picture, Pixels, Pool};

use crate::Way;
use crate::ndi::{self, Finder, Ndi};
use crate::port::{Heard, Inlet, Received};

/// How long the network has to answer when its sources are listed.
const LISTEN: Duration = Duration::from_millis(1500);
/// Between two tries when the way is missing or refuses.
const RETRY: Duration = Duration::from_secs(2);
/// The longest wait for one picture: how soon a dropped reader ends.
const STEP: Duration = Duration::from_millis(200);
/// A source silent for this long gives nothing any more.
const SILENCE: Duration = Duration::from_secs(3);
const NO_PICTURE: &str = "la source est là, mais n'envoie pas d'image";

/// The sources of the network, by name, in order; else why there can be
/// none, with a runtime already loaded. Waits for the network: never on the
/// window's thread.
///
/// # Errors
/// NDI refuses to look.
#[doc(hidden)]
pub fn sources_of(ndi: &Ndi) -> Result<Vec<String>, String> {
    let finder = Finder::new(ndi).ok_or("NDI refuse de chercher sur le réseau")?;
    let until = Instant::now() + LISTEN;
    // Each change of the list is one source more or less: they come one by
    // one, so the whole time is taken.
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        if !finder.wait(left) {
            // It may answer at once that nothing changed.
            std::thread::sleep(left.min(Duration::from_millis(20)));
        }
    }
    let mut names = finder.names();
    names.sort();
    names.dedup();
    Ok(names)
}

/// A source being read.
#[derive(Debug)]
pub struct ShareReader {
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
    rate: f32,
    stop: bool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits, unless the reader is dropped meanwhile: `true` then.
    fn wait(&self, time: Duration) -> bool {
        let (state, _) = self.stopped.wait_timeout_while(self.lock(), time, |s| !s.stop).unwrap_or_else(PoisonError::into_inner);
        state.stop
    }

    fn trouble(&self, status: LiveStatus) {
        let mut state = self.lock();
        (state.status, state.rate) = (status, 0.0);
    }
}

impl Drop for ShareReader {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.stopped.notify_all();
    }
}

impl ShareReader {
    /// Starts reading the source of that name.
    #[must_use]
    pub fn open(way: Way, source: String) -> Self {
        Self::opened_by(move || way.inlet(&source))
    }

    /// Reads a source of the network, with the NDI runtime `find` gives.
    #[doc(hidden)]
    #[must_use]
    pub fn open_with(source: String, find: impl Fn() -> Result<Ndi, String> + Send + 'static) -> Self {
        Self::opened_by(move || ndi::inlet(&find()?, &source))
    }

    fn opened_by(open: impl Fn() -> Result<Box<dyn Inlet>, String> + Send + 'static) -> Self {
        let state = State { latest: None, status: LiveStatus::Starting, rate: 0.0, stop: false };
        let shared = Arc::new(Shared { state: Mutex::new(state), stopped: Condvar::new() });
        let reading = Reading { shared: Arc::clone(&shared), pool: Arc::default() };
        let started = std::thread::Builder::new().name("softlight image lue".to_owned()).spawn(move || reading.run(open));
        if let Err(e) = started {
            shared.trouble(LiveStatus::Failed(format!("la lecture n'a pas démarré ({e})")));
        }
        Self { shared }
    }

    /// The newest picture, also once the source is gone; `None` until the
    /// first one.
    #[must_use]
    pub fn latest(&self) -> Option<Arc<Picture>> {
        self.shared.lock().latest.clone()
    }

    /// How the source is doing.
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

/// The thread that receives the pictures.
struct Reading {
    shared: Arc<Shared>,
    pool: Arc<Pool>,
}

impl Reading {
    fn run(self, open: impl Fn() -> Result<Box<dyn Inlet>, String>) {
        loop {
            match open() {
                Ok(mut inlet) => self.receive(inlet.as_mut()),
                Err(why) => self.shared.trouble(LiveStatus::Failed(why)),
            }
            if self.shared.wait(RETRY) {
                return;
            }
        }
    }

    /// Takes the pictures of one connection, until it breaks or the reader
    /// is dropped.
    fn receive(&self, receiver: &mut dyn Inlet) {
        let mut count = LiveCount::default();
        let mut last = Instant::now();
        while !self.shared.lock().stop {
            match receiver.next(STEP, &mut |picture| self.keep(picture, &mut count)) {
                Heard::Picture => last = Instant::now(),
                Heard::Refused(why) => {
                    last = Instant::now();
                    self.shared.trouble(LiveStatus::Failed(why));
                }
                Heard::Broken => return,
                Heard::Nothing if last.elapsed() >= SILENCE => {
                    count = LiveCount::default();
                    self.shared.trouble(if receiver.connected() { LiveStatus::Failed(NO_PICTURE.to_owned()) } else { LiveStatus::Absent });
                }
                Heard::Nothing => {}
            }
        }
    }

    /// Copies a picture and shows it.
    fn keep(&self, picture: &Received<'_>, count: &mut LiveCount) {
        let mut data = self.pool.take_bytes();
        let opaque = picture.copy(&mut data);
        let picture = Picture::new(picture.size, Pixels::Rgba { data, opaque }, &self.pool);
        count.add(Instant::now());
        let mut state = self.shared.lock();
        let before = state.latest.replace(Arc::new(picture));
        (state.status, state.rate) = (LiveStatus::Playing, count.rate);
        drop(state);
        // Gives its buffer back without the lock.
        drop(before);
    }
}
