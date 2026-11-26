//! Which protocol a USB box speaks, recognised from its USB identity: the
//! maker and product numbers, and the maker and product names it reports.
//! Numbers shared by many devices (FTDI's 0x0403:0x6001, Microchip's,
//! Atmel's, STMicroelectronics', obdev's free numbers) are only trusted
//! together with the right names.
//!
//! The numbers and names come from OLA and QLC+ (see the research notes in
//! each family's module). A bare FTDI adapter tells nothing: it may be an
//! Open DMX cable or a Eurolite USB-DMX512 PRO MK2, so the user picks.
//!
//! Data only, no I/O, never blocks: used by the listing thread (`list.rs`)
//! and by a box's own thread when it looks for its box (`raw_usb::find_in`),
//! so a route only ever opens a device recognised as its family.

use crate::sunlite;

/// The protocol families softlight drives (one module each).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    /// The ENTTEC Pro message protocol over a serial port: ENTTEC DMX USB
    /// Pro and Pro Mk2 (first universe), DMXIS, DMXking ultraDMX boxes,
    /// Eurolite USB-DMX512 PRO (both generations). See `enttec.rs`.
    Pro,
    /// An FTDI chip the computer drives directly, frame by frame (ENTTEC
    /// Open DMX USB and the many generic DMX cables). See `open_dmx.rs`.
    OpenDmx,
    /// Anyma uDMX and its copies, AVLdiy D512. See `udmx.rs`.
    Udmx,
    /// Velleman K8062 / VM116. See `velleman.rs`.
    Velleman,
    /// Nodle U1 and R4S, FX5, Digital Enlightenment. See `nodle.rs`.
    Nodle,
    /// DMXCreator 512 Basic. See `dmxcreator.rs`.
    DmxCreator,
    /// ShowJockey SJ-DMX-U1. See `showjockey.rs`.
    ShowJockey,
    /// DMX4ALL NanoDMX and USB-DMX STAGE-PROFI. See `dmx4all.rs`.
    Dmx4All,
    /// The old Sunlite / Digital Art System boxes (maker 0x0962): USBDMX2,
    /// and the SIUDI-DMX OUT with the same packets. See `sunlite.rs`.
    Sunlite,
    /// Nicolaudie boxes (Sunlite, Daslight, ADJ myDMX…): their software
    /// unlocks them with a licence check, which softlight never bypasses.
    Nicolaudie,
}

impl Family {
    /// Every family, for parsing and tests.
    pub const ALL: [Self; 10] = [Self::Pro, Self::OpenDmx, Self::Udmx, Self::Velleman, Self::Nodle, Self::DmxCreator, Self::ShowJockey, Self::Dmx4All, Self::Sunlite, Self::Nicolaudie];

    /// How the family is named in a show file. Never change a key: shows
    /// already saved refer to it.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Pro => "pro",
            Self::OpenDmx => "open-dmx",
            Self::Udmx => "udmx",
            Self::Velleman => "velleman",
            Self::Nodle => "nodle",
            Self::DmxCreator => "dmxcreator",
            Self::ShowJockey => "showjockey",
            Self::Dmx4All => "dmx4all",
            Self::Sunlite => "sunlite",
            Self::Nicolaudie => "nicolaudie",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == key)
    }

    /// The protocol, as the Interfaces view names it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pro => "protocole ENTTEC Pro",
            Self::OpenDmx => "Open DMX (puce FTDI pilotée par l'ordinateur)",
            Self::Udmx => "uDMX",
            Self::Velleman => "Velleman K8062",
            Self::Nodle => "Nodle / FX5 / Digital Enlightenment",
            Self::DmxCreator => "DMXCreator",
            Self::ShowJockey => "ShowJockey",
            Self::Dmx4All => "DMX4ALL",
            Self::Sunlite => "Sunlite USBDMX2",
            Self::Nicolaudie => "Nicolaudie (Sunlite, Daslight)",
        }
    }

    /// Whether softlight drives this family.
    #[must_use]
    pub const fn supported(self) -> bool {
        !matches!(self, Self::Nicolaudie)
    }
}

/// A recognised box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recognised {
    pub model: &'static str,
    pub family: Family,
    /// Other protocols the user may choose instead (a bare FTDI adapter).
    pub alternatives: &'static [Family],
    /// DMX outputs softlight can drive on it (0: none, a box that waits
    /// for a firmware softlight cannot load; the menus offer it nothing).
    pub ports: u8,
}

impl Recognised {
    /// Whether the box may be driven as `family`: its own protocol or one of
    /// the alternatives the user may pick. A box opened for a route is
    /// checked this way, so a device sharing the box's numbers (a USBasp
    /// programmer on obdev's 16C0:05DC) is never driven in its place.
    #[must_use]
    pub fn drives(&self, family: Family) -> bool {
        self.family == family || self.alternatives.contains(&family)
    }
}

