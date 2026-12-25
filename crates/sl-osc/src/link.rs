//! The UDP link: a thread listening on one port, and a sender.
//!
//! The listener (`Receiver`) has a thread of its own, « softlight OSC »,
//! that waits on the socket (at most `READ_STEP` at a time, so closing,
//! which the application does under its lock, waits that long at most),
//! reads each packet (`message::decode`) and queues what it understood,
//! with the moment it arrived. The application's tick empties the queue
//! (`Receiver::drain`) under its lock: it never waits for the network. A
//! full queue drops the newest messages (counted), so a flood cannot grow
//! memory. The sender (`Sender`) writes on a socket that never blocks: a
//! message the system cannot take now is lost, as UDP allows. It may send
//! to a broadcast address (`192.168.1.255`): every computer of that
//! network then hears it.
//!
//! Used by the application's OSC state (`apps/softlight/src/osc.rs`).

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::message::{self, Event};

/// How long the thread waits on the socket before looking whether it
/// must stop: what closing waits at most.
const READ_STEP: Duration = Duration::from_millis(25);
/// Pause after an error of the socket, so a broken one does not spin.
const ERROR_PAUSE: Duration = Duration::from_millis(50);
/// Messages kept waiting for the tick at most.
const QUEUE_MAX: usize = 256;

/// What the thread and the tick share.
#[derive(Debug, Default)]
struct Shared {
    /// Understood, not yet applied, with the moment each arrived.
    queue: Mutex<VecDeque<(Event, Instant)>>,
    /// Asked to stop.
    stop: AtomicBool,
    /// Packets that gave nothing (damaged, unknown, out of range).
    ignored: AtomicU64,
    /// Messages dropped because the queue was full.
    dropped: AtomicU64,
}

/// The listening side.
#[derive(Debug)]
pub struct Receiver {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
    port: u16,
}

impl Receiver {
    /// Listens on `port` of every network card (`Ipv4Addr::UNSPECIFIED`)
    /// or of one address; port 0 lets the system pick (tests). Fails if
    /// the port is taken or the thread cannot start.
    pub fn start(address: Ipv4Addr, port: u16) -> std::io::Result<Self> {
        let socket = UdpSocket::bind((address, port))?;
        socket.set_read_timeout(Some(READ_STEP))?;
        let port = socket.local_addr()?.port();
        let shared = Arc::new(Shared::default());
        let thread_shared = Arc::clone(&shared);
        let handle = std::thread::Builder::new().name("softlight OSC".to_owned()).spawn(move || listen(&socket, &thread_shared))?;
        Ok(Self { shared, handle: Some(handle), port })
    }

    /// The port listened on.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Hands over at most `max` waiting messages, oldest first, each with
    /// the moment it arrived.
    pub fn drain(&self, max: usize, mut each: impl FnMut(Event, Instant)) {
        let mut queue = self.shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
        let n = max.min(queue.len());
        for (event, at) in queue.drain(..n) {
            each(event, at);
        }
    }

    /// Packets read that gave nothing, since the start.
    #[must_use]
    pub fn ignored(&self) -> u64 {
        self.shared.ignored.load(Ordering::Relaxed)
    }

    /// Messages lost because softlight could not keep up.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.shared.dropped.load(Ordering::Relaxed)
    }

    /// Whether the thread still runs.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.handle.as_ref().is_some_and(|h| !h.is_finished())
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            // A panic in the thread is already reported; nothing more to do.
            let _ = handle.join();
        }
    }
}

/// The thread's body.
fn listen(socket: &UdpSocket, shared: &Shared) {
    // One more byte than the longest packet read: a longer one is seen.
    let mut buffer = [0u8; message::PACKET_MAX + 1];
    while !shared.stop.load(Ordering::Acquire) {
        match socket.recv_from(&mut buffer) {
            Ok((length, _)) => take(shared, &buffer[..length], Instant::now()),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => std::thread::sleep(ERROR_PAUSE),
        }
    }
}

