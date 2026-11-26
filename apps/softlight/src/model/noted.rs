//! What the undo history (`crate::history`) needs to know of the live
//! state, which two kinds of writers share.
//!
//! How `live` changes, precisely:
//! - The user's gestures on the screen write it: a slider, a swatch, a
//!   media dropped on a surface, the group panel, « Revenir à la scène »,
//!   adding, duplicating, moving or deleting a layer (its settings follow
//!   it). Those are steps of the history.
//! - Playing writes it, and is never a step: launching a scene (a click on
//!   its card, keys 1 to 9, Go, the palette, a MIDI pad) replaces the
//!   whole live state with the scene's and lets go of every hold
//!   (`launch_scene`); a MIDI controller sets one setting and holds it
//!   (`set_from_controller`), and its button gives it back as it was
//!   (`give_back`, `hand_state.rs`: a Flash released, a Toggle's second
//!   press). A controller may also move a scene's fade time
//!   (`set_fade_from_controller`), and a MIDI learn completed in the tick
//!   adds an assignment (`note_learned`): neither is a step.
//! - Opening a show starts it afresh, with a new history.
//! - Nothing else: cues, timelines, fades and tempo effects write
//!   `Show::output` only (`Show::update`), master and blackout act on the
//!   way out.
//!
//! The rule the history follows: undoing or redoing a step writes back
//! into `live` only the settings that step's own gesture changed, and
//! only while nothing playing has written them since. A scene launched
//! makes every older live change impossible to undo (it would make the
//! light jump back); a controller moving a setting does so for that
//! setting. The holds a gesture started or ended come and go with it;
//! every other hold, a controller's above all, is left as it is.
//!
//! To tell the user's changes from playing's, the live state as the
//! history last noted it (`Noted`) is kept here, and the playing writers
//! update it too, at once: what differs from it at the end of a gesture is
//! the gesture's own. They also note what they wrote (`Played`), which the
//! history takes at its next look to forget what can no longer be undone.
//!
//! Everything runs under the application's lock: the playing writers on
//! the window's thread or the playback thread (MIDI input, at every
//! tick), the history on the window's thread, a few times per gesture.

use super::*;

/// The live state and its holds as the history last noted them, kept up
/// to date by what plays.
#[derive(Debug, Clone, Default)]
pub(super) struct Noted {
    /// The live settings.
    live: State,
    /// The settings held by hand.
    held: BTreeSet<Setting>,
    /// What playing wrote since the history last looked.
    played: Played,
}

/// What playing wrote since the history last looked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Played {
    /// A scene was launched: the whole live state was replaced.
    pub launched: bool,
    /// Settings a MIDI controller set.
    pub settings: BTreeSet<Setting>,
    /// Scenes whose fade time a MIDI controller moved, by index.
    pub fades: BTreeSet<usize>,
    /// A MIDI learn completed: the assignments changed by themselves.
    pub learned: bool,
}

impl Played {
    /// Whether nothing played.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Show {
    /// Sets a setting as a MIDI controller does: held by hand
    /// (`set_by_hand`), and never a step of the undo history.
    pub fn set_from_controller(&mut self, setting: Setting, value: Value) {
        self.set_by_hand(setting, value.clone());
        self.noted.live.set(setting, value);
        self.noted.held.insert(setting);
        self.noted.played.settings.insert(setting);
    }

    /// Gives scene `index` the fade time a MIDI controller sets, in
    /// seconds; never a step of the undo history.
    pub fn set_fade_from_controller(&mut self, index: usize, fade: f32) {
        if let Some(scene) = self.scenes.get_mut(index) {
            scene.fade = fade;
            self.noted.played.fades.insert(index);
        }
    }

    /// A controller gave `setting` back as it was before its button
    /// (`Show::give_back`: a Flash released, a Toggle's second press): its
    /// live value and its hold are playing's, as they are now.
    pub(super) fn note_given_back(&mut self, setting: Setting) {
        match self.live.get(setting) {
            Some(value) => self.noted.live.set(setting, value.clone()),
            None => self.noted.live.remove(setting),
        }
        if self.by_hand.contains(&setting) {
            self.noted.held.insert(setting);
        } else {
            self.noted.held.remove(&setting);
        }
        self.noted.played.settings.insert(setting);
    }

