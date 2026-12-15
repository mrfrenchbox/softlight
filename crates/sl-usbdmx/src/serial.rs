//! Serial ports of USB boxes: FTDI virtual COM ports (ENTTEC, DMXking,
//! Eurolite MK2, Open DMX cables) and USB CDC ports (Eurolite PRO,
//! DMXking MAX, DMX4ALL). Finds the port of a box from its identity, every
//! time the box is opened (a box moved to another socket gets another COM
//! number), and opens it the way the box expects.
//!
//! Through `serialport` (pure Rust): COMn on Windows, /dev/cu.* on macOS
//! (the tty.* twins are skipped, as QLC+ does).
//!
//! Called on a box's own thread (sl-engine `usb_output.rs`, through the
//! `open` of `enttec.rs`, `open_dmx.rs` and `dmx4all.rs`) and on the listing
//! thread (`list.rs`: `port_of` and the hints), never from the window.
//! Listing the USB devices and the ports takes tens of milliseconds;
//! opening a port, as long as the system's driver needs.

use std::time::Duration;

use serialport::{SerialPort, SerialPortInfo, SerialPortType};

use crate::family::Family;
use crate::{BoxId, UsbError, raw_usb};

/// How long one write may take before the box is treated as gone. A DMX
/// frame is at most a few hundred bytes: far below this on a working box.
pub const WRITE_TIMEOUT: Duration = Duration::from_millis(250);

/// Line settings a family asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub baud: u32,
    /// Two stop bits (DMX framing on the wire); one otherwise.
    pub two_stop_bits: bool,
}

/// 250000 baud, 8 data bits, no parity, 2 stop bits: DMX on the wire.
/// Boxes with their own processor ignore it, but it is what QLC+ uses.
pub const DMX_LINE: Line = Line { baud: 250_000, two_stop_bits: true };

/// FTDI's maker number.
const FTDI: u16 = 0x0403;
/// DMX4ALL's own product number on FTDI chips (STAGE-PROFI MK2).
const DMX4ALL_FTDI: u16 = 0xC850;

/// Whether a port listed with serial number `listed` is box `id`'s. On
/// Windows the FTDI driver adds "A" (the chip's first port) to the serial
/// number of its COM port ("EN123456" becomes "EN123456A").
///
/// A box stored without serial number takes a port only if it is not one
/// of `taken`, the serial numbers of the devices plugged in with the same
/// numbers that have one: Windows lists the port of a device without
/// serial number under a piece of its place instead ("6" for
/// "USB\VID_…\6&A694CA9&0&0000", serialport `windows/enumerate.rs`), so
/// "no serial number" cannot be read from the port itself.
#[must_use]
pub fn serial_matches(listed: Option<&str>, id: &BoxId, taken: &[String]) -> bool {
    // The "A" is Windows' own: elsewhere "X" and "XA" are two boxes.
    let same = |listed: &str, serial: &str| listed == serial || (cfg!(windows) && listed.strip_suffix('A') == Some(serial));
    if id.serial.is_empty() {
        return listed.is_none_or(|s| s.is_empty() || !taken.iter().any(|t| same(s, t)));
    }
    listed.is_some_and(|s| same(s, &id.serial))
}

/// The name of box `id`'s port among `ports` ("COM5",
/// "/dev/cu.usbserial-EN123456"); `taken` as for [`serial_matches`]. A port
/// listed without serial number is also taken when its name ends with "-"
/// and the box's serial number: macOS names FTDI ports that way, should
/// the system keep the serial number only on the device's own entry.
#[must_use]
pub fn port_of<'a>(id: &BoxId, ports: &'a [SerialPortInfo], taken: &[String]) -> Option<&'a str> {
    // A port listed without serial number but named after another plugged-in
    // box's (macOS) is that box's: a box stored without one leaves it.
    let someone_elses = |name: &str, serial: Option<&str>| serial.is_none() && taken.iter().any(|t| named_after(name, t));
    let by_serial = with_numbers(id, ports).find(|(name, serial)| serial_matches(*serial, id, taken) && !someone_elses(name, *serial));
    let by_name = || with_numbers(id, ports).find(|(name, serial)| serial.is_none() && named_after(name, &id.serial));
    by_serial.or_else(by_name).map(|(name, _)| name)
}

