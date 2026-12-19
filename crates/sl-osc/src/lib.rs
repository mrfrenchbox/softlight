//! softlight's OSC link, independent of the window and of egui:
//! - the messages softlight understands and sends (`message.rs`): tempo,
//!   scene, main colour and first beat, checked on arrival (a value out
//!   of range, an unknown address or a damaged packet gives nothing);
//! - the UDP link (`link.rs`): a thread that listens on a port and queues
//!   what it understood, and a sender that never waits.
//!
//! Who uses it: the application's OSC state (`apps/softlight/src/osc.rs`),
//! from its tick (about every 20 ms, under the application's lock: every
//! call there is short and never waits for the network).

pub mod link;
pub mod message;

pub use link::{Receiver, Sender};
pub use message::Event;
