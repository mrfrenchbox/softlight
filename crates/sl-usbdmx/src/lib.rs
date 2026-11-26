//! USB DMX boxes for softlight: recognising them from their USB identity,
//! opening them, and sending DMX frames through each family's protocol.
//!
//! Boxes of one family speak the same protocol, and each family is its own
//! module, so a family can be added without touching the engine:
//! - `enttec.rs`: ENTTEC Pro protocol (ENTTEC, DMXking, Eurolite PRO);
//! - `open_dmx.rs`: FTDI chips driven frame by frame (Open DMX cables);
//! - `udmx.rs`: Anyma uDMX and copies, AVLdiy D512;
//! - `velleman.rs`, `nodle.rs`: HID boxes (Velleman, Nodle/FX5);
//! - `dmxcreator.rs`, `showjockey.rs`: raw USB boxes;
//! - `dmx4all.rs`: DMX4ALL command protocol;
//! - `sunlite.rs`: old Sunlite boxes (USBDMX2, SIUDI-DMX OUT by guess).
//!
//! They share three ways in: serial ports (`serial.rs`), HID (`hid.rs`)
//! and raw USB (`raw_usb.rs`). `family.rs` recognises a box (with the maker
//! names `names.rs` asks for where the system does not list them),
//! `list.rs` lists what is plugged in for the interface (every few seconds,
//! from a background thread). The engine (`sl-engine`, `usb_output.rs`)
//! runs one thread per box: it calls [`open`], then [`Driver::send`] at the
//! box's own pace, and opens the box again when it is unplugged and
//! plugged back. `probe.rs` describes one device without sending anything
//! (`sl-test usb-sonde` only). Nothing here is called from the window's
//! thread.
//!
//! The byte layouts come from the free code of OLA and QLC+ and the makers'
//! public documents (named in each module). No licence check is ever
//! bypassed: boxes that need one are recognised and listed, never driven.

pub mod dmx4all;
pub mod dmxcreator;
pub mod driver;
pub mod enttec;
pub mod family;
pub mod hid;
pub mod identity;
pub mod list;
pub mod names;
pub mod nodle;
pub mod open_dmx;
pub mod pro;
pub mod probe;
pub mod raw_usb;
pub mod serial;
pub mod showjockey;
pub mod sunlite;
pub mod udmx;
pub mod velleman;

pub use driver::{Driver, UsbError};
pub use family::{Family, Recognised, recognise};
pub use identity::BoxId;
pub use list::{Access, FoundBox, Listing, list};

/// Finds box `id` among the boxes plugged in and opens it as `family`.
/// Called by the box's thread, and again after each failure: each family
/// lists the devices once per attempt, and a box that is not plugged in
/// costs no more than that one listing.
pub fn open(id: &BoxId, family: Family) -> Result<Box<dyn Driver>, UsbError> {
    match family {
        Family::Pro => enttec::open(id),
        Family::OpenDmx => open_dmx::open(id),
        Family::Udmx => udmx::open(id),
        Family::Velleman => velleman::open(id),
        Family::Nodle => nodle::open(id),
        Family::DmxCreator => dmxcreator::open(id),
        Family::ShowJockey => showjockey::open(id),
        Family::Dmx4All => dmx4all::open(id),
        Family::Sunlite => sunlite::open(id),
        Family::Nicolaudie => Err(UsbError::Unsupported("boîtier verrouillé par la licence de son fabricant".to_owned())),
    }
}
