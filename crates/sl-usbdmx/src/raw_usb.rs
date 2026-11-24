//! Raw USB access for boxes the system has no driver for (uDMX and its
//! copies, AVLdiy, DMXCreator, ShowJockey, and the Eurolite PRO when it
//! has no COM port), through `nusb` (pure Rust). On Windows such a box
//! must be given the WinUSB driver once, by the user, with the Zadig tool:
//! softlight says so instead of failing silently. On macOS no driver is
//! needed; a box that is not configured yet is configured.
//!
//! Also where every family looks for its box among the USB devices
//! plugged in (`list`, `find_in`): by its numbers, its serial number and
//! what `recognise` makes of its names.
//!
//! Called on a box's own thread (sl-engine `usb_output.rs`, through each
//! family's `open` and `send`), never from the window. Listing the devices
//! takes tens of milliseconds; a transfer waits the timeout its family
//! gives (100 to 500 ms), twice when the box stalled it once. That bound
//! holds while the system's USB stack answers: after a timeout nusb
//! cancels the transfer and waits for the system to confirm, and a wedged
//! hub or driver could keep the box's thread there (never the window).

use std::time::Duration;

use nusb::MaybeFuture;
use nusb::descriptors::TransferType;
use nusb::transfer::{Buffer, Bulk, ControlOut, ControlType, Direction, Interrupt, Out, Recipient, TransferError};

use crate::family::{Family, recognise};
use crate::{BoxId, UsbError, names};

/// What the user must do on Windows when the box has no WinUSB driver.
pub const ZADIG_HINT: &str = "installe une fois le pilote WinUSB avec l'outil Zadig (zadig.akeo.ie) : choisis le boîtier dans la liste, puis « WinUSB », puis débranche-le et rebranche-le";

/// Times a claim is tried on macOS, and the wait between two: a box just
/// configured by `open_found` shows its interfaces a moment after
/// `set_configuration` returns, and nusb looks for them when claiming
/// ("interface not found" until then, nusb `macos_iokit/device.rs`).
const CLAIM_TRIES: u8 = 5;
const CLAIM_WAIT: Duration = Duration::from_millis(50);

/// What the system refused, in the user's terms: on Windows the WinUSB
/// driver is missing (nusb's `Unsupported`), which only Zadig fixes.
fn driver_hint() -> String {
    if cfg!(windows) { ZADIG_HINT.to_owned() } else { "le système ne laisse pas softlight s'en servir : débranche-le et rebranche-le, et ferme les autres logiciels DMX".to_owned() }
}

/// The USB devices plugged in now (one system listing).
pub fn list() -> Result<Vec<nusb::DeviceInfo>, UsbError> {
    let devices = nusb::list_devices().wait().map_err(|e| UsbError::Io(format!("liste des appareils USB impossible : {e}")))?;
    Ok(devices.collect())
}

/// Box `id` among `devices`: the first device with its numbers and serial
/// number that `recognise` takes for `family`. A device sharing the box's
/// numbers but not its names (a USBasp programmer on obdev's 16C0:05DC) is
/// passed over, so the box itself is still found behind it; when the only
/// such device is a box of another family, the user is told which.
pub fn find_in(devices: &[nusb::DeviceInfo], id: &BoxId, family: Family) -> Result<nusb::DeviceInfo, UsbError> {
    let mut other = None;
    let candidates = devices.iter().filter(|d| d.vendor_id() == id.vendor && d.product_id() == id.product && id.same_serial(d.serial_number()));
    for device in candidates {
        match recognise(device.vendor_id(), device.product_id(), &names::maker(device), device.product_string().unwrap_or_default()) {
            Some(found) if found.drives(family) => return Ok(device.clone()),
            Some(found) => other = other.or(Some(found.family)),
            None => {}
        }
    }
    Err(other.map_or(UsbError::Absent, |found| UsbError::NoAccess(format!("branché, mais il se présente comme « {} » : choisis-le à nouveau dans le menu Destination", found.label()))))
}

/// Box `id`, driven as `family`, among the USB devices plugged in now.
pub fn find(id: &BoxId, family: Family) -> Result<nusb::DeviceInfo, UsbError> {
    find_in(&list()?, id, family)
}

