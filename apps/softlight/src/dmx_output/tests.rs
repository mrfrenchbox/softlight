//! Tests of the DMX output (`dmx_output.rs`) with fake USB boxes: what each
//! box last received when the output stops, a destination is removed, a
//! write fails or the protocol changes. Also: a USB-only output opens no
//! network, and Art-Net broadcast leaves through the chosen card.
//!
//! The fake boxes write every frame into `RECEIVED`, shared by every test;
//! tests run in parallel, so each uses a box serial of its own.

use super::*;
use sl_dmx::DmxFrame;
use sl_dmx::artnet::PortAddress;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[test]
fn a_removed_destination_gets_the_look_with_light_cut() {
    let mut universe = UniverseFrame::new(1);
    universe.levels.set(1, 255).unwrap(); // a dimmer
    universe.levels.set(2, 100).unwrap(); // a pan
    universe.intensities.insert(1);
    let frames = Frames { universes: vec![universe] };
    let node = Target::ArtNet { node: Ipv4Addr::new(2, 0, 0, 10), port: PortAddress::new(0).unwrap() };
    let removed = Route { universe: 1, target: node };
    let (frames, routes) = with_fading(frames, &[], &[(removed, Instant::now())]);
    assert_eq!(routes.len(), 1);
    assert_eq!(routes[0].target, node);
    let sent = frames.universe(routes[0].universe).unwrap();
    assert_eq!(sent.levels.get(1), Ok(0), "light cut");
    assert_eq!(sent.levels.get(2), Ok(100), "position kept");
    assert_eq!(frames.universe(1).unwrap().levels.get(1), Ok(255), "the show itself is untouched");
}

/// A box with an FTDI chip's numbers and the serial `serial`.
fn device(serial: &str) -> BoxId {
    BoxId { vendor: 0x0403, product: 0x6001, serial: serial.to_owned() }
}

/// `universe` to output `port` of the box `serial`, with the Pro protocol.
fn route(universe: u16, serial: &str, port: u8) -> UsbRoute {
    UsbRoute { universe, device: device(serial), family: Family::Pro, port }
}

#[test]
fn each_box_gets_one_map_of_its_outputs() {
    let usb = [route(1, "A", 0), route(3, "A", 1), route(2, "B", 0), route(9, "B", 7)];
    let maps = port_maps(&usb);
    assert_eq!(maps[&device("A")], (Family::Pro, [Some(1), Some(3), None, None]));
    assert_eq!(maps[&device("B")].1, [Some(2), None, None, None], "an output no box has is ignored");
}

/// Frames received by the fake boxes of the tests below, by serial.
static RECEIVED: Mutex<Vec<(String, DmxFrame)>> = Mutex::new(Vec::new());

/// A box that keeps every frame it is sent in `RECEIVED`, under its serial.
#[derive(Debug)]
struct FakeBox(String);

impl Driver for FakeBox {
    fn send(&mut self, _port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        RECEIVED.lock().unwrap().push((self.0.clone(), frame.clone()));
        Ok(())
    }

    fn period(&self) -> Duration {
        Duration::from_millis(5)
    }
}

fn fake_open(id: &BoxId, _family: Family) -> Result<Box<dyn Driver>, UsbError> {
    Ok(Box::new(FakeBox(id.serial.clone())))
}

/// The frames the box `serial` received, oldest first.
fn received(serial: &str) -> Vec<DmxFrame> {
    RECEIVED.lock().unwrap().iter().filter(|(s, _)| s == serial).map(|(_, f)| f.clone()).collect()
}

/// Universe 1 lit: a dimmer at full on channel 1, a pan at 100 on channel 2.
fn lit_frames() -> Frames {
    let mut u = UniverseFrame::new(1);
    u.levels.set(1, 255).unwrap(); // a dimmer
    u.levels.set(2, 100).unwrap(); // a pan
    u.intensities.insert(1);
    Frames { universes: vec![u] }
}

/// Waits until `enough` holds, at most 2 s, then checks that it does.
fn wait_for(enough: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(2);
    while !enough() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(enough());
}

#[test]
fn stopping_leaves_every_box_with_the_light_cut_and_heads_in_place() {
    let mut dmx = DmxOutput::with_opener(fake_open);
    let settings = OutputSettings { usb: vec![route(1, "stop", 0)], ..OutputSettings::default() };
    dmx.start(&settings, lit_frames());
    wait_for(|| received("stop").iter().any(|f| f.get(1) == Ok(255)));
    dmx.stop();
    let last = received("stop").pop().unwrap();
    assert_eq!((last.get(1), last.get(2)), (Ok(0), Ok(100)));
    assert!(dmx.usb_lines().is_empty());
}

