//! softlight's show model, with no interface and no I/O: fixture types,
//! the patch, the values set on fixtures, where the universes are sent,
//! and their rendering to DMX frames. The show changes only through
//! checked commands.
//!
//! Everything runs on the window's thread and nothing blocks. The window
//! keeps one `Show` (its `patch` field, `apps/softlight/src/main.rs`) and
//! applies commands to it on user actions (patch view, add dialog,
//! Interfaces view); `render::render` runs on each of its frames
//! (`apps/softlight/src/patch_bridge.rs`). `sl-store` saves and reads
//! `ShowData`; `sl-gdtf` builds `FixtureType`s from GDTF files.

pub mod builtin;
pub mod cell_lights;
pub mod command;
pub mod dimmers;
pub mod fixture_type;
pub mod functions;
pub mod lasers;
pub mod outputs;
pub mod patch;
pub mod render;
pub mod show;

pub use cell_lights::{CellLight, CellLights};
pub use command::Command;
pub use fixture_type::{Attribute, CMY_FLAGS, FixtureType, Mode, Resolution};
pub use lasers::Lasers;
pub use outputs::OutputSettings;
pub use patch::{Address, Fixture, FixtureId, Patch, PatchError, Position, in_a_row};
pub use render::Values;
pub use show::{Show, ShowData};
