//! Settings held by hand: set by a MIDI controller, or by a gesture in
//! the inspector (a slider, a swatch, a list, a switch, a tempo effect,
//! a video's playback, the group panel), since the last scene change.
//! What a surface plays (its media and its effects, chosen, dropped or
//! given to a group) is not held: a cue that brings another video or a
//! logo must still show over it (a test of the video player says so). They
//! are part of the live state like any other
//! change, but pass over the cues and the scene's timeline (the spec's
//! priority rule, 4.9, rule 2: what is set by hand in the inspector or at
//! a controller comes right after the blackout and the master), until they
//! are released: a scene launched (Go included), « Revenir à la scène » on
//! what the inspector shows, a lane made for the setting in the timeline
//! editor (« Animer un réglage »: the animation is then seen at once), or
//! the setting's surface gone. Kept as the settings' names only
//! (`Show::by_hand`), never saved; their values are the live state's.
//!
//! `set_by_hand` is called by the tick that applies MIDI input (through
//! `Show::set_from_controller`, `noted.rs`) and by the panels on the
//! user's gestures, on the window's thread; `apply_by_hand` by
//! `Show::update` at every tick.

use super::*;

impl Show {
    /// Sets a setting by hand, as a controller or the inspector does: in
    /// the live state, held over the cues and the timeline until it is
    /// released.
    pub fn set_by_hand(&mut self, setting: Setting, value: Value) {
        self.note_hand_color(setting, &value);
        self.live.set(setting, value);
        self.by_hand.insert(setting);
        // A hand at work: the « Enchaînement auto » waits.
        self.auto_taken_over();
    }

    /// Takes a setting out of the live state by hand (a tempo effect
    /// stopped, a media's own settings taken back): it is no longer held,
    /// so what the cues and the timeline give it shows again.
    pub fn unset_by_hand(&mut self, setting: Setting) {
        self.live.remove(setting);
        self.by_hand.remove(&setting);
    }

    /// How many of the settings cue `index` holds are held by hand, and so
    /// pass over it.
    #[must_use]
    pub fn held_over_cue(&self, index: usize) -> usize {
        self.cues.get(index).map_or(0, |cue| cue.state.iter().filter(|(s, _)| self.by_hand.contains(s)).count())
    }

    /// What the status bar says when cue `index` was just started and
    /// some of its settings are held by hand: it does not show there.
    #[must_use]
    pub fn covered_cue_note(&self, index: usize) -> Option<String> {
        let held = self.held_over_cue(index);
        let cue = self.cues.get(index).filter(|_| held > 0 && self.cue_running(index))?;
        Some(format!("Cue « {} » : {held} réglage(s) tenu(s) à la main passent devant elle (« Revenir à la scène » pour les relâcher)", cue.name))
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
        Cue { name: "Flash".to_owned(), state, timeline: Timeline::default(), trigger: Default::default(), cell: None }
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
    fn what_the_inspector_sets_passes_over_a_running_cue_until_released() {
        let mut show = show();
        show.cues.push(cue(1.0));
        show.store_scene();
        show.toggle_cue(0);
        let row = crate::inspector_fixtures::rules::Row { attribute: crate::fixtures::Attribute::Dimmer, having: vec![0] };
        crate::inspector_fixtures::rules::set_value(&mut show, &row, 0.3);
        show.update(1.0);
        assert!((intensity(&show) - 0.3).abs() < 1e-6, "the slider wins over the cue");
        assert_eq!(show.held_over_cue(0), 1);
        show.selection.insert(0);
        show.focus = Focus::Fixtures;
        show.revert_selection();
        show.update(1.02);
        assert!((intensity(&show) - 1.0).abs() < 1e-6, "« Revenir à la scène »: the cue again");
        crate::inspector_fixtures::rules::set_value(&mut show, &row, 0.3);
        show.launch_scene(0);
        assert!(!show.held_by_hand(Setting::FixtureIntensity(0)), "a scene launched lets go");
    }

    #[test]
    fn a_cue_bringing_a_logo_shows_over_a_media_dropped_on_its_surface() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let mut covering = State::default();
        covering.set(Setting::SurfaceMedia(0), Value::Media(Some(1)));
        show.cues.push(Cue { name: "Logo".to_owned(), state: covering, timeline: Timeline::default(), trigger: Default::default(), cell: None });
        show.toggle_cue(show.cues.len() - 1);
        show.set_surface_media(0, 3);
        let effect = show.library.iter().position(|m| m.category == Category::Effect).unwrap();
        show.set_surface_media(0, effect);
        show.update(1.0);
        assert_eq!(show.output.media(Setting::SurfaceMedia(0)), Some(1), "the cue's logo");
        assert!(!show.held_by_hand(Setting::SurfaceMedia(0)) && !show.held_by_hand(Setting::SurfaceEffects(0)));
        show.set_by_hand(Setting::SurfaceOpacity(0), Value::Number(0.4));
        show.unset_by_hand(Setting::SurfaceOpacity(0));
        assert!(!show.held_by_hand(Setting::SurfaceOpacity(0)) && !show.live.contains(Setting::SurfaceOpacity(0)));
    }

    #[test]
    fn revenir_a_la_scene_lets_go_of_a_surface_a_media_or_a_group() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let param = Setting::MediaParam(4, crate::state::ParamKey(0));
        show.set_by_hand(param, Value::Number(0.2));
        show.set_by_hand(Setting::SurfaceOpacity(1), Value::Number(0.2));
        show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.2));
        show.focus = Focus::Media(4);
        show.revert_selection();
        assert!(!show.held_by_hand(param));
        assert_eq!(show.live.get(param), show.scenes[0].state.get(param), "as the scene says");
        let group = show.groups.iter().position(|g| g.members.contains(&Member::Fixture(0))).unwrap();
        show.focus = Focus::Group(group);
        show.revert_selection();
        assert!(!show.held_by_hand(Setting::FixtureIntensity(0)));
        assert!(show.held_by_hand(Setting::SurfaceOpacity(1)), "not in that group");
        show.focus = Focus::Surface(1);
        show.revert_selection();
        assert!(!show.held_by_hand(Setting::SurfaceOpacity(1)));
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
