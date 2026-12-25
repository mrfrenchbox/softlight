//! The listening thread, « softlight tempo »: opens the sound device of
//! the source chosen, feeds the ears (`ears.rs`) with what it captures,
//! asks them every half second, and sends what they say into one bounded
//! queue that the application drains at each tick (`Listener::drain`).
//! Nothing the application does waits for it: commands go through a
//! bounded queue too, and a full queue drops (a status or a beat lost is
//! sent again soon).
//!
//! The device is captured by `capture.rs`. One that errors or disappears is
//! closed and looked for again every `RETRY`, without ever touching the show: the
//! application keeps the last tempo. Silence (Windows sends nothing while
//! nothing plays) is just silence.
//!
//! `Listener::start` is called once by the application at launch;
//! dropping it asks the thread to stop (within a tenth of a second,
//! nobody waits for it).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::capture::{self, Capture};
use crate::ears::Ears;
use crate::{Choice, Devices, Problem, Source, Status};

/// Room in the queue towards the application.
const MESSAGES: usize = 64;
/// Room in the queue of commands.
const COMMANDS: usize = 16;
/// Messages handed over in one drain at most.
const PER_DRAIN: usize = 64;
/// The ears are asked this often.
const LISTEN_EVERY: Duration = Duration::from_millis(500);
/// A device that failed is tried again after this long.
const RETRY: Duration = Duration::from_secs(3);
/// The longest wait of the thread's loop: a stop is seen this fast.
const WAKE: Duration = Duration::from_millis(100);
/// How long the thread waits for captured sound before looking at the rest.
const PIECE_WAIT: Duration = Duration::from_millis(20);

/// A tempo heard, with a moment one of its beats fell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    pub bpm: f64,
    pub at: Instant,
    /// The last `Listener::hold` obeyed when it was heard (0: none).
    pub hold: u32,
}

/// What the thread tells the application.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Status(Status),
    Beat(Beat),
    Devices(Devices),
}

/// What the application asks the thread.
#[derive(Debug)]
enum Command {
    Choose(Choice),
    ListDevices,
    Hold { bpm: f64, beat: Instant, number: u32 },
}

/// The listening thread, seen from the application.
#[derive(Debug)]
pub struct Listener {
    commands: SyncSender<Command>,
    messages: Receiver<Message>,
    stop: Arc<AtomicBool>,
}

impl Listener {
    /// Starts the thread, listening to nothing (« Manuel »).
    ///
    /// # Errors
    /// The system refused a thread.
    pub fn start() -> std::io::Result<Self> {
        let (commands, commands_in) = sync_channel(COMMANDS);
        let (messages_out, messages) = sync_channel(MESSAGES);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        std::thread::Builder::new().name("softlight tempo".to_owned()).spawn(move || Thread::new(messages_out).run(&stopped, &commands_in))?;
        Ok(Self { commands, messages, stop })
    }

    /// Listens to `choice` from now on (a device left is closed);
    /// `false` when it could not be asked now (ask again later).
    #[must_use]
    pub fn choose(&self, choice: Choice) -> bool {
        self.send(Command::Choose(choice))
    }

    /// Asks for the devices of this computer (answered with
    /// `Message::Devices`); `false` when it could not be asked now.
    #[must_use]
    pub fn ask_devices(&self) -> bool {
        self.send(Command::ListDevices)
    }

    /// The hand's choice while the sound sets the tempo: `bpm` from now
    /// on, with a beat at `beat` (`Ears::hold`). The beats heard after it
    /// carry `number`: one with another number was heard before, at the
    /// former tempo. `false` when it could not be asked now.
    #[must_use]
    pub fn hold(&self, bpm: f64, beat: Instant, number: u32) -> bool {
        self.send(Command::Hold { bpm, beat, number })
    }

    fn send(&self, command: Command) -> bool {
        self.commands.try_send(command).is_ok()
    }