const fn box_of(model: &'static str, family: Family) -> Recognised {
    Recognised { model, family, alternatives: &[], ports: 1 }
}

/// Whether recognising a box with these numbers needs its maker name:
/// shared numbers checked by name, and FTDI chips (a DMXking says what it
/// is by its maker name only). Windows does not list maker names, so
/// `names.rs` asks the device for them, for these numbers only.
#[must_use]
pub fn needs_maker(vendor: u16, product: u16) -> bool {
    let checked = OWN_NUMBERS.iter().any(|(v, p, m, ..)| *v == vendor && *p == product && !m.is_empty());
    checked || (vendor == FTDI && product != DMX4ALL_FTDI && FTDI_DMX_PRODUCTS.contains(&product))
}

/// Whether a box says by its names that it is a DMXking (maker
/// "DMXking.com", or an "ultraDMX" product), whose outputs `enttec.rs`
/// asks about. Its product name alone is often ENTTEC's "DMX USB PRO".
#[must_use]
pub fn is_dmxking(maker: &str, name: &str) -> bool {
    [maker, name].iter().any(|s| {
        let s = s.to_uppercase();
        s.contains("DMXKING") || s.contains("ULTRADMX")
    })
}

const FTDI: u16 = 0x0403;
/// DMX4ALL's own number on FTDI chips (QLC+ `dmxinterface.h`).
const DMX4ALL_FTDI: u16 = 0xC850;
/// FTDI single and multi-port chips QLC+ accepts for DMX boxes.
const FTDI_DMX_PRODUCTS: [u16; 4] = [0x6001, 0x6010, 0x6011, DMX4ALL_FTDI];

/// Boxes with their own numbers: (vendor, product, required maker name,
/// required product name (prefix), what it is). An empty name is not
/// checked (numbers used by this box only).
const OWN_NUMBERS: [(u16, u16, &str, &str, Recognised); 15] = [
    (0x04D8, 0xFA63, "", "", box_of("Eurolite USB-DMX512 PRO", Family::Pro)),
    (0x1FC9, 0x0094, "", "", Recognised { model: "DMXking ultraDMX MAX", family: Family::Pro, alternatives: &[], ports: 2 }),
    (0x16C0, 0x05DC, "www.anyma.ch", "uDMX", box_of("Anyma uDMX", Family::Udmx)),
    (0x03EB, 0x8888, "AVLdiy.cn", "D512", box_of("AVLdiy D512", Family::Udmx)),
    (0x10CF, 0x8062, "", "", box_of("Velleman K8062 / VM116", Family::Velleman)),
    (0x16D0, 0x0830, "", "", box_of("Nodle U1", Family::Nodle)),
    (0x16D0, 0x0833, "", "", box_of("Nodle R4S", Family::Nodle)),
    (0x16C0, 0x088B, "", "", box_of("FX5 USB DMX", Family::Nodle)),
    (0x04B4, 0x0F1F, "", "", box_of("Digital Enlightenment USB-DMX", Family::Nodle)),
    (0x0A30, 0x0002, "", "", box_of("DMXCreator 512 Basic", Family::DmxCreator)),
    (0x0483, 0x57FE, "Showjockey Co.,Ltd", "Showjockey Co.,Ltd.USB TO DMX51", box_of("ShowJockey SJ-DMX-U1", Family::ShowJockey)),
    (0x03EB, 0x2018, "", "", box_of("DMX4ALL NanoDMX / STAGE-PROFI MK3", Family::Dmx4All)),
    // OLA trusts these numbers alone (`SunliteFactory.cpp`). The SIUDI-DMX
    // OUT takes the USBDMX2 packets (tried on a real box, 26 November 2026).
    (sunlite::VENDOR, sunlite::SIUDI_DMX_OUT, "", "", box_of("Sunlite SIUDI-DMX OUT", Family::Sunlite)),
    (sunlite::VENDOR, sunlite::USBDMX2, "", "", box_of("Sunlite USBDMX2", Family::Sunlite)),
    // Waiting for a firmware softlight cannot load: listed (`list.rs` says
    // why), with no output to offer.
    (sunlite::VENDOR, sunlite::USBDMX2_EMPTY, "", "", Recognised { model: "Sunlite USBDMX2 sans micrologiciel", family: Family::Sunlite, alternatives: &[], ports: 0 }),
];

/// Nicolaudie's own maker number (Sunlite, Daslight, ESA, ADJ myDMX).
const NICOLAUDIE: u16 = 0x6244;