    /// A gamepad changed `setting` some other way than one value
    /// (« Revenir à la scène » from its button): its live value and its
    /// hold are playing's, as they are now; never a step.
    pub fn note_from_controller(&mut self, setting: Setting) {
        self.note_given_back(setting);
    }

    /// A MIDI learn completed (in the tick that applies MIDI input): the
    /// assignment it made is not a step of the undo history.
    pub fn note_learned(&mut self) {
        self.noted.played.learned = true;
    }

    /// A scene was just launched (`launch_scene`): the live state and the
    /// holds are playing's, as they are now.
    pub(super) fn note_launch(&mut self) {
        self.noted.live = self.live.clone();
        self.noted.held = self.by_hand.clone();
        self.noted.played.launched = true;
    }

    /// The live state and its holds as the history last noted them, with
    /// what playing wrote since.
    #[must_use]
    pub fn noted_live(&self) -> (&State, &BTreeSet<Setting>) {
        (&self.noted.live, &self.noted.held)
    }

    /// The history has noted the live state and its holds as they are now.
    pub fn note_live(&mut self) {
        self.noted.live = self.live.clone();
        self.noted.held = self.by_hand.clone();
    }

    /// The history has noted the live state and its holds as `live` and
    /// `held` (as they were a moment ago, before the gesture now going on).
    pub fn note_live_as(&mut self, live: State, held: BTreeSet<Setting>) {
        self.noted.live = live;
        self.noted.held = held;
    }

    /// What playing wrote since the last time this was asked.
    pub fn take_played(&mut self) -> Played {
        std::mem::take(&mut self.noted.played)
    }

    /// The settings held by hand.
    #[must_use]
    pub const fn held(&self) -> &BTreeSet<Setting> {
        &self.by_hand
    }

    /// Holds a setting, or lets it go: an undone or redone gesture's own
    /// hold, put back as that gesture left it.
    pub fn set_held(&mut self, setting: Setting, held: bool) {
        if held {
            self.by_hand.insert(setting);
        } else {
            self.by_hand.remove(&setting);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show() -> Show {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        show.note_live();
        show
    }

    #[test]
    fn what_a_controller_sets_is_noted_as_played() {
        let mut show = show();
        show.set_from_controller(Setting::FixtureIntensity(2), Value::Number(0.3));
        assert!(show.held_by_hand(Setting::FixtureIntensity(2)));
        let (live, held) = show.noted_live();
        assert_eq!(live.get(Setting::FixtureIntensity(2)), Some(&Value::Number(0.3)), "not a change of the user's");
        assert!(held.contains(&Setting::FixtureIntensity(2)));
        let played = show.take_played();
        assert_eq!(played.settings, BTreeSet::from([Setting::FixtureIntensity(2)]));
        assert!(!played.launched);
        assert!(show.take_played().is_empty(), "taken once");
    }

    #[test]
    fn a_scene_launched_is_noted_whole() {
        let mut show = show();
        show.live.set(Setting::FixtureIntensity(0), Value::Number(0.9));
        show.launch_scene(3);
        assert_eq!(show.noted_live().0, &show.live);
        assert!(show.take_played().launched);
    }

    #[test]
    fn a_fade_time_moved_by_a_controller_is_noted() {
        let mut show = show();
        show.set_fade_from_controller(1, 4.0);
        show.set_fade_from_controller(99, 4.0);
        assert!((show.scenes[1].fade - 4.0).abs() < f32::EPSILON);
        assert_eq!(show.take_played().fades, BTreeSet::from([1]));
    }

    #[test]
    fn the_user_s_own_changes_are_not_noted() {
        let mut show = show();
        show.set_by_hand(Setting::SurfaceOpacity(0), Value::Number(0.2));
        assert_ne!(show.noted_live().0, &show.live);
        assert!(show.take_played().is_empty());
        show.set_held(Setting::SurfaceOpacity(0), false);
        assert!(!show.held_by_hand(Setting::SurfaceOpacity(0)));
    }
}
