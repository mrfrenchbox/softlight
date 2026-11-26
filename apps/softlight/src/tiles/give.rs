//! Giving a tile's changes to the show, as a hand on the inspector does:
//! each setting set by hand (over the cues until a scene is launched or
//! « Revenir à la scène », `model/by_hand.rs`), so the history makes the
//! click one step to undo, and « Mémoriser » or « Nouvelle cue avec ces
//! réglages » store it like any setting. A movement started grows from
//! nothing and one stopped shrinks to nothing (`motion/ramps.rs`); one
//! that a running cue still plays is held still by a movement without
//! swing, so « Stop mouvement » always stops.
//!
//! Called by the Palettes panel on a click, on the window's thread, under
//! the application's lock.

use super::Change;
use crate::fixtures::AttributeEffect;
use crate::model::Show;
use crate::state::{Setting, Value};

/// Gives `changes` to the show, by hand.
pub fn give(show: &mut Show, changes: Vec<Change>) {
    let now = show.now;
    for (setting, value) in changes {
        match value {
            Some(value) => {
                let starts = matches!(value, Value::Effect(_)) && show.live.effect(setting).is_none_or(|fx| fx.size <= 0.0);
                if starts {
                    show.motion_live.ramps.rise(setting, now);
                }
                show.set_by_hand(setting, value);
            }
            None => stop(show, setting, now),
        }
    }
}

/// Stops the movement of `setting`, smoothly.
fn stop(show: &mut Show, setting: Setting, now: f64) {
    let playing = show.output.effect(setting).or_else(|| show.live.effect(setting));
    if let Some(fx) = playing.filter(|fx| fx.size > 0.0) {
        show.motion_live.ramps.fall(setting, fx, now);
    }
    show.unset_by_hand(setting);
    if let Some(fx) = playing.filter(|_| in_running_cue(show, setting)) {
        show.set_by_hand(setting, Value::Effect(AttributeEffect { size: 0.0, ..fx }));
    }
}

/// Whether a running cue holds `setting`.
fn in_running_cue(show: &Show, setting: Setting) -> bool {
    show.active_cues.iter().any(|(c, _)| show.cues.get(*c).is_some_and(|cue| cue.state.contains(setting)))
}
