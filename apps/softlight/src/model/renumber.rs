//! What plays follows the lists when they change behind its back. Undoing
//! or redoing a step (`crate::history`) puts scenes, cues, surfaces,
//! fixtures and media back in their lists; everything that plays knows
//! them by their place: the running scene and cues, the settings of the
//! live state, the output, the fade in progress, what is held by hand,
//! the videos' playheads (each stays at its instant, on its surface), and
//! what the panels show. `Renumber` says where each place went, and
//! `NewPlaces` where the attributes of a fixture put back in another mode
//! went; `Show::renumber_playing` moves all of those along, so a surface
//! keeps what it plays when the layers move under it, and a value never
//! drives another channel than its own.
//!
//! Called by `history::step` when a step is undone or redone, on the
//! window's thread, under the application's lock.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::surface_ops::rebind_surface;
use super::fixture_ops::rebind_fixture;
use super::{Clip, Focus, PenTarget, Show, fixture_of, surface_of};
use crate::real_types::new_places::NewPlaces;
use crate::state::Setting;

/// Where the places of one list go when it changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Renumber {
    /// Every item keeps its place.
    #[default]
    Same,
    /// From place `at` on, `gone` items went and `new` came instead.
    Splice { at: usize, gone: usize, new: usize },
    /// Items changed places: (from, to).
    Moved(Vec<(usize, usize)>),
    /// The items at these places (sorted, numbered as before) went; the
    /// others close up, keeping their order: fixtures deleted from
    /// anywhere in the list (`Show::delete_fixtures`).
    Removed(Vec<usize>),
    /// Items came at these places (sorted, numbered as after); the others
    /// make room, keeping their order. The way back of `Removed`.
    Inserted(Vec<usize>),
}

impl Renumber {
    /// Where the item at `index` goes; `None`: it is no longer there.
    #[must_use]
    pub fn place(&self, index: usize) -> Option<usize> {
        match self {
            Self::Same => Some(index),
            Self::Splice { at, .. } if index < *at => Some(index),
            // Replaced one for one, as far as there are new ones.
            Self::Splice { at, gone, new } if index < at + gone => (index < at + new).then_some(index),
            Self::Splice { gone, new, .. } => Some(index - gone + new),
            Self::Moved(moves) => Some(moves.iter().find(|(from, _)| *from == index).map_or(index, |(_, to)| *to)),
            Self::Removed(places) => places.binary_search(&index).is_err().then(|| index - places.partition_point(|p| *p < index)),
            // Sorted: each place at or before where the item has got to
            // pushes it one further.
            Self::Inserted(places) => Some(places.iter().fold(index, |to, place| if *place <= to { to + 1 } else { to })),
        }
    }

    /// The way back.
    #[must_use]
    pub fn inverse(&self) -> Self {
        match self {
            Self::Same => Self::Same,
            Self::Splice { at, gone, new } => Self::Splice { at: *at, gone: *new, new: *gone },
            Self::Moved(moves) => Self::Moved(moves.iter().map(|(from, to)| (*to, *from)).collect()),
            Self::Removed(places) => Self::Inserted(places.clone()),
            Self::Inserted(places) => Self::Removed(places.clone()),
        }
    }
}

/// Where the places of every list go when a step is undone or redone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Renumbering {
    /// The attributes of the fixtures whose type or mode changes, numbered
    /// as before; `None`: no fixture changes.
    pub attributes: Option<Arc<NewPlaces>>,
    /// `Show::surfaces`.
    pub surfaces: Renumber,
    /// `Show::elements`.
    pub fixtures: Renumber,
    /// `Show::library`.
    pub media: Renumber,
    /// `Show::scenes`.
    pub scenes: Renumber,
    /// `Show::cues`.
    pub cues: Renumber,
    /// `Show::timelines`.
    pub timelines: Renumber,
    /// `Show::groups`.
    pub groups: Renumber,
    /// `Show::outputs`.
    pub outputs: Renumber,
}

impl Renumbering {
    /// The same setting in the new places; `None`: what it belongs to is
    /// no longer there.
    #[must_use]
    pub fn setting(&self, setting: Setting) -> Option<Setting> {
        let setting = self.attributes.as_ref().map_or(Some(setting), |places| places.setting(setting))?;
        if let Some(surface) = surface_of(setting) {
            return self.surfaces.place(surface).map(|to| rebind_surface(setting, to));
        }
        if let Some(fixture) = fixture_of(setting) {
            return self.fixtures.place(fixture).map(|to| rebind_fixture(setting, to));
        }
        match setting {
            Setting::MediaParam(media, _) | Setting::MediaParamFx(media, _) | Setting::MediaVideo(media, _) | Setting::MediaVideoFx(media, _) => self.media.place(media).map(|_| setting),
            _ => Some(setting),
        }
    }

