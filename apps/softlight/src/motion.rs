//! Moving heads as fast as they really are. Each fixture type has a top
//! speed for pan and for tilt (`limits.rs`, saved per type in `table.rs`):
//! tempo effects on pan and tilt are slowed to what the motor can follow
//! (`fit.rs`, « Adapter à la lyre »), the « Vitesse P/T » channel stays at
//! its fastest while they run unless the user set it, and the plan draws
//! each head where its motor would be (`motors.rs`), not where the DMX
//! asks it to be.
//!
//! `show_ops.rs` ties them to the show: `Show::update` adapts the effects
//! and moves the motors on every tick (window frame or playback thread,
//! under the application's lock); the inspector's controls are in `ui.rs`.

pub mod fit;
pub mod limits;
pub mod motors;
mod show_ops;
pub mod table;
pub mod ui;

pub use table::MotionTable;

/// The value « Adapter à la lyre » takes when a show file does not say:
/// on, for new effects and for those saved before it existed.
#[must_use]
pub const fn adapt_by_default() -> bool {
    true
}

/// Whether an effect adapts (then the show file need not say it).
#[must_use]
#[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` passes a reference
pub const fn is_adapting(adapt: &bool) -> bool {
    *adapt
}
