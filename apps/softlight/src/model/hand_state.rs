//! What a controller gives back: a Flash, or the second press of a
//! Toggle, puts a setting back as it was before the first press, held by
//! hand or not (`HandState`, `give_back`). Nothing is given back when the
//! setting changed meanwhile (a scene launched, another control moved
//! it): what came later wins. `number_beneath` says what a setting would
//! be if nothing held it: the live value under the scene's timeline and
//! the running cues, so a Toggle knows whether letting go turns the light
//! the way it was asked.
//!
//! Called by the tick that applies MIDI input (`crate::midi`), under the
//! application's lock. Kept apart from `by_hand.rs`, which only sets and
//! lets go of held settings.

use super::*;

/// A setting as it was before a controller changed it for a moment.
#[derive(Debug, Clone, PartialEq)]
pub struct HandState {
    /// The setting.
    pub setting: Setting,
    /// Its live value then (`None`: not set).
    value: Option<Value>,
    /// Whether a controller held it then.
    held: bool,
}

impl HandState {
    /// The live value it had (`None`: not set).
    #[must_use]
    pub const fn value(&self) -> Option<&Value> {
        self.value.as_ref()
    }
}

impl Show {
    /// `setting` as it is now, to give back later.
    #[must_use]
    pub fn hand_state(&self, setting: Setting) -> HandState {
        HandState { setting, value: self.live.get(setting).cloned(), held: self.held_by_hand(setting) }
    }

    /// Puts `state` back, if its setting is still as the controller left
    /// it (held, live value `left`). Returns whether it was given back.
    pub fn give_back(&mut self, state: &HandState, left: &Value) -> bool {
        if !self.held_by_hand(state.setting) || self.live.get(state.setting) != Some(left) {
            return false;
        }
        match &state.value {
            Some(value) => self.live.set(state.setting, value.clone()),
            None => self.live.remove(state.setting),
        }
        if !state.held {
            self.release_by_hand(|s| s == state.setting);
        }
        // Playing, not a step of the undo history (`noted.rs`).
        self.note_given_back(state.setting);
        true
    }

    /// Whether `setting` is held with live value `left` (what a
    /// controller left it at).
    #[must_use]
    pub fn left_by_hand(&self, setting: Setting, left: &Value) -> bool {
        self.held_by_hand(setting) && self.live.get(setting) == Some(left)
    }

    /// The number `setting` would have with `live` as its live value and
    /// nothing holding it: that value, then the current scene's timeline,
    /// the big timeline in place,
    /// then each running cue (its state, then its timeline). Fades and
    /// tempo effects are left out: they pass.
    #[must_use]
    pub fn number_beneath(&self, setting: Setting, live: Option<&Value>) -> f32 {
        let mut found = live.cloned();
        if let Some(scene) = self.current_scene.and_then(|i| self.scenes.get(i)) {
            found = timeline_value(&scene.timeline, self.beat_clock - self.scene_started, setting).or(found);
        }
        if let Some((timeline, at)) = self.timeline_out() {
            found = timeline.evaluate(at).get(setting).cloned().or(found);
        }
        for (index, started) in &self.active_cues {
            let Some(cue) = self.cues.get(*index) else { continue };
            found = cue.state.get(setting).cloned().or(found);
            found = timeline_value(&cue.timeline, self.beat_clock - started, setting).or(found);
        }
        match found {
            Some(Value::Number(value)) => value,
            Some(Value::Flag(on)) => f32::from(u8::from(on)),
            _ => self.unset_number(setting),
        }
    }

    /// The number a setting has when nothing sets it.
    fn unset_number(&self, setting: Setting) -> f32 {
        match setting {
            Setting::FixtureIntensity(_) => 0.0,
            Setting::Attr(fixture, attribute) => self.attr_default(fixture, attribute),
            Setting::SurfaceAdjust(_, adjust) => adjust.neutral(),
            Setting::MediaParam(media, key) => self.library.get(media).map_or(0.0, |m| m.defaults.number(key.index())),
            Setting::SurfaceParam(surface, key) => self.base_output.media(Setting::SurfaceMedia(surface)).map_or(0.0, |m| self.media_params(m).number(key.index())),
            _ => 1.0,
        }
    }
}

