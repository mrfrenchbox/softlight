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
use crate::backend::{Backend, InputPort, OutputPort, Port};
use crate::message::{self, Parser};
use crate::ports::{pair_outputs, unique_names};

/// Time between two listings of the ports. Listing is cheap on Windows:
/// often, so a device unplugged and plugged back in under a second (a
/// loose cable) is seen gone and opened again. A Mac makes a new MIDI
/// client for each listing (`midir_backend.rs`): every two seconds.
pub const RESCAN: Duration = if cfg!(windows) { Duration::from_millis(500) } else { Duration::from_secs(2) };
/// Times a message refused by the driver is tried, at once.
const SEND_TRIES: u32 = 3;
/// The pause between two tries.
const RETRY_PAUSE: Duration = Duration::from_millis(2);
/// Messages refused for good in a row before the device is taken as gone.
const GIVE_UP_AFTER: u32 = 5;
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
    /// Messages its output refused for good so far: when it grows, what
    /// it shows must be sent again too.
    pub missed: u64,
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
    /// Open outputs, by device name (the output thread sends on them,
    /// each behind its own lock).
    outputs: Mutex<HashMap<Arc<str>, Arc<Mutex<Sending>>>>,
    /// Messages refused for good so far, by device (`Device::missed`).
    missed: Mutex<HashMap<Arc<str>, u64>>,
    /// Why a device's output stopped, until it opens again.
    output_errors: Mutex<HashMap<Arc<str>, String>>,
    /// Devices whose output failed since the last listing.
    lost: Mutex<BTreeSet<Arc<str>>>,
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
            missed: Mutex::new(HashMap::new()),
            output_errors: Mutex::new(HashMap::new()),
            lost: Mutex::new(BTreeSet::new()),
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

