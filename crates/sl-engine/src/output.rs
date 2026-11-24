//! The DMX output thread. It wakes at a fixed rate (44 times a second by
//! default), reads the latest frames and routes without waiting (the
//! window swaps them atomically), builds every packet into buffers made
//! once, and sends them. It never allocates while sending (only the list
//! for its stop packets, once, as it ends), never takes a blocking lock,
//! and never stops on a network error: errors are counted for the
//! interface to show.
//!
//! Started by the window (`apps/softlight/src/dmx_output.rs`,
//! `open_network`) when the output is on and the show has a network
//! destination, and again when the network card changes or the user
//! restarts the network part; `sl-test` starts one too. Its thread is named "softlight DMX" and asks for the highest
//! priority. The window's calls (`set_frames`, `set_routes`,
//! `set_blackout`, `stats`) return at once; dropping the `Output` waits
//! for the thread's last frame and stop packets, about one period.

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

/// Default output rate in frames per second, as most DMX consoles.
pub const DEFAULT_RATE_HZ: u32 = 44;
/// Most destinations a show may have; bounds the work of one frame. The
/// show refuses more (`sl_show::OutputSettings::check`).
pub const MAX_ROUTES: usize = 4096;
/// TTL of sACN multicast packets: enough to cross a few switches.
const MULTICAST_TTL: u32 = 8;
/// sACN packets saying "this source stops" sent when the thread ends: the
/// standard asks for three.
const TERMINATION_PACKETS: usize = 3;

/// Counters the interface can read at any time. Only the output thread
/// writes them; each counts from the thread's start.
#[derive(Debug, Default)]
pub struct OutputStats {
    /// Frames sent (one per period, whatever the number of routes).
    pub frames: AtomicU64,
    /// Packets the system accepted.
    pub packets: AtomicU64,
    /// Packets the system refused (no route to the node, card down…).
    pub send_errors: AtomicU64,
    /// Frames that started more than half a period late.
    pub late_frames: AtomicU64,
    /// Frames skipped to catch up after a long delay (never sent in a burst).
    pub skipped_frames: AtomicU64,
}

/// A copy of the counters at one moment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StatsSnapshot {
    /// See [`OutputStats::frames`].
    pub frames: u64,
    /// See [`OutputStats::packets`].
    pub packets: u64,
    /// See [`OutputStats::send_errors`].
    pub send_errors: u64,
    /// See [`OutputStats::late_frames`].
    pub late_frames: u64,
    /// See [`OutputStats::skipped_frames`].
    pub skipped_frames: u64,
}

impl OutputStats {
    /// Reads every counter. Each is read on its own, so a snapshot taken
    /// while a frame is counted may be off by that frame: fine for a
    /// display.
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
    /// Sends one datagram to `to`. Called on the output thread, once per
    /// route and frame.
    fn send(&mut self, packet: &[u8], to: SocketAddrV4) -> std::io::Result<()>;
}

impl PacketSink for UdpSocket {
    fn send(&mut self, packet: &[u8], to: SocketAddrV4) -> std::io::Result<()> {
        self.send_to(packet, to).map(|_| ())
    }
}

/// What the window shares with the output thread.
#[derive(Debug)]
struct Shared {
    /// The latest frames; the thread reads them once per frame.
    frames: ArcSwap<Frames>,
    /// The latest destinations; the window replaces them only when they
    /// change.
    routes: ArcSwap<Vec<Route>>,
    /// Emergency blackout switch, read once per frame.
    blackout: AtomicBool,
    /// Set when the `Output` is dropped: the thread sends its stop
    /// packets and ends.
    stop: AtomicBool,
    /// False once the thread has ended (normally or not).
    alive: AtomicBool,
    /// Written by the thread, read by the window.
    stats: OutputStats,
}

