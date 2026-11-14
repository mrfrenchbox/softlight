//! softlight's DMX output engine.
//!
//! The show computes `Frames` (every channel of every universe) whenever
//! something changes and hands them over; a dedicated thread sends the
//! latest ones at a fixed rate over Art-Net and sACN, whatever the
//! interface is doing. An emergency blackout is a single switch read by
//! that thread, so it acts on the very next frame.

pub mod frames;
pub mod output;
pub mod routes;

pub use frames::{ChannelMask, Frames, UniverseFrame};
pub use output::{DEFAULT_RATE_HZ, Output, StatsSnapshot};
pub use routes::{Route, Target};
