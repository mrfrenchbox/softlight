//! Pictures over the network with NDI, both ways: a source of the network
//! read like a camera (`NdiReader`), and pictures of softlight sent as a
//! source other programs see (`Broadcast`).
//!
//! NDI is not free software: softlight neither ships it nor needs it. Its
//! runtime is looked for while softlight runs (`Ndi::here`), where NDI's own
//! installer puts it; without it, everything here says so in a few French
//! words and nothing else changes.
//!
//! `raw` is the only place where C is called, and the only `unsafe` code of
//! softlight: what it gives the rest is checked there (sizes, pointers).
//!
//! No call from the window's thread waits: a reader and a broadcast each
//! have a thread of their own. `sources` waits, and says so.
//!
//! NDI is a registered trademark of Vizrt NDI AB.

mod broadcast;
#[doc(hidden)]
#[cfg(feature = "fake")]
pub mod fake;
mod raw;
mod reader;

pub use broadcast::{Broadcast, BroadcastState, Ending, Shot};
pub use raw::{Ndi, Order};
pub use reader::{NdiReader, sources, sources_of};

/// Where to get what is missing, for the user.
pub const WHERE: &str = "ndi.video";
