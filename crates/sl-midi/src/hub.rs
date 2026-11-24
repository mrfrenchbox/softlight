//! The MIDI devices of the computer, followed in the background:
//! - the « softlight MIDI » thread lists the ports every `RESCAN`,
//!   opens the inputs and outputs of the devices that are switched on,
//!   and drops the ones unplugged (or switched off); a device that comes
//!   back, on the same USB socket or another, is opened again, known by
//!   its name;
//! - each open input has its callback on the system's MIDI thread: bytes
//!   into messages (`message.rs`), then into inputs (`assemble.rs`),
//!   pushed into a bounded queue the app empties in its tick (`drain`);
//!   when the app does not keep up, the newest inputs are dropped and
//!   counted;
//! - the « softlight MIDI sortie » thread sends what the app asked for
//!   (`send`), from a bounded queue: a device that is slow or gone never
//!   makes the app wait; when the queue is full, the message is dropped
//!   and counted.
//!
//! The app's thread never waits for MIDI: it reads the list of devices
//! (`devices`, replaced whole by the scanning thread), empties the queue
//! and pushes into the other one. Neither thread takes the app's lock.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::assemble::{Assembler, Input};
use crate::backend::{Backend, InputPort, OutputPort};
use crate::message::Parser;
use crate::ports::{pair_outputs, unique_names};

/// Time between two listings of the ports.
pub const RESCAN: Duration = Duration::from_secs(2);
/// Inputs waiting for the app at most (about 4 s of a fast sweep on
/// several faders at once).
const IN_QUEUE: usize = 4096;
/// Messages waiting to be sent at most.
const OUT_QUEUE: usize = 2048;
/// How long closing waits for the threads before leaving them behind.
const CLOSE_WAIT: Duration = Duration::from_secs(1);
/// How often the output thread looks whether it must stop.
const STOP_CHECK: Duration = Duration::from_millis(200);

/// One input received, for the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming {
    /// The device that sent it.
    pub device: Arc<str>,
    /// What it sent.
    pub input: Input,
    /// When its callback received it.
    pub at: Instant,
}

/// One message to send.
#[derive(Debug)]
struct Outgoing {
    device: Arc<str>,
    bytes: Vec<u8>,
}

/// A device: an input port, and its output when one was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Its input's name, made unique (`ports.rs`): how assignments and
    /// the Interfaces view know it.
    pub name: Arc<str>,
    /// Its output's name, if one was found.
    pub output: Option<Arc<str>>,
    /// Its input is open.
    pub input_open: bool,
    /// Its output is open (feedback can be sent).
    pub output_open: bool,
    /// Why one of its ports could not be opened, or stopped (French).
    pub error: Option<String>,
    /// Changes each time one of its ports is opened: what softlight
    /// knows of the device's state must then be sent again.
    pub connection: u64,
}

/// What the scanning thread last found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Devices {
    /// The devices plugged in, in the system's order.
    pub list: Vec<Device>,
    /// Why the ports cannot be listed, if they cannot.
    pub error: Option<String>,
    /// The first listing is done.
    pub scanned: bool,
}

impl Devices {
    /// The device called `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Device> {
        self.list.iter().find(|d| *d.name == *name)
    }
}

/// What the threads share with the app.
struct Shared {
    /// Replaced whole by the scanning thread.
    devices: Mutex<Arc<Devices>>,
    /// Names of the devices switched off by the user.
    off: Mutex<BTreeSet<String>>,
    /// Open outputs, by device name (the output thread sends on them).
    outputs: Mutex<HashMap<Arc<str>, Box<dyn OutputPort>>>,
    /// Why a device's output stopped, until it opens again.
    output_errors: Mutex<HashMap<Arc<str>, String>>,
    stop: AtomicBool,
    dropped_in: AtomicU64,
    dropped_out: AtomicU64,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared").finish_non_exhaustive()
    }
}

/// A lock left behind by a thread that panicked is taken as it is: every
/// state behind these locks is valid at any point.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The MIDI devices, followed in the background (see the module's
/// header). Dropping it closes every port.
pub struct Hub {
    shared: Arc<Shared>,
    incoming: Receiver<Incoming>,
    outgoing: SyncSender<Outgoing>,
    wake: SyncSender<()>,
    threads: Vec<JoinHandle<()>>,
}

impl std::fmt::Debug for Hub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hub").field("devices", &self.devices()).finish_non_exhaustive()
    }
}