/// The state one frame needs, made once.
#[derive(Debug)]
pub struct FrameState {
    /// Buffer each ArtDmx packet is built in, one route after the other.
    art: [u8; ART_DMX_MAX_LEN],
    /// Buffer each sACN packet is built in, one route after the other.
    sacn: [u8; SACN_MAX_LEN],
    /// A universe's levels with the light cut, during a blackout.
    scratch: DmxFrame,
    /// Sent for a routed universe the show gives no levels for.
    zero: DmxFrame,
    /// Who the sACN packets say they come from.
    source: SacnSource,
    /// Sequence numbers of this frame's packets. Every route sends one
    /// packet per frame, so one counter per protocol counts each universe's
    /// packets. Never reset, not even when the routes change: a strict sACN
    /// receiver drops a packet up to 20 numbers behind the last one it got,
    /// which would freeze a universe for up to half a second.
    art_sequence: Sequence,
    /// sACN's counter, by the rule above; it goes through 0 (255, 0, 1…).
    sacn_sequence: u8,
}

impl FrameState {
    /// Buffers made once; both counters start at 1. `source` names this
    /// output in its sACN packets.
    #[must_use]
    pub fn new(source: SacnSource) -> Self {
        Self {
            art: [0; ART_DMX_MAX_LEN],
            sacn: [0; SACN_MAX_LEN],
            scratch: DmxFrame::default(),
            zero: DmxFrame::default(),
            source,
            art_sequence: Sequence::FIRST,
            sacn_sequence: 1,
        }
    }
}

/// Sends one frame: one packet per route, all with this frame's sequence
/// numbers, then moves the numbers on. Returns (packets sent, errors).
/// Does not allocate. Only the first `MAX_ROUTES` routes are sent;
/// `options` flags the sACN packets (normal, or stop packets), and
/// `blackout` cuts every intensity channel.
pub fn send_frame(state: &mut FrameState, frames: &Frames, routes: &[Route], options: PacketOptions, blackout: bool, sink: &mut impl PacketSink) -> (u64, u64) {
    let (mut sent, mut errors) = (0, 0);
    for route in routes.iter().take(MAX_ROUTES) {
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
        let packet: &[u8] = match route.target {
            Target::ArtNet { port, .. } => {
                write_art_dmx(&mut state.art, state.art_sequence, port, levels);
                &state.art
            }
            Target::Sacn { universe, .. } => {
                write_sacn_dmx(&mut state.sacn, &state.source, state.sacn_sequence, universe, levels, options);
                &state.sacn
            }
        };
        match sink.send(packet, route.target.socket_address()) {
            Ok(()) => sent += 1,
            Err(_) => errors += 1,
        }
    }
    // Art-Net runs 1..=255 (0 would turn re-ordering off); sACN wraps.
    state.art_sequence = state.art_sequence.next();
    state.sacn_sequence = state.sacn_sequence.wrapping_add(1);
    (sent, errors)
}

/// Tells sACN receivers this source stops now, instead of letting them
/// wait 2.5 s. Receivers must ignore the levels of these packets, but some
/// do not and keep them: they carry the same look as the last frames, dark
/// when the blackout is on (the window cuts the light before stopping).
fn send_termination(state: &mut FrameState, frames: &Frames, routes: &[Route], blackout: bool, sink: &mut impl PacketSink) {
    let terminated = PacketOptions { terminated: true, ..PacketOptions::default() };
    // Art-Net has no such packet. One list, made once at the very end.
    let sacn: Vec<Route> = routes.iter().copied().filter(|r| matches!(r.target, Target::Sacn { .. })).collect();
    for _ in 0..TERMINATION_PACKETS {
        send_frame(state, frames, &sacn, terminated, blackout, sink);
    }
}

/// The running output thread. Dropping it stops the thread.
#[derive(Debug)]
pub struct Output {
    shared: Arc<Shared>,
    /// Taken and joined when the output is dropped.
    thread: Option<JoinHandle<()>>,
}

