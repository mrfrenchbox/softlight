//! Surface operations of the canvas show: adding one as the top layer,
//! swapping two layers, deleting, duplicating, playing a media on one,
//! and shaping one (turning it, fitting it to an output's zone, giving it
//! a media's proportions, straightening it, finding the output that shows
//! it; a locked shape is never changed).
//! Everything else knows a surface by its index (settings in the live
//! state and in every scene and cue, group places, timeline lanes, the
//! pen drawing a cut-out), so an operation that moves or removes a layer
//! renumbers all of those with it.
//!
//! Called on the user's actions in the panels, on the window's thread.

use super::*;
use crate::show_timeline::Plays;

impl Show {
    /// Adds a surface as the top layer, fully opaque, and opens it in the
    /// inspector.
    pub fn add_surface(&mut self, surface: Surface) {
        self.surfaces.push(surface);
        let index = self.surfaces.len() - 1;
        self.live
            .set(Setting::SurfaceOpacity(index), Value::Number(1.0));
        self.focus = Focus::Surface(index);
        // A new surface is edited in its own tab.
        self.tab = Tab::Surfaces;
    }

    /// Swaps two surfaces' layers, moving their settings everywhere with them.
    pub fn swap_surfaces(&mut self, a: usize, b: usize) {
        self.stop_recording();
        self.surfaces.swap(a, b);
        let swap = |state: &mut State| swap_surface_settings(state, a, b);
        swap(&mut self.live);
        for scene in &mut self.scenes {
            swap(&mut scene.state);
        }
        for cue in &mut self.cues {
            swap(&mut cue.state);
        }
        for member in self.groups.iter_mut().flat_map(|g| g.members.iter_mut()) {
            match member {
                Member::Surface(i) if *i == a => *i = b,
                Member::Surface(i) if *i == b => *i = a,
                _ => {}
            }
        }
        for lane in self.all_lanes_mut().flatten() {
            match surface_of(lane.setting) {
                Some(i) if i == a => lane.setting = rebind_surface(lane.setting, b),
                Some(i) if i == b => lane.setting = rebind_surface(lane.setting, a),
                _ => {}
            }
        }
        self.rebind_blocks(|plays| match plays {
            Plays::Clip { surface, media } if surface == a => Some(Plays::Clip { surface: b, media }),
            Plays::Clip { surface, media } if surface == b => Some(Plays::Clip { surface: a, media }),
            other => Some(other),
        });
        if let Some(PenTarget::Cutout(i)) = &mut self.aids.pen {
            *i = if *i == a { b } else if *i == b { a } else { *i };
        }
        let rebound = |s: Setting| match surface_of(s) {
            Some(i) if i == a => rebind_surface(s, b),
            Some(i) if i == b => rebind_surface(s, a),
            _ => s,
        };
        self.midi_map.rebind_settings(|s| Some(rebound(s)));
        self.rebind_by_hand(|s| Some(rebound(s)));
        self.videos.swap_surfaces(a, b);
    }

    /// Deletes a surface. The layers above move down one place, carrying
    /// their settings, group places and timeline lanes; the deleted one's
    /// go with it.
    pub fn delete_surface(&mut self, index: usize) {
        if index >= self.surfaces.len() {
            return;
        }
        self.stop_recording();
        let last = self.surfaces.len() - 1;
        for i in index..last {
            self.swap_surfaces(i, i + 1);
        }
        self.surfaces.pop();
        let gone = |s: Setting| surface_of(s) != Some(last);
        self.live = self.live.subset(gone);
        for scene in &mut self.scenes {
            scene.state = scene.state.subset(gone);
        }
        for cue in &mut self.cues {
            cue.state = cue.state.subset(gone);
        }
        for group in &mut self.groups {
            group.members.retain(|m| *m != Member::Surface(last));
        }
        for lanes in self.all_lanes_mut() {
            lanes.retain(|lane| surface_of(lane.setting) != Some(last));
        }
        self.rebind_blocks(|plays| (!matches!(plays, Plays::Clip { surface, .. } if surface == last)).then_some(plays));
        self.midi_map.rebind_settings(|s| gone(s).then_some(s));
        self.rebind_by_hand(|s| gone(s).then_some(s));
        if matches!(self.aids.pen, Some(PenTarget::Cutout(_))) {
            self.aids.cancel_pen();
        }
        self.focus = Focus::Fixtures;
    }

    /// Copies a surface as the top layer, shifted by half a metre, playing
    /// the same in every scene and cue.
    pub fn duplicate_surface(&mut self, index: usize) {
        let Some(mut copy) = self.surfaces.get(index).cloned() else {
            return;
        };
        copy.id = crate::surface_id::SurfaceId::fresh();
        copy.name = format!("{} (copie)", copy.name);
        copy.shape.translate(Vec2::new(0.5, 0.5));
        self.surfaces.push(copy);
        let new = self.surfaces.len() - 1;
        // The copy plays the same in every scene and cue; it is not spread
        // over the original's group, which it is not part of.
        let copy_into = |state: &mut State| {
            let copied = state.subset(|s| surface_of(s) == Some(index) && !matches!(s, Setting::SurfaceSpan(_)));
            for (setting, value) in copied.iter() {
                state.set(rebind_surface(*setting, new), value.clone());
            }
        };
        copy_into(&mut self.live);
        for scene in &mut self.scenes {
            copy_into(&mut scene.state);
        }
        for cue in &mut self.cues {
            copy_into(&mut cue.state);
        }
        self.focus = Focus::Surface(new);
    }

