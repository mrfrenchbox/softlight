//! Open DMX boxes: an FTDI chip with nothing behind it (ENTTEC Open DMX USB
//! and the many generic DMX cables). The computer makes the DMX signal
//! itself, frame by frame, as QLC+ (`enttecdmxusbopen.cpp`) and OLA
//! (`ftdidmx`) do: line at 250000 baud 8N2, a break (QLC+ asks 110 µs),
//! the mark after break (16 µs), then the start code 0 and the 512 slots.
//! The box repeats nothing: frames are sent again and again.
//!
//! Through the virtual COM port, the break is the system's break call and
//! its length is whatever the system's sleep gives (DMX allows a break of
//! 88 µs up to 1 s, so a longer one is fine). The next break must wait
//! until the frame has left the wire (513 bytes at 44 µs each, 22.6 ms):
//! frames are timed from their start, and the frame period (30 ms) leaves
//! that margin even when a write returns early. The port is also drained
//! before each break: macOS does not wait for queued bytes before a break
//! (Linux does), so a break could otherwise cut the end of the previous
//! frame. A drain has no time limit of its own (tcdrain on macOS,
//! FlushFileBuffers on Windows), so it runs on a helper thread and the
//! box's thread waits for it at most `DRAIN_LIMIT`: a box that stays
//! plugged in but stops taking data fails its frame instead of holding the
//! thread for good.
//!
//! Some serial drivers hold a break far longer than asked (Apple's serial
//! layer queues a 0.25 s delay after every break, IOSerialBSDClient's
//! BRK_DELAY), which would slow DMX to a few frames a second. The first
//! frame is timed whole, from the break until it has left the wire, so the
//! delay shows wherever the system puts it (in the break call or queued
//! with the data): if it took too long, the box switches to the classic
//! fallback for the rest of the session, a single 0 byte sent at 57600
//! baud: its start bit and 8 zero bits hold the line low 156 µs (the
//! break), its 2 stop bits give 35 µs of mark.
//!
//! Called on the box's own thread (sl-engine `usb_output.rs`), never from
//! the window: a frame sleeps until the previous one has left (up to
//! 25 ms), then waits for the drain (at most `DRAIN_LIMIT`).

use std::io::Write;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use serialport::SerialPort;
use sl_dmx::{DMX_SLOTS, DmxFrame};

use crate::driver::{Driver, UsbError};
use crate::family::Family;
use crate::{BoxId, serial};

/// Break asked of the system (QLC+: 110 µs).
const BREAK: Duration = Duration::from_micros(110);
/// Mark after break (QLC+: 16 µs; DMX asks at least 8, or 12 for
/// DMX512-A transmitters).
const MARK_AFTER_BREAK: Duration = Duration::from_micros(16);
/// Time for one whole frame on the wire: 513 bytes of 11 bits at 250 kbit/s,
/// plus 2 ms for the USB link to start sending it.
const ON_THE_WIRE: Duration = Duration::from_micros(513 * 44 + 2000);
/// One frame every 30 ms (about 33 a second; QLC+ defaults to 30).
const PERIOD: Duration = Duration::from_millis(30);
/// A first frame (break, then the frame until it has left) taking longer
/// than this means the system holds the break itself, far longer than
/// asked: use the slow-byte break instead. A normal first frame takes
/// about `ON_THE_WIRE`, plus coarse sleeps and the FTDI chip's 16 ms
/// latency on Windows; macOS adds 250 ms. The wide margin keeps a normal
/// Windows frame from ever passing for a held break (which would change
/// the baud rate twice per frame for the whole session).
const FIRST_FRAME_LIMIT: Duration = ON_THE_WIRE.saturating_add(Duration::from_millis(150));
/// Baud rate of the slow-byte break: one 0 byte = 156 µs low, 35 µs high.
const SLOW_BREAK_BAUD: u32 = 57_600;
/// Time for the slow-byte break to leave the wire (191 µs) plus the USB link.
const SLOW_BREAK_ON_WIRE: Duration = Duration::from_millis(2);
/// Longest wait for the port to drain: far beyond a frame (23 ms) even
/// after a break the system holds 0.25 s, so only a box that stopped
/// taking data reaches it.
const DRAIN_LIMIT: Duration = Duration::from_secs(1);

/// How the break before each frame is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BreakMethod {
    /// Not tried yet: the first frame times the system's break.
    Untried,
    /// The system's break call (set, wait, clear).
    Line,
    /// A 0 byte at 57600 baud.
    SlowByte,
}

/// Whether a first frame that took `measured`, from its break until it
/// had left the wire, shows the system holding the break itself.
#[must_use]
pub fn break_held_by_system(measured: Duration) -> bool {
    measured > FIRST_FRAME_LIMIT
}

