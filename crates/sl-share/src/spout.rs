//! Spout: pictures shared between programs of the same Windows computer,
//! through the graphics card's memory. softlight speaks its protocol itself,
//! as the Spout SDK 2.007 does it (`THIRD_PARTY.md`), with nothing to
//! install:
//!
//! - a list of names in named memory, one block per sender that says where
//!   its picture is, and which one is « active » (`table`);
//! - the picture, a shared texture of the graphics card (`card`);
//! - a named lock held while the texture is read or written, and a named
//!   counter that says a new picture is there (`named`).
//!
//! The rest of the crate sees an `Outlet` and an `Inlet`, each used by one
//! thread.
//
// shortcut: softlight's pictures come from the graphics card, go through the
// computer's memory and back to the card. Copying from card to card would
// spare that, but asks for the drawing library's own Direct3D device.

#[cfg(windows)]
mod card;
#[cfg(windows)]
mod inlet;
#[cfg(windows)]
mod named;
#[cfg(windows)]
mod outlet;
#[cfg_attr(not(windows), allow(dead_code))] // tested on every system
mod table;

#[cfg(windows)]
pub use inlet::{inlet, sources};
#[cfg(windows)]
pub use outlet::outlet;