    /// Whether nothing moves.
    #[must_use]
    pub fn is_same(&self) -> bool {
        *self == Self::default()
    }

    /// What the inspector shows, in the new places; nothing selected when
    /// it is no longer there.
    fn focus(&self, focus: Focus) -> Focus {
        let moved = match focus {
            Focus::Fixtures => Some(Focus::Fixtures),
            Focus::Media(i) => self.media.place(i).map(Focus::Media),
            Focus::Surface(i) => self.surfaces.place(i).map(Focus::Surface),
            Focus::Output(i) => self.outputs.place(i).map(Focus::Output),
            Focus::Group(i) => self.groups.place(i).map(Focus::Group),
            Focus::Scene(i) => self.scenes.place(i).map(Focus::Scene),
            Focus::Cue(i) => self.cues.place(i).map(Focus::Cue),
        };
        moved.unwrap_or(Focus::Fixtures)
    }
}

impl Show {
    /// What plays, and what the panels show, follow the lists to their new
    /// places. Nothing else changes: the settings keep their values, the
    /// fade goes on, the running cues and scene stay the same ones.
    /// Settings of something no longer there are dropped.
    pub fn renumber_playing(&mut self, places: &Renumbering) {
        if places.is_same() {
            return;
        }
        self.rebind_playing(|s| places.setting(s));
        if places.surfaces != Renumber::Same {
            // The videos playing go on where they are, on their surface.
            self.videos.renumber_surfaces(|i| places.surfaces.place(i));
        }
        self.current_scene = self.current_scene.and_then(|i| places.scenes.place(i));
        self.active_cues = self.active_cues.iter().filter_map(|(i, started)| places.cues.place(*i).map(|i| (i, *started))).collect();
        self.move_running(|i| places.timelines.place(i));
        self.move_timeline_cues(|i| places.cues.place(i));
        self.move_timeline_scene(|i| places.scenes.place(i));
        self.renumber_shown(places);
    }

    /// The selection, the inspector, the timeline editor, the drawing tool
    /// and a MIDI learn in progress, in the new places.
    fn renumber_shown(&mut self, places: &Renumbering) {
        self.clip = self.clip.and_then(|clip| match clip {
            Clip::Scene(i) => places.scenes.place(i).map(Clip::Scene),
            Clip::Cue(i) => places.cues.place(i).map(Clip::Cue),
        });
        self.focus = places.focus(self.focus);
        self.selection = self.selection.iter().filter_map(|i| places.fixtures.place(*i)).collect::<BTreeSet<usize>>();
        if let Some(PenTarget::Cutout(surface)) = self.aids.pen {
            match places.surfaces.place(surface) {
                Some(to) => self.aids.pen = Some(PenTarget::Cutout(to)),
                None => self.aids.cancel_pen(),
            }
        }
        // A target named by its place may now be another one.
        self.midi_learn = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Cue;
    use crate::state::{State, Value};
    use crate::timeline::Timeline;
    use std::path::Path;

    #[test]
    fn places_follow_an_item_taken_out_and_put_back() {
        let out = Renumber::Splice { at: 1, gone: 1, new: 0 };
        assert_eq!([0, 1, 2, 3].map(|i| out.place(i)), [Some(0), None, Some(1), Some(2)]);
        let back = out.inverse();
        assert_eq!([0, 1, 2].map(|i| back.place(i)), [Some(0), Some(2), Some(3)]);
    }

    #[test]
    fn items_replaced_one_for_one_keep_their_place() {
        // Two items, of which the first changed, became three.
        let grown = Renumber::Splice { at: 0, gone: 2, new: 3 };
        assert_eq!([0, 1, 2].map(|i| grown.place(i)), [Some(0), Some(1), Some(3)]);
        assert_eq!([0, 1, 2, 3].map(|i| grown.inverse().place(i)), [Some(0), Some(1), None, Some(2)]);
    }

    #[test]
    fn exchanged_items_go_to_each_other_s_place() {
        let moved = Renumber::Moved(vec![(0, 2), (2, 0)]);
        assert_eq!([0, 1, 2].map(|i| moved.place(i)), [Some(2), Some(1), Some(0)]);
        let turned = Renumber::Moved(vec![(0, 1), (1, 2), (2, 0)]);
        for i in 0..3 {
            assert_eq!(turned.place(i).and_then(|to| turned.inverse().place(to)), Some(i));
        }
        assert_eq!(Renumber::Same.place(7), Some(7));
    }

    fn demo() -> Show {
        Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"))
    }

    #[test]
    fn a_layer_put_back_below_keeps_what_every_surface_plays() {
        let mut show = demo();
        show.update(0.0);
        show.set_by_hand(Setting::SurfaceOpacity(1), Value::Number(0.3));
        show.launch_scene(1);
        show.set_by_hand(Setting::SurfaceOpacity(2), Value::Number(0.6));
        show.update(0.5);
        let (live, output) = (show.live.clone(), show.output.clone());
        // A layer comes back at place 1: the ones above move up.
        show.renumber_playing(&Renumbering { surfaces: Renumber::Splice { at: 1, gone: 0, new: 1 }, ..Renumbering::default() });
        assert!((show.live.number(Setting::SurfaceOpacity(3), 0.0) - 0.6).abs() < 1e-6, "what was on layer 2 is on layer 3");
        assert!(show.held_by_hand(Setting::SurfaceOpacity(3)) && !show.held_by_hand(Setting::SurfaceOpacity(2)));
        assert_eq!(show.live.get(Setting::SurfaceMedia(0)), live.get(Setting::SurfaceMedia(0)));
        assert_eq!(show.output.get(Setting::SurfaceMedia(2)), output.get(Setting::SurfaceMedia(1)));
        assert_eq!(show.output.get(Setting::FixtureIntensity(3)), output.get(Setting::FixtureIntensity(3)), "fixtures do not move");
        assert!(show.fading(), "the fade goes on");
    }

    #[test]
    fn the_running_scene_and_cues_stay_the_same_ones() {
        let mut show = demo();
        show.launch_scene(2);
        show.cues = (0..3).map(|i| Cue { name: format!("C{i}"), state: State::default(), timeline: Timeline::default(), trigger: Default::default(), cell: None }).collect();
        show.toggle_cue(0);
        show.toggle_cue(2);
        show.focus = Focus::Cue(2);
        show.clip = Some(Clip::Scene(2));
        let back = Renumber::Splice { at: 1, gone: 0, new: 1 };
        show.renumber_playing(&Renumbering { scenes: back.clone(), cues: back, ..Renumbering::default() });
        assert_eq!(show.current_scene, Some(3));
        assert_eq!(show.active_cues.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 3]);
        assert_eq!((show.focus, show.clip), (Focus::Cue(3), Some(Clip::Scene(3))));
    }

