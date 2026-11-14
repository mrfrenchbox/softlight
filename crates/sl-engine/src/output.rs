//! The DMX output thread. It wakes at a fixed rate (44 times a second by
//! default), reads the latest frames and routes without waiting (they are
//! swapped atomically by the show), builds every packet into buffers made
//! once, and sends them. It never allocates, never takes a blocking lock,
//! and never stops on a network error: errors are counted for the
//! interface to show.

use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use sl_dmx::DmxFrame;
use sl_dmx::artnet::{ART_DMX_MAX_LEN, ARTNET_PORT, Sequence, write_art_dmx};
use sl_dmx::sacn::{PacketOptions, SACN_MAX_LEN, SacnSource, write_sacn_dmx};

use crate::frames::Frames;
use crate::routes::{Route, Target};

/// Default output rate, as most DMX consoles.
pub const DEFAULT_RATE_HZ: u32 = 44;
/// Most routes; sequence counters for them are made once, up front.
pub const MAX_ROUTES: usize = 4096;
/// TTL of sACN multicast packets: enough to cross a few switches.
const MULTICAST_TTL: u32 = 8;

/// Counters the interface can read at any time.
#[derive(Debug, Default)]
pub struct OutputStats {
    pub frames: AtomicU64,
    pub packets: AtomicU64,
    pub send_errors: AtomicU64,
    /// Frames that started more than half a period late.
    pub late_frames: AtomicU64,
    /// Frames skipped to catch up after a long delay (never sent in a burst).
    pub skipped_frames: AtomicU64,
}

/// A copy of the counters at one moment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StatsSnapshot {
    pub frames: u64,
    pub packets: u64,
    pub send_errors: u64,
    pub late_frames: u64,
    pub skipped_frames: u64,
}

impl OutputStats {
    #[must_use]
    pub fn snapshot(&self) -> StatsSnapshot {
        let load = |c: &AtomicU64| c.load(Ordering::Relaxed);
        StatsSnapshot {
            frames: load(&self.frames),
            packets: load(&self.packets),
            send_errors: load(&self.send_errors),
            late_frames: load(&self.late_frames),
            skipped_frames: load(&self.skipped_frames),
        }
    }
}

/// Where packets go. The real one is a UDP socket; tests record packets.
pub trait PacketSink {
    fn send(&mut self, packet: &[u8], to: SocketAddrV4) -> std::io::Result<()>;
}

impl PacketSink for UdpSocket {
    fn send(&mut self, packet: &[u8], to: SocketAddrV4) -> std::io::Result<()> {
        self.send_to(packet, to).map(|_| ())
    }
}

/// What the show shares with the output thread.
#[derive(Debug)]
struct Shared {
    frames: ArcSwap<Frames>,
    routes: ArcSwap<Vec<Route>>,
    blackout: AtomicBool,
    stop: AtomicBool,
    /// False once the thread has ended (normally or not).
    alive: AtomicBool,
    stats: OutputStats,
}

/// The state one frame needs, made once.
#[derive(Debug)]
pub struct FrameState {
    art: [u8; ART_DMX_MAX_LEN],
    sacn: [u8; SACN_MAX_LEN],
    scratch: DmxFrame,
    /// Sent for a routed universe the show gives no levels for.
    zero: DmxFrame,
    source: SacnSource,
    sequences: Vec<u8>,
}

impl FrameState {
    #[must_use]
    pub fn new(source: SacnSource) -> Self {
        Self { art: [0; ART_DMX_MAX_LEN], sacn: [0; SACN_MAX_LEN], scratch: DmxFrame::default(), zero: DmxFrame::default(), source, sequences: vec![1; MAX_ROUTES] }
    }
}

/// Sends one frame: one packet per route. Returns (packets sent, errors).
/// Does not allocate.
pub fn send_frame(state: &mut FrameState, frames: &Frames, routes: &[Route], options: PacketOptions, blackout: bool, sink: &mut impl PacketSink) -> (u64, u64) {
    let (mut sent, mut errors) = (0, 0);
    for (index, route) in routes.iter().take(MAX_ROUTES).enumerate() {
        // A routed universe without levels is sent dark, so a node never
        // keeps an old look the show (or the blackout) no longer controls.
        let levels = match frames.universe(route.universe) {
            Some(universe) if blackout => {
                universe.blacked_out_into(&mut state.scratch);
                &state.scratch
            }
            Some(universe) => &universe.levels,
            None => &state.zero,
        };
        let sequence = state.sequences[index];
        let packet: &[u8] = match route.target {
            Target::ArtNet { port, .. } => {
                write_art_dmx(&mut state.art, art_sequence(sequence), port, levels);
                &state.art
            }
            Target::Sacn { universe, .. } => {
                write_sacn_dmx(&mut state.sacn, &state.source, sequence, universe, levels, options);
                &state.sacn
            }
        };
        match sink.send(packet, route.target.socket_address()) {
            Ok(()) => sent += 1,
            Err(_) => errors += 1,
        }
        state.sequences[index] = next_sequence(route.target, sequence);
    }
    (sent, errors)
}