    /// Puts `media` (`None`: nothing) on a surface, in the live state. The
    /// settings made there for another media go with it (`State::play`).
    pub fn play_on(&mut self, surface: usize, media: Option<usize>) {
        if self.live.media(Setting::SurfaceMedia(surface)) != media {
            self.release_by_hand(|setting| setting.surface_of_param() == Some(surface));
        }
        self.live.play(surface, media);
    }

    /// Plays a media on a surface (in the live state). Not held by hand:
    /// what a surface plays stays under the cues, so a cue that brings
    /// another video or a logo still shows (`by_hand.rs`).
    pub fn set_surface_media(&mut self, surface: usize, media: usize) {
        if self
            .library
            .get(media)
            .is_some_and(|m| m.category == Category::Effect)
        {
            self.live
                .edit_effects(Setting::SurfaceEffects(surface), |list| {
                    list.push(EffectSlot { media, amount: 0.5 })
                });
        } else {
            self.play_on(surface, Some(media));
            // Played by hand: the plan shows it, not what was tried there.
            self.stop_trying(&[surface]);
            if let Some(played) = self.library.get(media) {
                self.media_marks.note_played(played);
            }
        }
    }

    /// A surface to give another shape; `None` when its shape is locked (its
    /// padlock or its group's): one click changes it no more than a drag on
    /// the plan.
    fn reshapable(&mut self, surface: usize) -> Option<&mut Surface> {
        if self.is_locked(crate::edit_rules::PlanItem::Surface(surface)) { None } else { self.surfaces.get_mut(surface) }
    }

    /// Turns a surface to `degrees`, clockwise, around its middle
    /// (`Surface::turned_to`). A locked shape is left as it is.
    pub fn turn_surface(&mut self, surface: usize, degrees: f32) {
        if let Some(s) = self.reshapable(surface) {
            *s = s.turned_to(degrees);
        }
    }

    /// Makes a surface cover an output's zone exactly, upright. A locked
    /// shape is left as it is.
    pub fn fit_surface_to_output(&mut self, surface: usize, output: usize) {
        let Some(zone) = self.outputs.get(output).map(|o| o.region) else { return };
        if let Some(s) = self.reshapable(surface) {
            *s = s.turned_to(0.0);
            s.shape.fit_into(zone);
        }
    }

    /// Gives a surface the media's proportions: a rectangle with the same
    /// centre, width and angle. A locked shape is left as it is.
    pub fn shape_surface_like_media(&mut self, surface: usize, media_aspect: f32) {
        let Some(s) = self.reshapable(surface) else { return };
        let mut upright = s.turned_to(0.0);
        let bounds = upright.shape.bounds();
        let width = bounds.width();
        upright.shape.fit_into(egui::Rect::from_center_size(bounds.center(), Vec2::new(width, width / media_aspect.max(1e-3))));
        *s = upright.turned_to(s.turn);
    }

    /// Straightens a surface, turned back to 0°, into the rectangle around
    /// it. A locked shape is left as it is.
    pub fn straighten_surface(&mut self, surface: usize) {
        if let Some(s) = self.reshapable(surface) {
            *s = s.turned_to(0.0);
            s.shape.fit_into(s.shape.bounds());
        }
    }

    /// The output whose zone holds most of a surface, if any.
    #[must_use]
    pub fn output_of_surface(&self, surface: usize) -> Option<usize> {
        let center = self.surfaces.get(surface).map(|s| egui::Rect::from_points(&s.shape.outline()).center())?;
        self.outputs.iter().position(|o| o.region.contains(center))
    }
}

/// The same setting for surface `to` instead of its own; a setting that
/// is not a surface's comes back unchanged.
pub(crate) const fn rebind_surface(setting: Setting, to: usize) -> Setting {
    match setting {
        Setting::SurfaceMedia(_) => Setting::SurfaceMedia(to),
        Setting::SurfaceEffects(_) => Setting::SurfaceEffects(to),
        Setting::SurfaceOpacity(_) => Setting::SurfaceOpacity(to),
        Setting::SurfaceVisible(_) => Setting::SurfaceVisible(to),
        Setting::SurfaceParam(_, k) => Setting::SurfaceParam(to, k),
        Setting::SurfaceParamFx(_, k) => Setting::SurfaceParamFx(to, k),
        Setting::SurfaceSpan(_) => Setting::SurfaceSpan(to),
        Setting::SurfaceAdjust(_, a) => Setting::SurfaceAdjust(to, a),
        Setting::SurfaceBlend(_) => Setting::SurfaceBlend(to),
        Setting::SurfaceOpacityFx(_) => Setting::SurfaceOpacityFx(to),
        Setting::SurfaceAdjustFx(_, a) => Setting::SurfaceAdjustFx(to, a),
        Setting::SurfaceVideo(_, k) => Setting::SurfaceVideo(to, k),
        Setting::SurfaceVideoFx(_, k) => Setting::SurfaceVideoFx(to, k),
        Setting::SurfacePlace(_, p) => Setting::SurfacePlace(to, p),
        other => other,
    }
}

/// Exchanges the settings of surfaces `a` and `b` in `state`: each one
/// takes the other's values.
fn swap_surface_settings(state: &mut State, a: usize, b: usize) {
    let moved: Vec<(Setting, Value)> = state
        .iter()
        .filter(|(s, _)| matches!(surface_of(**s), Some(i) if i == a || i == b))
        .map(|(s, v)| (*s, v.clone()))
        .collect();
    let mut next = state.subset(|s| !matches!(surface_of(s), Some(i) if i == a || i == b));
    for (setting, value) in moved {
        let target = if surface_of(setting) == Some(a) { b } else { a };
        next.set(rebind_surface(setting, target), value);
    }
    *state = next;
}
