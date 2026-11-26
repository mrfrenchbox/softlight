//! A read-only description of a USB device, for `sl-test usb-sonde`: what
//! it says about itself (device, configuration, interface and endpoint
//! descriptors, its strings), which driver the system gives it, whether
//! softlight could open it, and, when asked, whether its chip is a Cypress
//! EZ-USB. Meant for a box whose protocol is not known yet (the Sunlite
//! SIUDI-DMX OUT), recognised or not.
//!
//! Nothing is written to the device and no DMX is sent: descriptors are
//! read with the standard GET_DESCRIPTOR request (through the hub on
//! Windows, which needs no driver), an interface is claimed and let go to
//! see whether softlight could, and the EZ-USB question is one vendor read
//! (request 0xA0, device to host, one byte) at two addresses. The device
//! is never configured (on macOS a device left unconfigured stays so).
//!
//! Called by `sl-test usb-sonde` on its main thread, once per run, never
//! by softlight:
//! a probe takes well under a second while the device answers (each
//! request waits at most `TIMEOUT`).

use std::collections::BTreeSet;
use std::num::NonZeroU8;
use std::time::Duration;

use nusb::MaybeFuture;
use nusb::descriptors::{ConfigurationDescriptor, DeviceDescriptor, TransferType, language_id};
use nusb::transfer::{ControlIn, ControlType, Recipient, TransferError};

use crate::{BoxId, UsbError, raw_usb};

/// Longest wait for one request.
const TIMEOUT: Duration = Duration::from_millis(500);
/// Cypress EZ-USB "firmware load" request, answered by the chip itself.
const EZUSB_REQUEST: u8 = 0xA0;
/// CPUCS of the EZ-USB AN21xx and FX (CY7C646xx).
const CPUCS_AN21: u16 = 0x7F92;
/// CPUCS of the EZ-USB FX2 and FX2LP.
const CPUCS_FX2: u16 = 0xE600;
/// CPUCS bit 0: the 8051 is held in reset (no firmware running).
const CPU_RESET_BIT: u8 = 0x01;
/// Configuration attributes: powered by itself, may wake the computer.
const SELF_POWERED: u8 = 0x40;
const REMOTE_WAKEUP: u8 = 0x20;
/// The direction bit of an endpoint address (set: IN).
const IN_BIT: u8 = 0x80;

/// Which devices to describe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    /// A box from the listing (`list.rs`): its numbers and serial number.
    Box(BoxId),
    /// Every device with these numbers, recognised or not.
    Numbers { vendor: u16, product: u16 },
}

impl Wanted {
    fn matches(&self, device: &nusb::DeviceInfo) -> bool {
        match self {
            Self::Box(id) => device.vendor_id() == id.vendor && device.product_id() == id.product && id.same_serial(device.serial_number()),
            Self::Numbers { vendor, product } => device.vendor_id() == *vendor && device.product_id() == *product,
        }
    }
}

/// The report, line by line, in French; indented by two spaces per level.
#[derive(Debug, Default)]
struct Report {
    lines: Vec<String>,
}

impl Report {
    fn title(&mut self, text: impl Into<String>) {
        self.lines.push(text.into());
    }

    fn item(&mut self, text: impl AsRef<str>) {
        self.lines.push(format!("  {}", text.as_ref()));
    }

    fn detail(&mut self, text: impl AsRef<str>) {
        self.lines.push(format!("    {}", text.as_ref()));
    }
}

/// Describes every device plugged in that `wanted` designates (usually
/// one), and asks the EZ-USB question when `ezusb` is set. `Absent` when
/// none is plugged in.
pub fn probe(wanted: &Wanted, ezusb: bool) -> Result<Vec<String>, UsbError> {
    let devices = raw_usb::list()?;
    let found: Vec<&nusb::DeviceInfo> = devices.iter().filter(|d| wanted.matches(d)).collect();
    if found.is_empty() {
        return Err(UsbError::Absent);
    }
    let mut report = Report::default();
    for (n, info) in found.iter().enumerate() {
        if found.len() > 1 {
            report.title(format!("=== Appareil {} sur {} avec ces numéros ===", n + 1, found.len()));
        }
        describe(&mut report, info, ezusb);
    }
    report.title("Aucun octet DMX envoyé, rien écrit dans l'appareil.");
    Ok(report.lines)
}