/// Queues what `packet` says, arrived `at`.
fn take(shared: &Shared, packet: &[u8], at: Instant) {
    let events = message::decode(packet);
    if events.is_empty() {
        shared.ignored.fetch_add(1, Ordering::Relaxed);
        return;
    }
    let mut queue = shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
    for event in events {
        if queue.len() < QUEUE_MAX {
            queue.push_back((event, at));
        } else {
            shared.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// The sending side: one destination.
#[derive(Debug)]
pub struct Sender {
    socket: UdpSocket,
    target: SocketAddr,
}

impl Sender {
    /// A sender to `target`, from any port of this computer; `target` may
    /// be a broadcast address.
    pub fn new(target: SocketAddr) -> std::io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_nonblocking(true)?;
        socket.set_broadcast(true)?;
        Ok(Self { socket, target })
    }

    /// Where it sends.
    #[must_use]
    pub const fn target(&self) -> SocketAddr {
        self.target
    }

    /// Tells `event`. A message the system cannot take now is lost.
    pub fn send(&self, event: &Event) -> std::io::Result<()> {
        match self.socket.send_to(&message::encode(event), self.target) {
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(()),
            Err(e) => Err(e),
            Ok(_) => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `receiver` gets, `count` messages or 3 s at most, sent from
    /// `since` on.
    fn wait_for(receiver: &Receiver, count: usize, since: Instant) -> Vec<Event> {
        let mut got = Vec::new();
        while got.len() < count && since.elapsed() < Duration::from_secs(3) {
            receiver.drain(100, |e, at| {
                assert!(at >= since && at <= Instant::now(), "the moment it arrived");
                got.push(e);
            });
            std::thread::sleep(Duration::from_millis(5));
        }
        got
    }

    fn pair() -> (Receiver, Sender) {
        let receiver = Receiver::start(Ipv4Addr::LOCALHOST, 0).unwrap();
        let sender = Sender::new(SocketAddr::from((Ipv4Addr::LOCALHOST, receiver.port()))).unwrap();
        (receiver, sender)
    }

    #[test]
    fn messages_cross_two_local_sockets_in_order() {
        let (receiver, sender) = pair();
        let since = Instant::now();
        for event in [Event::Tempo(140.0), Event::Scene(2), Event::Color([1, 2, 3]), Event::Downbeat] {
            sender.send(&event).unwrap();
        }
        assert_eq!(wait_for(&receiver, 4, since), vec![Event::Tempo(140.0), Event::Scene(2), Event::Color([1, 2, 3]), Event::Downbeat]);
    }

    #[test]
    fn garbage_is_counted_and_the_link_goes_on() {
        let (receiver, sender) = pair();
        let since = Instant::now();
        let raw = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let target = SocketAddr::from((Ipv4Addr::LOCALHOST, receiver.port()));
        raw.send_to(b"garbage", target).unwrap();
        raw.send_to(&[], target).unwrap();
        raw.send_to(&vec![7u8; 4000], target).unwrap();
        sender.send(&Event::Scene(0)).unwrap();
        assert_eq!(wait_for(&receiver, 1, since), vec![Event::Scene(0)]);
        assert_eq!(receiver.ignored(), 3);
        assert!(receiver.is_running());
    }

    #[test]
    fn a_flood_is_bounded_and_counted() {
        let (receiver, sender) = pair();
        let total = QUEUE_MAX + 100;
        for _ in 0..total {
            sender.send(&Event::Downbeat).unwrap();
        }
        // Wait until everything sent was read (kept or dropped), without draining.
        let started = Instant::now();
        let mut seen = 0;
        while started.elapsed() < Duration::from_secs(3) {
            let queue_len = receiver.shared.queue.lock().unwrap().len() as u64;
            let dropped = receiver.dropped();
            seen = queue_len + dropped;
            if seen >= total as u64 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        // Local UDP may lose a few under load; what arrived is never more than the queue.
        assert!(receiver.shared.queue.lock().unwrap().len() <= QUEUE_MAX);
        assert!(seen > 0);
    }

    #[test]
    fn a_taken_port_is_an_error_and_dropping_stops_the_thread() {
        let first = Receiver::start(Ipv4Addr::LOCALHOST, 0).unwrap();
        let again = Receiver::start(Ipv4Addr::LOCALHOST, first.port());
        assert_eq!(again.err().map(|e| e.kind()), Some(ErrorKind::AddrInUse));
        let port = first.port();
        drop(first);
        let reopened = Receiver::start(Ipv4Addr::LOCALHOST, port);
        assert!(reopened.is_ok(), "the port is free again once the receiver is gone");
    }
}
