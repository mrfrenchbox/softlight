//! Finds the Art-Net nodes on the network, all the time, in the
//! background: an ArtPoll every few seconds and every reply kept with the
//! time it was seen.
//!
//! The Art-Net port (6454) is opened shared, so another lighting program
//! (MadMapper…) can use it at the same time; if one holds it exclusively,
//! the search says so and tries again every few seconds, so closing that
//! program is enough for softlight to find the nodes.

use std::net::{IpAddr, Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use sl_dmx::artnet::ARTNET_PORT;
use sl_dmx::artpoll::{ART_POLL_LEN, NodeInfo, parse_art_poll_reply, write_art_poll};

use crate::threads::Worker;

/// Time between two polls (Art-Net asks controllers for 2.5 to 3 s).
const POLL_EVERY: Duration = Duration::from_secs(3);
/// A node not heard from for this long is no longer listed.
const FORGET_AFTER: Duration = Duration::from_secs(12);
/// Time between two attempts to open the port when it is taken.
const RETRY_EVERY: Duration = Duration::from_secs(5);
const READ_STEP: Duration = Duration::from_millis(200);
const RECEIVE_BUFFER: usize = 1500;
/// Most nodes listed (a real network has a handful).
const MAX_NODES: usize = 256;

/// A node and when it last answered.
#[derive(Debug, Clone)]
pub struct Node {
    pub info: NodeInfo,
    pub last_seen: Instant,
}

/// A network card of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    pub ip: Ipv4Addr,
    pub broadcast: Option<Ipv4Addr>,
}

/// The computer's IPv4 network cards (loopback left out).
pub fn cards() -> Result<Vec<Card>, String> {
    let interfaces = if_addrs::get_if_addrs().map_err(|e| format!("liste des cartes réseau indisponible : {e}"))?;
    Ok(interfaces
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() => Some(Card { name: i.name, ip: v4.ip, broadcast: v4.broadcast }),
            _ => None,
        })
        .collect())
}

#[derive(Debug, Default)]
struct Found {
    nodes: Vec<Node>,
    /// Why the search does not run right now (port taken…).
    error: Option<String>,
}

#[derive(Debug)]
pub struct Discovery {
    found: Arc<Mutex<Found>>,
    worker: Option<Worker>,
}

impl Discovery {
    #[must_use]
    pub fn start() -> Self {
        let found = Arc::new(Mutex::new(Found::default()));
        let shared = Arc::clone(&found);
        match Worker::spawn("softlight découverte", move |stop| search(&shared, stop)) {
            Ok(worker) => Self { found, worker: Some(worker) },
            Err(e) => {
                lock(&found).error = Some(format!("recherche des nodes impossible : {e}"));
                Self { found, worker: None }
            }
        }
    }

    /// The nodes heard from recently, by address.
    #[must_use]
    pub fn nodes(&self) -> Vec<Node> {
        lock(&self.found).nodes.clone()
    }

    #[must_use]
    pub fn error(&self) -> Option<String> {
        lock(&self.found).error.clone()
    }

    /// Asks the search to stop, without waiting (closing waits a moment).
    pub fn request_stop(&self) {
        if let Some(worker) = &self.worker {
            worker.request_stop();
        }
    }
}

fn lock(found: &Mutex<Found>) -> std::sync::MutexGuard<'_, Found> {
    // The list stays usable even if a holder panicked.
    found.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Opens the port (again and again while another program holds it), then
/// listens until asked to stop.
fn search(found: &Mutex<Found>, stop: &AtomicBool) {
    while !stop.load(Ordering::Acquire) {
        match open_shared() {
            Ok(socket) => {
                lock(found).error = None;
                listen(&socket, found, stop);
            }
            Err(e) => {
                lock(found).error = Some(format!("le port Art-Net 6454 est pris par un autre logiciel ({e}) : nouvel essai toutes les 5 s"));
                wait(stop, RETRY_EVERY);
            }
        }
    }
}

fn wait(stop: &AtomicBool, duration: Duration) {
    let started = Instant::now();
    while started.elapsed() < duration && !stop.load(Ordering::Acquire) {
        std::thread::sleep(READ_STEP);
    }
}

/// The Art-Net port, shared with other programs that allow it.
fn open_shared() -> std::io::Result<UdpSocket> {
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, Some(socket2::Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(unix)]
    socket.set_reuse_port(true)?;
    socket.bind(&SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, ARTNET_PORT).into())?;
    socket.set_broadcast(true)?;
    socket.set_read_timeout(Some(READ_STEP))?;
    Ok(socket.into())
}

fn listen(socket: &UdpSocket, found: &Mutex<Found>, stop: &AtomicBool) {
    let mut poll = [0u8; ART_POLL_LEN];
    write_art_poll(&mut poll);
    let mut buf = [0u8; RECEIVE_BUFFER];
    let mut last_poll: Option<Instant> = None;
    while !stop.load(Ordering::Acquire) {
        if last_poll.is_none_or(|t| t.elapsed() >= POLL_EVERY) {
            send_poll(socket, &poll);
            last_poll = Some(Instant::now());
            lock(found).nodes.retain(|n| n.last_seen.elapsed() < FORGET_AFTER);
        }
        let (len, from) = match socket.recv_from(&mut buf) {
            Ok(received) => received,
            // Nothing yet, or Windows reporting a closed port after a send.
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::ConnectionReset) => continue,
            Err(_) => {
                // Network down for a moment (cable out, card asleep): wait
                // instead of looping at full speed, then try again.
                std::thread::sleep(READ_STEP);
                continue;
            }
        };
        let Some(packet) = buf.get(..len) else { continue };
        let Ok(mut info) = parse_art_poll_reply(packet) else { continue };
        // Some nodes report 0.0.0.0: the packet's sender is then the truth.
        if let (true, IpAddr::V4(sender)) = (info.ip.is_unspecified(), from.ip()) {
            info.ip = sender;
        }
        remember(found, Node { info, last_seen: Instant::now() });
    }
}

/// Adds or refreshes a node, keeping the list sorted by address.
fn remember(found: &Mutex<Found>, seen: Node) {
    let mut found = lock(found);
    let room = found.nodes.len() < MAX_NODES;
    match found.nodes.iter_mut().find(|n| n.info.ip == seen.info.ip && n.info.outputs == seen.info.outputs) {
        Some(known) => *known = seen,
        // Bounded, whatever the network sends.
        None if room => {
            found.nodes.push(seen);
            found.nodes.sort_by_key(|n| n.info.ip);
        }
        None => {}
    }
}

/// Polls everywhere a node may be: the whole network, the usual Art-Net
/// ranges, and each card's own network.
fn send_poll(socket: &UdpSocket, poll: &[u8]) {
    let mut targets = vec![Ipv4Addr::BROADCAST, Ipv4Addr::new(2, 255, 255, 255), Ipv4Addr::new(10, 255, 255, 255)];
    // Without the list of cards, the general addresses above still go out.
    targets.extend(cards().unwrap_or_default().into_iter().filter_map(|c| c.broadcast));
    targets.sort_unstable();
    targets.dedup();
    for address in targets {
        // A network that cannot be reached right now (cable out, card off)
        // is simply polled again next time.
        let _ = socket.send_to(poll, SocketAddrV4::new(address, ARTNET_PORT));
    }
}