/// Art-Net sequences run 1..=255 (0 would disable re-ordering).
const fn art_sequence(value: u8) -> Sequence {
    Sequence::from_value(value)
}

fn next_sequence(target: Target, value: u8) -> u8 {
    match target {
        Target::ArtNet { .. } => art_sequence(value).next().value(),
        Target::Sacn { .. } => value.wrapping_add(1),
    }
}

/// The running output thread. Dropping it stops the thread.
#[derive(Debug)]
pub struct Output {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Output {
    /// Starts sending at `rate_hz` frames a second, through the network
    /// card with address `interface` (`None`: the one the system prefers).
    pub fn start(rate_hz: u32, source: SacnSource, interface: Option<Ipv4Addr>) -> std::io::Result<Self> {
        let socket = open_socket(interface)?;
        let shared = Arc::new(Shared {
            frames: ArcSwap::from_pointee(Frames::default()),
            routes: ArcSwap::from_pointee(Vec::new()),
            blackout: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            alive: AtomicBool::new(true),
            stats: OutputStats::default(),
        });
        let worker = Arc::clone(&shared);
        let period = Duration::from_secs(1) / rate_hz.clamp(1, 1000);
        let thread = std::thread::Builder::new()
            .name("softlight DMX".to_owned())
            .spawn(move || run(&worker, period, FrameState::new(source), socket))?;
        Ok(Self { shared, thread: Some(thread) })
    }

    /// Replaces what is sent from the next frame on.
    pub fn set_frames(&self, frames: Frames) {
        self.shared.frames.store(Arc::new(frames));
    }

    pub fn set_routes(&self, routes: Vec<Route>) {
        self.shared.routes.store(Arc::new(routes));
    }

    /// Emergency blackout: intensities at zero from the next frame, whatever
    /// the show sends.
    pub fn set_blackout(&self, on: bool) {
        self.shared.blackout.store(on, Ordering::Release);
    }

    /// Whether the output thread is still running (false if it stopped
    /// unexpectedly: the interface must then warn loudly).
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.shared.alive.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn stats(&self) -> StatsSnapshot {
        self.shared.stats.snapshot()
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // A panic in the thread is already reported; nothing more to do.
            let _ = thread.join();
        }
    }
}

/// A socket that can broadcast (Art-Net) and multicast (sACN), bound to
/// one network card when asked, so packets never leave through Wi-Fi or a
/// VPN by mistake. Art-Net asks for source port 6454; another program may
/// hold it, then any port.
pub fn open_socket(interface: Option<Ipv4Addr>) -> std::io::Result<UdpSocket> {
    let ip = interface.unwrap_or(Ipv4Addr::UNSPECIFIED);
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, Some(socket2::Protocol::UDP))?;
    let bound = socket.bind(&SocketAddrV4::new(ip, ARTNET_PORT).into());
    if bound.is_err() {
        socket.bind(&SocketAddrV4::new(ip, 0).into())?;
    }
    socket.set_broadcast(true)?;
    socket.set_multicast_ttl_v4(MULTICAST_TTL)?;
    if let Some(card) = interface {
        socket.set_multicast_if_v4(&card)?;
    }
    Ok(socket.into())
}

fn run(shared: &Shared, period: Duration, mut state: FrameState, mut socket: UdpSocket) {
    if let Err(e) = thread_priority::ThreadPriority::Max.set_for_current() {
        // Still works, with less margin when the machine is busy.
        eprintln!("DMX output: high priority refused ({e:?})");
    }
    let _alive = AliveGuard(&shared.alive);
    let mut deadline = Instant::now();
    let mut routes_seen: *const Vec<Route> = std::ptr::null();
    while !shared.stop.load(Ordering::Acquire) {
        let now = Instant::now();
        if now < deadline {
            std::thread::sleep(deadline - now);
        }
        // Measured after waking: a sleep that overshoots counts as late too.
        if Instant::now().saturating_duration_since(deadline) > period / 2 {
            shared.stats.late_frames.fetch_add(1, Ordering::Relaxed);
        }
        let frames = shared.frames.load();
        let routes = shared.routes.load();
        if !std::ptr::eq(Arc::as_ptr(&routes), routes_seen) {
            // New routes: fresh sequence numbers, without allocating.
            state.sequences.fill(1);
            routes_seen = Arc::as_ptr(&routes);
        }
        let blackout = shared.blackout.load(Ordering::Acquire);
        let (sent, errors) = send_frame(&mut state, &frames, &routes, PacketOptions::default(), blackout, &mut socket);
        shared.stats.frames.fetch_add(1, Ordering::Relaxed);
        shared.stats.packets.fetch_add(sent, Ordering::Relaxed);
        shared.stats.send_errors.fetch_add(errors, Ordering::Relaxed);
        deadline += period;
        // Skip missed frames instead of sending them in a burst.
        let now = Instant::now();
        while deadline + period <= now {
            deadline += period;
            shared.stats.skipped_frames.fetch_add(1, Ordering::Relaxed);
        }
    }
    // Tell sACN receivers this source stops now, instead of letting them
    // wait 2.5 s (the standard sends three such packets).
    let terminated = PacketOptions { terminated: true, ..PacketOptions::default() };
    let routes = shared.routes.load();
    let sacn: Vec<Route> = routes.iter().copied().filter(|r| matches!(r.target, Target::Sacn { .. })).collect();
    for _ in 0..3 {
        send_frame(&mut state, &shared.frames.load(), &sacn, terminated, false, &mut socket);
    }
}

