//! softlight's show model, with no interface and no I/O: fixture types,
//! the patch, the values set on fixtures, and their rendering to DMX
//! frames. The show changes only through checked commands, which can all
//! be undone.

pub mod builtin;
pub mod fixture_type;
pub mod patch;
pub mod render;
pub mod show;

pub use fixture_type::{Attribute, FixtureType, Mode, Resolution};
pub use patch::{Address, Fixture, FixtureId, Patch, PatchError};
pub use render::Values;
pub use show::{Command, Show};