/// How long letting a box go waits for the helper to close its copy of
/// the port, so the box can be opened again at once. Normally no time at
/// all; a helper stuck in a drain is left behind.
const RELEASE_WAIT: Duration = Duration::from_millis(100);

/// Runs the port's drain on a helper thread (see the module doc), so the
/// box's thread waits for it at most `limit`. The channels are bounded
/// (one request, one answer): no allocation per drain.
struct Drainer {
    /// Dropped to end the helper.
    ask: Option<SyncSender<()>>,
    drained: Receiver<std::io::Result<()>>,
    /// Disconnects once the helper has closed its copy of the port.
    released: Receiver<()>,
    limit: Duration,
    /// A drain ran past the limit: the box stopped taking data, and its
    /// helper may still be in that drain.
    stuck: bool,
}

impl Drainer {
    /// Starts the helper; `flush` drains the port (through a copy of it,
    /// which the helper owns and closes when the box is let go).
    fn start(mut flush: impl FnMut() -> std::io::Result<()> + Send + 'static, limit: Duration) -> std::io::Result<Self> {
        let (ask, asked) = sync_channel::<()>(1);
        let (done, drained) = sync_channel(1);
        let (release, released) = sync_channel::<()>(1);
        std::thread::Builder::new().name("softlight Open DMX vidage".to_owned()).spawn(move || {
            while asked.recv().is_ok() {
                if done.send(flush()).is_err() {
                    break;
                }
            }
            // The copy of the port first, then the word that it is closed.
            drop(flush);
            drop(release);
        })?;
        Ok(Self { ask: Some(ask), drained, released, limit, stuck: false })
    }

    /// Waits until everything written has left the port, at most the limit.
    fn drain(&mut self) -> Result<(), UsbError> {
        let not_draining = || UsbError::Io("ne transmet plus : ce qui lui est écrit ne part plus".to_owned());
        let helper_gone = || UsbError::Io("ne transmet plus : fil de vidage arrêté".to_owned());
        let Some(ask) = self.ask.as_ref().filter(|_| !self.stuck) else { return Err(not_draining()) };
        ask.send(()).map_err(|_| helper_gone())?;
        match self.drained.recv_timeout(self.limit) {
            Ok(drained) => drained.map_err(UsbError::from),
            Err(RecvTimeoutError::Timeout) => {
                self.stuck = true;
                Err(not_draining())
            }
            Err(RecvTimeoutError::Disconnected) => Err(helper_gone()),
        }
    }
}

impl Drop for Drainer {
    fn drop(&mut self) {
        drop(self.ask.take());
        // Disconnected (the copy is closed) or, for a helper stuck in a
        // drain, the end of the wait: either way nothing more to do.
        let _ = self.released.recv_timeout(RELEASE_WAIT);
    }
}

pub struct OpenDmx {
    port: Box<dyn SerialPort>,
    /// Dropped after the port: the helper's copy is the last one closed.
    drainer: Drainer,
    /// Start code then the 512 slots.
    frame: [u8; DMX_SLOTS + 1],
    /// When the previous frame started leaving.
    started: Option<Instant>,
    method: BreakMethod,
}

impl std::fmt::Debug for OpenDmx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenDmx").field("method", &self.method).finish_non_exhaustive()
    }
}

pub fn open(id: &BoxId) -> Result<Box<dyn Driver>, UsbError> {
    let path = serial::find(id, Family::OpenDmx)?.port(id)?;
    let mut port = serial::open(&path, serial::DMX_LINE)?;
    // The state QLC+ and OLA leave the chip in (their FTDI reset clears
    // both lines): macOS raises DTR when a port opens.
    port.write_data_terminal_ready(false).map_err(|e| serial::not_opened(&path, &e))?;
    let mut copy = port.try_clone().map_err(|e| serial::not_opened(&path, &e))?;
    let drainer = Drainer::start(move || copy.flush(), DRAIN_LIMIT).map_err(|e| UsbError::Io(format!("{path} ne s'ouvre pas : fil de vidage impossible ({e})")))?;
    Ok(Box::new(OpenDmx { port, drainer, frame: [0; DMX_SLOTS + 1], started: None, method: BreakMethod::Untried }))
}

fn io(e: &serialport::Error) -> UsbError {
    UsbError::Io(format!("ne répond plus : {e}"))
}

impl OpenDmx {
    /// The system's break: set, wait, clear, then the mark after break.
    fn line_break(&mut self) -> Result<(), UsbError> {
        self.port.set_break().map_err(|e| io(&e))?;
        std::thread::sleep(BREAK);
        self.port.clear_break().map_err(|e| io(&e))?;
        std::thread::sleep(MARK_AFTER_BREAK);
        Ok(())
    }