/// One device: what the system lists, then what the device says.
fn describe(report: &mut Report, info: &nusb::DeviceInfo, ezusb: bool) {
    describe_listed(report, info);
    let device = match info.open().wait() {
        Ok(device) => device,
        Err(e) => {
            report.title(format!("Descripteurs illisibles : {e}"));
            return;
        }
    };
    let descriptor = device.device_descriptor();
    describe_device(report, &descriptor);
    let mut strings = BTreeSet::new();
    strings.extend([descriptor.manufacturer_string_index(), descriptor.product_string_index(), descriptor.serial_number_string_index()].into_iter().flatten());
    let active = device.active_configuration().ok().map(|c| c.configuration_value());
    for config in device.configurations() {
        strings.extend(describe_configuration(report, &config, active));
    }
    describe_strings(report, &device, &strings);
    report.title("Ouverture par softlight");
    let Some(interface) = try_claim(report, &device) else {
        if ezusb {
            report.item("Question EZ-USB pas posée : il faut d'abord pouvoir l'ouvrir.");
        }
        return;
    };
    if ezusb {
        ask_ezusb(report, &interface);
    }
}

/// What the system lists without asking the device.
fn describe_listed(report: &mut Report, info: &nusb::DeviceInfo) {
    let name = info.product_string().unwrap_or("(sans nom)");
    report.title(format!("Appareil USB {:04X}:{:04X} « {name} »", info.vendor_id(), info.product_id()));
    report.item(format!("fabricant listé par le système : {}", info.manufacturer_string().unwrap_or("aucun (Windows ne le liste pas)")));
    report.item(format!("numéro de série : {}", info.serial_number().filter(|s| !s.is_empty()).unwrap_or("aucun (retrouvé par ses numéros)")));
    report.item(format!("position : bus {}, prise {}", info.bus_id(), port_chain(info.port_chain())));
    report.item(format!("vitesse : {}", speed_name(info.speed())));
    #[cfg(windows)]
    report.item(format!("pilote Windows : {}", info.driver().filter(|d| !d.is_empty()).unwrap_or("aucun")));
}

/// The device descriptor.
fn describe_device(report: &mut Report, d: &DeviceDescriptor) {
    report.title("Descripteur d'appareil");
    report.item(format!("USB {}, classe {}, sous-classe 0x{:02X}, protocole 0x{:02X}", bcd_version(d.usb_version()), class_name(d.class()), d.subclass(), d.protocol()));
    report.item(format!("numéros {:04X}:{:04X}, version de l'appareil 0x{:04X} (bcdDevice)", d.vendor_id(), d.product_id(), d.device_version()));
    report.item(format!("paquets de contrôle de {} octets, {} configuration(s)", d.max_packet_size_0(), d.num_configurations()));
    let index = |i: Option<NonZeroU8>| i.map_or_else(|| "aucune".to_owned(), |i| format!("n° {i}"));
    report.item(format!(
        "chaînes : fabricant {}, produit {}, numéro de série {}",
        index(d.manufacturer_string_index()),
        index(d.product_string_index()),
        index(d.serial_number_string_index())
    ));
}

/// One configuration with its interfaces and endpoints; gives back the
/// string indices it names.
fn describe_configuration(report: &mut Report, config: &ConfigurationDescriptor<'_>, active: Option<u8>) -> Vec<NonZeroU8> {
    let value = config.configuration_value();
    let state = if active == Some(value) { "active" } else { "pas active" };
    report.title(format!("Configuration {value} ({state})"));
    let attributes = config.attributes();
    let power = if attributes & SELF_POWERED == 0 { "alimenté par l'USB" } else { "alimenté par lui-même" };
    let wakeup = if attributes & REMOTE_WAKEUP == 0 { "" } else { ", réveil à distance" };
    report.item(format!("{} interface(s), {power}{wakeup}, {} mA au plus", config.num_interfaces(), u16::from(config.max_power()) * 2));
    let mut strings: Vec<NonZeroU8> = config.string_index().into_iter().collect();
    for setting in config.interface_alt_settings() {
        report.item(format!(
            "interface {}, réglage {} : classe {}, sous-classe 0x{:02X}, protocole 0x{:02X}, {} point(s) d'accès",
            setting.interface_number(),
            setting.alternate_setting(),
            class_name(setting.class()),
            setting.subclass(),
            setting.protocol(),
            setting.num_endpoints()
        ));
        strings.extend(setting.string_index());
        for endpoint in setting.endpoints() {
            report.detail(endpoint_line(endpoint.address(), endpoint.transfer_type(), endpoint.max_packet_size(), endpoint.interval()));
        }
    }
    strings
}