impl Hub {
    /// Follows the devices of `backend`. `fits` tells which profile a
    /// port name asks for, to pair inputs and outputs (`ports.rs`).
    ///
    /// # Errors
    /// When the system refuses a thread.
    pub fn start(backend: Box<dyn Backend>, fits: impl Fn(&str) -> Option<usize> + Send + 'static) -> Result<Self, String> {
        Self::with_rescan(backend, fits, RESCAN)
    }

    /// `start` with another time between listings (tests).
    fn with_rescan(backend: Box<dyn Backend>, fits: impl Fn(&str) -> Option<usize> + Send + 'static, rescan: Duration) -> Result<Self, String> {
        let shared = Arc::new(Shared {
            devices: Mutex::new(Arc::new(Devices::default())),
            off: Mutex::new(BTreeSet::new()),
            outputs: Mutex::new(HashMap::new()),
            output_errors: Mutex::new(HashMap::new()),
            stop: AtomicBool::new(false),
            dropped_in: AtomicU64::new(0),
            dropped_out: AtomicU64::new(0),
        });
        let (in_tx, incoming) = sync_channel(IN_QUEUE);
        let (outgoing, out_rx) = sync_channel(OUT_QUEUE);
        let (wake, wake_rx) = sync_channel(1);
        let scanner = Scanner { backend, fits: Box::new(fits), shared: Arc::clone(&shared), incoming: in_tx, open: BTreeMap::new(), connections: 0 };
        let scan = spawn("softlight MIDI", move || scanner.run(&wake_rx, rescan))?;
        let sender = Arc::clone(&shared);
        let send = spawn("softlight MIDI sortie", move || send_all(&sender, &out_rx))?;
        Ok(Self { shared, incoming, outgoing, wake, threads: vec![scan, send] })
    }

    /// The devices, as last listed.
    #[must_use]
    pub fn devices(&self) -> Arc<Devices> {
        Arc::clone(&lock(&self.shared.devices))
    }

    /// Hands every input received since the last call to `take`, in
    /// order, `limit` at most.
    pub fn drain(&self, limit: usize, mut take: impl FnMut(Incoming)) {
        for _ in 0..limit {
            match self.incoming.try_recv() {
                Ok(incoming) => take(incoming),
                Err(_) => return,
            }
        }
    }

    /// Queues `bytes` for `device`'s output. Returns whether it was
    /// queued: never waits, drops it when the queue is full.
    pub fn send(&self, device: &Arc<str>, bytes: Vec<u8>) -> bool {
        if bytes.is_empty() {
            return true;
        }
        let sent = self.outgoing.try_send(Outgoing { device: Arc::clone(device), bytes }).is_ok();
        if !sent {
            self.shared.dropped_out.fetch_add(1, Ordering::Relaxed);
        }
        sent
    }

    /// The devices switched off by the user: closed, so another program
    /// may use them. The scanning thread is woken when it changes.
    pub fn set_off(&self, off: &BTreeSet<String>) {
        let mut current = lock(&self.shared.off);
        if *current != *off {
            current.clone_from(off);
            let _ = self.wake.try_send(());
        }
    }

