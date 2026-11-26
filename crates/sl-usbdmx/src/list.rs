//! What is plugged in, for the Interfaces view: every USB device, the DMX
//! boxes recognised (`family.rs`) with whether softlight can open them now
//! or what the user must do first. It only lists: it never opens a box
//! nor sends anything.
//!
//! Called every few seconds by the listing thread (apps/softlight
//! `interfaces.rs`; also the `sl-test` tool), never from the window: a
//! listing takes tens of milliseconds, plus one maker-name request to each
//! newly plugged device whose numbers need it (`names.rs`).

use nusb::MaybeFuture;

use crate::family::{Family, Recognised, recognise};
use crate::{BoxId, enttec, names, serial, sunlite};

/// Whether softlight can open a box now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    Ready,
    /// Something to do first, in words (a driver, a setting).
    Blocked(String),
    /// softlight does not drive it.
    Unsupported(String),
}

/// A USB device that is a DMX box (or may be one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundBox {
    pub id: BoxId,
    /// The maker and product names it reports (may be empty).
    pub maker: String,
    pub name: String,
    pub recognised: Recognised,
    pub access: Access,
}

/// Every USB device plugged in: DMX boxes first, the rest only counted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    pub boxes: Vec<FoundBox>,
    /// Other USB devices (keyboard, mouse…).
    pub others: usize,
}

/// Lists the USB devices plugged in now.
pub fn list() -> Result<Listing, String> {
    let devices: Vec<nusb::DeviceInfo> = nusb::list_devices().wait().map_err(|e| format!("liste USB indisponible : {e}"))?.collect();
    // Listed once for every box that needs a serial port.
    let ports = serialport::available_ports().unwrap_or_default();
    let mut listing = Listing::default();
    for device in &devices {
        let maker = names::maker(device);
        let name = device.product_string().unwrap_or_default().to_owned();
        let Some(recognised) = recognise(device.vendor_id(), device.product_id(), &maker, &name) else {
            listing.others += 1;
            continue;
        };
        let id = BoxId { vendor: device.vendor_id(), product: device.product_id(), serial: device.serial_number().unwrap_or_default().to_owned() };
        let recognised = with_probed_outputs(recognised, enttec::probed_outputs(&id));
        let access = access(&id, recognised.family, device, &devices, &ports);
        listing.boxes.push(FoundBox { id, maker, name, recognised, access });
    }
    names::forget_unplugged(&devices);
    // A stable order from one listing to the next, so lines do not swap.
    listing.boxes.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(listing)
}

/// `recognised` with the outputs the box said it has when it was last
/// opened (`probed`: a DMXking asked by `enttec.rs`), so the destination
/// menu offers exactly those (« sortie 2 » of an ultraDMX Pro).
fn with_probed_outputs(recognised: Recognised, probed: Option<u8>) -> Recognised {
    match probed {
        Some(ports) if recognised.family == Family::Pro => Recognised { ports, ..recognised },
        _ => recognised,
    }
}

/// Whether the box (`device`, among all the `devices` listed) can be opened
/// as `family` now: its serial port exists, its USB driver is the one
/// softlight needs.
#[cfg_attr(not(windows), allow(unused_variables))]
fn access(id: &BoxId, family: Family, device: &nusb::DeviceInfo, devices: &[nusb::DeviceInfo], ports: &[serialport::SerialPortInfo]) -> Access {
    match family {
        Family::Nicolaudie => Access::Unsupported("son logiciel le déverrouille par une licence : softlight ne contourne jamais une licence. Passe par un node Art-Net si tu en as un.".to_owned()),
        Family::Pro | Family::OpenDmx | Family::Dmx4All => {
            let has_port = serial::port_of(id, ports, &serial::taken_serials(devices, id)).is_some();
            // The Eurolite PRO also works without a port, through WinUSB.
            #[cfg(windows)]
            if !has_port && enttec::reachable_without_port(id) && device.driver().is_some_and(|d| d.eq_ignore_ascii_case("winusb")) {
                return Access::Ready;
            }
            match serial::find_port_reason(id, has_port) {
                None => Access::Ready,
                // Nothing the user can do on this computer.
                Some(why) if serial::no_driver_here(id) => Access::Unsupported(why),
                Some(why) => Access::Blocked(why),
            }
        }
        // Before the driver: WinUSB would not help it.
        Family::Sunlite if sunlite::needs_firmware(id) => Access::Unsupported(sunlite::NO_FIRMWARE.to_owned()),
        Family::Udmx | Family::DmxCreator | Family::ShowJockey | Family::Sunlite => {
            #[cfg(windows)]
            if !device.driver().is_some_and(|d| d.eq_ignore_ascii_case("winusb") || d.eq_ignore_ascii_case("usbccgp")) {
                return Access::Blocked(crate::raw_usb::ZADIG_HINT.to_owned());
            }
            Access::Ready
        }
        Family::Velleman | Family::Nodle => Access::Ready,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dmxking_shows_the_outputs_it_said_it_has() {
        let ultra = recognise(0x0403, 0x6001, "DMXking.com", "DMX USB PRO").unwrap();
        assert_eq!(ultra.ports, 1, "one output until it is asked");
        assert_eq!(with_probed_outputs(ultra, Some(2)).ports, 2, "an ultraDMX Pro, once opened");
        assert_eq!(with_probed_outputs(ultra, None).ports, 1);
        let max = recognise(0x1FC9, 0x0094, "", "").unwrap();
        assert_eq!(with_probed_outputs(max, Some(1)).ports, 1, "a MAX with one port set as input");
        let cable = recognise(0x16C0, 0x05DC, "www.anyma.ch", "uDMX").unwrap();
        assert_eq!(with_probed_outputs(cable, Some(2)).ports, 1, "only boxes of the ENTTEC Pro family are asked");
    }
}
