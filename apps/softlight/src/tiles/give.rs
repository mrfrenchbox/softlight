//! Giving a tile's changes to the show, as a hand on the inspector does:
//! each setting set by hand (over the cues until a scene is launched or
//! « Revenir à la scène », `model/by_hand.rs`), so the history makes the
//! click one step to undo, and « Mémoriser » or « Nouvelle cue avec ces
//! réglages » store it like any setting.
//!
//! Movements never jump (`motion/ramps.rs`): one started where nothing
//! moved grows from nothing (a movement a cue already plays does not dip);
//! one changed while it plays blends into the new one; one stopped
//! shrinks to nothing. A stopped movement that a running cue, or the
//! scene's or a cue's timeline, still plays is held still by a movement
//! without swing, so « Stop mouvement » always stops.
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
                if let Value::Effect(new) = &value {
                    match show.output.effect(setting).filter(|fx| fx.size > 0.0) {
                        None => show.motion_live.ramps.rise(setting, now),
                        Some(old) if old != *new => show.motion_live.ramps.cross(setting, now),
                        Some(_) => {}
                    }
                }
                show.set_by_hand(setting, value);
            }
            None => stop(show, setting, now),
        }
    }
}

/// Stops the movement of `setting`, smoothly, whatever plays it.
fn stop(show: &mut Show, setting: Setting, now: f64) {
    let playing = show.output.effect(setting).or_else(|| show.live.effect(setting)).filter(|fx| fx.size > 0.0);
    if playing.is_some() {
        show.motion_live.ramps.fall(setting, now);
    }
    show.unset_by_hand(setting);
    if let Some(fx) = playing.filter(|_| still_played(show, setting)) {
        show.set_by_hand(setting, Value::Effect(AttributeEffect { size: 0.0, ..fx }));
    }
}

/// Whether something but the live state plays `setting`: a running cue
/// (its settings or its timeline), or the current scene's timeline.
fn still_played(show: &Show, setting: Setting) -> bool {
    let in_cue = show.active_cues.iter().filter_map(|(c, _)| show.cues.get(*c)).any(|cue| cue.state.contains(setting) || cue.timeline.lanes.iter().any(|l| l.setting == setting));
    let in_scene = show.current_scene.and_then(|i| show.scenes.get(i)).is_some_and(|scene| scene.timeline.lanes.iter().any(|l| l.setting == setting));
    in_cue || in_scene
}