/// Every string the descriptors name, in the device's first language.
fn describe_strings(report: &mut Report, device: &nusb::Device, indices: &BTreeSet<NonZeroU8>) {
    report.title("Chaînes");
    let languages: Vec<u16> = match device.get_string_descriptor_supported_languages(TIMEOUT).wait() {
        Ok(languages) => languages.collect(),
        Err(e) => {
            report.item(format!("langues illisibles : {e}"));
            Vec::new()
        }
    };
    let listed: Vec<String> = languages.iter().map(|l| format!("0x{l:04X}")).collect();
    report.item(format!("langues : {}", if listed.is_empty() { "aucune".to_owned() } else { listed.join(", ") }));
    let language = languages.first().copied().unwrap_or(language_id::US_ENGLISH);
    for &index in indices {
        match device.get_string_descriptor(index, language, TIMEOUT).wait() {
            Ok(text) => report.item(format!("n° {index} : « {text} »")),
            Err(e) => report.item(format!("n° {index} : illisible ({e})")),
        }
    }
}

/// Claims the first interface of the active configuration, as softlight
/// does before sending; says why not when it cannot (on Windows, the
/// Zadig hint when the WinUSB driver is missing).
fn try_claim(report: &mut Report, device: &nusb::Device) -> Option<nusb::Interface> {
    let Ok(config) = device.active_configuration() else {
        report.item("aucune configuration active (macOS laisse ainsi les boîtiers propres au fabricant) : softlight le configurerait en l'ouvrant pour envoyer, la sonde ne le fait pas");
        return None;
    };
    let number = config.interfaces().next().map_or(0, |i| i.interface_number());
    match raw_usb::claim(device, number) {
        Ok(interface) => {
            report.item(format!("interface {number} ouverte : softlight peut s'en servir (aucune donnée envoyée)"));
            Some(interface)
        }
        Err(e) => {
            report.item(format!("interface {number} pas ouverte : {e}"));
            None
        }
    }
}

/// Asks the chip for its CPUCS register at the two places EZ-USB chips
/// keep it, and says what the answers suggest.
fn ask_ezusb(report: &mut Report, interface: &nusb::Interface) {
    report.title("Question EZ-USB (requête 0xA0, lecture d'un octet)");
    let read = |address: u16| {
        let request = ControlIn { control_type: ControlType::Vendor, recipient: Recipient::Device, request: EZUSB_REQUEST, value: address, index: 0, length: 1 };
        interface.control_in(request, TIMEOUT).wait()
    };
    let an21 = read(CPUCS_AN21);
    report.item(ezusb_answer_line("EZ-USB AN21xx et FX", CPUCS_AN21, &an21));
    let fx2 = read(CPUCS_FX2);
    report.item(ezusb_answer_line("EZ-USB FX2", CPUCS_FX2, &fx2));
    report.item(ezusb_verdict(&an21, &fx2));
}

/// "1.00" for 0x0100: a version written in binary-coded decimal.
#[must_use]
pub fn bcd_version(value: u16) -> String {
    format!("{:x}.{:02x}", value >> 8, value & 0xFF)
}

/// "3.2" for the chain of hub ports leading to the device.
fn port_chain(ports: &[u8]) -> String {
    if ports.is_empty() {
        return "inconnue".to_owned();
    }
    ports.iter().map(u8::to_string).collect::<Vec<_>>().join(".")
}

fn speed_name(speed: Option<nusb::Speed>) -> &'static str {
    match speed {
        Some(nusb::Speed::Low) => "basse (1,5 Mbit/s)",
        Some(nusb::Speed::Full) => "pleine (12 Mbit/s)",
        Some(nusb::Speed::High) => "haute (480 Mbit/s)",
        Some(_) => "super (5 Gbit/s ou plus)",
        None => "inconnue",
    }
}

/// A USB class number with its name.
#[must_use]
pub fn class_name(class: u8) -> String {
    let name = match class {
        0x00 => "donnée par chaque interface",
        0x02 => "communication (port série)",
        0x03 => "HID",
        0x08 => "stockage",
        0x09 => "hub",
        0x0A => "données (port série)",
        0xEF => "divers",
        0xFF => "propre au fabricant",
        _ => "autre",
    };
    format!("0x{class:02X} ({name})")
}

/// One endpoint: "0x01 OUT (vers le boîtier), bulk, paquets de 32 octets,
/// intervalle 0".
#[must_use]
pub fn endpoint_line(address: u8, transfer: TransferType, max_packet: usize, interval: u8) -> String {
    let direction = if address & IN_BIT == 0 { "OUT (vers le boîtier)" } else { "IN (vers l'ordinateur)" };
    let kind = match transfer {
        TransferType::Control => "contrôle",
        TransferType::Isochronous => "isochrone",
        TransferType::Bulk => "bulk",
        TransferType::Interrupt => "interruption",
    };
    format!("point d'accès 0x{address:02X} {direction}, {kind}, paquets de {max_packet} octets, intervalle {interval}")
}