/// Opens box `id` as `family`, configured, ready for its interface to be
/// claimed.
pub fn open(id: &BoxId, family: Family) -> Result<nusb::Device, UsbError> {
    open_found(&find(id, family)?)
}

/// Opens a box already found (`find_in`), configured, ready for its
/// interface to be claimed.
pub fn open_found(info: &nusb::DeviceInfo) -> Result<nusb::Device, UsbError> {
    #[cfg(windows)]
    if !info.driver().is_some_and(|d| d.eq_ignore_ascii_case("winusb") || d.eq_ignore_ascii_case("usbccgp")) {
        return Err(UsbError::NoAccess(ZADIG_HINT.to_owned()));
    }
    let device = info.open().wait().map_err(|e| usb_error(&e))?;
    #[cfg(target_os = "macos")]
    if device.active_configuration().is_err() {
        // macOS leaves vendor-class devices unconfigured.
        device.set_configuration(1).wait().map_err(|e| usb_error(&e))?;
    }
    Ok(device)
}

/// Claims interface `number` for softlight alone. On macOS a box just
/// configured may not show its interfaces yet: tried a few times, and
/// said as such rather than as an unplugged box.
pub fn claim(device: &nusb::Device, number: u8) -> Result<nusb::Interface, UsbError> {
    let mut tries = if cfg!(target_os = "macos") { CLAIM_TRIES } else { 1 };
    loop {
        tries -= 1;
        match device.claim_interface(number).wait() {
            Ok(interface) => return Ok(interface),
            Err(e) if cfg!(target_os = "macos") && matches!(e.kind(), nusb::ErrorKind::NotFound) => {
                if tries == 0 {
                    return Err(UsbError::Io("configuration USB en cours : nouvel essai dans un instant".to_owned()));
                }
                std::thread::sleep(CLAIM_WAIT);
            }
            Err(e) => return Err(usb_error(&e)),
        }
    }
}

/// The first bulk OUT endpoint of the device: its interface, address and
/// packet size (read from the device, as OLA does for ShowJockey and
/// Eurolite boxes, whose numbers are not documented).
#[must_use]
pub fn bulk_out(device: &nusb::Device) -> Option<(u8, u8, usize)> {
    let config = device.active_configuration().ok()?;
    config.interface_alt_settings().find_map(|interface| {
        interface
            .endpoints()
            .find(|e| e.transfer_type() == TransferType::Bulk && e.direction() == Direction::Out)
            .map(|e| (interface.interface_number(), e.address(), e.max_packet_size()))
    })
}

fn usb_error(e: &nusb::Error) -> UsbError {
    match e.kind() {
        nusb::ErrorKind::Disconnected | nusb::ErrorKind::NotFound => UsbError::Absent,
        nusb::ErrorKind::Busy => UsbError::NoAccess("utilisé par un autre logiciel (ferme-le) ou par un pilote du système".to_owned()),
        nusb::ErrorKind::Unsupported => UsbError::NoAccess(driver_hint()),
        nusb::ErrorKind::PermissionDenied => UsbError::NoAccess("le système ne donne pas l'accès USB à softlight".to_owned()),
        _ => UsbError::Io(format!("ne s'ouvre pas : {e}")),
    }
}

/// Where one transfer goes, so the stall rule below is written once (and
/// tested without a box).
trait Pipe {
    /// One transfer of `data`.
    fn transfer(&mut self, data: &[u8], timeout: Duration) -> Result<(), TransferError>;
    /// Clears a stall, so the pipe takes transfers again.
    fn clear_halt(&mut self) -> Result<(), UsbError>;
}

/// One transfer of `data`. A stall (the box refused that packet) is a lost
/// update, not a box gone: OLA ignores it on the uDMX ("Sometimes we get
/// PIPE errors here, those are non-fatal", `AnymauDMX.cpp`) and on the
/// DMXCreator (`DMXCreator512Basic.cpp`). It is cleared and the same
/// transfer sent once more; `Ok` only when the data reached the box, since
/// the engine counts a frame as sent (and a light-cut look as delivered)
/// on `Ok`. Anything else, or a second stall, is the box's error.
fn send_with_retry(pipe: &mut impl Pipe, data: &[u8], timeout: Duration) -> Result<(), UsbError> {
    match pipe.transfer(data, timeout) {
        Err(TransferError::Stall) => {
            pipe.clear_halt()?;
            pipe.transfer(data, timeout).map_err(|e| transfer_error(&e))
        }
        other => other.map_err(|e| transfer_error(&e)),
    }
}

