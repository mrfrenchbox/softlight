//! The listening thread, « softlight tempo »: opens the sound device of
//! the source chosen, feeds the ears (`ears.rs`) with what it captures,
//! asks them every half second, and sends what they say into one bounded
//! queue that the application drains at each tick (`Listener::drain`).
//! Nothing the application does waits for it: commands go through a
//! bounded queue too, and a full queue drops (a status or a beat lost is
//! sent again soon).
//!
//! Capture, through cpal:
//! - « Son du PC » on Windows and macOS: an output device opened as an
//!   input, which cpal turns into a capture of what it plays (WASAPI
//!   loopback; on macOS 14.6 and later a process tap, which needs the
//!   permission « Enregistrement audio du système »). On Linux: the
//!   « Monitor of … » source of an output, as PulseAudio and PipeWire
//!   list it;
//! - « Entrée son »: an input device (line, microphone).
//!
//! The audio callback only mixes to one channel and queues (bounded,
//! dropped when full). A device that errors or disappears is closed and
//! looked for again every `RETRY`, without ever touching the show: the
//! application keeps the last tempo. Silence (Windows sends nothing while
//! nothing plays) is just silence.
//!
//! `Listener::start` is called once by the application at launch;
//! dropping it asks the thread to stop (within a tenth of a second,
//! nobody waits for it).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::ears::Ears;
use crate::{Choice, Devices, Problem, Source, Status};

