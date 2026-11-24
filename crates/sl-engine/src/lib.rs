//! softlight's DMX output engine.
//!
//! The window computes `Frames` (every channel of every universe) on each
//! of its own frames, drawn or not (`apps/softlight/src/main.rs`,
//! `send_dmx`), and hands them over (`apps/softlight/src/dmx_output.rs`);
//! a dedicated thread sends the latest ones at a fixed rate over Art-Net
//! and sACN (`output.rs`), and one thread per USB DMX box sends that box's
//! universes at its own pace (`usb_output.rs`), whatever the interface is
//! doing. An emergency blackout is a single switch read by those threads,
//! so it acts on the very next frame.
//!
//! Handing over never blocks the window: frames, routes and switches are
//! swapped atomically (`ArcSwap`, atomics). Only dropping an output waits,
//! for its thread to end. `routes.rs` says where each universe goes,
//! `frames.rs` what is sent.

pub mod frames;
pub mod output;
pub mod routes;
pub mod usb_output;

pub use frames::{ChannelMask, Frames, UniverseFrame};
pub use output::{DEFAULT_RATE_HZ, Output, StatsSnapshot};
pub use routes::{Route, Target, UsbRoute};
pub use sl_usbdmx::{BoxId, Family, UsbError};
pub use usb_output::{MAX_PORTS, Opener, PortMap, UsbOutput, UsbStart, UsbState};
