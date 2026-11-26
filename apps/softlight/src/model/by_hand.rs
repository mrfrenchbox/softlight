//! Settings held by hand: set by a MIDI controller since the last scene
//! change. They are part of the live state like any other change, but
//! pass over the cues and the scene's timeline (the spec's priority
//! rule: what is set by hand comes right after the blackout and the
//! master), until they are released: a scene launched (Go included),
//! « Revenir à la scène » on what is selected, or the setting's surface
//! gone. Kept as the settings' names only (`Show::by_hand`), never saved;
//! their values are the live state's.
//!
//! `set_by_hand` is called by the tick that applies MIDI input (through
//! `Show::set_from_controller`, `noted.rs`); `apply_by_hand` by
//! `Show::update` at every tick.

use super::*;

impl Show {
    /// Sets a setting as a controller does: in the live state, held over
    /// the cues and the timeline until it is released.
    pub fn set_by_hand(&mut self, setting: Setting, value: Value) {
        self.live.set(setting, value);
        self.by_hand.insert(setting);
    }

    /// Whether `setting` is held by hand.
    #[must_use]
    pub fn held_by_hand(&self, setting: Setting) -> bool {
        self.by_hand.contains(&setting)
    }

    /// The number a setting has before tempo effects move it: what a
    /// controller's fader is compared with, and an encoder steps from.
    /// A setting held by hand has the live state's value at once, so
    /// several steps of one tick add up.
    #[must_use]
    pub fn base_number(&self, setting: Setting) -> Option<f32> {
        let state = if self.held_by_hand(setting) { &self.live } else { &self.base_output };
        match state.get(setting).cloned().unwrap_or_else(|| self.current_value(setting)) {
            Value::Number(value) => Some(value),
            Value::Flag(on) => Some(f32::from(u8::from(on))),
            _ => None,
        }
    }

    /// Writes the held settings, as they are in the live state, over
    /// `out` (after the cues).
    pub(super) fn apply_by_hand(&self, out: &mut State) {
        for setting in &self.by_hand {
            if let Some(value) = self.live.get(*setting) {
                out.set(*setting, value.clone());
            }
        }
    }

    /// Lets go of the held settings `concerned` picks.
    pub(super) fn release_by_hand(&mut self, concerned: impl Fn(Setting) -> bool) {
        self.by_hand.retain(|setting| !concerned(*setting));
    }

    /// A layer moved or went: the held settings follow (`rebound` gives
    /// the new one, `None` drops it).
    pub(super) fn rebind_by_hand(&mut self, rebound: impl Fn(Setting) -> Option<Setting>) {
        self.by_hand = self.by_hand.iter().filter_map(|setting| rebound(*setting)).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show() -> Show {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        show.scenes.clear();
        show.cues.clear();
        show.active_cues.clear();
        show.current_scene = None;
        show.live = State::default();
        show
    }

    /// A cue that lights fixture 0 to `level`.
    fn cue(level: f32) -> Cue {
        let mut state = State::default();
        state.set(Setting::FixtureIntensity(0), Value::Number(level));
        Cue { name: "Flash".to_owned(), state, timeline: Timeline::default() }
    }

    fn intensity(show: &Show) -> f32 {
        show.output.number(Setting::FixtureIntensity(0), 0.0)
    }

    #[test]
    fn what_a_controller_sets_passes_over_a_running_cue() {
        let mut show = show();
        show.cues.push(cue(1.0));
        show.toggle_cue(0);
        show.update(1.0);
        assert!((intensity(&show) - 1.0).abs() < 1e-6, "the cue plays");
        show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.25));
        show.update(1.02);
        assert!((intensity(&show) - 0.25).abs() < 1e-6, "the fader wins over the cue");
        assert!(show.held_by_hand(Setting::FixtureIntensity(0)));
        assert_eq!(show.origin(Setting::FixtureIntensity(0)), Origin::ByHand);
    }

    #[test]
    fn a_scene_change_or_revert_lets_go() {
        let mut show = show();
        show.cues.push(cue(1.0));
        show.toggle_cue(0);
        show.store_scene();
        show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.25));
        show.launch_scene(0);
        show.update(1.0);
        assert!(!show.held_by_hand(Setting::FixtureIntensity(0)), "the scene launched released it");
        show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.4));
        show.selection.insert(0);
        show.focus = Focus::Fixtures;
        show.revert_selection();
        assert!(!show.held_by_hand(Setting::FixtureIntensity(0)));
        // Another held setting, not selected, stays held.
        show.set_by_hand(Setting::FixtureIntensity(3), Value::Number(0.4));
        show.revert_selection();
        assert!(show.held_by_hand(Setting::FixtureIntensity(3)));
    }

    #[test]
    fn held_settings_follow_their_surface() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        show.set_by_hand(Setting::SurfaceOpacity(1), Value::Number(0.5));
        show.swap_surfaces(0, 1);
        assert!(show.held_by_hand(Setting::SurfaceOpacity(0)));
        show.delete_surface(0);
        assert!(!show.by_hand.iter().any(|s| surface_of(*s).is_some()), "its surface is gone");
    }
}