/// Marks the thread as stopped when it ends, even by a panic.
struct AliveGuard<'a>(&'a AtomicBool);

impl Drop for AliveGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frames::UniverseFrame;
    use sl_dmx::artnet::{PortAddress, parse_art_dmx};
    use sl_dmx::sacn::{SacnUniverse, parse_sacn_dmx};
    use std::net::Ipv4Addr;

    #[derive(Default)]
    struct Recorder(Vec<(Vec<u8>, SocketAddrV4)>);

    impl PacketSink for Recorder {
        fn send(&mut self, packet: &[u8], to: SocketAddrV4) -> std::io::Result<()> {
            self.0.push((packet.to_vec(), to));
            Ok(())
        }
    }

    fn frames() -> Frames {
        let mut u = UniverseFrame::new(1);
        u.levels.set(1, 255).unwrap();
        u.levels.set(2, 100).unwrap();
        u.intensities.insert(1);
        Frames { universes: vec![u] }
    }

    fn routes() -> Vec<Route> {
        vec![
            Route { universe: 1, target: Target::ArtNet { node: Ipv4Addr::new(2, 0, 0, 10), port: PortAddress::new(0).unwrap() } },
            Route { universe: 1, target: Target::Sacn { universe: SacnUniverse::new(1).unwrap(), unicast: None } },
            Route { universe: 9, target: Target::Sacn { universe: SacnUniverse::new(9).unwrap(), unicast: None } },
        ]
    }

    fn state() -> FrameState {
        FrameState::new(SacnSource::new([1; 16], "test", 100).unwrap())
    }

    #[test]
    fn one_packet_per_route_of_a_known_universe() {
        let mut sink = Recorder::default();
        let (sent, errors) = send_frame(&mut state(), &frames(), &routes(), PacketOptions::default(), false, &mut sink);
        assert_eq!((sent, errors), (3, 0));
        let dark = parse_sacn_dmx(&sink.0[2].0).unwrap();
        assert_eq!(dark.frame, DmxFrame::default(), "a routed universe without levels is sent dark");
        let art = parse_art_dmx(&sink.0[0].0).unwrap();
        assert_eq!(art.frame.get(1), Ok(255));
        assert_eq!(sink.0[0].1, "2.0.0.10:6454".parse().unwrap());
        let sacn = parse_sacn_dmx(&sink.0[1].0).unwrap();
        assert_eq!(sacn.frame.get(2), Ok(100));
        assert_eq!(sink.0[1].1, "239.255.0.1:5568".parse().unwrap());
    }

    #[test]
    fn the_emergency_blackout_cuts_intensities_but_keeps_positions() {
        let mut sink = Recorder::default();
        send_frame(&mut state(), &frames(), &routes(), PacketOptions::default(), true, &mut sink);
        let art = parse_art_dmx(&sink.0[0].0).unwrap();
        assert_eq!(art.frame.get(1), Ok(0));
        assert_eq!(art.frame.get(2), Ok(100));
    }

    #[test]
    fn sequences_advance_per_route_and_art_net_skips_zero() {
        let mut state = state();
        let mut sink = Recorder::default();
        for _ in 0..300 {
            send_frame(&mut state, &frames(), &routes(), PacketOptions::default(), false, &mut sink);
        }
        let art: Vec<u8> = sink.0.iter().filter(|(_, to)| to.port() == ARTNET_PORT).map(|(p, _)| p[12]).collect();
        assert!(art.iter().all(|s| *s != 0), "Art-Net never sends sequence 0");
        assert_eq!(&art[..3], &[1, 2, 3]);
        let sacn: Vec<u8> = sink.0.iter().filter(|(_, to)| to.ip().octets() == [239, 255, 0, 1]).map(|(p, _)| p[111]).collect();
        assert_eq!(sacn[255], 0, "sACN wraps through 0");
    }

    #[test]
    fn the_thread_sends_and_stops_cleanly() {
        let output = Output::start(200, SacnSource::new([2; 16], "test", 100).unwrap(), None);
        let Ok(output) = output else { return }; // No network in this environment.
        output.set_frames(frames());
        output.set_routes(vec![Route { universe: 1, target: Target::ArtNet { node: Ipv4Addr::LOCALHOST, port: PortAddress::new(0).unwrap() } }]);
        std::thread::sleep(Duration::from_millis(100));
        let stats = output.stats();
        assert!(stats.frames > 5, "{stats:?}");
        assert!(output.is_running());
        drop(output);
    }
}
