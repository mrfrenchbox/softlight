//! Finds the Art-Net nodes on the network, all the time, in the
//! background: an ArtPoll every few seconds and every reply kept with the
//! time it was seen. Started before the DMX output so it holds the
//! Art-Net port (replies arrive there); the output then sends from
//! another port, which nodes accept.

use std::net::{IpAddr, Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use sl_dmx::artnet::ARTNET_PORT;
use sl_dmx::artpoll::{ART_POLL_LEN, NodeInfo, parse_art_poll_reply, write_art_poll};

/// Time between two polls (Art-Net asks controllers for 2.5 to 3 s).
const POLL_EVERY: Duration = Duration::from_secs(3);
/// A node not heard from for this long is no longer listed.
const FORGET_AFTER: Duration = Duration::from_secs(12);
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
#[must_use]
pub fn cards() -> Vec<Card> {
    let Ok(interfaces) = if_addrs::get_if_addrs() else { return Vec::new() };
    interfaces
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() => Some(Card { name: i.name, ip: v4.ip, broadcast: v4.broadcast }),
            _ => None,
        })
        .collect()
}

#[derive(Debug, Default)]
struct Found {
    nodes: Vec<Node>,
    /// Why discovery does not run (port taken…).
    error: Option<String>,
}

#[derive(Debug)]
pub struct Discovery {
    found: Arc<Mutex<Found>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Discovery {
    #[must_use]
    pub fn start() -> Self {
        let found = Arc::new(Mutex::new(Found::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, flag) = (Arc::clone(&found), Arc::clone(&stop));
        let thread = std::thread::Builder::new().name("softlight découverte".to_owned()).spawn(move || {
            if let Err(e) = listen(&shared, &flag) {
                lock(&shared).error = Some(e);
            }
        });
        match thread {
            Ok(thread) => Self { found, stop, thread: Some(thread) },
            Err(e) => {
                lock(&found).error = Some(format!("recherche des nodes impossible : {e}"));
                Self { found, stop, thread: None }
            }
        }
    }

    /// The nodes heard from recently, by address.
    #[must_use]
    pub fn nodes(&self) -> Vec<Node> {
        let mut nodes = lock(&self.found).nodes.clone();
        nodes.sort_by_key(|n| n.info.ip);
        nodes
    }

    #[must_use]
    pub fn error(&self) -> Option<String> {
        lock(&self.found).error.clone()
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // Ends within one read step; a panic there was already reported.
            let _ = thread.join();
        }
    }
}

fn lock(found: &Mutex<Found>) -> std::sync::MutexGuard<'_, Found> {
    // The list stays usable even if a holder panicked.
    found.lock().unwrap_or_else(PoisonError::into_inner)
}

fn listen(found: &Mutex<Found>, stop: &AtomicBool) -> Result<(), String> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, ARTNET_PORT))
        .map_err(|e| format!("le port Art-Net 6454 est pris par un autre logiciel ({e}) : les nodes ne peuvent pas être recherchés"))?;
    socket.set_broadcast(true).map_err(|e| e.to_string())?;
    socket.set_read_timeout(Some(READ_STEP)).map_err(|e| e.to_string())?;
    let mut poll = [0u8; ART_POLL_LEN];
    write_art_poll(&mut poll);
    let mut buf = [0u8; RECEIVE_BUFFER];
    let mut last_poll: Option<Instant> = None;
    while !stop.load(Ordering::Acquire) {
        if last_poll.is_none_or(|t| t.elapsed() >= POLL_EVERY) {
            send_poll(&socket, &poll);
            last_poll = Some(Instant::now());
            lock(found).nodes.retain(|n| n.last_seen.elapsed() < FORGET_AFTER);
        }
        let (len, from) = match socket.recv_from(&mut buf) {
            Ok(received) => received,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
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
        let mut found = lock(found);
        let seen = Node { info, last_seen: Instant::now() };
        let room = found.nodes.len() < MAX_NODES;
        match found.nodes.iter_mut().find(|n| n.info.ip == seen.info.ip && n.info.outputs == seen.info.outputs) {
            Some(known) => *known = seen,
            // Bounded, whatever the network sends.
            None if room => found.nodes.push(seen),
            None => {}
        }
    }
    Ok(())
}

/// Polls everywhere a node may be: the whole network, the usual Art-Net
/// ranges, and each card's own network.
fn send_poll(socket: &UdpSocket, poll: &[u8]) {
    let mut targets = vec![Ipv4Addr::BROADCAST, Ipv4Addr::new(2, 255, 255, 255), Ipv4Addr::new(10, 255, 255, 255)];
    targets.extend(cards().into_iter().filter_map(|c| c.broadcast));
    targets.sort_unstable();
    targets.dedup();
    for address in targets {
        // A network that cannot be reached right now (cable out, card off)
        // is simply polled again next time.
        let _ = socket.send_to(poll, SocketAddrV4::new(address, ARTNET_PORT));
    }
}
