//! DMX universes and network protocol encoding for softlight.
//!
//! This crate has no I/O: it only builds and parses packets, so it can be
//! tested without hardware and used from the real-time output thread
//! without allocating.

pub mod artnet;
pub mod artpoll;
pub mod sacn;
pub mod universe;

pub use universe::{ChannelOutOfRange, DMX_SLOT_COUNT, DMX_SLOTS, DmxFrame, TooManySlots};
