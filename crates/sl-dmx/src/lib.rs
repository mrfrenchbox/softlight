//! DMX universes and network protocol encoding for softlight.
//!
//! This crate has no I/O: it only builds and parses packets, so it can be
//! tested without hardware and used from the real-time output thread
//! without allocating.
//!
//! Who uses it, and on which thread (each call runs on its caller's
//! thread, never blocks, and takes microseconds):
//! - the network output thread (`sl_engine::output`) writes one ArtDmx
//!   or sACN packet per route, every DMX frame (44 a second);
//! - the USB boxes' threads (`sl_engine::usb_output`, `sl-usbdmx`) hand
//!   each box a `DmxFrame` at the box's own pace;
//! - the window's thread fills a `DmxFrame` per universe on each of its
//!   frames (`sl_show::render`), and checks addresses against
//!   `DMX_SLOT_COUNT` (patch, GDTF reader);
//! - the node search (`apps/softlight/src/discovery.rs`, its own thread)
//!   and `sl-test decouvrir` write ArtPolls and read the replies; the
//!   reply reader allocates the node's names, off the output thread.
//!
//! The DMX data readers (`parse_art_dmx`, `parse_sacn_dmx`) only serve
//! tests and the spikes for now: softlight sends DMX, it does not receive
//! it yet.

pub mod artnet;
pub mod artpoll;
pub mod sacn;
pub mod universe;

pub use universe::{ChannelOutOfRange, DMX_SLOT_COUNT, DMX_SLOTS, DmxFrame, TooManySlots};