/// Room in the queue towards the application.
const MESSAGES: usize = 64;
/// Room in the queue of commands.
const COMMANDS: usize = 16;
/// Room in the queue of captured pieces (about 10 ms each: a few seconds).
const PIECES: usize = 512;
/// Messages handed over in one drain at most.
const PER_DRAIN: usize = 64;
/// The ears are asked this often.
const LISTEN_EVERY: Duration = Duration::from_millis(500);
/// A device that failed is tried again after this long.
const RETRY: Duration = Duration::from_secs(3);
/// How long opening a device may take.
const OPEN_WITHIN: Duration = Duration::from_secs(3);
/// The longest wait of the thread's loop: a stop is seen this fast.
const WAKE: Duration = Duration::from_millis(100);
/// How long the thread waits for captured sound before looking at the rest.
const PIECE_WAIT: Duration = Duration::from_millis(20);
/// On Linux, the end of a source's name that makes it a monitor of an
/// output (PulseAudio and PipeWire).
#[cfg(target_os = "linux")]
const MONITOR: &str = ".monitor";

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
    /// Kept for as long as the sound is wanted (closed when dropped).
    _stream: cpal::Stream,
    device: String,
    pieces: Receiver<(Instant, Vec<f32>)>,
    /// Set by the stream's error callback when the device is gone.
    broken: Arc<Mutex<Option<String>>>,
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
                let devices = devices(self.host.get_or_insert_with(cpal::default_host));
                self.send(Message::Devices(devices));
            }
        }
    }

    fn try_open(&mut self) {
        let host = self.host.get_or_insert_with(cpal::default_host);
        match open(host, &self.choice) {
            Ok(open) => {
                self.say(Status::Listening { device: open.device.clone(), hearing: crate::Hearing::Silence });
                self.open = Some(open);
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
        let broken = open.broken.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(reason) = broken {
            self.open = None;
            self.retry_at = Instant::now() + RETRY;
            self.say(Status::Trouble(Problem::Failed(reason)));
            return;
        }
        match open.pieces.recv_timeout(PIECE_WAIT) {
            Ok(piece) => {
                open.hear(&piece);
                while let Ok(piece) = open.pieces.try_recv() {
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
        let status = Status::Listening { device: open.device.clone(), hearing };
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

/// Opens the device of `choice` and starts capturing it.
fn open(host: &cpal::Host, choice: &Choice) -> Result<Open, Problem> {
    let device = find(host, choice)?;
    let name = name_of(&device);
    // Outside Linux, « Son du PC » is an output opened as an input.
    let loopback = choice.source == Source::Computer && !cfg!(target_os = "linux");
    let refused = |e: cpal::Error| if loopback { Problem::NoComputerSound(e.to_string()) } else { Problem::Failed(e.to_string()) };
    let config = if loopback { device.default_output_config() } else { device.default_input_config() }.map_err(refused)?;
    let format = if mixable(config.sample_format()) { config.sample_format() } else { cpal::SampleFormat::F32 };
    let channels = usize::from(config.channels().max(1));
    let (pieces_in, pieces) = sync_channel(PIECES);
    let broken = Arc::new(Mutex::new(None));
    let broken_in = Arc::clone(&broken);
    let stream = device
        .build_input_stream_raw(
            config.config(),
            format,
            move |data: &cpal::Data, _: &cpal::InputCallbackInfo| {
                if let Some(mono) = mono(data, channels) {
                    // Full: the thread is behind; this piece is dropped.
                    let _ = pieces_in.try_send((Instant::now(), mono));
                }
            },
            move |error: cpal::Error| {
                if breaks(error.kind()) {
                    *broken_in.lock().unwrap_or_else(PoisonError::into_inner) = Some(error.to_string());
                }
            },
            Some(OPEN_WITHIN),
        )
        .map_err(refused)?;
    stream.play().map_err(refused)?;
    let now = Instant::now();
    Ok(Open { _stream: stream, device: name, pieces, broken, ears: Ears::new(config.sample_rate()), since: now, last_piece: None, last_listen: now })
}

/// Whether a stream error means the device is gone: an overrun, a real
/// time priority refused or a change of the default device (cpal follows
/// it by itself) is not.
fn breaks(kind: cpal::ErrorKind) -> bool {
    !matches!(kind, cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::DeviceChanged)
}

/// The device of `choice`: the one named, or the system's default.
fn find(host: &cpal::Host, choice: &Choice) -> Result<cpal::Device, Problem> {
    let candidates = candidates(host, choice.source);
    if let Some(wanted) = &choice.device {
        return candidates.into_iter().find(|d| &name_of(d) == wanted).ok_or_else(|| Problem::Missing(wanted.clone()));
    }
    let default = default_device(host, choice.source, &candidates);
    default.or_else(|| candidates.into_iter().next()).ok_or_else(|| match choice.source {
        Source::Computer => Problem::NoComputerSound("aucune sortie son à écouter".to_owned()),
        _ => Problem::Missing("entrée son par défaut".to_owned()),
    })
}

/// The devices offered for `source`.
fn candidates(host: &cpal::Host, source: Source) -> Vec<cpal::Device> {
    let inputs = || host.input_devices().map(Iterator::collect::<Vec<_>>).unwrap_or_default();
    match source {
        Source::Manual => Vec::new(),
        #[cfg(target_os = "linux")]
        Source::Computer => inputs().into_iter().filter(is_monitor).collect(),
        #[cfg(not(target_os = "linux"))]
        Source::Computer => host.output_devices().map(Iterator::collect::<Vec<_>>).unwrap_or_default(),
        #[cfg(target_os = "linux")]
        Source::Input => inputs().into_iter().filter(|d| !is_monitor(d)).collect(),
        #[cfg(not(target_os = "linux"))]
        Source::Input => inputs(),
    }
}

/// The system's default device for `source`, among `candidates`.
fn default_device(host: &cpal::Host, source: Source, candidates: &[cpal::Device]) -> Option<cpal::Device> {
    match source {
        Source::Manual => None,
        // The monitor of the default output.
        #[cfg(target_os = "linux")]
        Source::Computer => {
            let output = host.default_output_device()?.id().ok()?;
            let monitor = format!("{}{MONITOR}", output.id());
            candidates.iter().find(|d| d.id().is_ok_and(|id| id.id() == monitor)).cloned()
        }
        #[cfg(not(target_os = "linux"))]
        Source::Computer => {
            let _ = candidates;
            host.default_output_device()
        }
        Source::Input => {
            let device = host.default_input_device()?;
            let name = name_of(&device);
            // On Linux the default source may be a monitor: not an input.
            candidates.iter().any(|d| name_of(d) == name).then_some(device)
        }
    }
}

/// Whether a Linux source is the monitor of an output.
#[cfg(target_os = "linux")]
fn is_monitor(device: &cpal::Device) -> bool {
    device.id().is_ok_and(|id| id.id().ends_with(MONITOR))
}

/// The devices of this computer, by source.
fn devices(host: &cpal::Host) -> Devices {
    let names = |source| candidates(host, source).iter().map(name_of).collect();
    Devices { computer: names(Source::Computer), inputs: names(Source::Input) }
}

/// A device's name as the system shows it.
fn name_of(device: &cpal::Device) -> String {
    device.description().map_or_else(|_| device.to_string(), |d| d.name().to_owned())
}

/// Whether `mono` reads samples of this format.
const fn mixable(format: cpal::SampleFormat) -> bool {
    use cpal::SampleFormat as F;
    matches!(format, F::F32 | F::F64 | F::I8 | F::I16 | F::I32 | F::U8 | F::U16)
}

/// The captured samples mixed to one channel, -1 to 1.
#[allow(clippy::cast_possible_truncation)] // f64 samples to f32: plenty for a tempo
fn mono(data: &cpal::Data, channels: usize) -> Option<Vec<f32>> {
    use cpal::SampleFormat as F;
    match data.sample_format() {
        F::F32 => data.as_slice::<f32>().map(|s| mix(s, channels, |x| x)),
        F::F64 => data.as_slice::<f64>().map(|s| mix(s, channels, |x| x as f32)),
        F::I8 => data.as_slice::<i8>().map(|s| mix(s, channels, |x| f32::from(x) / 128.0)),
        F::I16 => data.as_slice::<i16>().map(|s| mix(s, channels, |x| f32::from(x) / 32_768.0)),
        F::I32 => data.as_slice::<i32>().map(|s| mix(s, channels, |x| (f64::from(x) / 2_147_483_648.0) as f32)),
        F::U8 => data.as_slice::<u8>().map(|s| mix(s, channels, |x| (f32::from(x) - 128.0) / 128.0)),
        F::U16 => data.as_slice::<u16>().map(|s| mix(s, channels, |x| (f32::from(x) - 32_768.0) / 32_768.0)),
        _ => None,
    }
}

/// Interleaved `samples` of `channels` channels, averaged into one.
fn mix<T: Copy>(samples: &[T], channels: usize, to_f32: impl Fn(T) -> f32) -> Vec<f32> {
    let channels = channels.max(1);
    #[allow(clippy::cast_precision_loss)] // a handful of channels
    let scale = 1.0 / channels as f32;
    samples.chunks(channels).map(|frame| frame.iter().map(|&x| to_f32(x)).sum::<f32>() * scale).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interleaved_channels_are_averaged_and_scaled() {
        assert_eq!(mix(&[1.0f32, 0.0, 0.5, 0.5], 2, |x| x), vec![0.5, 0.5]);
        assert_eq!(mix(&[i16::MIN, i16::MIN], 2, |x| f32::from(x) / 32_768.0), vec![-1.0]);
        // A last frame cut short still counts for one sample.
        assert_eq!(mix(&[0.2f32, 0.2, 0.4], 2, |x| x).len(), 2);
        assert_eq!(mix(&[0.3f32], 0, |x| x), vec![0.3]);
    }

    #[test]
    fn only_a_lost_device_breaks_the_stream() {
        assert!(breaks(cpal::ErrorKind::DeviceNotAvailable));
        assert!(breaks(cpal::ErrorKind::StreamInvalidated));
        assert!(!breaks(cpal::ErrorKind::Xrun));
        assert!(!breaks(cpal::ErrorKind::DeviceChanged));
    }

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
