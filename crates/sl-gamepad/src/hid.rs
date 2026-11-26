//! Sony pads (DualSense, DualShock 4) read directly as HID devices, over
//! USB or Bluetooth: the system's game controller layer does not always
//! show them (on Windows, Windows.Gaming.Input may list a DualSense without
//! its buttons' names). Each scan lists Sony's HID devices only; each pad
//! found gets its own reading thread (« softlight manette HID »), which
//! turns its reports into changes (`sony.rs`) and stops when the pad goes,
//! when a scan no longer lists it, or when asked.
//!
//! A pad hidden by a tool such as HidHide (used with DS4Windows or DSX)
//! is not listed: the virtual Xbox pad those tools show is read through
//! the system instead (`system.rs`).
//!
//! `HidPads::scan` runs on the « softlight manettes » thread about once a
//! second (`hub.rs`); the reading threads never take a lock.

use std::ffi::CString;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::SyncSender;

use hidapi::{HidApi, HidDevice};

use crate::hub::Outbox;
use crate::pad::{Change, Incoming, PadId, PadInfo, PadState, Source, changes};
use crate::sony::{self, Model};

/// The first id given to a HID pad (gilrs pads count from 0).
const HID_IDS: u64 = 1 << 32;
/// How long one read waits for a report, in milliseconds: how fast a
/// reading thread notices it is asked to stop.
const READ_WAIT_MS: i32 = 50;
/// The longest report read (a DualSense over Bluetooth sends 78 bytes).
const REPORT_ROOM: usize = 128;
/// The most Sony pads read at once.
const MAX_HID_PADS: usize = 8;
/// HID usage page and usages of a game controller.
const GENERIC_DESKTOP: u16 = 0x01;
const JOYSTICK: u16 = 0x04;
const GAMEPAD: u16 = 0x05;

/// One pad being read.
#[derive(Debug)]
struct Reader {
    path: CString,
    numbers: (u16, u16),
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
}

/// The Sony pads read as HID (see the module's header).
pub struct HidPads {
    /// The hidapi context, made at the first scan (`None` until then, or
    /// when the system refused it).
    api: Option<HidApi>,
    /// Why HID pads cannot be read, if they cannot.
    pub problem: Option<String>,
    readers: Vec<Reader>,
    next: u64,
}

impl HidPads {
    /// Nothing read yet.
    #[must_use]
    pub const fn new() -> Self {
        Self { api: None, problem: None, readers: Vec::new(), next: HID_IDS }
    }

    /// The USB numbers of the pads being read.
    #[must_use]
    pub fn serving(&self) -> Vec<(u16, u16)> {
        self.readers.iter().filter(|r| !r.done.load(Ordering::Relaxed)).map(|r| r.numbers).collect()
    }

    /// Lists Sony's pads: a new one gets a reading thread, one no longer
    /// listed is asked to stop.
    pub fn scan(&mut self, tx: &SyncSender<Incoming>, dropped: &Arc<AtomicU64>) {
        self.readers.retain(|r| !r.done.load(Ordering::Relaxed));
        let found = match self.list() {
            Ok(found) => found,
            Err(problem) => {
                self.problem = Some(problem);
                return;
            }
        };
        for reader in &self.readers {
            if !found.iter().any(|f| f.path == reader.path) {
                reader.stop.store(true, Ordering::Relaxed);
            }
        }
        for pad in found {
            if self.readers.len() >= MAX_HID_PADS || self.readers.iter().any(|r| r.path == pad.path) {
                continue;
            }
            // Busy (another program holds it) or gone meanwhile: next scan.
            let Some(device) = self.api.as_ref().and_then(|api| api.open_path(&pad.path).ok()) else { continue };
            let id = PadId(self.next);
            self.next += 1;
            match start(device, pad, id, Outbox::new(tx.clone(), Arc::clone(dropped))) {
                Ok(reader) => self.readers.push(reader),
                Err(problem) => self.problem = Some(problem),
            }
        }
    }

    /// Sony's game controllers among the HID devices (the context made at
    /// the first call).
    fn list(&mut self) -> Result<Vec<Found>, String> {
        if self.api.is_none() {
            self.api = Some(HidApi::new().map_err(|e| format!("accès HID impossible : {e}"))?);
        }
        let Some(api) = self.api.as_mut() else { return Ok(Vec::new()) };
        api.reset_devices().and_then(|()| api.add_devices(sony::SONY, 0)).map_err(|e| format!("liste des manettes Sony impossible : {e}"))?;
        Ok(api
            .device_list()
            .filter(|d| d.usage_page() == 0 || (d.usage_page() == GENERIC_DESKTOP && matches!(d.usage(), JOYSTICK | GAMEPAD)))
            .filter_map(|d| {
                let model = Model::of(d.vendor_id(), d.product_id())?;
                let name = d.product_string().filter(|s| !s.is_empty()).unwrap_or(model.name()).to_owned();
                Some(Found { path: d.path().to_owned(), model, numbers: (d.vendor_id(), d.product_id()), name })
            })
            .collect())
    }

    /// Asks every reading thread to stop.
    pub fn stop_all(&self) {
        for reader in &self.readers {
            reader.stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Default for HidPads {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for HidPads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HidPads").field("problem", &self.problem).field("readers", &self.readers).finish_non_exhaustive()
    }
}

/// A Sony pad listed.
struct Found {
    path: CString,
    model: Model,
    numbers: (u16, u16),
    name: String,
}

/// Starts the reading thread of a pad just opened.
fn start(device: HidDevice, pad: Found, id: PadId, outbox: Outbox) -> Result<Reader, String> {
    let (vendor, product) = pad.numbers;
    let info = PadInfo { name: pad.name, source: Source::Hid, vendor: Some(vendor), product: Some(product) };
    let (stop, done) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let reading = Reading { device, model: pad.model, id, stop: Arc::clone(&stop), done: Arc::clone(&done) };
    std::thread::Builder::new()
        .name("softlight manette HID".to_owned())
        .spawn(move || reading.run(info, outbox))
        .map_err(|e| format!("lecture d'une manette impossible : {e}"))?;
    Ok(Reader { path: pad.path, numbers: pad.numbers, stop, done })
}

/// What a reading thread owns.
struct Reading {
    device: HidDevice,
    model: Model,
    id: PadId,
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
}

impl Reading {
    /// Reads reports until the pad goes or the thread is asked to stop;
    /// says the pad came first and went last.
    fn run(self, info: PadInfo, mut outbox: Outbox) {
        outbox.send_surely(Incoming { pad: self.id, change: Change::Connected(info) }, &self.stop);
        let mut last = PadState::default();
        let mut report = [0_u8; REPORT_ROOM];
        while !self.stop.load(Ordering::Relaxed) {
            match self.device.read_timeout(&mut report, READ_WAIT_MS) {
                Ok(0) => {}
                Ok(length) => {
                    let Some(state) = report.get(..length).and_then(|r| sony::parse(self.model, r)) else { continue };
                    for change in changes(&last, &state) {
                        outbox.send(Incoming { pad: self.id, change });
                    }
                    last = state;
                }
                // Unplugged, out of range or switched off.
                Err(_) => break,
            }
            outbox.settle(|_| Some(last));
        }
        outbox.send_surely(Incoming { pad: self.id, change: Change::Disconnected }, &AtomicBool::new(false));
        self.done.store(true, Ordering::Relaxed);
    }
}
