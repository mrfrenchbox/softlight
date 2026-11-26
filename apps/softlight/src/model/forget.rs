//! Forgetting some settings everywhere the show keeps them: the live
//! state, the output, the fade, what is held by hand, every scene and cue,
//! their timelines' lanes and the MIDI assignments. Used when a fixture's
//! type or mode changed under it (`real_types::sync`): the values of its
//! other channels (`Attribute::Extra1`…) meant another channel of the old
//! type, and would drive an unrelated one of the new.
//!
//! Called on the window's thread or the playback thread, under the
//! application's lock, only when the patch changed.

use super::Show;
use crate::state::Setting;

impl Show {
    /// Forgets every setting `gone` says, everywhere (see the module's
    /// header).
    pub fn forget_settings(&mut self, gone: impl Fn(Setting) -> bool) {
        let keep = |s: Setting| (!gone(s)).then_some(s);
        for state in [&mut self.live, &mut self.output, &mut self.base_output] {
            *state = state.rebound(keep);
        }
        if let Some((from, ..)) = &mut self.fade {
            *from = from.rebound(keep);
        }
        self.rebind_by_hand(keep);
        for state in self.scenes.iter_mut().map(|s| &mut s.state).chain(self.cues.iter_mut().map(|c| &mut c.state)) {
            *state = state.rebound(keep);
        }
        let timelines = self.scenes.iter_mut().map(|s| &mut s.timeline).chain(self.cues.iter_mut().map(|c| &mut c.timeline));
        for timeline in timelines {
            timeline.lanes.retain(|lane| !gone(lane.setting));
        }
        self.midi_map.rebind_settings(keep);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Attribute;
    use crate::state::Value;

    #[test]
    fn a_setting_is_forgotten_everywhere_and_the_others_stay() {
        let mut show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
        let gone = Setting::Attr(0, Attribute::Extra1);
        let kept = Setting::Attr(1, Attribute::Extra1);
        show.set_by_hand(gone, Value::Number(0.3));
        show.set_by_hand(kept, Value::Number(0.4));
        show.output.set(gone, Value::Number(0.3));
        show.store_scene();
        show.forget_settings(|s| s == gone);
        assert!(!show.live.contains(gone) && !show.output.contains(gone) && !show.held_by_hand(gone));
        assert!(show.scenes.iter().all(|s| !s.state.contains(gone)));
        assert!(show.live.contains(kept), "another fixture's value stays");
    }
}
