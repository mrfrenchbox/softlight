//! Everything softlight can talk to, watched in the background so the
//! window never waits: network cards and USB devices listed every few
//! seconds, Art-Net nodes found continuously (see `discovery.rs`).
//! Screens are listed by the window itself (`output_window.rs`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::discovery::{Card, Discovery, Node, cards};
use crate::threads::Worker;
use crate::usb::{self, UsbDevice};

/// Time between two listings of cards and USB devices.
const WATCH_EVERY: Duration = Duration::from_secs(3);
/// A listing older than this is shown as out of date (the system is slow
/// to answer, or the watcher stopped).
pub const STALE_AFTER: Duration = Duration::from_secs(10);
/// Granularity of the watcher's wait, so it stops quickly.
const WAIT_STEP: Duration = Duration::from_millis(100);

/// What the last listing found.
#[derive(Debug, Clone)]
pub struct Watched {
    pub cards: Result<Vec<Card>, String>,
    pub usb: Result<Vec<UsbDevice>, String>,
    /// When the listing was made (`None`: not yet).
    pub at: Option<Instant>,
}

impl Default for Watched {
    fn default() -> Self {
        Self { cards: Ok(Vec::new()), usb: Ok(Vec::new()), at: None }
    }
}

#[derive(Debug)]
pub struct Interfaces {
    discovery: Discovery,
    watched: Arc<Mutex<Watched>>,
    // Field order matters on closing: both threads are asked to stop
    // first (see `Drop`), then each is given its moment.
    worker: Option<Worker>,
}

impl Interfaces {
    #[must_use]
    pub fn start() -> Self {
        let watched = Arc::new(Mutex::new(Watched::default()));
        let shared = Arc::clone(&watched);
        let worker = match Worker::spawn("softlight interfaces", move |stop| watch(&shared, stop)) {
            Ok(worker) => Some(worker),
            Err(e) => {
                lock(&watched).usb = Err(format!("surveillance des interfaces impossible : {e}"));
                None
            }
        };
        Self { discovery: Discovery::start(), watched, worker }
    }

    /// The Art-Net nodes heard from recently.
    #[must_use]
    pub fn nodes(&self) -> Vec<Node> {
        self.discovery.nodes()
    }

    /// Why nodes cannot be searched for right now, if they cannot.
    #[must_use]
    pub fn discovery_error(&self) -> Option<String> {
        self.discovery.error()
    }

    #[must_use]
    pub fn watched(&self) -> Watched {
        lock(&self.watched).clone()
    }
}

impl Drop for Interfaces {
    fn drop(&mut self) {
        // Both stop together, so closing waits for the slower one only.
        self.discovery.request_stop();
        if let Some(worker) = &self.worker {
            worker.request_stop();
        }
    }
}

fn lock(watched: &Mutex<Watched>) -> std::sync::MutexGuard<'_, Watched> {
    // The lists stay usable even if a holder panicked.
    watched.lock().unwrap_or_else(PoisonError::into_inner)
}

fn watch(shared: &Mutex<Watched>, stop: &AtomicBool) {
    while !stop.load(Ordering::Acquire) {
        // A failure inside a system listing ends that listing, not the watch.
        let usb = std::panic::catch_unwind(usb::devices).unwrap_or_else(|_| Err("la liste USB a échoué : nouvel essai dans 3 s".to_owned()));
        let found = Watched { cards: cards(), usb, at: Some(Instant::now()) };
        *lock(shared) = found;
        let started = Instant::now();
        while started.elapsed() < WATCH_EVERY && !stop.load(Ordering::Acquire) {
            std::thread::sleep(WAIT_STEP);
        }
    }
}