    /// What the thread said since the last drain (bounded, never waits),
    /// and whether it still runs: `false` once it ended (a panic in a
    /// sound driver), after which nothing comes any more.
    #[must_use]
    pub fn drain(&self) -> (Vec<Message>, bool) {
        let mut messages = Vec::new();
        while messages.len() < PER_DRAIN {
            match self.messages.try_recv() {
                Ok(message) => messages.push(message),
                Err(TryRecvError::Empty) => return (messages, true),
                Err(TryRecvError::Disconnected) => return (messages, false),
            }
        }
        (messages, true)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// A device open, and the ears that hear it.
struct Open {
    sound: Capture,
    ears: Ears,
    /// The ears' seconds count from here.
    since: Instant,
    /// When the last piece captured ended.
    last_piece: Option<Instant>,
    last_listen: Instant,
}

/// The thread's state.
struct Thread {
    out: SyncSender<Message>,
    /// The system's sound, opened the first time it is needed.
    host: Option<cpal::Host>,
    choice: Choice,
    open: Option<Open>,
    retry_at: Instant,
    /// The last status sent: only changes are sent.
    said: Option<Status>,
    /// The last `Command::Hold` obeyed.
    hold: u32,
}

impl Thread {
    fn new(out: SyncSender<Message>) -> Self {
        Self { out, host: None, choice: Choice::default(), open: None, retry_at: Instant::now(), said: None, hold: 0 }
    }

    fn run(mut self, stop: &AtomicBool, commands: &Receiver<Command>) {
        while !stop.load(Ordering::Relaxed) {
            loop {
                match commands.try_recv() {
                    Ok(command) => self.obey(command),
                    Err(TryRecvError::Empty) => break,
                    // The application is gone.
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if self.choice.source == Source::Manual {
                self.say(Status::Off);
                std::thread::sleep(WAKE);
                continue;
            }
            if self.open.is_none() && Instant::now() >= self.retry_at {
                self.try_open();
            }
            if self.open.is_some() {
                self.listen();
            } else {
                std::thread::sleep(WAKE);
            }
        }
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Choose(choice) if choice != self.choice => {
                self.open = None;
                self.choice = choice;
                self.retry_at = Instant::now();
            }
            Command::Choose(_) => {}
            Command::Hold { bpm, beat, number } => {
                self.hold = number;
                if let Some(open) = &mut self.open {
                    open.ears.hold(bpm, seconds_from(open.since, beat));
                }
            }
            Command::ListDevices => {
                let devices = capture::devices(self.host.get_or_insert_with(cpal::default_host));
                self.send(Message::Devices(devices));
            }
        }
    }

    fn try_open(&mut self) {
        let host = self.host.get_or_insert_with(cpal::default_host);
        match capture::open(host, &self.choice) {
            Ok(sound) => {
                self.say(Status::Listening { device: sound.device.clone(), hearing: crate::Hearing::Silence });
                let now = Instant::now();
                self.open = Some(Open { ears: Ears::new(sound.rate), sound, since: now, last_piece: None, last_listen: now });
            }
            Err(problem) => {
                self.say(Status::Trouble(problem));
                self.retry_at = Instant::now() + RETRY;
            }
        }
    }

    /// Feeds the ears with what was captured, and asks them every
    /// `LISTEN_EVERY`; a broken device is closed.
    fn listen(&mut self) {
        let Some(open) = &mut self.open else { return };
        if let Some(reason) = open.sound.broken() {
            self.open = None;
            self.retry_at = Instant::now() + RETRY;
            self.say(Status::Trouble(Problem::Failed(reason)));
            return;
        }
        match open.sound.pieces.recv_timeout(PIECE_WAIT) {
            Ok(piece) => {
                open.hear(&piece);
                while let Ok(piece) = open.sound.pieces.try_recv() {
                    open.hear(&piece);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                self.open = None;
                self.retry_at = Instant::now() + RETRY;
                self.say(Status::Trouble(Problem::Failed("le flux du son s'est arrêté".to_owned())));
                return;
            }
        }
        let now = Instant::now();
        if now.duration_since(open.last_listen) < LISTEN_EVERY {
            return;
        }
        open.last_listen = now;
        let end = open.last_piece.unwrap_or(now);
        let (hearing, heard) = open.ears.listen(end.duration_since(open.since).as_secs_f64());
        let status = Status::Listening { device: open.sound.device.clone(), hearing };
        let beat = heard.and_then(|heard| {
            let at = Duration::try_from_secs_f64(heard.beat_at.max(0.0)).ok().and_then(|d| open.since.checked_add(d))?;
            Some(Beat { bpm: heard.bpm, at, hold: self.hold })
        });
        self.say(status);
        if let Some(beat) = beat {
            self.send(Message::Beat(beat));
        }
    }

    /// Sends a status when it changed.
    fn say(&mut self, status: Status) {
        if self.said.as_ref() != Some(&status) && self.send(Message::Status(status.clone())) {
            self.said = Some(status);
        }
    }

    /// Sends a message; `false` when the queue was full (dropped).
    fn send(&self, message: Message) -> bool {
        !matches!(self.out.try_send(message), Err(TrySendError::Full(_) | TrySendError::Disconnected(_)))
    }
}

impl Open {
    fn hear(&mut self, (at, samples): &(Instant, Vec<f32>)) {
        self.ears.hear(samples);
        self.last_piece = Some(*at);
    }
}

/// Seconds from `start` to `at`, negative when `at` is before.
fn seconds_from(start: Instant, at: Instant) -> f64 {
    at.checked_duration_since(start).map_or_else(|| -start.duration_since(at).as_secs_f64(), |d| d.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thread_stays_off_in_manual_and_ends_when_dropped() {
        let listener = Listener::start().unwrap_or_else(|e| unreachable!("{e}"));
        assert!(listener.choose(Choice::default()));
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut said = Vec::new();
        while said.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
            said.extend(listener.drain().0);
        }
        assert_eq!(said, vec![Message::Status(Status::Off)]);
        drop(listener);
    }
}
