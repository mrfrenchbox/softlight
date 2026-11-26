//! Tests of `hub.rs` with a computer whose ports, devices and failures the
//! test decides: plugging, unplugging, twins, failing and stuck outputs,
//! full queues, devices switched off or taken by another program.

use super::*;
use crate::backend::Sink;
use crate::control::{ControlKey, ControlKind, Raw};

/// A computer whose ports and devices the test decides.
#[derive(Default)]
struct Desk {
    inputs: Vec<Port>,
    outputs: Vec<Port>,
    sinks: HashMap<String, Sink>,
    sent: Vec<(String, Vec<u8>)>,
    refuse: BTreeSet<String>,
    opened: Vec<String>,
    fail_sends: BTreeSet<String>,
    /// Sends refused before they work again.
    fail_next: u32,
    /// A send waits in the driver until this goes false.
    stuck: Option<Arc<AtomicBool>>,
    /// A send is waiting there.
    waiting: bool,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Desk>>);

#[derive(Debug)]
struct FakeInput;
impl InputPort for FakeInput {}

struct FakeOutput {
    desk: Arc<Mutex<Desk>>,
    name: String,
}
impl std::fmt::Debug for FakeOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FakeOutput")
    }
}
impl OutputPort for FakeOutput {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        let stuck = lock(&self.desk).stuck.clone();
        if let Some(stuck) = stuck {
            lock(&self.desk).waiting = true;
            while stuck.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let mut desk = lock(&self.desk);
        if desk.fail_next > 0 {
            desk.fail_next -= 1;
            return Err("occupé".to_owned());
        }
        if desk.fail_sends.contains(&self.name) {
            return Err("débranché".to_owned());
        }
        desk.sent.push((self.name.clone(), bytes.to_vec()));
        Ok(())
    }
}

impl Backend for Fake {
    fn inputs(&mut self) -> Result<Vec<Port>, String> {
        Ok(lock(&self.0).inputs.clone())
    }
    fn outputs(&mut self) -> Result<Vec<Port>, String> {
        Ok(lock(&self.0).outputs.clone())
    }
    fn open_input(&mut self, index: usize, name: &str, sink: Sink) -> Result<Box<dyn InputPort>, String> {
        let mut desk = lock(&self.0);
        if desk.refuse.contains(name) {
            return Err(format!("{name} pris par un autre logiciel"));
        }
        if desk.inputs.get(index).is_none_or(|p| p.name != name) {
            return Err("liste des ports changée".to_owned());
        }
        desk.opened.push(format!("entrée {name}"));
        desk.sinks.insert(format!("{name}#{index}"), sink);
        Ok(Box::new(FakeInput))
    }
    fn open_output(&mut self, index: usize, name: &str) -> Result<Box<dyn OutputPort>, String> {
        let mut desk = lock(&self.0);
        if desk.outputs.get(index).is_none_or(|p| p.name != name) {
            return Err("liste des ports changée".to_owned());
        }
        desk.opened.push(format!("sortie {name}"));
        Ok(Box::new(FakeOutput { desk: Arc::clone(&self.0), name: name.to_owned() }))
    }
}

/// Ports written « name » or « name@id »; without an id, the same name
/// in the same rank is the same port.
fn ports(written: &[&str]) -> Vec<Port> {
    written
        .iter()
        .enumerate()
        .map(|(index, text)| match text.split_once('@') {
            Some((name, id)) => Port { name: name.to_owned(), id: id.to_owned() },
            None => {
                let rank = written.iter().take(index).filter(|other| *other == text).count();
                Port { name: (*text).to_owned(), id: format!("{text}/{rank}") }
            }
        })
        .collect()
}

impl Fake {
    fn plug(&self, inputs: &[&str], outputs: &[&str]) {
        let mut desk = lock(&self.0);
        desk.inputs = ports(inputs);
        desk.outputs = ports(outputs);
    }
    fn inject(&self, port: &str, bytes: &[u8]) {
        let mut sink = lock(&self.0).sinks.remove(port).expect("no such open input");
        sink(1_000, bytes);
        lock(&self.0).sinks.insert(port.to_owned(), sink);
    }
}

