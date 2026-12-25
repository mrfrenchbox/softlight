//! What a button lends and gives back. The rule, never surprising in a
//! show:
//! - a **Flash** gives back, when released, exactly what was there before
//!   it was pressed: the cue's or the scene's value comes back, or the
//!   value a fader held, never a 0 held over everything;
//! - a **Toggle**'s next press gives back what was there before its first
//!   press when that is on the side asked (on or off); otherwise it holds
//!   the side asked (100 % or 0), so « off » always means off, whatever a
//!   cue started underneath meanwhile;
//! - nothing is given back when it changed meanwhile (a scene launched,
//!   another control or the mouse moved it): what came later wins.
//!
//! Used by `input.rs`, in the tick, under the application's lock.

use super::targets::{Drives, MAX_FADE};
use crate::model::{HandState, Show, attr_setting};
use crate::state::{Setting, Value};

/// What a target was before a button changed it.
#[derive(Debug, Clone, PartialEq)]
pub enum Before {
    /// Each setting it drives, as it was.
    Settings(Vec<HandState>),
    /// The master.
    Master(f32),
    /// The blackout.
    Blackout(bool),
    /// The video switch.
    Video(bool),
    /// A scene's fade time, in seconds.
    Fade(f32),
}

/// What a button lent: the target, what it was before, and what the
/// button left it at (0 to 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Lent {
    pub drives: Drives,
    pub before: Before,
    pub left: f32,
}

impl Lent {
    /// Lends `drives`: notes what it is, then sets it to `left`. `None`
    /// for a moment (a scene, a cue, Go, Tap), which lends nothing.
    pub fn take(show: &mut Show, drives: &Drives, left: f32) -> Option<Self> {
        let before = before(show, drives)?;
        drives.set_unit(show, left);
        Some(Self { drives: drives.clone(), before, left })
    }

    /// Whether the target is still as the button left it.
    #[must_use]
    pub fn still_left(&self, show: &Show) -> bool {
        match &self.before {
            Before::Settings(states) => states.iter().all(|state| show.left_by_hand(state.setting, &Value::Number(self.left))),
            Before::Master(_) => (show.master - self.left).abs() < f32::EPSILON,
            Before::Blackout(_) => show.blackout == (self.left >= 0.5),
            Before::Video(_) => show.video_on == (self.left >= 0.5),
            Before::Fade(_) => fade(show, &self.drives).is_some_and(|fade| (fade - self.left * MAX_FADE).abs() < f32::EPSILON),
        }
    }

    /// Gives back what was there before, where nothing changed it since.
    pub fn give_back(&self, show: &mut Show) {
        match &self.before {
            Before::Settings(states) => {
                for state in states {
                    show.give_back(state, &Value::Number(self.left));
                }
            }
            _ if !self.still_left(show) => {}
            Before::Master(master) => show.master = *master,
            Before::Blackout(on) => show.blackout = *on,
            Before::Video(on) => show.video_on = *on,
            Before::Fade(seconds) => {
                if let Drives::SceneFade(index) = self.drives {
                    // Playing, not a step of the undo history.
                    show.set_fade_from_controller(index, *seconds);
                }
            }
        }
    }

    /// Whether what it gives back would be on (half or more), cues and
    /// timelines included.
    #[must_use]
    pub fn on_beneath(&self, show: &Show) -> bool {
        match &self.before {
            Before::Settings(states) => states.first().is_some_and(|state| show.number_beneath(state.setting, state.value()) >= 0.5),
            Before::Master(master) => *master >= 0.5,
            Before::Blackout(on) | Before::Video(on) => *on,
            Before::Fade(seconds) => *seconds / MAX_FADE >= 0.5,
        }
    }
}

/// What `drives` is now, to give back later.
fn before(show: &Show, drives: &Drives) -> Option<Before> {
    let states = |settings: Vec<Setting>| Before::Settings(settings.into_iter().map(|s| show.hand_state(s)).collect());
    Some(match drives {
        Drives::Setting(setting) => states(vec![*setting]),
        Drives::Attribute { attribute, fixtures } => states(fixtures.iter().map(|f| attr_setting(*f, *attribute)).collect()),
        Drives::Master => Before::Master(show.master),
        Drives::Blackout => Before::Blackout(show.blackout),
        Drives::Video => Before::Video(show.video_on),
        Drives::SceneFade(_) => Before::Fade(fade(show, drives)?),
        Drives::Go | Drives::Tap | Drives::Scene(_) | Drives::Cue(_) | Drives::TimelinePlay | Drives::TimelineStop | Drives::LaserCut => return None,
    })
}

/// A scene's fade time, in seconds.
fn fade(show: &Show, drives: &Drives) -> Option<f32> {
    let Drives::SceneFade(index) = drives else { return None };
    show.scenes.get(*index).map(|scene| scene.fade)
}

/// What a toggle's press does: gives back what was there before its
/// first press when that is on the side asked, otherwise holds that side
/// (see the module's header). `lent` is what the toggle lent so far.
pub fn toggle(show: &mut Show, drives: &Drives, lent: Option<Lent>) -> Option<Lent> {
    let on = !drives.is_on(show);
    let side = if on { 1.0 } else { 0.0 };
    match lent {
        Some(lent) if lent.drives == *drives && lent.still_left(show) => {
            if lent.on_beneath(show) == on {
                lent.give_back(show);
                None
            } else {
                drives.set_unit(show, side);
                Some(Lent { left: side, ..lent })
            }
        }
        _ => Lent::take(show, drives, side),
    }
}
