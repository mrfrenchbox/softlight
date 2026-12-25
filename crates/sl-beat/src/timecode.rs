//! The thread « softlight timecode »: listens to a line or microphone
//! input for the sound of a timecode (LTC, `sl_timecode::ltc`), and queues
//! each frame it reads with the instant it ended, for the application to
//! take at each tick (`Ear::take`, bounded, never waits).
//!
//! It runs only while an `Ear` is held: the application opens one when a
//! show needs it. An input that fails or disappears is looked for again
//! every `RETRY`; meanwhile nothing comes, and the show stays where it is.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use sl_timecode::Reading;
use sl_timecode::ltc::{Decoder, Frame};

use crate::capture::{self, Capture};
use crate::{Choice, Problem, Source};

/// Frames waiting for the application at most (two seconds).
const FRAMES: usize = 64;
const RETRY: Duration = Duration::from_secs(3);
/// The longest wait of the thread's loop: a stop is seen this fast.
const WAKE: Duration = Duration::from_millis(100);

/// What the ear is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// The input is being opened.
    Opening,
    Listening {
        device: String,
        /// Something comes in, timecode or not.
        sound: bool,
    },
    Trouble(Problem),
}

/// An input listened to for a timecode; dropping it closes it.
#[derive(Debug)]
pub struct Ear {
    frames: Receiver<(Reading, Instant)>,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Ear {
    /// Listens to the input called `device`, or to the system's default.
    ///
    /// # Errors
    /// The system refused a thread.
    pub fn open(device: Option<String>) -> std::io::Result<Self> {
        let (out, frames) = sync_channel(FRAMES);
        let state = Arc::new(Mutex::new(State::Opening));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = Thread { out, state: Arc::clone(&state), choice: Choice { source: Source::Input, device } };
        let stopped = Arc::clone(&stop);
        std::thread::Builder::new().name("softlight timecode".to_owned()).spawn(move || thread.run(&stopped))?;
        Ok(Self { frames, state, stop })
    }

    /// The frames read since the last call, each with the instant it is
    /// true at.
    pub fn take(&self) -> impl Iterator<Item = (Reading, Instant)> {
        self.frames.try_iter().take(FRAMES)
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

struct Thread {
    out: SyncSender<(Reading, Instant)>,
    state: Arc<Mutex<State>>,
    choice: Choice,
}

impl Thread {
    fn run(self, stop: &AtomicBool) {
        let host = cpal::default_host();
        while !stop.load(Ordering::Relaxed) {
            let problem = match capture::open(&host, &self.choice) {
                Ok(sound) => self.listen(&sound, stop),
                Err(problem) => problem,
            };
            self.say(State::Trouble(problem));
            let since = Instant::now();
            while since.elapsed() < RETRY && !stop.load(Ordering::Relaxed) {
                std::thread::sleep(WAKE);
            }
        }
    }

    /// Reads what comes in until the input is gone (why) or `stop`.
    fn listen(&self, sound: &Capture, stop: &AtomicBool) -> Problem {
        let mut decoder = Decoder::new(sound.rate);
        let mut last = None;
        while !stop.load(Ordering::Relaxed) {
            if let Some(reason) = sound.broken() {
                return Problem::Failed(reason);
            }
            let heard = match sound.pieces.recv_timeout(WAKE) {
                Ok((at, samples)) => {
                    let mut frames = Vec::new();
                    decoder.hear(&samples, &mut |frame| frames.push(frame));
                    for frame in frames {
                        // Full: the application is behind; the next frame
                        // says as much.
                        let _ = self.out.try_send(dated(frame, (decoder.heard(), at), sound.rate));
                    }
                    decoder.hears_sound()
                }
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return Problem::Failed("le flux du son s'est arrêté".to_owned()),
            };
            if last != Some(heard) {
                last = Some(heard);
                self.say(State::Listening { device: sound.device.clone(), sound: heard });
            }
        }
        Problem::Failed(String::new())
    }

    fn say(&self, state: State) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = state;
    }
}

/// A frame and the instant it ended, `now` being that of the last sample
/// heard (its number, and when).
#[allow(clippy::cast_precision_loss)] // a few samples
fn dated(frame: Frame, now: (u64, Instant), rate: u32) -> (Reading, Instant) {
    let since = now.0.saturating_sub(frame.ended_at) as f64 / f64::from(rate.max(1));
    let at = Duration::try_from_secs_f64(since).ok().and_then(|since| now.1.checked_sub(since)).unwrap_or(now.1);
    // It is known once it is over.
    (Reading::begun(frame.timecode, 1.0), at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_timecode::{Rate, Timecode};

    #[test]
    fn a_frame_is_dated_by_the_sample_it_ended_at() {
        let now = Instant::now();
        let timecode = Timecode::new((1, 0, 0, 0), Rate::F25).unwrap();
        let (reading, at) = dated(Frame { timecode, ended_at: 47_520 }, (48_000, now), 48_000);
        assert!((reading.seconds - 3600.04).abs() < 1e-9);
        assert_eq!(now.duration_since(at), Duration::from_millis(10));
    }
}