/// What `timeline` gives `setting` after `beats`, if it animates it.
fn timeline_value(timeline: &Timeline, beats: f64, setting: Setting) -> Option<Value> {
    if !timeline.animates(setting) {
        return None;
    }
    // A position in a timeline: a few hundred beats at most.
    #[allow(clippy::cast_possible_truncation)]
    let (beat, _) = timeline.position(beats.max(0.0) as f32);
    timeline.evaluate(beat).get(setting).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT: Setting = Setting::FixtureIntensity(0);

    fn show() -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.elements = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux")).elements;
        show.update(0.0);
        show
    }

    fn cue(level: f32) -> Cue {
        let mut state = State::default();
        state.set(LIGHT, Value::Number(level));
        Cue { name: "Cue".to_owned(), state, timeline: Timeline::default(), trigger: Default::default(), cell: None }
    }

    #[test]
    fn a_setting_is_given_back_as_it_was_held_or_not() {
        let mut show = show();
        show.live.set(LIGHT, Value::Number(0.3));
        let before = show.hand_state(LIGHT);
        show.set_by_hand(LIGHT, Value::Number(1.0));
        assert!(show.left_by_hand(LIGHT, &Value::Number(1.0)));
        assert!(show.give_back(&before, &Value::Number(1.0)));
        assert_eq!(show.live.get(LIGHT), Some(&Value::Number(0.3)));
        assert!(!show.held_by_hand(LIGHT), "it was not held before: let go");
        // Held before (a fader at 0.6): held again at 0.6.
        show.set_by_hand(LIGHT, Value::Number(0.6));
        let before = show.hand_state(LIGHT);
        show.set_by_hand(LIGHT, Value::Number(1.0));
        assert!(show.give_back(&before, &Value::Number(1.0)));
        assert!(show.held_by_hand(LIGHT) && show.live.get(LIGHT) == Some(&Value::Number(0.6)));
        // Not set before: unset again.
        let unset = show.hand_state(Setting::FixtureIntensity(1));
        show.set_by_hand(Setting::FixtureIntensity(1), Value::Number(1.0));
        assert!(show.give_back(&unset, &Value::Number(1.0)));
        assert!(!show.live.contains(Setting::FixtureIntensity(1)));
    }

    #[test]
    fn what_changed_meanwhile_is_not_given_back() {
        let mut show = show();
        show.store_scene();
        let before = show.hand_state(LIGHT);
        show.set_by_hand(LIGHT, Value::Number(1.0));
        show.launch_scene(0);
        assert!(!show.give_back(&before, &Value::Number(1.0)), "a scene took over");
        show.set_by_hand(LIGHT, Value::Number(1.0));
        show.set_by_hand(LIGHT, Value::Number(0.4));
        assert!(!show.give_back(&before, &Value::Number(1.0)), "another control moved it");
        assert_eq!(show.live.get(LIGHT), Some(&Value::Number(0.4)));
    }

    #[test]
    fn the_value_beneath_is_the_cue_s_over_the_live_one() {
        let mut show = show();
        assert!(show.number_beneath(LIGHT, None).abs() < 1e-6, "an intensity rests at 0");
        assert!((show.number_beneath(LIGHT, Some(&Value::Number(0.7))) - 0.7).abs() < 1e-6);
        show.cues.push(cue(0.9));
        show.toggle_cue(0);
        assert!((show.number_beneath(LIGHT, Some(&Value::Number(0.2))) - 0.9).abs() < 1e-6, "the cue passes over the live value");
        assert!((show.number_beneath(Setting::SurfaceOpacity(0), None) - 1.0).abs() < 1e-6, "an opacity rests at 1");
    }
}
