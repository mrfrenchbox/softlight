//! HID boxes (Velleman K8062/VM116, Nodle U1, FX5, Digital Enlightenment):
//! the system's own HID driver reaches them, so nothing is installed. Each
//! write is one output report; the HID API wants the report id first (0
//! for boxes without report ids), so a report of n bytes is written as
//! n + 1 bytes, which behaves the same on Windows and macOS.
//!
//! One `hidapi` context serves every opening for the program's life: its
//! creation lists every HID device (on Windows it opens each one and reads
//! its names), so that is done once, and each opening then lists only the
//! devices with the box's numbers. On macOS, hidapi re-reads the devices
//! at each listing (`hid_enumerate` sets the manager's matching again,
//! hidapi `mac/hid.c`) and writes are direct calls, so the thread that
//! created the context may end without harm.
//!
//! Called on a box's own thread (sl-engine `usb_output.rs`, through
//! `velleman.rs` and `nodle.rs`), never from the window. Opening takes tens
//! of milliseconds (the first one, a full listing); a write waits for the
//! box, up to hidapi's own 1 s on Windows.

use std::sync::{Mutex, PoisonError};

use hidapi::{HidApi, HidDevice};

use crate::{BoxId, UsbError};

/// The hidapi context, made by the first opening and kept.
static API: Mutex<Option<HidApi>> = Mutex::new(None);

/// An open HID box.
pub struct Hid {
    device: HidDevice,
}

impl std::fmt::Debug for Hid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hid")
    }
}

impl Hid {
    /// Opens box `id` (when it has no serial number: the first box with its
    /// numbers that has none either).
    pub fn open(id: &BoxId) -> Result<Self, UsbError> {
        // A panic elsewhere while holding it leaves the context usable.
        let mut shared = API.lock().unwrap_or_else(PoisonError::into_inner);
        let api = match &mut *shared {
            Some(api) => api,
            empty => empty.insert(HidApi::new().map_err(listing_failed)?),
        };
        api.reset_devices().map_err(listing_failed)?;
        api.add_devices(id.vendor, id.product).map_err(listing_failed)?;
        let info = api.device_list().find(|d| d.vendor_id() == id.vendor && d.product_id() == id.product && id.same_serial(d.serial_number())).ok_or(UsbError::Absent)?;
        let device = info.open_device(api).map_err(|e| UsbError::NoAccess(format!("ne s'ouvre pas ({e}) : un autre logiciel l'utilise peut-être")))?;
        Ok(Self { device })
    }

    /// Writes one output report given with its report id first (`buf[0]`).
    /// A write that took fewer bytes than given is an error, so `Ok` means
    /// the box has the whole report (hidapi counts the report id: macOS
    /// gives back the length asked, Windows the report's full size).
    pub fn write(&self, buf: &[u8]) -> Result<(), UsbError> {
        let written = self.device.write(buf).map_err(|e| UsbError::Io(format!("ne répond plus : écriture HID refusée ({e})")))?;
        if written < buf.len() {
            return Err(UsbError::Io(format!("ne répond plus : écriture HID incomplète ({written} octets sur {})", buf.len())));
        }
        Ok(())
    }
}

fn listing_failed(e: hidapi::HidError) -> UsbError {
    UsbError::Io(format!("liste des appareils HID impossible : {e}"))
}