    /// Inputs and messages dropped so far because a queue was full.
    #[must_use]
    pub fn dropped(&self) -> (u64, u64) {
        (self.shared.dropped_in.load(Ordering::Relaxed), self.shared.dropped_out.load(Ordering::Relaxed))
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        let _ = self.wake.try_send(());
        let deadline = Instant::now() + CLOSE_WAIT;
        for thread in self.threads.drain(..) {
            // A thread stuck in a driver call is left behind rather than
            // making softlight's closing hang.
            while !thread.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
        // Outputs the scanner did not close (it was left behind).
        lock(&self.shared.outputs).clear();
    }
}

fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> Result<JoinHandle<()>, String> {
    std::thread::Builder::new().name(name.to_owned()).spawn(body).map_err(|e| format!("fil MIDI refusé par le système : {e}"))
}

/// The output thread: sends what is queued on the open outputs. An
/// output that fails is closed (the device was unplugged); the scanning
/// thread opens it again when it is back.
fn send_all(shared: &Shared, queue: &Receiver<Outgoing>) {
    loop {
        match queue.recv_timeout(STOP_CHECK) {
            Ok(Outgoing { device, bytes }) => {
                let mut outputs = lock(&shared.outputs);
                let failed = outputs.get_mut(&device).and_then(|port| port.send(&bytes).err());
                if let Some(e) = failed {
                    outputs.remove(&device);
                    lock(&shared.output_errors).insert(device, format!("envoi impossible : {e}"));
                }
            }
            Err(RecvTimeoutError::Timeout) if shared.stop.load(Ordering::Relaxed) => return,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// One device the scanning thread holds open.
struct Open {
    input: Option<Box<dyn InputPort>>,
    output: bool,
    error: Option<String>,
    connection: u64,
}

/// Which profile a port name asks for (its place in the profile list).
type Fits = Box<dyn Fn(&str) -> Option<usize> + Send>;

/// The scanning thread's state.
struct Scanner {
    backend: Box<dyn Backend>,
    fits: Fits,
    shared: Arc<Shared>,
    incoming: SyncSender<Incoming>,
    /// By device name.
    open: BTreeMap<String, Open>,
    /// Connections made so far (`Device::connection`).
    connections: u64,
}

impl Scanner {
    fn run(mut self, wake: &Receiver<()>, rescan: Duration) {
        while !self.shared.stop.load(Ordering::Relaxed) {
            let devices = self.scan();
            *lock(&self.shared.devices) = Arc::new(devices);
            match wake.recv_timeout(rescan) {
                Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Lists the ports, opens and closes what must be, and says what is
    /// plugged in.
    fn scan(&mut self) -> Devices {
        let listed = self.backend.inputs().and_then(|inputs| Ok((inputs, self.backend.outputs()?)));
        let (raw_inputs, raw_outputs) = match listed {
            Ok(listed) => listed,
            Err(error) => {
                // Nothing can be listed: what is open stays open.
                let mut devices = Devices::clone(&lock(&self.shared.devices));
                devices.error = Some(error);
                devices.scanned = true;
                return devices;
            }
        };
        let inputs = unique_names(&raw_inputs);
        let outputs = unique_names(&raw_outputs);
        let pairs = pair_outputs(&inputs, &outputs, &self.fits);
        let off = lock(&self.shared.off).clone();
        self.open.retain(|name, _| inputs.contains(name) && !off.contains(name));
        self.close_missing_outputs();
        let mut list = Vec::with_capacity(inputs.len());
        for (index, name) in inputs.iter().enumerate() {
            let output = pairs.get(index).copied().flatten();
            let device = if off.contains(name) {
                let output = output.and_then(|o| outputs.get(o)).map(|o| Arc::from(o.as_str()));
                Device { name: Arc::from(name.as_str()), output, input_open: false, output_open: false, error: None, connection: 0 }
            } else {
                let output = output.and_then(|o| Some((o, raw_outputs.get(o)?.as_str(), outputs.get(o)?.as_str())));
                let raw = raw_inputs.get(index).map_or(name.as_str(), String::as_str);
                self.device((index, raw, name), output)
            };
            list.push(device);
        }
        Devices { list, error: None, scanned: true }
    }

    /// Opens what is missing of a device switched on (`input`: its place,
    /// raw name and unique name; `output` the same), and describes it.
    fn device(&mut self, (index, raw, name): (usize, &str, &str), output: Option<(usize, &str, &str)>) -> Device {
        let device: Arc<str> = Arc::from(name);
        let mut open = self.open.remove(name).unwrap_or(Open { input: None, output: false, error: None, connection: 0 });
        open.error = None;
        if open.input.is_none() {
            match self.open_input(index, raw, &device) {
                Ok(port) => {
                    open.input = Some(port);
                    self.connections += 1;
                    open.connection = self.connections;
                }
                Err(e) => open.error = Some(e),
            }
        }
        open.output = lock(&self.shared.outputs).contains_key(&device);
        if let (Some((out_index, out_raw, _)), false) = (output, open.output) {
            match self.backend.open_output(out_index, out_raw) {
                Ok(port) => {
                    lock(&self.shared.outputs).insert(Arc::clone(&device), port);
                    lock(&self.shared.output_errors).remove(&device);
                    open.output = true;
                    self.connections += 1;
                    open.connection = self.connections;
                }
                Err(e) => open.error = open.error.take().or(Some(e)),
            }
        }
        let error = open.error.clone().or_else(|| lock(&self.shared.output_errors).get(&device).cloned());
        let described = Device {
            name: device,
            output: output.map(|(_, _, o)| Arc::from(o)),
            input_open: open.input.is_some(),
            output_open: open.output,
            error,
            connection: open.connection,
        };
        self.open.insert(name.to_owned(), open);
        described
    }

    /// Opens an input; its callback parses, assembles and queues.
    fn open_input(&mut self, index: usize, raw: &str, device: &Arc<str>) -> Result<Box<dyn InputPort>, String> {
        // No known profile has 14-bit controls: only an unknown device's
        // control changes may turn out to be pairs.
        let assembler = if (self.fits)(raw).is_some() { Assembler::without_pairs() } else { Assembler::new() };
        let mut reader = Reader { parser: Parser::new(), assembler, device: Arc::clone(device), incoming: self.incoming.clone(), shared: Arc::clone(&self.shared) };
        self.backend.open_input(index, raw, Box::new(move |at_us, bytes| reader.read(at_us, bytes)))
    }

    /// Outputs whose device is no longer open are closed.
    fn close_missing_outputs(&mut self) {
        let mut outputs = lock(&self.shared.outputs);
        outputs.retain(|device, _| self.open.contains_key(&**device));
    }
}

/// What an input's callback owns.
struct Reader {
    parser: Parser,
    assembler: Assembler,
    device: Arc<str>,
    incoming: SyncSender<Incoming>,
    shared: Arc<Shared>,
}

impl Reader {
    /// A buffer arrived (on the system's MIDI thread).
    fn read(&mut self, at_us: u64, bytes: &[u8]) {
        let at = Instant::now();
        let Self { parser, assembler, device, incoming, shared } = self;
        parser.feed(bytes, &mut |message| {
            if let Some(input) = assembler.take(message, at_us)
                && incoming.try_send(Incoming { device: Arc::clone(device), input, at }).is_err()
            {
                shared.dropped_in.fetch_add(1, Ordering::Relaxed);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Sink;
    use crate::control::{ControlKey, ControlKind, Raw};

    /// A computer whose ports and devices the test decides.
    #[derive(Default)]
    struct Desk {
        inputs: Vec<String>,
        outputs: Vec<String>,
        sinks: HashMap<String, Sink>,
        sent: Vec<(String, Vec<u8>)>,
        refuse: BTreeSet<String>,
        opened: Vec<String>,
        fail_sends: BTreeSet<String>,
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
            let mut desk = lock(&self.desk);
            if desk.fail_sends.contains(&self.name) {
                return Err("débranché".to_owned());
            }
            desk.sent.push((self.name.clone(), bytes.to_vec()));
            Ok(())
        }
    }

    impl Backend for Fake {
        fn inputs(&mut self) -> Result<Vec<String>, String> {
            Ok(lock(&self.0).inputs.clone())
        }
        fn outputs(&mut self) -> Result<Vec<String>, String> {
            Ok(lock(&self.0).outputs.clone())
        }
        fn open_input(&mut self, index: usize, name: &str, sink: Sink) -> Result<Box<dyn InputPort>, String> {
            let mut desk = lock(&self.0);
            if desk.refuse.contains(name) {
                return Err(format!("{name} pris par un autre logiciel"));
            }
            assert_eq!(desk.inputs.get(index).map(String::as_str), Some(name));
            desk.opened.push(format!("entrée {name}"));
            desk.sinks.insert(format!("{name}#{index}"), sink);
            Ok(Box::new(FakeInput))
        }
        fn open_output(&mut self, index: usize, name: &str) -> Result<Box<dyn OutputPort>, String> {
            let mut desk = lock(&self.0);
            assert_eq!(desk.outputs.get(index).map(String::as_str), Some(name));
            desk.opened.push(format!("sortie {name}"));
            Ok(Box::new(FakeOutput { desk: Arc::clone(&self.0), name: name.to_owned() }))
        }
    }

    impl Fake {
        fn plug(&self, inputs: &[&str], outputs: &[&str]) {
            let mut desk = lock(&self.0);
            desk.inputs = inputs.iter().map(|n| (*n).to_owned()).collect();
            desk.outputs = outputs.iter().map(|n| (*n).to_owned()).collect();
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
        hub.send(&Arc::from("APC"), vec![0xB0, 7, 1]);
        // The failed output is closed; the next listing opens it again.
        wait(|| hub.devices().get("APC").is_some_and(|d| d.connection > before));
        lock(&fake.0).fail_sends.clear();
        wait(|| hub.devices().get("APC").is_some_and(|d| d.output_open));
        hub.send(&Arc::from("APC"), vec![0xB0, 7, 2]);
        wait(|| lock(&fake.0).sent.iter().any(|(_, b)| b == &[0xB0, 7, 2]));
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
}
