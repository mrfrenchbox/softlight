//! softlight's MIDI controllers, independent of the window and of egui:
//! - ports and hot-plug (`hub.rs`, with `backend.rs`, `midir_backend.rs`
//!   and `ports.rs`): the « softlight MIDI » thread lists them every two
//!   seconds, the inputs' callbacks run on the system's MIDI thread, and
//!   « softlight MIDI sortie » sends;
//! - decoding: bytes to messages (`message.rs`), messages to control
//!   inputs (`assemble.rs`: 7- and 14-bit controls, NRPN, pitch bend,
//!   clock);
//! - controls (`control.rs`), learning one (`learn.rs`), what each does
//!   to what it drives (`behaviour.rs`), when feedback may go back to it
//!   (`feedback.rs`) and in which bytes (`encode.rs`);
//! - the tempo of a MIDI clock (`clock.rs`);
//! - device profiles, as data files (`profile.rs`, `builtin.rs`,
//!   `profiles/*.json`).
//!
//! Who uses it: the application's MIDI state (`apps/softlight/src/midi`),
//! from its tick (about every 20 ms, under the application's lock: every
//! call there is short and never waits for MIDI) and its panels.

pub mod assemble;
pub mod backend;
pub mod behaviour;
pub mod builtin;
pub mod clock;
pub mod control;
pub mod encode;
pub mod feedback;
pub mod hub;
pub mod learn;
pub mod message;
pub mod midir_backend;
pub mod ports;
pub mod profile;