/// The output thread: sends what is queued on the open outputs. The map
/// of outputs is only held to find the port: a driver that hangs in a
/// send holds that port alone, never the listing nor softlight's closing.
/// A message refused is tried again at once (`SEND_TRIES`); one refused
/// for good is counted (`Device::missed`: the app sends everything
/// again). After `GIVE_UP_AFTER` messages refused for good in a row, the
/// device is taken as unplugged (even for less time than between two
/// listings): the scanning thread opens it again, input too, when it is
/// back.
fn send_all(shared: &Shared, queue: &Receiver<Outgoing>) {
    loop {
        match queue.recv_timeout(STOP_CHECK) {
            Ok(Outgoing { device, bytes }) => {
                let port = lock(&shared.outputs).get(&device).cloned();
                if let Some(port) = port {
                    send_one(shared, &device, &port, &bytes);
                }
            }
            Err(RecvTimeoutError::Timeout) if shared.stop.load(Ordering::Relaxed) => return,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Sends `bytes` (one message at a time: a port takes no more) on
/// `device`'s port, and keeps count of what failed.
fn send_one(shared: &Shared, device: &Arc<str>, port: &Arc<Mutex<Sending>>, bytes: &[u8]) {
    let mut sending = lock(port);
    let failed = message::split(bytes).find_map(|message| tried(&mut *sending.port, message).err());
    let Some(error) = failed else {
        sending.failures = 0;
        return;
    };
    sending.failures += 1;
    *lock(&shared.missed).entry(Arc::clone(device)).or_default() += 1;
    if sending.failures < GIVE_UP_AFTER {
        return;
    }
    drop(sending);
    let mut outputs = lock(&shared.outputs);
    if outputs.get(device).is_some_and(|open| Arc::ptr_eq(open, port)) {
        outputs.remove(device);
    }
    drop(outputs);
    lock(&shared.output_errors).insert(Arc::clone(device), format!("envoi impossible : {error}"));
    lock(&shared.lost).insert(Arc::clone(device));
}

/// One message, tried `SEND_TRIES` times.
fn tried(port: &mut dyn OutputPort, message: &[u8]) -> Result<(), String> {
    let mut last = Ok(());
    for attempt in 0..SEND_TRIES {
        if attempt > 0 {
            std::thread::sleep(RETRY_PAUSE);
        }
        last = port.send(message);
        if last.is_ok() {
            break;
        }
    }
    last
}

/// An open output, and how many messages it refused for good in a row.
struct Sending {
    port: Box<dyn OutputPort>,
    failures: u32,
}

/// One device the scanning thread holds open.
#[derive(Default)]
struct Open {
    input: Option<Box<dyn InputPort>>,
    output: bool,
    /// The ports' ids when they were opened: another id under the same
    /// name is another device (one of two identical controllers was
    /// unplugged), or the same one plugged elsewhere.
    input_id: String,
    output_id: String,
    error: Option<String>,
    connection: u64,
}

/// A device as just listed: each port with its place in the listing.
struct Listed<'a> {
    /// Its name, unique.
    name: &'a str,
    input: (usize, &'a Port),
    /// With its unique name.
    output: Option<(usize, &'a Port, &'a str)>,
}

/// Which profile a port name asks for (its place in the profile list).
type Fits = Box<dyn Fn(&str) -> Option<usize> + Send>;

impl Listed<'_> {
    /// The device with nothing open.
    fn closed(&self) -> Device {
        Device {
            name: Arc::from(self.name),
            output: self.output.map(|(_, _, name)| Arc::from(name)),
            input_open: false,
            output_open: false,
            error: None,
            connection: 0,
            missed: 0,
        }
    }
}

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
        self.drop_the_lost();
        self.open.retain(|name, _| inputs.contains(name) && !off.contains(name));
        self.close_missing_outputs();
        let mut list = Vec::with_capacity(inputs.len());
        for (index, (name, port)) in inputs.iter().zip(&raw_inputs).enumerate() {
            let output = pairs.get(index).copied().flatten().and_then(|o| Some((o, raw_outputs.get(o)?, outputs.get(o)?.as_str())));
            let listed = Listed { name, input: (index, port), output };
            list.push(if off.contains(name) { listed.closed() } else { self.device(&listed) });
        }
        Devices { list, error: None, scanned: true }
    }

    /// Devices whose output failed are closed whole: they were unplugged
    /// between two listings, and their input is dead too.
    fn drop_the_lost(&mut self) {
        for device in std::mem::take(&mut *lock(&self.shared.lost)) {
            self.open.remove(&*device);
        }
    }

    /// Opens what is missing of a device switched on, and describes it.
    fn device(&mut self, listed: &Listed<'_>) -> Device {
        let device: Arc<str> = Arc::from(listed.name);
        let mut open = self.open.remove(listed.name).unwrap_or_default();
        if open.input.is_some() && open.input_id != listed.input.1.id {
            // The name is another port's now.
            open = Open::default();
            lock(&self.shared.outputs).remove(&device);
        }
        open.error = None;
        if open.input.is_none() {
            self.connect_input(&mut open, listed, &device);
        }
        let output_id = listed.output.map_or("", |(_, port, _)| port.id.as_str());
        if open.output && open.output_id != output_id {
            lock(&self.shared.outputs).remove(&device);
        }
        open.output = lock(&self.shared.outputs).contains_key(&device);
        if !open.output {
            self.connect_output(&mut open, listed, &device);
        }
        let error = open.error.clone().or_else(|| lock(&self.shared.output_errors).get(&device).cloned());
        let missed = lock(&self.shared.missed).get(&device).copied().unwrap_or(0);
        let described = Device { input_open: open.input.is_some(), output_open: open.output, error, connection: open.connection, missed, ..listed.closed() };
        self.open.insert(listed.name.to_owned(), open);
        described
    }

    fn connect_input(&mut self, open: &mut Open, listed: &Listed<'_>, device: &Arc<str>) {
        let (index, port) = listed.input;
        match self.open_input(index, &port.name, device) {
            Ok(opened) => {
                open.input = Some(opened);
                open.input_id.clone_from(&port.id);
                self.connections += 1;
                open.connection = self.connections;
            }
            Err(e) => open.error = Some(e),
        }
    }

    fn connect_output(&mut self, open: &mut Open, listed: &Listed<'_>, device: &Arc<str>) {
        let Some((index, port, _)) = listed.output else { return };
        match self.backend.open_output(index, &port.name) {
            Ok(opened) => {
                lock(&self.shared.outputs).insert(Arc::clone(device), Arc::new(Mutex::new(Sending { port: opened, failures: 0 })));
                lock(&self.shared.output_errors).remove(device);
                open.output = true;
                open.output_id.clone_from(&port.id);
                self.connections += 1;
                open.connection = self.connections;
            }
            Err(e) => open.error = open.error.take().or(Some(e)),
        }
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
mod tests;
