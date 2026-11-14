//! Loopback receiver: records when each universe's packets arrive, to see
//! what a node would see.

use std::collections::HashMap;
use std::net::UdpSocket;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sl_dmx::artnet::{ARTNET_PORT, parse_art_dmx};

/// How long a blocking read waits before checking whether to stop.
const READ_TIMEOUT: Duration = Duration::from_millis(100);

#[derive(Debug, Default)]
pub struct ReceiverReport {
    /// Gaps between consecutive packets of the same universe, in microseconds.
    pub arrival_intervals_us: Vec<f64>,
    pub packets_received: u64,
    pub malformed: u64,
    /// Packets whose sequence number was not the expected successor.
    pub sequence_gaps: u64,
    /// The socket failed with a non-transient error and reception stopped.
    pub receive_failed: bool,
}

#[derive(Debug, Clone, Copy)]
struct UniverseState {
    last_arrival: Instant,
    last_sequence: u8,
}

pub fn bind() -> std::io::Result<UdpSocket> {
    let socket = UdpSocket::bind(("127.0.0.1", ARTNET_PORT))?;
    socket.set_read_timeout(Some(READ_TIMEOUT))?;
    Ok(socket)
}

pub fn run(socket: &UdpSocket, stop: &Arc<AtomicBool>) -> ReceiverReport {
    let mut report = ReceiverReport::default();
    let mut states: HashMap<u16, UniverseState> = HashMap::new();
    let mut buf = [0u8; 1024];

    while !stop.load(Ordering::Relaxed) {
        let len = match socket.recv(&mut buf) {
            Ok(len) => len,
            Err(e) if is_transient(&e) => continue,
            Err(_) => {
                // A persistent socket error would otherwise spin this loop.
                report.receive_failed = true;
                break;
            }
        };
        let now = Instant::now();
        let Ok(packet) = parse_art_dmx(&buf[..len]) else {
            report.malformed += 1;
            continue;
        };
        report.packets_received += 1;
        let key = packet.port.value();
        if let Some(prev) = states.get(&key) {
            report
                .arrival_intervals_us
                .push((now - prev.last_arrival).as_secs_f64() * 1e6);
            if !is_successor(prev.last_sequence, packet.sequence) {
                report.sequence_gaps += 1;
            }
        }
        states.insert(
            key,
            UniverseState {
                last_arrival: now,
                last_sequence: packet.sequence,
            },
        );
    }
    report
}

/// Errors that only mean "nothing arrived yet" (read timeout) or that
/// Windows reports after an unreachable destination; reading goes on.
fn is_transient(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock
            | std::io::ErrorKind::TimedOut
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::Interrupted
    )
}

const fn is_successor(previous: u8, current: u8) -> bool {
    let expected = if previous == u8::MAX { 1 } else { previous + 1 };
    current == expected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn successor_wraps_from_255_to_1() {
        assert!(is_successor(1, 2));
        assert!(is_successor(255, 1));
        assert!(!is_successor(255, 0));
        assert!(!is_successor(3, 5));
    }
}
