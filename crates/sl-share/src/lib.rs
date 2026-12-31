//! Pictures shared live with other programs, both ways: a source read like
//! a camera (`ShareReader`), and pictures of softlight sent as a source
//! other programs see (`Broadcast`). Two ways (`Way`):
//!
//! - NDI, over the network or on the same computer (`ndi`). It is not free
//!   software: softlight neither ships it nor needs it. Its runtime is
//!   looked for while softlight runs, where NDI's own installer puts it.
//! - between programs of the same computer, with what its system has:
//!   Spout on Windows (`spout`), Syphon on a Mac (`syphon`), nothing on
//!   Linux. A show says « the programs of this computer », not which of the
//!   two: made on a Mac, it works on a PC.
//!
//! What a computer lacks is said in a few French words, and nothing else
//! changes.
//!
//! Each way gives an `Outlet` and an `Inlet` (`port`), used by one thread of
//! its own; `broadcast` and `reader` are those threads. The `unsafe` code
//! of softlight is all in this crate, in the files `Cargo.toml` names: what
//! comes from other programs is checked there (sizes, pointers).
//!
//! No call from the window's thread waits. `sources` waits, and says so.
//!
//! NDI is a registered trademark of Vizrt NDI AB.

mod broadcast;
#[doc(hidden)]
#[cfg(feature = "fake")]
pub mod fake;
mod ndi;
mod port;
mod reader;
mod spout;
#[cfg(target_os = "macos")]
mod syphon;

use sl_video::LiveWay;

pub use broadcast::{Broadcast, BroadcastState, Ending, Shot};
pub use ndi::Ndi;
pub use port::Order;
pub use reader::{ShareReader, sources_of};
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub use syphon::stages as syphon_stages;

/// Where to get what NDI needs, for the user.
pub const WHERE: &str = "ndi.video";

/// What programs of this computer share pictures with; `None`: its system
/// has nothing for it.
pub const LOCAL: Option<&str> = if cfg!(windows) {
    Some("Spout")
} else if cfg!(target_os = "macos") {
    Some("Syphon")
} else {
    None
};

/// A way pictures are shared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Way {
    Ndi,
    /// Between programs of this computer (`LOCAL`).
    Local,
}

impl Way {
    pub const ALL: [Self; 2] = [Self::Ndi, Self::Local];

    /// Its name here.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match (self, LOCAL) {
            (Self::Ndi, _) => "NDI",
            (Self::Local, Some(name)) => name,
            (Self::Local, None) => "Spout / Syphon",
        }
    }

    /// Whether this computer's system has it (NDI may still have to be
    /// installed).
    #[must_use]
    pub const fn exists_here(self) -> bool {
        match self {
            Self::Ndi => true,
            Self::Local => LOCAL.is_some(),
        }
    }

    /// The way of a live input; `None` for one that is plugged in.
    #[must_use]
    pub const fn of(live: LiveWay) -> Option<Self> {
        match live {
            LiveWay::Plugged => None,
            LiveWay::Ndi => Some(Self::Ndi),
            LiveWay::Local => Some(Self::Local),
        }
    }

    #[must_use]
    pub const fn live(self) -> LiveWay {
        match self {
            Self::Ndi => LiveWay::Ndi,
            Self::Local => LiveWay::Local,
        }
    }

    /// The sources there are, by name, in order; else why there can be none.
    /// Waits for them to answer: never on the window's thread.
    ///
    /// # Errors
    /// This way is not installed, or cannot be used here.
    pub fn sources(self) -> Result<Vec<String>, String> {
        match self {
            Self::Ndi => sources_of(&Ndi::here()?),
            Self::Local => local::sources(),
        }
    }

    /// A new source of softlight.
    fn outlet(self, name: &str) -> Result<Box<dyn port::Outlet>, String> {
        match self {
            Self::Ndi => ndi::outlet(&Ndi::here()?, name),
            Self::Local => local::outlet(name),
        }
    }

    /// What reads the source of that name.
    fn inlet(self, source: &str) -> Result<Box<dyn port::Inlet>, String> {
        match self {
            Self::Ndi => ndi::inlet(&Ndi::here()?, source),
            Self::Local => local::inlet(source),
        }
    }
}

#[cfg(windows)]
use spout as local;
#[cfg(target_os = "macos")]
use syphon as local;

/// Systems that have neither Spout nor Syphon.
#[cfg(not(any(windows, target_os = "macos")))]
mod local {
    use crate::port::{Inlet, Outlet};

    const NONE_HERE: &str = "Spout est fait pour Windows et Syphon pour Mac : utilise NDI";

    pub fn sources() -> Result<Vec<String>, String> {
        Err(NONE_HERE.to_owned())
    }

    pub fn outlet(_name: &str) -> Result<Box<dyn Outlet>, String> {
        Err(NONE_HERE.to_owned())
    }

    pub fn inlet(_source: &str) -> Result<Box<dyn Inlet>, String> {
        Err(NONE_HERE.to_owned())
    }
}