/// A box that takes 0.2 s per frame, like a slow USB link.
#[derive(Debug)]
struct SlowBox(String);

impl Driver for SlowBox {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        std::thread::sleep(Duration::from_millis(200));
        FakeBox(self.0.clone()).send(port, frame)
    }

    fn period(&self) -> Duration {
        Duration::from_millis(5)
    }
}

fn slow_open(id: &BoxId, _family: Family) -> Result<Box<dyn Driver>, UsbError> {
    Ok(Box::new(SlowBox(id.serial.clone())))
}

#[test]
fn stopping_waits_until_a_slow_box_has_sent_its_dark_frame() {
    let mut dmx = DmxOutput::with_opener(slow_open);
    let settings = OutputSettings { usb: vec![route(1, "slow", 0)], ..OutputSettings::default() };
    dmx.start(&settings, lit_frames());
    wait_for(|| received("slow").iter().any(|f| f.get(1) == Ok(255)));
    dmx.stop();
    let last = received("slow").pop().unwrap();
    assert_eq!((last.get(1), last.get(2)), (Ok(0), Ok(100)), "not the lit frame that was in flight");
}

/// Set to make the next write of a `FlakyBox` fail once, as a USB write
/// timeout does; the box works again once opened again.
static FAIL_ONCE: AtomicBool = AtomicBool::new(false);

/// A fake box that fails one write when `FAIL_ONCE` is set.
#[derive(Debug)]
struct FlakyBox(String);

impl Driver for FlakyBox {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        if FAIL_ONCE.swap(false, Ordering::SeqCst) {
            return Err(UsbError::Io("délai dépassé".to_owned()));
        }
        FakeBox(self.0.clone()).send(port, frame)
    }

    fn period(&self) -> Duration {
        Duration::from_millis(5)
    }
}

fn flaky_open(id: &BoxId, _family: Family) -> Result<Box<dyn Driver>, UsbError> {
    Ok(Box::new(FlakyBox(id.serial.clone())))
}

#[test]
fn stopping_waits_for_a_box_that_failed_a_write_to_get_the_cut_look() {
    let mut dmx = DmxOutput::with_opener(flaky_open);
    let settings = OutputSettings { usb: vec![route(1, "flaky", 0)], ..OutputSettings::default() };
    dmx.start(&settings, lit_frames());
    wait_for(|| received("flaky").iter().any(|f| f.get(1) == Ok(255)));
    // Still powered and repeating the lit look, but no longer `Sending`.
    FAIL_ONCE.store(true, Ordering::SeqCst);
    wait_for(|| dmx.boxes.first().is_some_and(|b| b.output.failures() > 0));
    dmx.stop();
    let last = received("flaky").pop().unwrap();
    assert_eq!((last.get(1), last.get(2)), (Ok(0), Ok(100)), "opened again and sent the cut look before stopping");
}

/// Boxes a fake driver holds open, as a COM port is held: a second
/// open of the same box is refused, and counted.
static HELD: Mutex<Vec<String>> = Mutex::new(Vec::new());
static REFUSED: AtomicUsize = AtomicUsize::new(0);

/// A fake box only one thread at a time can hold open (`HELD`).
#[derive(Debug)]
struct ExclusiveBox(String);

impl Driver for ExclusiveBox {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        FakeBox(self.0.clone()).send(port, frame)
    }

    fn period(&self) -> Duration {
        Duration::from_millis(5)
    }
}

impl Drop for ExclusiveBox {
    fn drop(&mut self) {
        HELD.lock().unwrap().retain(|s| *s != self.0);
    }
}

fn exclusive_open(id: &BoxId, _family: Family) -> Result<Box<dyn Driver>, UsbError> {
    let mut held = HELD.lock().unwrap();
    if held.contains(&id.serial) {
        REFUSED.fetch_add(1, Ordering::SeqCst);
        return Err(UsbError::NoAccess("déjà ouvert".to_owned()));
    }
    held.push(id.serial.clone());
    Ok(Box::new(ExclusiveBox(id.serial.clone())))
}