/// A vendor request on the default control endpoint.
struct Control<'a> {
    interface: &'a nusb::Interface,
    request: u8,
    value: u16,
    index: u16,
}

impl Pipe for Control<'_> {
    fn transfer(&mut self, data: &[u8], timeout: Duration) -> Result<(), TransferError> {
        let setup = ControlOut { control_type: ControlType::Vendor, recipient: Recipient::Device, request: self.request, value: self.value, index: self.index, data };
        self.interface.control_out(setup, timeout).wait()
    }

    fn clear_halt(&mut self) -> Result<(), UsbError> {
        // A control endpoint's stall ends with the next request (nusb
        // `TransferError::Stall`): nothing to clear.
        Ok(())
    }
}

/// A vendor request to the device (bmRequestType 0x40: vendor, device,
/// host to device) carrying `data`. The device recipient matters: with
/// the interface recipient WinUSB would overwrite the low byte of `index`.
/// nusb copies `data` for each request (its control API owns its data),
/// the one allocation per update the drivers cannot avoid.
pub fn vendor_out(interface: &nusb::Interface, request: u8, value: u16, index: u16, data: &[u8], timeout: Duration) -> Result<(), UsbError> {
    send_with_retry(&mut Control { interface, request, value, index }, data, timeout)
}

#[derive(Debug)]
enum Endpoint {
    Bulk(nusb::Endpoint<Bulk, Out>),
    Interrupt(nusb::Endpoint<Interrupt, Out>),
}

/// A bulk or interrupt OUT endpoint with its transfer buffer, made once at
/// open: nusb hands the buffer back with each completion and it is reused,
/// so sending allocates nothing (the WinUSB and IOKit backends reuse their
/// own transfer too).
#[derive(Debug)]
pub struct OutPipe {
    endpoint: Endpoint,
    buffer: Buffer,
}

impl OutPipe {
    /// Opens endpoint `address` of `interface` with the transfer type the
    /// device declares for it (bulk unless interrupt), for messages of at
    /// most `largest` bytes. Used where the sources only show the endpoint
    /// numbers (DMXCreator): a bulk endpoint opened as interrupt, or the
    /// reverse, would be refused.
    pub fn open(device: &nusb::Device, interface: &nusb::Interface, address: u8, largest: usize) -> Result<Self, UsbError> {
        let endpoint = match declared_type(device, address) {
            Some(TransferType::Interrupt) => interface.endpoint::<Interrupt, Out>(address).map(Endpoint::Interrupt),
            _ => interface.endpoint::<Bulk, Out>(address).map(Endpoint::Bulk),
        };
        let endpoint = endpoint.map_err(|e| UsbError::Io(format!("ne s'ouvre pas : sortie USB {address:#04x} refusée ({e})")))?;
        Ok(Self { endpoint, buffer: Buffer::new(largest) })
    }

    /// Opens bulk endpoint `address` of `interface`, read from the device
    /// (`bulk_out`), for messages of at most `largest` bytes.
    pub fn bulk(interface: &nusb::Interface, address: u8, largest: usize) -> Result<Self, UsbError> {
        let endpoint = interface.endpoint::<Bulk, Out>(address).map_err(|e| UsbError::Io(format!("ne s'ouvre pas : sortie USB {address:#04x} refusée ({e})")))?;
        Ok(Self { endpoint: Endpoint::Bulk(endpoint), buffer: Buffer::new(largest) })
    }

    /// One OUT transfer of `data` (a stall is cleared and sent again once).
    pub fn send(&mut self, data: &[u8], timeout: Duration) -> Result<(), UsbError> {
        send_with_retry(self, data, timeout)
    }
}

