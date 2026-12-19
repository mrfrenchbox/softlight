//! Background threads that must never hold the window up when softlight
//! closes: each one is asked to stop, then given a moment; one still stuck
//! in a slow system call (a USB hub that does not answer) is left behind,
//! since it only reads and the program is ending anyway.
//!
//! Used by the network and USB watchers (`interfaces.rs`, `discovery.rs`)
//! and the playback thread (`playback_thread.rs`), started at launch, and
//! by the AI's door (`ai_bridge/door.rs`), while « Autoriser l'IA » is
//! ticked. Dropping a `Worker` happens on the window's thread when
//! softlight closes, and waits up to `STOP_WITHIN` there (the AI's door
//! is dropped without the lock, `shell.rs`). `lock` is how the
//! application's lock is taken, by the window's shell and the playback
//! thread only: the AI's door never takes it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Takes a lock, whatever happened to the thread that last held it: after
/// a panic there the state is used as it was left (softlight must keep the
/// light and the window going), never an abort in turn.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long closing waits for a thread at most.
const STOP_WITHIN: Duration = Duration::from_secs(1);
/// How often closing looks whether the thread has ended.
const STOP_STEP: Duration = Duration::from_millis(20);

/// A background thread, its stop request, and whether it has ended.
#[derive(Debug)]
pub struct Worker {
    /// Set to ask the thread to stop; `body` watches it.
    stop: Arc<AtomicBool>,
    /// Set by the thread once `body` has returned.
    done: Arc<AtomicBool>,
    /// Joined only once the thread has ended, so dropping never blocks on
    /// a stuck one (it is then left behind).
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

    /// Whether the thread has ended: `body` returned, or it panicked.
    pub fn has_ended(&self) -> bool {
        self.done.load(Ordering::Acquire) || self.handle.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.request_stop();
        let started = Instant::now();
        while !self.has_ended() && started.elapsed() < STOP_WITHIN {
            std::thread::sleep(STOP_STEP);
        }
        if let (true, Some(handle)) = (self.has_ended(), self.handle.take()) {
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
    fn a_thread_that_panicked_is_seen_ended_and_not_waited_for() {
        // Unwinds like a panic, without the message a real one prints.
        let worker = Worker::spawn("tombé", |_| std::panic::resume_unwind(Box::new(()))).unwrap();
        let started = Instant::now();
        while !worker.has_ended() && started.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(worker.has_ended());
        let closing = Instant::now();
        drop(worker);
        assert!(closing.elapsed() < Duration::from_millis(500), "no second spent waiting for it");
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