/// What one CPUCS read gave.
#[must_use]
pub fn ezusb_answer_line(chip: &str, address: u16, answer: &Result<Vec<u8>, TransferError>) -> String {
    match answer {
        Ok(bytes) => match bytes.first() {
            Some(&byte) => {
                let cpu = if byte & CPU_RESET_BIT == 0 { "processeur en marche" } else { "processeur arrêté" };
                format!("0x{address:04X} (CPUCS des {chip}) : 0x{byte:02X} = {byte:08b} (si c'est bien CPUCS, bit 0 : {cpu})")
            }
            None => format!("0x{address:04X} (CPUCS des {chip}) : réponse vide"),
        },
        Err(TransferError::Stall) => format!("0x{address:04X} (CPUCS des {chip}) : refusé (stall)"),
        Err(e) => format!("0x{address:04X} (CPUCS des {chip}) : pas de réponse ({e})"),
    }
}

/// What the two reads suggest about the chip.
#[must_use]
pub fn ezusb_verdict(an21: &Result<Vec<u8>, TransferError>, fx2: &Result<Vec<u8>, TransferError>) -> &'static str {
    let answered = |r: &Result<Vec<u8>, TransferError>| r.as_ref().is_ok_and(|b| !b.is_empty());
    match (answered(an21), answered(fx2)) {
        (true, false) => "conclusion : il répond à la requête des Cypress EZ-USB à 0x7F92 : sans doute un EZ-USB AN21xx ou FX",
        (false, true) => "conclusion : il répond à la requête des Cypress EZ-USB à 0xE600 : sans doute un EZ-USB FX2",
        (true, true) => "conclusion : il répond à la requête des Cypress EZ-USB aux deux adresses : sans doute un EZ-USB (la valeur qui a un sens dit lequel)",
        (false, false) => "conclusion : pas de réponse : ce n'est pas un EZ-USB, ou bien c'est un EZ-USB dont le micrologiciel a pris la main et refuse cette requête",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_read_as_written() {
        assert_eq!(bcd_version(0x0100), "1.00", "the SIUDI-DMX OUT's USB 1.0");
        assert_eq!(bcd_version(0x0110), "1.10");
        assert_eq!(bcd_version(0x0200), "2.00");
        assert_eq!(bcd_version(0x0260), "2.60");
    }

    #[test]
    fn endpoints_say_their_direction_type_and_size() {
        assert_eq!(endpoint_line(0x01, TransferType::Bulk, 32, 0), "point d'accès 0x01 OUT (vers le boîtier), bulk, paquets de 32 octets, intervalle 0");
        assert_eq!(endpoint_line(0x81, TransferType::Bulk, 32, 1), "point d'accès 0x81 IN (vers l'ordinateur), bulk, paquets de 32 octets, intervalle 1");
        assert!(endpoint_line(0x82, TransferType::Interrupt, 8, 10).contains("interruption"));
    }

    #[test]
    fn classes_and_positions_are_named() {
        assert_eq!(class_name(0xFF), "0xFF (propre au fabricant)");
        assert_eq!(class_name(0x42), "0x42 (autre)");
        assert_eq!(port_chain(&[3, 2]), "3.2");
        assert_eq!(port_chain(&[]), "inconnue");
    }

    #[test]
    fn a_cpucs_answer_is_shown_with_its_bit_0() {
        assert_eq!(ezusb_answer_line("EZ-USB FX2", CPUCS_FX2, &Ok(vec![0x01])), "0xE600 (CPUCS des EZ-USB FX2) : 0x01 = 00000001 (si c'est bien CPUCS, bit 0 : processeur arrêté)");
        assert!(ezusb_answer_line("EZ-USB AN21xx et FX", CPUCS_AN21, &Ok(vec![0x40])).contains("processeur en marche"));
        assert_eq!(ezusb_answer_line("EZ-USB FX2", CPUCS_FX2, &Err(TransferError::Stall)), "0xE600 (CPUCS des EZ-USB FX2) : refusé (stall)");
        assert!(ezusb_answer_line("EZ-USB FX2", CPUCS_FX2, &Ok(Vec::new())).contains("réponse vide"));
    }

    #[test]
    fn the_verdict_follows_the_addresses_that_answered() {
        let yes = Ok(vec![0x00]);
        let no = Err(TransferError::Stall);
        assert!(ezusb_verdict(&yes, &no).contains("AN21xx"));
        assert!(ezusb_verdict(&no, &yes).contains("FX2"));
        assert!(ezusb_verdict(&yes, &yes).contains("deux adresses"));
        assert!(ezusb_verdict(&no, &Err(TransferError::Cancelled)).contains("pas de réponse"));
        assert!(ezusb_verdict(&Ok(Vec::new()), &no).contains("pas de réponse"), "an empty answer is no answer");
    }
}
