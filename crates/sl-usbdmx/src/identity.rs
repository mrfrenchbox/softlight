//! Who a box is: the identity softlight keeps in the show to find the same
//! box again, from one plug-in or one computer to the next. Data only, no
//! I/O: used by the listing thread (`list.rs`), by each box's own thread
//! when it opens its box, and by the window to show it; never blocks.

/// A box's USB maker and product numbers and its serial number. A show
/// stores this, never the COM port or the USB socket, which change when
/// the box moves to another socket.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BoxId {
    pub vendor: u16,
    pub product: u16,
    /// The serial number the box reports ("EN123456"). Empty for boxes
    /// without one (many uDMX copies): the first box found with these
    /// numbers and no serial number is used, never one that has its own.
    pub serial: String,
}

impl BoxId {
    /// "USB 0403:6001 · n° EN123456", as the Interfaces view shows it.
    #[must_use]
    pub fn label(&self) -> String {
        let serial = if self.serial.is_empty() { String::new() } else { format!(" · n° {}", self.serial) };
        format!("USB {:04X}:{:04X}{serial}", self.vendor, self.product)
    }

    /// Whether a USB or HID device listed with serial number `listed` may be
    /// this box. A box stored without one is only ever a device without one:
    /// never another routed box that has its own (serial ports have their
    /// own rule, `serial::serial_matches`).
    #[must_use]
    pub fn same_serial(&self, listed: Option<&str>) -> bool {
        if self.serial.is_empty() {
            return listed.is_none_or(str::is_empty);
        }
        listed == Some(self.serial.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_stored_without_serial_matches_only_a_box_without_one() {
        let stored = BoxId { vendor: 0x16C0, product: 0x05DC, serial: String::new() };
        assert!(stored.same_serial(None));
        assert!(stored.same_serial(Some("")), "HID lists a missing serial number as empty");
        assert!(!stored.same_serial(Some("A1B2")), "another box, with its own serial number");
        let numbered = BoxId { serial: "A1B2".to_owned(), ..stored };
        assert!(numbered.same_serial(Some("A1B2")));
        assert!(!numbered.same_serial(None));
        assert!(!numbered.same_serial(Some("A1B3")));
    }

    #[test]
    fn a_box_is_shown_with_its_numbers() {
        let id = BoxId { vendor: 0x0403, product: 0x6001, serial: "EN123456".to_owned() };
        assert_eq!(id.label(), "USB 0403:6001 · n° EN123456");
        assert_eq!(BoxId { serial: String::new(), ..id }.label(), "USB 0403:6001");
    }
}
