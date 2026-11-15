//! Background threads that must never hold the window up when softlight
//! closes: each one is asked to stop, then given a moment; one still stuck
//! in a slow system call (a USB hub that does not answer) is left behind,
//! since it only reads and the program is ending anyway.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How long closing waits for a thread at most.
const STOP_WITHIN: Duration = Duration::from_secs(1);
const STOP_STEP: Duration = Duration::from_millis(20);

/// A background thread, its stop request, and whether it has ended.
#[derive(Debug)]
pub struct Worker {
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Worker {
    /// Starts `body`, which should return soon after `stop` is set.
    pub fn spawn(name: &str, body: impl FnOnce(&AtomicBool) + Send + 'static) -> std::io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let (flag, finished) = (Arc::clone(&stop), Arc::clone(&done));
        let handle = std::thread::Builder::new().name(name.to_owned()).spawn(move || {
            body(&flag);
            finished.store(true, Ordering::Release);
        })?;
        Ok(Self { stop, done, handle: Some(handle) })
    }

    /// Asks the thread to stop, without waiting.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.request_stop();
        let started = Instant::now();
        while !self.done.load(Ordering::Acquire) && started.elapsed() < STOP_WITHIN {
            std::thread::sleep(STOP_STEP);
        }
        if let (true, Some(handle)) = (self.done.load(Ordering::Acquire), self.handle.take()) {
            // It has ended; a panic inside was already printed by Rust.
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_never_waits_long_for_a_stuck_thread() {
        let worker = Worker::spawn("bloqué", |_| std::thread::sleep(Duration::from_secs(10))).unwrap();
        let started = Instant::now();
        drop(worker);
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_thread_that_listens_stops_at_once() {
        let worker = Worker::spawn("sage", |stop| {
            while !stop.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(5));
            }
        })
        .unwrap();
        let started = Instant::now();
        drop(worker);
        assert!(started.elapsed() < Duration::from_millis(500));
    }
}
