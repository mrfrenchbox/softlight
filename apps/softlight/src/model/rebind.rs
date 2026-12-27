//! Settings that change places, or go, everywhere the show keeps them:
//! what plays (`rebind_playing`: the output, the fade, the live state and
//! what is held by hand) and what is kept (`rebind_stored`: every scene and
//! cue, all the timelines' curves and the MIDI assignments). Used when a
//! fixture's type or mode changed under it (`real_types::sync`) and when
//! fixtures are deleted (`fixture_ops.rs`); only what plays when a step is
//! undone or redone (`renumber.rs`): the rest is put back by the step
//! itself.
//!
//! Called on the window's thread or the playback thread, under the
//! application's lock, only when the patch or the list of fixtures changed.

use super::Show;
use crate::state::Setting;

impl Show {
    /// Moves every setting to the place `to` gives it, everywhere; `None`
    /// forgets it (see the module's header).
    pub fn rebind_settings(&mut self, to: impl Fn(Setting) -> Option<Setting>) {
        self.stop_recording();
        self.rebind_playing(&to);
        self.rebind_stored(&to);
    }

    /// The same for what plays only. A recording in progress is dropped,
    /// the places it noted being the old ones: written before by who wants
    /// it kept.
    pub(super) fn rebind_playing(&mut self, to: impl Fn(Setting) -> Option<Setting>) {
        self.recording = None;
        for state in [&mut self.live, &mut self.output, &mut self.base_output] {
            *state = state.rebound(&to);
        }
        if let Some((from, ..)) = &mut self.fade {
            *from = from.rebound(&to);
        }
        self.rebind_by_hand(&to);
    }

    /// The same for what is kept: scenes, cues, curves, MIDI assignments.
    pub(super) fn rebind_stored(&mut self, to: impl Fn(Setting) -> Option<Setting>) {
        for state in self.scenes.iter_mut().map(|s| &mut s.state).chain(self.cues.iter_mut().map(|c| &mut c.state)) {
            *state = state.rebound(&to);
        }
        for lanes in self.all_lanes_mut() {
            lanes.retain_mut(|lane| to(lane.setting).map(|setting| lane.setting = setting).is_some());
        }
        self.midi_map.rebind_settings(&to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Attribute;
    use crate::state::Value;

    #[test]
    fn a_setting_goes_to_its_new_place_everywhere_and_the_others_stay() {
        let mut show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
        let (gone, moved, to) = (Setting::Attr(0, Attribute::Extra1), Setting::Attr(0, Attribute::Extra2), Setting::Attr(0, Attribute::Extra3));
        let kept = Setting::Attr(1, Attribute::Extra1);
        for (setting, value) in [(gone, 0.3), (moved, 0.4), (kept, 0.5)] {
            show.set_by_hand(setting, Value::Number(value));
        }
        show.update(1.0);
        show.store_scene();
        let scene = show.scenes.len() - 1;
        for setting in [gone, moved, kept] {
            show.scenes[scene].timeline.set_key(setting, 1.0, Value::Number(0.9));
            show.cues[0].state.set(setting, Value::Number(0.8));
        }
        // A fade in progress from there, then settings held again.
        show.launch_scene(0);
        show.update(1.1);
        for (setting, value) in [(gone, 0.3), (moved, 0.4), (kept, 0.5)] {
            show.set_by_hand(setting, Value::Number(value));
        }
        show.rebind_settings(|s| if s == gone { None } else { Some(if s == moved { to } else { s }) });
        let (from, ..) = show.fade.as_ref().expect("still fading");
        let states = [&show.live, &show.output, &show.base_output, from, &show.scenes[scene].state, &show.cues[0].state];
        for (n, state) in states.into_iter().enumerate() {
            assert!(!state.contains(gone) && !state.contains(moved), "{n}");
            assert!(state.contains(to) && state.contains(kept), "{n}");
        }
        assert!(show.held_by_hand(to) && show.held_by_hand(kept) && !show.held_by_hand(moved) && !show.held_by_hand(gone));
        let lanes: Vec<Setting> = show.scenes[scene].timeline.lanes.iter().map(|lane| lane.setting).collect();
        assert_eq!(lanes, [to, kept]);
    }
}