/// The USB ports with box `id`'s numbers, as (name, serial number); on
/// macOS only the cu.* twin of each port.
fn with_numbers<'a>(id: &BoxId, ports: &'a [SerialPortInfo]) -> impl Iterator<Item = (&'a str, Option<&'a str>)> {
    let (vendor, product) = (id.vendor, id.product);
    ports.iter().filter(|p| !p.port_name.starts_with("/dev/tty.")).filter_map(move |p| match &p.port_type {
        SerialPortType::UsbPort(usb) if usb.vid == vendor && usb.pid == product => Some((p.port_name.as_str(), usb.serial_number.as_deref())),
        _ => None,
    })
}

/// Whether port `name` ends with "-" then the whole of `serial`.
fn named_after(name: &str, serial: &str) -> bool {
    !serial.is_empty() && name.strip_suffix(serial).is_some_and(|rest| rest.ends_with('-'))
}

/// The serial numbers of the devices in `devices` that have box `id`'s
/// numbers and a serial number of their own: the ports a box stored
/// without one must leave alone. Empty for a box with a serial number.
#[must_use]
pub fn taken_serials(devices: &[nusb::DeviceInfo], id: &BoxId) -> Vec<String> {
    if !id.serial.is_empty() {
        return Vec::new();
    }
    devices
        .iter()
        .filter(|d| d.vendor_id() == id.vendor && d.product_id() == id.product)
        .filter_map(nusb::DeviceInfo::serial_number)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// What the system shows of a serial box now.
#[derive(Debug)]
pub struct Found {
    /// The box's USB entry: its names, and its driver on Windows.
    pub usb: nusb::DeviceInfo,
    /// Its serial port, if the system made one.
    pub port: Option<String>,
}

impl Found {
    /// The port's name, or what the user must do for the box to get one.
    pub fn port(self, id: &BoxId) -> Result<String, UsbError> {
        self.port.ok_or_else(|| UsbError::NoAccess(no_port_hint(id)))
    }
}

/// Finds box `id`, driven as `family`, and its serial port. The USB
/// devices are listed first and once: an absent box costs no port listing,
/// and the same listing tells the box from other devices with its numbers
/// (`raw_usb::find_in`) and gives the serial numbers other boxes take.
pub fn find(id: &BoxId, family: Family) -> Result<Found, UsbError> {
    let devices = raw_usb::list()?;
    let usb = raw_usb::find_in(&devices, id, family)?;
    let ports = serialport::available_ports().map_err(|e| UsbError::Io(format!("liste des ports série impossible : {e}")))?;
    let port = port_of(id, &ports, &taken_serials(&devices, id)).map(str::to_owned);
    Ok(Found { usb, port })
}

/// For a box that is plugged in: `None` when it has its serial port,
/// otherwise why not and what to do.
#[must_use]
pub fn find_port_reason(id: &BoxId, has_port: bool) -> Option<String> {
    (!has_port).then(|| no_port_hint(id))
}

/// Whether box `id` gets no port on this computer whatever the user does:
/// on macOS, Apple's FTDI driver takes FTDI's own product numbers only, so
/// DMX4ALL's 0403:C850 (STAGE-PROFI MK2) gets no /dev/cu.* port.
#[must_use]
pub fn no_driver_here(id: &BoxId) -> bool {
    cfg!(target_os = "macos") && (id.vendor, id.product) == (FTDI, DMX4ALL_FTDI)
}

/// Why a box that is plugged in has no serial port, and what to do.
#[must_use]
pub fn no_port_hint(id: &BoxId) -> String {
    let hint = if no_driver_here(id) {
        "macOS n'a pas de pilote pour ce modèle (FTDI 0403:C850) : softlight ne peut pas encore le piloter sur Mac"
    } else if cfg!(target_os = "macos") {
        // FTDI's D2XX helper, installed with some DMX programs, keeps
        // Apple's driver (which makes the port) off FTDI chips.
        "macOS ne lui a pas créé de port série (/dev/cu.*) : débranche-le et rebranche-le, et ferme les autres logiciels DMX (un pilote FTDI « D2XX » installé par l'un d'eux empêche aussi le port)"
    } else if id.vendor == FTDI {
        // FTDI's driver makes the COM port only when the chip asks for it.
        "pas de port COM pour sa puce FTDI : dans le Gestionnaire de périphériques, ouvre « Contrôleurs de bus USB » → « USB Serial Converter » → Propriétés → Avancé, coche « Charger VCP » (Load VCP), puis débranche et rebranche le boîtier"
    } else {
        "branché, mais Windows ne lui a pas donné de port série : installe le pilote du fabricant"
    };
    hint.to_owned()
}

/// Opens `path` alone (no other program can then use it), raw 8-bit, no
/// flow control, RTS cleared and buffers emptied, as QLC+ does.
pub fn open(path: &str, line: Line) -> Result<Box<dyn SerialPort>, UsbError> {
    let stop_bits = if line.two_stop_bits { serialport::StopBits::Two } else { serialport::StopBits::One };
    let mut port = serialport::new(path, line.baud)
        .data_bits(serialport::DataBits::Eight)
        .parity(serialport::Parity::None)
        .stop_bits(stop_bits)
        .flow_control(serialport::FlowControl::None)
        .timeout(WRITE_TIMEOUT)
        .open()
        .map_err(|e| open_error(path, &e))?;
    port.write_request_to_send(false).map_err(|e| not_opened(path, &e))?;
    port.clear(serialport::ClearBuffer::All).map_err(|e| not_opened(path, &e))?;
    Ok(port)
}

fn open_error(path: &str, e: &serialport::Error) -> UsbError {
    match e.kind {
        // Windows reports "port in use" this way too.
        serialport::ErrorKind::NoDevice => UsbError::NoAccess(format!("{path} ne s'ouvre pas : débranché, ou déjà utilisé par un autre logiciel (ferme-le)")),
        _ => not_opened(path, e),
    }
}

/// Port `path` could not be opened or set up.
pub fn not_opened(path: &str, e: &serialport::Error) -> UsbError {
    UsbError::Io(format!("{path} ne s'ouvre pas : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(serial: &str) -> BoxId {
        BoxId { vendor: 0x0403, product: 0x6001, serial: serial.to_owned() }
    }

    #[test]
    fn the_windows_ftdi_port_letter_is_ignored() {
        assert!(serial_matches(Some("EN123456"), &id("EN123456"), &[]));
        assert_eq!(serial_matches(Some("EN123456A"), &id("EN123456"), &[]), cfg!(windows), "Windows FTDI COM port only");
        assert!(!serial_matches(Some("EN999999A"), &id("EN123456"), &[]));
        assert!(!serial_matches(None, &id("EN123456"), &[]));
        assert!(serial_matches(None, &id(""), &[]), "a box without serial: the first one");
    }

    #[test]
    fn a_box_stored_without_serial_never_takes_the_port_of_a_box_with_one() {
        let taken = ["EN123456".to_owned()];
        // Windows lists that box's port with an "A" added, so `taken` covers it too;
        // elsewhere "EN123456A" is a box of its own and a serial-less box may take it.
        assert_eq!(serial_matches(Some("EN123456A"), &id(""), &taken), !cfg!(windows));
        assert!(!serial_matches(Some("EN123456"), &id(""), &taken));
        assert!(serial_matches(Some("6"), &id(""), &taken), "Windows names a port without serial by a piece of its place");
        assert!(serial_matches(None, &id(""), &taken));
    }

    fn usb_port(name: &str, serial: Option<&str>) -> SerialPortInfo {
        let usb = serialport::UsbPortInfo { vid: 0x0403, pid: 0x6001, serial_number: serial.map(str::to_owned), manufacturer: None, product: None };
        SerialPortInfo { port_name: name.to_owned(), port_type: SerialPortType::UsbPort(usb) }
    }

    #[test]
    fn the_port_with_the_box_serial_number_is_chosen() {
        // Windows' FTDI driver lists the first port's serial number with an "A" added.
        let (other, ours) = if cfg!(windows) { ("EN999999A", "EN123456A") } else { ("EN999999", "EN123456") };
        let ports = [usb_port("COM3", Some(other)), usb_port("COM5", Some(ours))];
        assert_eq!(port_of(&id("EN123456"), &ports, &[]), Some("COM5"));
        assert_eq!(port_of(&id("EN000000"), &ports, &[]), None);
    }

    #[test]
    fn a_mac_ftdi_port_listed_without_serial_is_found_by_its_name() {
        let ports = [usb_port("/dev/tty.usbserial-EN123456", None), usb_port("/dev/cu.usbserial-EN999999", None), usb_port("/dev/cu.usbserial-EN123456", None)];
        assert_eq!(port_of(&id("EN123456"), &ports, &[]), Some("/dev/cu.usbserial-EN123456"), "the cu twin, never tty");
        assert_eq!(port_of(&id("123456"), &ports, &[]), None, "the whole serial number, not its end");
    }

    #[test]
    fn a_box_without_serial_leaves_a_mac_port_named_after_another_box() {
        let ports = [usb_port("/dev/cu.usbserial-EN123456", None)];
        assert_eq!(port_of(&id(""), &ports, &["EN123456".to_owned()]), None, "the ENTTEC's port, listed without its number");
        assert_eq!(port_of(&id(""), &ports, &[]), Some("/dev/cu.usbserial-EN123456"), "no other box: it may be this one");
    }
}