/// What a USB device is, from its numbers and names; `None`: not a DMX box.
/// An empty `maker` means the system did not give it (Windows, when the
/// device could not be asked either): the product name then decides alone,
/// as distinctive as OLA's pair for these boxes ("uDMX", "D512", the
/// ShowJockey's long name), while a maker given and wrong still refuses.
#[must_use]
pub fn recognise(vendor: u16, product: u16, maker: &str, name: &str) -> Option<Recognised> {
    if vendor == NICOLAUDIE {
        return Some(box_of("Sunlite / Daslight", Family::Nicolaudie));
    }
    let (maker, name) = (maker.trim(), name.trim());
    if let Some((.., found)) = OWN_NUMBERS.iter().find(|(v, p, m, n, _)| *v == vendor && *p == product && (m.is_empty() || maker.is_empty() || maker == *m) && name.starts_with(n)) {
        return Some(*found);
    }
    if vendor == FTDI && FTDI_DMX_PRODUCTS.contains(&product) {
        return Some(recognise_ftdi(product, maker, name));
    }
    None
}

/// FTDI chips: the product name decides (QLC+ order: Mk2 before Pro).
fn recognise_ftdi(product: u16, maker: &str, name: &str) -> Recognised {
    if product == DMX4ALL_FTDI {
        return box_of("DMX4ALL USB-DMX STAGE-PROFI", Family::Dmx4All);
    }
    let dmxking = is_dmxking(maker, name);
    let name = name.to_uppercase();
    let pro = |model| box_of(model, Family::Pro);
    if name.contains("PRO MK2") {
        // The second universe needs a key ENTTEC gives to developers:
        // softlight drives the first one only.
        pro("ENTTEC DMX USB Pro Mk2")
    } else if dmxking {
        // One output until the box says it has two (`enttec.rs` asks it
        // when opening it; the listing then shows what it answered).
        pro("DMXking ultraDMX")
    } else if name.contains("DMX USB PRO") {
        pro("ENTTEC DMX USB Pro")
    } else if name.contains("DMXIS") {
        pro("ENTTEC DMXIS")
    } else {
        // A stock FTDI adapter: an Open DMX cable, or a Eurolite PRO MK2
        // (which keeps FTDI's own names): the user picks.
        Recognised { model: "adaptateur FTDI (câble DMX générique ?)", family: Family::OpenDmx, alternatives: &[Family::Pro], ports: 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn family(vendor: u16, product: u16, maker: &str, name: &str) -> Option<Family> {
        recognise(vendor, product, maker, name).map(|r| r.family)
    }

    #[test]
    fn ftdi_boxes_are_told_apart_by_their_names() {
        assert_eq!(recognise(FTDI, 0x6001, "ENTTEC", "DMX USB PRO").map(|r| r.model), Some("ENTTEC DMX USB Pro"));
        assert_eq!(recognise(FTDI, 0x6001, "ENTTEC", "DMX USB PRO Mk2").map(|r| r.model), Some("ENTTEC DMX USB Pro Mk2"));
        assert_eq!(recognise(FTDI, 0x6001, "DMXking.com", "DMX USB PRO").map(|r| r.model), Some("DMXking ultraDMX"));
        let bare = recognise(FTDI, 0x6001, "FTDI", "FT232R USB UART").unwrap();
        assert_eq!((bare.family, bare.alternatives), (Family::OpenDmx, &[Family::Pro][..]), "Open DMX or Eurolite MK2: the user picks");
        assert_eq!(family(FTDI, 0xC850, "", ""), Some(Family::Dmx4All));
        assert_eq!(family(FTDI, 0x6014, "FTDI", "FT232H"), None, "not a chip DMX boxes use");
    }

    #[test]
    fn shared_numbers_need_the_right_names() {
        assert_eq!(family(0x16C0, 0x05DC, "www.anyma.ch", "uDMX"), Some(Family::Udmx));
        assert_eq!(family(0x16C0, 0x05DC, "www.fischl.de", "USBasp"), None, "the uDMX's own bootloader, or a programmer");
        assert_eq!(family(0x03EB, 0x8888, "AVLdiy.cn", "D512"), Some(Family::Udmx));
        assert_eq!(family(0x0483, 0x57FE, "Showjockey Co.,Ltd", "Showjockey Co.,Ltd.USB TO DMX512"), Some(Family::ShowJockey), "a longer name than OLA could read");
        assert_eq!(family(0x0483, 0x57FE, "STMicroelectronics", "Virtual COM Port"), None);
    }

    #[test]
    fn boxes_with_their_own_numbers_are_recognised() {
        assert_eq!(family(0x04D8, 0xFA63, "Eurolite", "Eurolite DMX512 Pro"), Some(Family::Pro));
        assert_eq!(recognise(0x1FC9, 0x0094, "", "").map(|r| r.ports), Some(2));
        assert_eq!(family(0x10CF, 0x8062, "", ""), Some(Family::Velleman));
        assert_eq!(family(0x16D0, 0x0830, "", ""), Some(Family::Nodle));
        assert_eq!(family(0x0A30, 0x0002, "", ""), Some(Family::DmxCreator));
        assert_eq!(family(0x6244, 0x0591, "", "SIUDI"), Some(Family::Nicolaudie));
        assert_eq!(family(0x046D, 0xC52B, "Logitech", "USB Receiver"), None);
    }

    #[test]
    fn the_old_sunlite_boxes_are_recognised_by_their_numbers() {
        // The SIUDI-DMX OUT as read on the real box: no maker name listed,
        // no serial number.
        let siudi = recognise(0x0962, 0x1000, "", "SIUDI-DMX OUT").unwrap();
        assert_eq!((siudi.model, siudi.family, siudi.ports), ("Sunlite SIUDI-DMX OUT", Family::Sunlite, 1), "driven with the USBDMX2 packets");
        assert_eq!(recognise(0x0962, 0x2001, "", "").map(|r| (r.model, r.family, r.ports)), Some(("Sunlite USBDMX2", Family::Sunlite, 1)));
        let empty = recognise(0x0962, 0x2000, "", "").unwrap();
        assert_eq!((empty.model, empty.family, empty.ports), ("Sunlite USBDMX2 sans micrologiciel", Family::Sunlite, 0), "listed, but no output offered");
        assert_eq!(family(0x0962, 0x3000, "", ""), None);
        assert!(Family::Sunlite.supported(), "unlike Nicolaudie's later boxes, no licence check");
        assert!(!needs_maker(0x0962, 0x1000), "numbers of its own");
    }

    #[test]
    fn a_box_whose_maker_the_system_does_not_give_is_recognised_by_its_product_name() {
        // Windows lists no maker names (nusb): when asking the device fails
        // too, the product name decides alone.
        assert_eq!(family(0x16C0, 0x05DC, "", "uDMX"), Some(Family::Udmx));
        assert_eq!(family(0x16C0, 0x05DC, "", "USBasp"), None, "a programmer with the same numbers");
        assert_eq!(family(0x03EB, 0x8888, "", "D512"), Some(Family::Udmx));
        assert_eq!(family(0x0483, 0x57FE, "", "Showjockey Co.,Ltd.USB TO DMX512"), Some(Family::ShowJockey));
        assert_eq!(family(0x0483, 0x57FE, "", "Virtual COM Port"), None);
        assert_eq!(family(0x16C0, 0x05DC, "www.fischl.de", "uDMX"), None, "a maker given, and wrong, still refuses");
    }

    #[test]
    fn only_boxes_told_apart_by_their_maker_need_it() {
        assert!(needs_maker(0x16C0, 0x05DC), "uDMX");
        assert!(needs_maker(0x03EB, 0x8888), "AVLdiy");
        assert!(needs_maker(0x0483, 0x57FE), "ShowJockey");
        assert!(needs_maker(FTDI, 0x6001), "a DMXking says so by its maker only");
        assert!(!needs_maker(FTDI, DMX4ALL_FTDI), "DMX4ALL's own number");
        assert!(!needs_maker(0x10CF, 0x8062), "Velleman's own numbers");
        assert!(!needs_maker(0x046D, 0xC52B), "not a DMX box");
    }

    #[test]
    fn a_dmxking_is_known_by_its_maker_or_its_product_name() {
        assert!(is_dmxking("DMXking.com", "DMX USB PRO"));
        assert!(is_dmxking("", "ultraDMX Micro"));
        assert!(!is_dmxking("ENTTEC", "DMX USB PRO"));
        assert!(!is_dmxking("", "DMX USB PRO"), "without its maker, a DMXking looks like an ENTTEC");
    }

    #[test]
    fn a_bare_ftdi_adapter_may_be_driven_with_either_protocol() {
        let bare = recognise(FTDI, 0x6001, "FTDI", "FT232R USB UART").unwrap();
        assert!(bare.drives(Family::OpenDmx) && bare.drives(Family::Pro));
        let pro = recognise(FTDI, 0x6001, "ENTTEC", "DMX USB PRO").unwrap();
        assert!(!pro.drives(Family::OpenDmx), "an ENTTEC Pro is never an Open DMX cable");
    }

    #[test]
    fn keys_read_back_and_never_collide() {
        for family in Family::ALL {
            assert_eq!(Family::from_key(family.key()), Some(family));
        }
        assert_eq!(Family::from_key("pigeon"), None);
        assert!(!Family::Nicolaudie.supported());
    }
}
