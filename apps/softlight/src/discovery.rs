//! Finds the Art-Net nodes on the network, all the time, in the
//! background: an ArtPoll every few seconds and every reply kept with the
//! time it was seen. The timecodes other machines send to the same port are
//! kept too, for the big timelines (`timecode.rs`).
//!
//! The Art-Net port (6454) is opened shared, so another lighting program
//! (MadMapper…) can use it at the same time; if one holds it exclusively,
//! the search says so and tries again every few seconds, so closing that
//! program is enough for softlight to find the nodes.
//!
//! The search has its own thread, started at launch by `Interfaces::start`.
//! The window reads what it found every frame (`Discovery::nodes`, without
//! a copy). `cards` asks the system, which may take a moment: it is called
//! by the background threads, and by the DMX output when its network part
//! opens.

use std::net::{IpAddr, Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use sl_dmx::artnet::{ARTNET_PORT, parse_time_code};
use sl_dmx::artpoll::{ART_POLL_LEN, NodeInfo, parse_art_poll_reply, write_art_poll};

use sl_timecode::{Rate, Reading, Timecode};

use crate::threads::Worker;
use crate::timecode::{MAIL, Mail};

/// Time between two polls (Art-Net asks controllers for 2.5 to 3 s).
const POLL_EVERY: Duration = Duration::from_secs(3);
/// A node not heard from for this long is no longer listed.
const FORGET_AFTER: Duration = Duration::from_secs(12);
/// Time between two attempts to open the port when it is taken.
const RETRY_EVERY: Duration = Duration::from_secs(5);
/// How long a read waits for a packet: the stop request is looked at
/// between two reads.
const READ_STEP: Duration = Duration::from_millis(200);
/// Room for the largest packet read (an Ethernet frame's payload).
const RECEIVE_BUFFER: usize = 1500;
/// Most nodes listed (a real network has a handful).
const MAX_NODES: usize = 256;

/// A node and when it last answered.
#[derive(Debug, Clone)]
pub struct Node {
    /// What it says of itself in its ArtPollReply (names, address, the
    /// universes it outputs).
    pub info: NodeInfo,
    /// Not heard from for `FORGET_AFTER`, it leaves the list.
    pub last_seen: Instant,
}

/// A network card of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// The system's name for it.
    pub name: String,
    /// Its address: what the show keeps when this card is chosen for DMX.
    pub ip: Ipv4Addr,
    /// Its network's broadcast address, where Art-Net "diffusion" is sent
    /// when this card is chosen (`dmx_output.rs`).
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

/// What the search found, shared between its thread and the window.
#[derive(Debug, Default)]
struct Found {
    /// Shared with the window, which reads it every frame without a copy;
    /// the search changes it in place (`Arc::make_mut` copies only when the
    /// window happens to hold it at that moment).
    nodes: Arc<Vec<Node>>,
    /// Why the search does not run right now (port taken…).
    error: Option<String>,
}

/// The search for Art-Net nodes, owned by `Interfaces`.
#[derive(Debug)]
pub struct Discovery {
    found: Arc<Mutex<Found>>,
    /// The timecodes received on the same port, for `timecode.rs`.
    timecodes: Mail,
    /// The search thread; `None` if the system refused it (`error` says).
    worker: Option<Worker>,
}

impl Discovery {
    /// Starts the search thread.
    #[must_use]
    pub fn start() -> Self {
        let found = Arc::new(Mutex::new(Found::default()));
        let timecodes = Mail::default();
        let (shared, mail) = (Arc::clone(&found), Arc::clone(&timecodes));
        match Worker::spawn("softlight découverte", move |stop| search(&shared, &mail, stop)) {
            Ok(worker) => Self { found, timecodes, worker: Some(worker) },
            Err(e) => {
                lock(&found).error = Some(format!("recherche des nodes impossible : {e}"));
                Self { found, timecodes, worker: None }
            }
        }
    }

    /// The nodes heard from recently, by address. Cheap: no copy.
    #[must_use]
    pub fn nodes(&self) -> Arc<Vec<Node>> {
        Arc::clone(&lock(&self.found).nodes)
    }

    /// Where the timecodes received are left.
    #[must_use]
    pub fn timecodes(&self) -> Mail {
        Arc::clone(&self.timecodes)
    }

    /// Why the search does not run right now (the port taken…), if so.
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
fn search(found: &Mutex<Found>, timecodes: &Mail, stop: &AtomicBool) {
    while !stop.load(Ordering::Acquire) {
        match open_shared() {
            Ok(socket) => {
                lock(found).error = None;
                listen(&socket, found, timecodes, stop);
            }
            Err(e) => {
                lock(found).error = Some(format!("le port Art-Net 6454 est pris par un autre logiciel ({e}) : nouvel essai toutes les 5 s"));
                wait(stop, RETRY_EVERY);
            }
        }
    }
}

/// Waits `duration`, or less if asked to stop meanwhile.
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

/// Polls every `POLL_EVERY` (forgetting nodes gone silent) and keeps each
/// reply, until asked to stop.
fn listen(socket: &UdpSocket, found: &Mutex<Found>, timecodes: &Mail, stop: &AtomicBool) {
    let mut poll = [0u8; ART_POLL_LEN];
    write_art_poll(&mut poll);
    let mut buf = [0u8; RECEIVE_BUFFER];
    let mut last_poll: Option<Instant> = None;
    while !stop.load(Ordering::Acquire) {
        if last_poll.is_none_or(|t| t.elapsed() >= POLL_EVERY) {
            send_poll(socket, &poll);
            last_poll = Some(Instant::now());
            Arc::make_mut(&mut lock(found).nodes).retain(|n| n.last_seen.elapsed() < FORGET_AFTER);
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
        if let Some(reading) = timecode_in(packet) {
            let mut mail = timecodes.lock().unwrap_or_else(PoisonError::into_inner);
            // Nobody takes them (softlight is busy): the last ones do.
            if mail.len() >= MAIL {
                mail.remove(0);
            }
            mail.push((reading, Instant::now()));
            continue;
        }
        let Ok(mut info) = parse_art_poll_reply(packet) else { continue };
        // Some nodes report 0.0.0.0: the packet's sender is then the truth.
        if let (true, IpAddr::V4(sender)) = (info.ip.is_unspecified(), from.ip()) {
            info.ip = sender;
        }
        remember(found, Node { info, last_seen: Instant::now() });
    }
}

/// The timecode of an Art-Net packet, if it carries one that exists.
fn timecode_in(packet: &[u8]) -> Option<Reading> {
    let time = parse_time_code(packet)?;
    let timecode = Timecode::new((time.hours, time.minutes, time.seconds, time.frames), Rate::from_code(time.kind)?)?;
    Some(Reading::begun(timecode, 0.0))
}

/// Adds or refreshes a node, keeping the list sorted by address.
fn remember(found: &Mutex<Found>, seen: Node) {
    let mut found = lock(found);
    let nodes = Arc::make_mut(&mut found.nodes);
    let room = nodes.len() < MAX_NODES;
    match nodes.iter_mut().find(|n| n.info.ip == seen.info.ip && n.info.outputs == seen.info.outputs) {
        Some(known) => *known = seen,
        // Bounded, whatever the network sends.
        None if room => {
            nodes.push(seen);
            nodes.sort_by_key(|n| n.info.ip);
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