fn hub(fake: &Fake) -> Hub {
    let fits = |name: &str| name.to_lowercase().contains("launchpad").then_some(0);
    Hub::with_rescan(Box::new(fake.clone()), fits, Duration::from_millis(5)).unwrap()
}

/// Waits for `done` to be true, at most 5 seconds.
fn wait(mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn received(hub: &Hub) -> Vec<Incoming> {
    let mut all = Vec::new();
    hub.drain(100, |i| all.push(i));
    all
}

#[test]
fn a_device_plugged_in_is_opened_and_what_it_sends_arrives() {
    let fake = Fake::default();
    let hub = hub(&fake);
    wait(|| hub.devices().scanned);
    assert!(hub.devices().list.is_empty());
    fake.plug(&["APC mini mk2"], &["Autre", "APC mini mk2"]);
    wait(|| hub.devices().get("APC mini mk2").is_some_and(|d| d.input_open && d.output_open));
    let device = hub.devices().get("APC mini mk2").unwrap().clone();
    assert_eq!(device.output.as_deref(), Some("APC mini mk2"));
    fake.inject("APC mini mk2#0", &[0x90, 36, 127, 0xF8]);
    let mut all = Vec::new();
    wait(|| {
        all.extend(received(&hub));
        all.len() == 2
    });
    assert_eq!(&*all[0].device, "APC mini mk2");
    let pad = ControlKey::new(1, ControlKind::Note, 36).unwrap();
    assert_eq!(all[0].input, Input::Control { key: pad, raw: Raw::seven(127) });
    assert_eq!(all[1].input, Input::Clock(crate::assemble::Clock::Pulse));
}

#[test]
fn a_device_unplugged_and_plugged_again_comes_back_with_a_new_connection() {
    let fake = Fake::default();
    fake.plug(&["X-Touch"], &["X-Touch"]);
    let hub = hub(&fake);
    wait(|| hub.devices().get("X-Touch").is_some_and(|d| d.output_open));
    let before = hub.devices().get("X-Touch").unwrap().connection;
    fake.plug(&[], &[]);
    wait(|| hub.devices().get("X-Touch").is_none());
    // Plugged in again, on another USB socket: another place in the list.
    fake.plug(&["Autre", "X-Touch"], &["X-Touch"]);
    wait(|| hub.devices().get("X-Touch").is_some_and(|d| d.input_open && d.output_open && d.connection > before));
    fake.inject("X-Touch#1", &[0xB0, 7, 12]);
    let mut all = Vec::new();
    wait(|| {
        all.extend(received(&hub));
        !all.is_empty()
    });
    assert_eq!(all[0].device.as_ref(), "X-Touch");
}

#[test]
fn messages_go_to_the_device_s_output_and_never_block() {
    let fake = Fake::default();
    fake.plug(&["APC"], &["APC"]);
    let hub = hub(&fake);
    wait(|| hub.devices().get("APC").is_some_and(|d| d.output_open));
    let device: Arc<str> = Arc::from("APC");
    assert!(hub.send(&device, vec![0x90, 1, 2]));
    wait(|| !lock(&fake.0).sent.is_empty());
    assert_eq!(lock(&fake.0).sent[0], ("APC".to_owned(), vec![0x90, 1, 2]));
    // A 14-bit value is two messages: each is sent on its own.
    hub.send(&device, vec![0xB0, 1, 64, 0xB0, 33, 12]);
    wait(|| lock(&fake.0).sent.len() == 3);
    assert_eq!(lock(&fake.0).sent[2].1, [0xB0, 33, 12]);
    // Nothing is opened for this device: queued, then dropped quietly.
    assert!(hub.send(&Arc::from("absent"), vec![0x90, 1, 2]));
}

#[test]
fn a_full_output_queue_drops_instead_of_waiting() {
    let fake = Fake::default();
    fake.plug(&["APC"], &["APC"]);
    let hub = hub(&fake);
    wait(|| hub.devices().get("APC").is_some_and(|d| d.output_open));
    let device: Arc<str> = Arc::from("APC");
    let start = Instant::now();
    let dropped = (0..100_000).filter(|_| !hub.send(&device, vec![0xB0, 7, 1])).count();
    assert!(start.elapsed() < Duration::from_secs(5));
    // Some may have been sent meanwhile; whatever did not fit was dropped.
    let (_, counted) = hub.dropped();
    assert_eq!(u64::try_from(dropped).unwrap(), counted);
}

#[test]
fn a_device_switched_off_is_not_opened_and_one_in_use_says_so() {
    let fake = Fake::default();
    lock(&fake.0).refuse.insert("Occupé".to_owned());
    fake.plug(&["APC", "Occupé"], &["APC"]);
    let hub = hub(&fake);
    hub.set_off(&BTreeSet::from(["APC".to_owned()]));
    wait(|| hub.devices().get("APC").is_some_and(|d| !d.input_open) && hub.devices().get("Occupé").is_some_and(|d| d.error.is_some()));
    assert!(!hub.devices().get("APC").unwrap().output_open);
    assert!(hub.devices().get("Occupé").unwrap().error.as_ref().unwrap().contains("pris par un autre logiciel"));
    hub.set_off(&BTreeSet::new());
    wait(|| hub.devices().get("APC").is_some_and(|d| d.input_open && d.output_open));
}

#[test]
fn an_output_that_fails_is_closed_and_opened_again() {
    let fake = Fake::default();
    fake.plug(&["APC"], &["APC"]);
    let hub = hub(&fake);
    wait(|| hub.devices().get("APC").is_some_and(|d| d.output_open));
    let before = hub.devices().get("APC").unwrap().connection;
    lock(&fake.0).fail_sends.insert("APC".to_owned());
    for value in 0..u8::try_from(GIVE_UP_AFTER).unwrap() {
        hub.send(&Arc::from("APC"), vec![0xB0, 7, value]);
    }
    // Failing again and again: closed; the next listing opens it again.
    wait(|| hub.devices().get("APC").is_some_and(|d| d.connection > before));
    lock(&fake.0).fail_sends.clear();
    wait(|| hub.devices().get("APC").is_some_and(|d| d.output_open));
    hub.send(&Arc::from("APC"), vec![0xB0, 7, 2]);
    wait(|| lock(&fake.0).sent.iter().any(|(_, b)| b == &[0xB0, 7, 2]));
    // Unplugged for less time than between two listings: the input
    // was dead too, and is opened again.
    assert!(lock(&fake.0).opened.iter().filter(|o| *o == "entrée APC").count() >= 2);
}

#[test]
fn unplugging_the_first_of_two_identical_controllers_keeps_the_other() {
    let fake = Fake::default();
    fake.plug(&["Pad@gauche", "Pad@droite"], &["Pad@gauche", "Pad@droite"]);
    let hub = hub(&fake);
    wait(|| hub.devices().list.len() == 2 && hub.devices().list.iter().all(|d| d.input_open && d.output_open));
    let before = hub.devices().get("Pad").unwrap().connection;
    fake.plug(&["Pad@droite"], &["Pad@droite"]);
    // The one left is « Pad » now: opened again under that name.
    wait(|| hub.devices().list.len() == 1 && hub.devices().get("Pad").is_some_and(|d| d.input_open && d.output_open && d.connection > before));
    fake.inject("Pad#0", &[0x90, 5, 1]);
    let mut all = Vec::new();
    wait(|| {
        all.extend(received(&hub));
        !all.is_empty()
    });
    assert_eq!(all[0].device.as_ref(), "Pad");
}

#[test]
fn two_devices_of_the_same_name_are_told_apart() {
    let fake = Fake::default();
    fake.plug(&["Pad", "Pad"], &["Pad", "Pad"]);
    let hub = hub(&fake);
    wait(|| hub.devices().list.len() == 2 && hub.devices().list.iter().all(|d| d.input_open && d.output_open));
    let names: Vec<String> = hub.devices().list.iter().map(|d| d.name.to_string()).collect();
    assert_eq!(names, ["Pad", "Pad #2"]);
    fake.inject("Pad#1", &[0x90, 5, 1]);
    let mut all = Vec::new();
    wait(|| {
        all.extend(received(&hub));
        !all.is_empty()
    });
    assert_eq!(all[0].device.as_ref(), "Pad #2");
    hub.send(&Arc::from("Pad #2"), vec![0x90, 5, 0]);
    wait(|| !lock(&fake.0).sent.is_empty());
}

#[test]
fn a_stuck_output_never_holds_the_listing_nor_the_closing() {
    let fake = Fake::default();
    fake.plug(&["APC"], &["APC"]);
    let hub = hub(&fake);
    wait(|| hub.devices().get("APC").is_some_and(|d| d.output_open));
    let stuck = Arc::new(AtomicBool::new(true));
    lock(&fake.0).stuck = Some(Arc::clone(&stuck));
    hub.send(&Arc::from("APC"), vec![0x90, 1, 127]);
    wait(|| lock(&fake.0).waiting);
    // The driver holds the send: devices still come and go…
    fake.plug(&["APC", "Pad"], &["APC"]);
    wait(|| hub.devices().get("Pad").is_some_and(|d| d.input_open));
    // …and closing softlight does not wait for it.
    let start = Instant::now();
    drop(hub);
    assert!(start.elapsed() < Duration::from_millis(2_500), "{:?}", start.elapsed());
    stuck.store(false, Ordering::Relaxed);
}

#[test]
fn one_failed_send_does_not_close_the_device() {
    let fake = Fake::default();
    fake.plug(&["APC"], &["APC"]);
    let hub = hub(&fake);
    wait(|| hub.devices().get("APC").is_some_and(|d| d.output_open));
    let before = hub.devices().get("APC").unwrap().connection;
    // The driver refuses twice: tried again at once, sent.
    lock(&fake.0).fail_next = 2;
    hub.send(&Arc::from("APC"), vec![0x90, 1, 127]);
    wait(|| lock(&fake.0).sent.iter().any(|(_, b)| b == &[0x90, 1, 127]));
    // Refused more than its tries: that message is lost and counted, so
    // the app sends everything again, but the device stays open.
    lock(&fake.0).fail_next = SEND_TRIES;
    hub.send(&Arc::from("APC"), vec![0x90, 2, 127]);
    wait(|| hub.devices().get("APC").is_some_and(|d| d.missed > 0));
    hub.send(&Arc::from("APC"), vec![0x90, 3, 127]);
    wait(|| lock(&fake.0).sent.iter().any(|(_, b)| b == &[0x90, 3, 127]));
    let device = hub.devices().get("APC").unwrap().clone();
    assert_eq!((device.connection, device.output_open), (before, true));
    assert_eq!(lock(&fake.0).opened.iter().filter(|o| *o == "sortie APC").count(), 1, "never closed");
}

#[test]
fn a_device_missing_from_one_listing_is_opened_again_whole() {
    let fake = Fake::default();
    fake.plug(&["Clavier"], &[]);
    let hub = hub(&fake);
    wait(|| hub.devices().get("Clavier").is_some_and(|d| d.input_open));
    let before = hub.devices().get("Clavier").unwrap().connection;
    // Unplugged for one listing only, nothing ever sent to it: its input
    // was dead all the same.
    fake.plug(&[], &[]);
    wait(|| hub.devices().get("Clavier").is_none());
    fake.plug(&["Clavier"], &[]);
    wait(|| hub.devices().get("Clavier").is_some_and(|d| d.input_open && d.connection > before));
    assert_eq!(lock(&fake.0).opened.iter().filter(|o| *o == "entrée Clavier").count(), 2);
}

#[test]
fn ports_are_listed_often_enough_to_see_a_short_unplug_on_windows() {
    assert!(RESCAN <= Duration::from_secs(2));
    if cfg!(windows) {
        assert!(RESCAN <= Duration::from_millis(500), "listing is cheap there");
    }
}