    #[test]
    fn items_taken_from_anywhere_close_up_and_come_back() {
        let out = Renumber::Removed(vec![1, 3]);
        assert_eq!([0, 1, 2, 3, 4, 5].map(|i| out.place(i)), [Some(0), None, Some(1), None, Some(2), Some(3)]);
        let back = out.inverse();
        assert_eq!([0, 1, 2, 3].map(|i| back.place(i)), [Some(0), Some(2), Some(4), Some(5)]);
        for i in [0, 2, 4, 5] {
            assert_eq!(out.place(i).and_then(|to| back.place(to)), Some(i));
        }
    }

    #[test]
    fn a_fixture_s_settings_follow_it_to_its_new_place() {
        use crate::fixtures::Attribute;
        let places = Renumbering { fixtures: Renumber::Removed(vec![0, 2]), ..Renumbering::default() };
        assert_eq!(places.setting(Setting::FixtureIntensity(3)), Some(Setting::FixtureIntensity(1)));
        assert_eq!(places.setting(Setting::Attr(1, Attribute::Pan)), Some(Setting::Attr(0, Attribute::Pan)));
        assert_eq!(places.setting(Setting::AttrFx(4, Attribute::Zoom)), Some(Setting::AttrFx(2, Attribute::Zoom)));
        assert_eq!(places.setting(Setting::FixturePixelMap(5)), Some(Setting::FixturePixelMap(3)));
        assert_eq!(places.setting(Setting::FixtureColor(2)), None);
        assert_eq!(places.setting(Setting::SurfaceOpacity(2)), Some(Setting::SurfaceOpacity(2)), "surfaces stay");
    }

    #[test]
    fn settings_of_what_is_no_longer_there_are_dropped() {
        let mut show = demo();
        let last = show.elements.len() - 1;
        show.selection = BTreeSet::from([0, last]);
        show.set_by_hand(Setting::FixtureIntensity(last), Value::Number(1.0));
        show.renumber_playing(&Renumbering { fixtures: Renumber::Splice { at: last, gone: 1, new: 0 }, ..Renumbering::default() });
        assert!(!show.live.contains(Setting::FixtureIntensity(last)) && !show.held_by_hand(Setting::FixtureIntensity(last)));
        assert_eq!(show.selection, BTreeSet::from([0]));
    }
}
