//! Everything softlight can talk to, watched in the background so the
//! window never waits: network cards and USB devices listed every few
//! seconds, Art-Net nodes found continuously (see `discovery.rs`).
//! Screens are listed by the window itself (`output_window.rs`).
//!
//! Started once, at launch (`DesignApp::new`): two threads, this watcher
//! and the node search. The window reads their latest results every frame
//! (`DesignApp::draw_panels`) for the status bar and the Interfaces view;
//! each read clones an `Arc`, never the lists.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use sl_usbdmx::Listing;

use crate::discovery::{Card, Discovery, Node, cards};
use crate::threads::Worker;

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
    /// The network cards, or why they could not be listed.
    pub cards: Result<Vec<Card>, String>,
    /// USB DMX boxes plugged in (`sl_usbdmx::list`), and the other devices counted.
    pub usb: Result<Listing, String>,
    /// When the listing was made (`None`: not yet).
    pub at: Option<Instant>,
}

impl Default for Watched {
    fn default() -> Self {
        Self { cards: Ok(Vec::new()), usb: Ok(Listing::default()), at: None }
    }
}

/// The background watchers, owned by the window (`DesignApp::interfaces`).
#[derive(Debug)]
pub struct Interfaces {
    /// The Art-Net node search, on its own thread.
    discovery: Discovery,
    /// The last listing, replaced whole by the watcher: the window reads
    /// it every frame by cloning the `Arc`, never the lists.
    watched: Arc<Mutex<Arc<Watched>>>,
    /// The thread listing cards and USB devices; `None` if the system
    /// refused it (the USB listing then says why).
    // Field order matters on closing: both threads are asked to stop
    // first (see `Drop`), then each is given its moment.
    worker: Option<Worker>,
}

impl Interfaces {
    /// Starts both threads. The first listing comes a moment later
    /// (`Watched::at` is `None` until then).
    #[must_use]
    pub fn start() -> Self {
        let watched = Arc::new(Mutex::new(Arc::new(Watched::default())));
        let shared = Arc::clone(&watched);
        let worker = match Worker::spawn("softlight interfaces", move |stop| watch(&shared, stop)) {
            Ok(worker) => Some(worker),
            Err(e) => {
                *lock(&watched) = Arc::new(Watched { usb: Err(format!("surveillance des interfaces impossible : {e}")), ..Watched::default() });
                None
            }
        };
        Self { discovery: Discovery::start(), watched, worker }
    }

    /// The Art-Net nodes heard from recently. Cheap: no copy.
    #[must_use]
    pub fn nodes(&self) -> Arc<Vec<Node>> {
        self.discovery.nodes()
    }

    /// Why nodes cannot be searched for right now, if they cannot.
    #[must_use]
    pub fn discovery_error(&self) -> Option<String> {
        self.discovery.error()
    }

    /// Where the timecodes received from the network are left.
    #[must_use]
    pub fn timecodes(&self) -> crate::timecode::Mail {
        self.discovery.timecodes()
    }

    /// The last listing of cards and USB devices. Cheap: no copy.
    #[must_use]
    pub fn watched(&self) -> Arc<Watched> {
        Arc::clone(&lock(&self.watched))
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

fn lock(watched: &Mutex<Arc<Watched>>) -> std::sync::MutexGuard<'_, Arc<Watched>> {
    // The lists stay usable even if a holder panicked.
    watched.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The watcher thread: a listing every `WATCH_EVERY`, until asked to stop.
/// A listing may be slow (a USB hub that does not answer): it never holds
/// the window, which keeps showing the last one.
fn watch(shared: &Mutex<Arc<Watched>>, stop: &AtomicBool) {
    while !stop.load(Ordering::Acquire) {
        // A failure inside a system listing ends that listing, not the watch.
        let usb = std::panic::catch_unwind(sl_usbdmx::list).unwrap_or_else(|_| Err("la liste USB a échoué : nouvel essai dans 3 s".to_owned()));
        let found = Watched { cards: cards(), usb, at: Some(Instant::now()) };
        *lock(shared) = Arc::new(found);
        let started = Instant::now();
        while started.elapsed() < WATCH_EVERY && !stop.load(Ordering::Acquire) {
            std::thread::sleep(WAIT_STEP);
        }
    }
}
