//! USB DMX boxes plugged into the computer, recognised by their USB
//! identity (maker and product numbers, product name). Recognising a box
//! is not driving it yet: sending DMX through each family comes with its
//! driver (fusion step 5). Boxes protected by a maker's licence check are
//! listed but will never be unlocked by softlight.

/// The FTDI chip maker, used by many DMX boxes (and many other devices).
const FTDI: u16 = 0x0403;
/// Anyma uDMX and its many copies.
const UDMX: (u16, u16) = (0x16C0, 0x05DC);
/// Eurolite USB-DMX512 (the model without PRO).
const EUROLITE_USB: (u16, u16) = (0x04D8, 0xFA63);
/// Nicolaudie (Sunlite, Daslight, ESA) boxes.
const NICOLAUDIE: u16 = 0x6244;

/// How a box is spoken to: boxes of one family share a driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// The ENTTEC DMX USB Pro protocol (also DMXking ultraDMX, Eurolite
    /// USB-DMX512-PRO, ENTTEC DMXIS).
    EnttecPro,
    /// A bare FTDI chip driven directly (ENTTEC Open DMX USB and copies).
    OpenDmx,
    Udmx,
    EuroliteUsb,
    /// Licensed boxes: need a capture of a real unit to be studied.
    Nicolaudie,
}

impl Family {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::EnttecPro => "protocole ENTTEC Pro",
            Self::OpenDmx => "Open DMX (puce FTDI)",
            Self::Udmx => "uDMX",
            Self::EuroliteUsb => "Eurolite USB-DMX512",
            Self::Nicolaudie => "Nicolaudie (Sunlite, Daslight)",
        }
    }
}

/// What a USB device is, for softlight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Dmx { model: &'static str, family: Family },
    /// A bare FTDI adapter: an Open DMX box, or something else entirely.
    MaybeDmx,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbDevice {
    pub vendor: u16,
    pub product: u16,
    pub maker: String,
    pub name: String,
    pub serial: String,
    pub kind: Kind,
}

/// Recognises a DMX box from its USB identity. FTDI's numbers are shared
/// by many boxes (and non-DMX devices), so its product name decides.
#[must_use]
pub fn classify(vendor: u16, product: u16, maker: &str, name: &str) -> Kind {
    let text = format!("{maker} {name}").to_lowercase();
    let dmx = |model, family| Kind::Dmx { model, family };
    // These numbers are shared with hobby devices (programmers, kits):
    // the name confirms when there is one.
    let says_dmx = text.trim().is_empty() || ["dmx", "anyma", "eurolite"].iter().any(|k| text.contains(k));
    if (vendor, product) == UDMX {
        return if says_dmx { dmx("uDMX", Family::Udmx) } else { Kind::Other };
    }
    if (vendor, product) == EUROLITE_USB {
        return if says_dmx { dmx("Eurolite USB-DMX512", Family::EuroliteUsb) } else { Kind::Other };
    }
    if vendor == NICOLAUDIE {
        return dmx("Sunlite / Daslight", Family::Nicolaudie);
    }
    if vendor != FTDI && !text.contains("enttec") {
        return Kind::Other;
    }
    let named = [
        ("dmx usb pro mk2", "ENTTEC DMX USB Pro Mk2", Family::EnttecPro),
        ("dmx usb pro", "ENTTEC DMX USB Pro", Family::EnttecPro),
        ("dmxis", "ENTTEC DMXIS", Family::EnttecPro),
        ("ultradmx", "DMXking ultraDMX", Family::EnttecPro),
        ("usb-dmx512-pro", "Eurolite USB-DMX512-PRO", Family::EnttecPro),
        ("open dmx", "ENTTEC Open DMX USB", Family::OpenDmx),
    ];
    named.iter().find(|(key, ..)| text.contains(key)).map_or(Kind::MaybeDmx, |(_, model, family)| dmx(model, *family))
}

/// USB devices plugged in now, DMX boxes first.
pub fn devices() -> Result<Vec<UsbDevice>, String> {
    use nusb::MaybeFuture;
    let list = nusb::list_devices().wait().map_err(|e| format!("liste USB indisponible : {e}"))?;
    let mut found: Vec<UsbDevice> = list
        .map(|d| {
            let maker = d.manufacturer_string().unwrap_or_default().to_owned();
            let name = d.product_string().unwrap_or_default().to_owned();
            let kind = classify(d.vendor_id(), d.product_id(), &maker, &name);
            UsbDevice { vendor: d.vendor_id(), product: d.product_id(), maker, name, serial: d.serial_number().unwrap_or_default().to_owned(), kind }
        })
        .collect();
    // A stable order from one listing to the next, so lines do not swap.
    found.sort_by_key(|d| {
        let rank = match d.kind {
            Kind::Dmx { .. } => 0,
            Kind::MaybeDmx => 1,
            Kind::Other => 2,
        };
        (rank, d.vendor, d.product, d.serial.clone())
    });
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_sharing_the_ftdi_chip_are_told_apart_by_name() {
        assert_eq!(classify(FTDI, 0x6001, "ENTTEC", "DMX USB PRO"), Kind::Dmx { model: "ENTTEC DMX USB Pro", family: Family::EnttecPro });
        assert_eq!(classify(FTDI, 0x6001, "ENTTEC", "DMX USB PRO Mk2"), Kind::Dmx { model: "ENTTEC DMX USB Pro Mk2", family: Family::EnttecPro });
        assert_eq!(classify(FTDI, 0x6001, "DMXking.com", "ultraDMX Micro"), Kind::Dmx { model: "DMXking ultraDMX", family: Family::EnttecPro });
        assert_eq!(classify(FTDI, 0x6001, "FTDI", "Open DMX USB"), Kind::Dmx { model: "ENTTEC Open DMX USB", family: Family::OpenDmx });
        assert_eq!(classify(FTDI, 0x6001, "FTDI", "FT232R USB UART"), Kind::MaybeDmx, "a bare adapter: maybe an Open DMX");
    }

    #[test]
    fn boxes_with_their_own_numbers_are_recognised() {
        assert!(matches!(classify(0x16C0, 0x05DC, "www.anyma.ch", "uDMX"), Kind::Dmx { family: Family::Udmx, .. }));
        assert!(matches!(classify(0x04D8, 0xFA63, "", ""), Kind::Dmx { family: Family::EuroliteUsb, .. }));
        assert!(matches!(classify(0x6244, 0x0591, "", "SIUDI"), Kind::Dmx { family: Family::Nicolaudie, .. }));
        assert_eq!(classify(0x046D, 0xC52B, "Logitech", "USB Receiver"), Kind::Other);
        assert_eq!(classify(0x16C0, 0x05DC, "www.fischl.de", "USBasp"), Kind::Other, "same numbers, a programmer");
    }
}