#[test]
fn a_box_changing_protocol_is_opened_again_once_its_old_thread_let_go() {
    let mut dmx = DmxOutput::with_opener(exclusive_open);
    let as_pro = OutputSettings { usb: vec![route(1, "switch", 0)], ..OutputSettings::default() };
    dmx.start(&as_pro, lit_frames());
    wait_for(|| received("switch").len() > 2);
    let as_open_dmx = OutputSettings { usb: vec![UsbRoute { family: Family::OpenDmx, ..route(1, "switch", 0) }], ..OutputSettings::default() };
    let taken_over = |dmx: &DmxOutput| dmx.boxes.iter().any(|b| b.family == Family::OpenDmx && b.output.state() == UsbState::Sending);
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until && !taken_over(&dmx) {
        dmx.sync(&as_open_dmx, lit_frames());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(taken_over(&dmx), "the new protocol took over");
    assert_eq!(REFUSED.load(Ordering::SeqCst), 0, "never opened while the old thread held the box");
    dmx.stop();
}

#[test]
fn a_usb_only_output_opens_no_network() {
    let mut dmx = DmxOutput::with_opener(fake_open);
    let settings = OutputSettings { usb: vec![route(1, "sans réseau", 0)], ..OutputSettings::default() };
    dmx.start(&settings, lit_frames());
    assert_eq!(dmx.status(), Status::Unused);
    dmx.stop();
    assert_eq!(dmx.status(), Status::Off);
}

#[test]
fn a_usb_only_output_is_healthy_and_can_be_switched_off() {
    let mut dmx = DmxOutput::with_opener(fake_open);
    let settings = OutputSettings { usb: vec![route(1, "seul", 0)], ..OutputSettings::default() };
    dmx.start(&settings, lit_frames());
    assert!(!dmx.network_down(), "no network destination: nothing to be down");
    assert!(dmx.is_healthy());
    dmx.stop();
    assert!(!dmx.is_on());
}

#[test]
fn art_net_broadcast_leaves_through_the_chosen_card() {
    let port = PortAddress::new(0).unwrap();
    let node = Route { universe: 2, target: Target::ArtNet { node: Ipv4Addr::new(2, 0, 0, 10), port } };
    let routes = vec![Route { universe: 1, target: Target::ArtNet { node: Ipv4Addr::BROADCAST, port } }, node];
    let card = Ipv4Addr::new(2, 255, 255, 255);
    let sent = directed(routes.clone(), Some(card));
    assert_eq!(sent[0].target, Target::ArtNet { node: card, port });
    assert_eq!(sent[1], node, "a node's own address is kept");
    assert_eq!(directed(routes.clone(), None), routes, "no card chosen: the system decides");
}

#[test]
fn a_box_that_loses_its_destination_is_left_dark() {
    let mut dmx = DmxOutput::with_opener(fake_open);
    let routed = OutputSettings { usb: vec![route(1, "removed", 0)], ..OutputSettings::default() };
    dmx.start(&routed, lit_frames());
    wait_for(|| received("removed").iter().any(|f| f.get(1) == Ok(255)));
    dmx.sync(&OutputSettings::default(), lit_frames());
    assert!(dmx.usb_lines().is_empty(), "no longer listed as routed");
    let marked = received("removed").len();
    wait_for(|| received("removed").len() > marked + 2);
    let last = received("removed").pop().unwrap();
    assert_eq!((last.get(1), last.get(2)), (Ok(0), Ok(100)));
    dmx.stop();
}

#[test]
fn a_destination_another_universe_still_feeds_gets_no_dark_look() {
    let target = |last| Target::ArtNet { node: Ipv4Addr::new(127, 0, 0, last), port: PortAddress::new(0).unwrap() };
    let (shared, alone) = (Route { universe: 1, target: target(2) }, Route { universe: 1, target: target(3) });
    let taking_over = Route { universe: 2, target: target(2) };
    let mut fading = Vec::new();
    // Universe 1 loses both: the node universe 2 now feeds is never dark.
    fade_removed(&mut fading, &[shared, alone], &[taking_over], Instant::now());
    assert_eq!(fading.iter().map(|(r, _)| *r).collect::<Vec<_>>(), [alone]);
    // One already fading that gets a new universe stops fading at once.
    fade_removed(&mut fading, &[taking_over], &[taking_over, Route { universe: 3, target: target(3) }], Instant::now());
    assert!(fading.is_empty());
}