impl Pipe for OutPipe {
    fn transfer(&mut self, data: &[u8], timeout: Duration) -> Result<(), TransferError> {
        // Taken out for the transfer, put back from its completion; an
        // empty buffer allocates nothing.
        let mut buffer = std::mem::replace(&mut self.buffer, Buffer::new(0));
        if buffer.capacity() < data.len() {
            // Never with the sizes given at open; a longer message gets a
            // larger buffer rather than a panic in `extend_from_slice`.
            buffer = Buffer::new(data.len());
        }
        buffer.clear();
        buffer.extend_from_slice(data);
        let completion = match &mut self.endpoint {
            Endpoint::Bulk(endpoint) => endpoint.transfer_blocking(buffer, timeout),
            Endpoint::Interrupt(endpoint) => endpoint.transfer_blocking(buffer, timeout),
        };
        self.buffer = completion.buffer;
        // A short transfer did not deliver the whole message: an error, so
        // `Ok` always means the box has all of it.
        let short = if completion.actual_len < data.len() { Err(TransferError::Fault) } else { Ok(()) };
        completion.status.and(short)
    }

    fn clear_halt(&mut self) -> Result<(), UsbError> {
        let cleared = match &mut self.endpoint {
            Endpoint::Bulk(endpoint) => endpoint.clear_halt().wait(),
            Endpoint::Interrupt(endpoint) => endpoint.clear_halt().wait(),
        };
        cleared.map_err(|e| match e.kind() {
            nusb::ErrorKind::Disconnected => UsbError::Absent,
            _ => UsbError::Io(format!("ne répond plus : sortie USB bloquée ({e})")),
        })
    }
}

/// The transfer type the device declares for endpoint `address`.
fn declared_type(device: &nusb::Device, address: u8) -> Option<TransferType> {
    let config = device.active_configuration().ok()?;
    for interface in config.interface_alt_settings() {
        if let Some(endpoint) = interface.endpoints().find(|e| e.address() == address) {
            return Some(endpoint.transfer_type());
        }
    }
    None
}

fn transfer_error(e: &TransferError) -> UsbError {
    match e {
        TransferError::Disconnected => UsbError::Absent,
        TransferError::Cancelled => UsbError::Io("ne répond plus à temps".to_owned()),
        other => UsbError::Io(format!("ne répond plus : {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pipe answering each transfer from a list (then `Ok`), counting
    /// what it was asked.
    #[derive(Debug, Default)]
    struct Scripted {
        answers: Vec<Result<(), TransferError>>,
        sent: usize,
        cleared: usize,
    }

    impl Pipe for Scripted {
        fn transfer(&mut self, _data: &[u8], _timeout: Duration) -> Result<(), TransferError> {
            self.sent += 1;
            if self.answers.is_empty() { Ok(()) } else { self.answers.remove(0) }
        }

        fn clear_halt(&mut self) -> Result<(), UsbError> {
            self.cleared += 1;
            Ok(())
        }
    }

    fn scripted(answers: Vec<Result<(), TransferError>>) -> Scripted {
        Scripted { answers, ..Scripted::default() }
    }

    #[test]
    fn a_stalled_transfer_is_cleared_and_sent_again_once() {
        let mut pipe = scripted(vec![Err(TransferError::Stall)]);
        assert_eq!(send_with_retry(&mut pipe, &[1, 2, 3], Duration::ZERO), Ok(()), "delivered the second time");
        assert_eq!((pipe.sent, pipe.cleared), (2, 1));
    }

    #[test]
    fn a_transfer_stalled_twice_fails_so_the_box_is_opened_again() {
        let mut pipe = scripted(vec![Err(TransferError::Stall), Err(TransferError::Stall)]);
        assert!(send_with_retry(&mut pipe, &[1], Duration::ZERO).is_err(), "never Ok without the data delivered");
        assert_eq!((pipe.sent, pipe.cleared), (2, 1));
    }

    #[test]
    fn other_transfer_errors_are_not_tried_again() {
        let mut late = scripted(vec![Err(TransferError::Cancelled)]);
        assert!(matches!(send_with_retry(&mut late, &[1], Duration::ZERO), Err(UsbError::Io(_))));
        assert_eq!((late.sent, late.cleared), (1, 0));
        let mut unplugged = scripted(vec![Err(TransferError::Disconnected)]);
        assert_eq!(send_with_retry(&mut unplugged, &[1], Duration::ZERO), Err(UsbError::Absent));
    }
}