impl Output {
    /// Starts sending at `rate_hz` frames a second (kept within 1..=1000),
    /// through the network card with address `interface` (`None`: the one
    /// the system prefers). Nothing is sent until routes are given. Fails
    /// only if the socket cannot be opened or the thread cannot start.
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
        self.set_shared_frames(Arc::new(frames));
    }

    /// Same, with frames shared with the USB boxes' threads (no copy).
    pub fn set_shared_frames(&self, frames: Arc<Frames>) {
        self.shared.frames.store(frames);
    }

    /// Replaces where frames go, from the next frame on. Sequence numbers
    /// carry on: routes can change at any time.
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

    /// The counters since the thread started, for the interface (the
    /// window turns them into rates).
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
/// one network card when asked. Binding the card's address sets the
/// packets' source address and pins sACN multicast to that card
/// (`set_multicast_if_v4`); on Windows it pins everything else too. On
/// macOS a packet to 255.255.255.255 can still leave through the primary
/// card (the Wi-Fi of a MacBook): that is why the window gives Art-Net
/// broadcast routes the chosen card's own broadcast address
/// (`dmx_output.rs`), which the routing table sends through that card on
/// every system. Art-Net asks for source port 6454; another program may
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

/// The thread's body: one frame every `period` until a stop is asked,
/// then the sACN stop packets.
fn run(shared: &Shared, period: Duration, mut state: FrameState, mut socket: UdpSocket) {
    // First, so it covers the whole thread: however it ends, the window
    // can tell (`is_running`).
    let _alive = AliveGuard(&shared.alive);
    if let Err(e) = thread_priority::ThreadPriority::Max.set_for_current() {
        // Still works, with less margin when the machine is busy.
        eprintln!("sortie DMX : priorité haute refusée ({e:?})");
    }
    let mut deadline = Instant::now();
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
    let blackout = shared.blackout.load(Ordering::Acquire);
    send_termination(&mut state, &shared.frames.load(), &shared.routes.load(), blackout, &mut socket);
}

/// Marks a thread as stopped when it ends, even by a panic. Shared by the
/// network thread and the USB boxes' threads (`usb_output.rs`).
pub(crate) struct AliveGuard<'a>(pub(crate) &'a AtomicBool);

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
    fn sequences_advance_once_per_frame_and_art_net_skips_zero() {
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

    /// The sACN sequence number of each packet sent to universe 1.
    fn sacn_numbers(sink: &Recorder) -> Vec<u8> {
        sink.0.iter().filter(|(_, to)| to.ip().octets() == [239, 255, 0, 1]).map(|(p, _)| parse_sacn_dmx(p).unwrap().sequence).collect()
    }

    #[test]
    fn new_routes_carry_on_with_the_sequence_numbers() {
        let mut state = state();
        let mut sink = Recorder::default();
        for _ in 0..50 {
            send_frame(&mut state, &frames(), &routes(), PacketOptions::default(), false, &mut sink);
        }
        // The Art-Net route is removed: the sACN universe must not restart
        // at 1, which a receiver would drop as 50 numbers late.
        send_frame(&mut state, &frames(), &routes()[1..], PacketOptions::default(), false, &mut sink);
        let numbers = sacn_numbers(&sink);
        assert_eq!(numbers[50], numbers[49].wrapping_add(1));
    }

    #[test]
    fn the_stop_packets_follow_the_universes_numbers_and_the_blackout() {
        let mut state = state();
        let mut sink = Recorder::default();
        // 600 frames: Art-Net (1..=255) and sACN (0..=255) counters drift
        // apart, so a counter borrowed from the Art-Net route would show.
        for _ in 0..600 {
            send_frame(&mut state, &frames(), &routes(), PacketOptions::default(), false, &mut sink);
        }
        let last = *sacn_numbers(&sink).last().unwrap();
        sink.0.clear();
        send_termination(&mut state, &frames(), &routes(), true, &mut sink);
        assert_eq!(sink.0.len(), 2 * TERMINATION_PACKETS, "the sACN routes only");
        let expected: Vec<u8> = (1..=3).map(|n| last.wrapping_add(n)).collect();
        assert_eq!(sacn_numbers(&sink), expected);
        for (packet, _) in &sink.0 {
            let parsed = parse_sacn_dmx(packet).unwrap();
            assert!(parsed.options.terminated);
            assert_eq!(parsed.frame.get(1), Ok(0), "light cut even for receivers that keep these levels");
        }
        let first = parse_sacn_dmx(&sink.0[0].0).unwrap();
        assert_eq!(first.frame.get(2), Ok(100), "positions kept");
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
