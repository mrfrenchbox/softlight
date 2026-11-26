//! Deleting canvas fixtures from anywhere in the list. Everything else
//! knows a fixture by its index in `Show::elements`: the settings of the
//! live state, the output and every scene and cue, timeline lanes, group
//! members, what a controller holds, MIDI assignments, the selection. When
//! fixtures go, all of those close up with the list: each remaining
//! fixture keeps exactly what it had, under its new number; what belonged
//! to a deleted one goes with it. A fixture deleted while a scene or a cue
//! plays it simply stops being sent. Groups stay, even emptied.
//!
//! This is only the canvas side: taking the fixtures out of the real
//! patch, the Live and padlock rules and the status bar's line are in
//! `crate::fixture_delete`. The undo history sees the whole deletion as
//! one step and puts everything back (`history`, `Renumber::Removed`).
//!
//! Called on the user's action, on the window's thread, under the
//! application's lock.

use super::renumber::{Renumber, Renumbering};
use super::{Member, Show};
use crate::state::Setting;

impl Show {
    /// Deletes the canvas fixtures at `indices` (out of range ones are
    /// ignored), renumbering everything that names a fixture (see the
    /// module's header). Returns the indices deleted, sorted.
    pub fn delete_fixtures(&mut self, indices: impl IntoIterator<Item = usize>) -> Vec<usize> {
        let mut gone: Vec<usize> = indices.into_iter().filter(|i| *i < self.elements.len()).collect();
        gone.sort_unstable();
        gone.dedup();
        if gone.is_empty() {
            return gone;
        }
        let places = Renumbering { fixtures: Renumber::Removed(gone.clone()), ..Renumbering::default() };
        let mut index = 0;
        self.elements.retain(|_| {
            let keep = gone.binary_search(&index).is_err();
            index += 1;
            keep
        });
        // The live state, the output, the fade, the holds, the selection.
        self.renumber_playing(&places);
        let setting = |s: Setting| places.setting(s);
        for state in self.scenes.iter_mut().map(|s| &mut s.state).chain(self.cues.iter_mut().map(|c| &mut c.state)) {
            *state = state.rebound(setting);
        }
        let timelines = self.scenes.iter_mut().map(|s| &mut s.timeline).chain(self.cues.iter_mut().map(|c| &mut c.timeline));
        for timeline in timelines {
            timeline.lanes.retain_mut(|lane| setting(lane.setting).map(|to| lane.setting = to).is_some());
        }
        for group in &mut self.groups {
            group.members.retain_mut(|member| match member {
                Member::Fixture(i) => places.fixtures.place(*i).map(|to| *i = to).is_some(),
                Member::Surface(_) => true,
            });
        }
        self.midi_map.rebind_settings(setting);
        self.midi_map.fixtures_renumbered(|i| places.fixtures.place(i));
        self.real_types.outdated();
        gone
    }
}

/// The same setting for fixture `to` instead of its own; a setting that is
/// not a fixture's comes back unchanged.
pub(crate) const fn rebind_fixture(setting: Setting, to: usize) -> Setting {
    match setting {
        Setting::FixtureIntensity(_) => Setting::FixtureIntensity(to),
        Setting::FixtureColor(_) => Setting::FixtureColor(to),
        Setting::FixturePixelMap(_) => Setting::FixturePixelMap(to),
        Setting::Attr(_, a) => Setting::Attr(to, a),
        Setting::AttrFx(_, a) => Setting::AttrFx(to, a),
        other => other,
    }
}

#[cfg(test)]
mod tests;