    /// The fallback break: a 0 byte at 57600 baud, then back to 250000.
    fn slow_byte_break(&mut self) -> Result<(), UsbError> {
        self.port.set_baud_rate(SLOW_BREAK_BAUD).map_err(|e| io(&e))?;
        self.port.write_all(&[0]).map_err(UsbError::from)?;
        // The baud rate must not change while the byte is still leaving.
        self.drainer.drain()?;
        std::thread::sleep(SLOW_BREAK_ON_WIRE);
        self.port.set_baud_rate(serial::DMX_LINE.baud).map_err(|e| io(&e))
    }
}

impl Driver for OpenDmx {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        if port != 0 {
            return Ok(());
        }
        // Never break before the previous frame has left the wire.
        if let Some(rest) = self.started.and_then(|at| ON_THE_WIRE.checked_sub(at.elapsed())) {
            std::thread::sleep(rest);
        }
        self.frame[1..].copy_from_slice(frame.slots());
        self.drainer.drain()?;
        let cycle = Instant::now();
        match self.method {
            BreakMethod::Untried | BreakMethod::Line => self.line_break()?,
            BreakMethod::SlowByte => self.slow_byte_break()?,
        }
        self.started = Some(Instant::now());
        self.port.write_all(&self.frame).map_err(UsbError::from)?;
        if self.method == BreakMethod::Untried {
            self.drainer.drain()?;
            self.method = if break_held_by_system(cycle.elapsed()) { BreakMethod::SlowByte } else { BreakMethod::Line };
        }
        Ok(())
    }

    fn period(&self) -> Duration {
        PERIOD
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    #[test]
    fn a_break_held_far_longer_than_asked_switches_to_the_slow_byte() {
        assert!(!break_held_by_system(ON_THE_WIRE + Duration::from_millis(5)), "a normal first frame: the break, then the frame on the wire");
        assert!(break_held_by_system(Duration::from_millis(250) + ON_THE_WIRE), "the system kept the break a quarter second");
    }

    #[test]
    fn the_slow_byte_is_a_valid_dmx_break_and_mark() {
        // One bit at 57600 baud; a 0 byte holds the line low for its start
        // bit and 8 data bits, then high for its 2 stop bits.
        let bit = Duration::from_secs(1) / SLOW_BREAK_BAUD;
        assert!(bit * 9 >= Duration::from_micros(88), "break at least 88 µs");
        assert!(bit * 2 >= Duration::from_micros(12), "mark after break at least 12 µs");
    }

    #[test]
    fn a_drain_that_never_ends_fails_the_frame_instead_of_holding_the_thread() {
        let mut drainer = Drainer::start(
            || {
                std::thread::sleep(Duration::from_millis(400));
                Ok(())
            },
            Duration::from_millis(30),
        )
        .unwrap();
        let asked = Instant::now();
        assert!(matches!(drainer.drain(), Err(UsbError::Io(_))));
        assert!(asked.elapsed() < Duration::from_millis(300), "given up at the limit, not when the drain ends");
        assert!(drainer.drain().is_err(), "failed until the box is opened again");
    }

    #[test]
    fn a_drain_that_ends_lets_the_frame_go_on() {
        let drains = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&drains);
        let mut drainer = Drainer::start(
            move || {
                counted.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
            Duration::from_millis(500),
        )
        .unwrap();
        assert_eq!(drainer.drain(), Ok(()));
        assert_eq!(drainer.drain(), Ok(()));
        assert_eq!(drains.load(Ordering::SeqCst), 2);
        let mut unplugged = Drainer::start(|| Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "débranché")), Duration::from_millis(500)).unwrap();
        assert!(matches!(unplugged.drain(), Err(UsbError::Io(_))), "the drain's own error is the frame's");
    }

    /// Stands for the helper's copy of the port: says when it is closed.
    struct PortCopy(Arc<AtomicBool>);

    impl Drop for PortCopy {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    #[test]
    fn letting_the_box_go_waits_for_the_helper_to_close_its_copy_of_the_port() {
        let closed = Arc::new(AtomicBool::new(false));
        let copy = PortCopy(Arc::clone(&closed));
        let mut drainer = Drainer::start(
            move || {
                let _port = &copy;
                Ok(())
            },
            Duration::from_millis(500),
        )
        .unwrap();
        assert_eq!(drainer.drain(), Ok(()));
        assert!(!closed.load(Ordering::SeqCst), "kept while the box is open");
        drop(drainer);
        assert!(closed.load(Ordering::SeqCst), "closed before the box can be opened again");
    }
}
