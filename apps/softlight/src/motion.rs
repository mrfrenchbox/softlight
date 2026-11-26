//! Moving heads as fast as they really are. Each fixture type has a top
//! speed for pan and for tilt (`limits.rs`, saved per type in `table.rs`):
//! tempo effects on pan and tilt are slowed to what the motor can follow
//! (`fit.rs`, « Adapter à la lyre »), the « Vitesse P/T » channel stays at
//! its fastest while they run unless the user set it, and the plan draws
//! each head where its motor would be (`motors.rs`), not where the DMX
//! asks it to be.
//!
//! `show_ops.rs` and `show_tick.rs` tie them to the show: `Show::update`
//! adapts the effects and moves the motors on every tick (window frame or
//! playback thread, under the application's lock), keeping what it needs
//! from one tick to the next in `live.rs` and `cycles.rs`; the inspector's
//! controls are in `ui.rs`.

pub mod cycles;
pub mod fit;
pub mod limits;
pub mod live;
pub mod motors;
pub mod ramps;
mod show_ops;
mod show_tick;
pub mod table;
pub mod ui;

pub use table::MotionTable;

#[cfg(test)]
pub mod testing;

/// What GDTF files read in the add dialog said of the movement, saved for
/// the types that now have fixtures on the canvas; files only browsed
/// stay waiting (`live::Runtime::pending`). Called once fixtures are added
/// (`patch_bridge::add`), on the window's thread.
pub fn adopt_pending(show: &mut crate::model::Show, patch: &sl_show::Patch) {
    if show.motion_live.pending.is_empty() {
        return;
    }
    let type_of: std::collections::HashMap<u32, usize> = patch.fixtures.iter().map(|f| (f.id.0, f.fixture_type)).collect();
    let used: Vec<(&str, &str)> = show
        .elements
        .iter()
        .filter_map(|e| type_of.get(&e.fixture?))
        .filter_map(|t| patch.types.get(*t))
        .map(|t| (t.manufacturer.as_str(), t.name.as_str()))
        .collect();
    let (taken, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut show.motion_live.pending).into_iter().partition(|(maker, model, _)| used.contains(&(maker.as_str(), model.as_str())));
    for (maker, model, read) in taken {
        show.motion.learn_file(&maker, &model, &read);
    }
    show.motion_live.pending = waiting;
}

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
