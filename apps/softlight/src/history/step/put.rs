//! Putting a step on the show, undone or redone: the lists and parts it
//! changed go back to how it found them (or forward to how it left them),
//! and what plays follows them to their new places without changing
//! (`Show::renumber_playing`). The live settings it changed are written
//! back only while nothing playing has written them since: the history
//! forgets them otherwise (`History::forget_played`). The holds it
//! started or ended follow; every other hold stays as it is.
//!
//! Called by `History::undo` and `History::redo`, on the window's thread,
//! under the application's lock, once the step `fits` and has no
//! `refusal`.

use super::*;
use crate::output_window::{Monitor, ScreenId, find_screens, wanted_screen};
use crate::outputs::{Destination, OutputKind};

impl Step {
    /// Whether every place it names is there, going `way`: always, unless
    /// the show was changed behind the history's back.
    #[must_use]
    pub fn fits(&self, show: &Show, way: Way) -> bool {
        fn list<T: Item>(edit: Option<&ListEdit<T>>, items: &[T], way: Way) -> bool {
            edit.is_none_or(|e| e.fits(items, way))
        }
        let library = self.library.as_ref().is_none_or(|edit| {
            edit.stayed || if way == Way::Undo { show.library.len() >= edit.at + edit.added.len() } else { show.library.len() == edit.at }
        });
        list(self.groups.as_ref(), &show.groups, way)
            && list(self.elements.as_ref(), &show.elements, way)
            && list(self.surfaces.as_ref(), &show.surfaces, way)
            && list(self.outputs.as_ref(), &show.outputs, way)
            && list(self.scenes.as_ref(), &show.scenes, way)
            && list(self.cues.as_ref(), &show.cues, way)
            && list(self.timelines.as_ref(), &show.timelines, way)
            && self.media.iter().all(|m| m.index < show.library.len())
            && library
    }

    /// Puts it on the show going `way`. Returns what the status bar should
    /// add (an output whose screen is missing, media that stayed).
    pub fn put(&mut self, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor], way: Way) -> Vec<String> {
        let places = self.renumbering(way);
        let running = show.current_scene;
        let dropped: Vec<Kept> = show
            .live
            .iter()
            .filter(|(s, _)| places.setting(**s).is_none())
            .map(|(s, v)| Kept { setting: *s, value: v.clone(), held: show.held_by_hand(*s) })
            .collect();
        show.renumber_playing(&places);
        let lasers = |show: &Show| show.outputs.iter().filter(|o| o.kind == OutputKind::Laser).cloned().collect::<Vec<_>>();
        let before = show.laser_on.then(|| lasers(show));
        self.put_lists(show, way);
        // A zone, a power or a box of before: nothing goes on lit there
        // until a human has looked.
        let cut = before.is_some_and(|before| before != lasers(show));
        if cut {
            show.cut_lasers();
        }
        self.put_live(show, &places, way);
        for kept in std::mem::replace(&mut self.gone, dropped) {
            show.live.set(kept.setting, kept.value);
            show.set_held(kept.setting, kept.held);
        }
        self.put_current(show, running, way);
        self.put_parts(show, patch, way);
        let mut notes = self.put_library(show, way);
        notes.extend(self.put_screens(show, monitors, way));
        notes.extend(cut.then(|| "réglages d'une sortie laser changés : lasers coupés, vérifie puis rallume".to_owned()));
        // Fixtures put back with the modes, the labels and the laser marks
        // they had then: the mirror of the patch is built again.
        if self.elements.is_some() || self.patch.is_some() {
            crate::real_types::put_back(show, patch);
        }
        notes
    }

    fn put_lists(&self, show: &mut Show, way: Way) {
        fn list<T: Item>(edit: Option<&ListEdit<T>>, items: &mut Vec<T>, way: Way) {
            if let Some(edit) = edit {
                edit.put(items, way);
            }
        }
        list(self.groups.as_ref(), &mut show.groups, way);
        list(self.elements.as_ref(), &mut show.elements, way);
        list(self.surfaces.as_ref(), &mut show.surfaces, way);
        list(self.outputs.as_ref(), &mut show.outputs, way);
        list(self.scenes.as_ref(), &mut show.scenes, way);
        list(self.cues.as_ref(), &mut show.cues, way);
        list(self.timelines.as_ref(), &mut show.timelines, way);
    }

    /// The live settings it changed, in the places they have going `way`,
    /// with the holds it started or ended.
    fn put_live(&self, show: &mut Show, places: &Renumbering, way: Way) {
        for live in &self.live {
            let setting = match way {
                Way::Undo => places.setting(live.change.setting),
                Way::Redo => Some(live.change.setting),
            };
            let Some(setting) = setting else { continue };
            match live.change.value.to(way) {
                Some(value) => show.live.set(setting, value.clone()),
                None => show.live.remove(setting),
            }
            if live.held.before != live.held.after {
                show.set_held(setting, *live.held.to(way));
            }
        }
    }

    /// The scene that ran before « Enregistrer » (or before its scene was
    /// deleted) runs again, when nothing was launched since and that
    /// changes nothing out: a scene with an animation would start moving
    /// the light, so the show then runs with no scene, as the deletion
    /// left it.
    fn put_current(&self, show: &mut Show, running: Option<usize>, way: Way) {
        let Some(pair) = &self.current else { return };
        if running != *pair.from(way) {
            return;
        }
        let target = *pair.to(way);
        if target.is_none_or(|i| show.scenes.get(i).is_some_and(|s| s.timeline.lanes.is_empty())) {
            show.current_scene = target;
        }
    }

    /// The MIDI map, the notes, the banks, the palettes, the stage (the plan's view follows what it
    /// moved) and the patch.
    fn put_parts(&self, show: &mut Show, patch: &mut sl_show::Show, way: Way) {
        if let Some(midi) = &self.midi {
            super::super::midi_edit::put_midi(&mut show.midi_map, midi, way);
        }
        if let Some(notes) = &self.notes {
            notes.to(way).clone_into(&mut show.notes);
        }
        if let Some(banks) = &self.banks {
            banks.to(way).clone_into(&mut show.banks);
        }
        if let Some(palettes) = &self.palettes {
            palettes.to(way).clone_into(&mut show.palettes);
        }
        if let Some(motion) = &self.motion {
            motion.to(way).clone_into(&mut show.motion);
        }
        if let Some(stage) = &self.stage {
            show.stage = *stage.to(way);
            show.aids.view_shift += self.shift(way);
        }
        if let Some(pair) = &self.patch {
            *patch = (**pair.to(way)).clone();
        }
    }

    /// How far a stage resize moved what is placed, going `way`: the first
    /// fixture, surface or output it moved says it.
    fn shift(&self, way: Way) -> egui::Vec2 {
        let first = |edit: Option<&ListEdit<Element>>| match edit {
            Some(ListEdit::InPlace(changes)) => changes.first().map(|(_, p)| p.to(way).pos - p.from(way).pos),
            _ => None,
        };
        let surface = || match self.surfaces.as_ref() {
            Some(ListEdit::InPlace(changes)) => changes.first().map(|(_, p)| p.to(way).shape.bounds().min - p.from(way).shape.bounds().min),
            _ => None,
        };
        let output = || match self.outputs.as_ref() {
            Some(ListEdit::InPlace(changes)) => changes.first().map(|(_, p)| p.to(way).region.min - p.from(way).region.min),
            _ => None,
        };
        first(self.elements.as_ref()).or_else(surface).or_else(output).filter(|v| v.is_finite()).unwrap_or(egui::Vec2::ZERO)
    }

    /// Media added by the gesture go, or come back; when others came after
    /// them meanwhile they stay (and are said so), since everything after
    /// would change places. Media settings go back.
    fn put_library(&mut self, show: &mut Show, way: Way) -> Vec<String> {
        for change in &self.media {
            if let Some(media) = show.library.get_mut(change.index) {
                // The shader as last read stays: only the show's settings
                // change. A laser text is the show's own: it goes back too.
                if media.laser().is_some() {
                    *media = change.media.to(way).clone();
                    continue;
                }
                let (source, category) = (media.source.clone(), media.category);
                *media = change.media.to(way).clone();
                (media.source, media.category) = (source, category);
            }
        }
        let Some(edit) = self.library.as_mut().filter(|e| !e.stayed) else { return Vec::new() };
        match way {
            Way::Undo if show.library.len() == edit.at + edit.added.len() => {
                show.stop_trying_media_from(edit.at);
                show.library.truncate(edit.at);
            }
            Way::Undo => {
                edit.stayed = true;
                let stays = match edit.added.as_slice() {
                    [one] => format!("« {} » reste", one.name),
                    several => format!("les {} médias restent", several.len()),
                };
                return vec![format!("{stays} dans la bibliothèque : d'autres médias sont arrivés après")];
            }
            Way::Redo => show.library.extend(edit.added.iter().cloned()),
        }
        Vec::new()
    }

    /// The outputs it changed go back to where they were sent: a test
    /// window, the preview, or their screen, found by name
    /// (`output_window::find_screens`). Only those: an output it did not
    /// change keeps its screen, and its claim to it comes first. A screen
    /// not plugged in is waited for, and said. When the system gave no
    /// list of screens, no output is put on a screen (nothing moves).
    fn put_screens(&self, show: &mut Show, monitors: &[Monitor], way: Way) -> Vec<String> {
        let changed: Vec<(u64, Wanted)> = self.screens.iter().filter_map(|c| c.wanted.to(way).clone().map(|w| (c.id, w))).collect();
        let mut screens: Vec<(u64, ScreenId)> = Vec::new();
        for (id, wanted) in changed {
            let Some(output) = show.outputs.iter_mut().find(|o| o.id == id) else { continue };
            match wanted {
                Wanted::Screen(screen) => screens.push((id, screen)),
                Wanted::Window | Wanted::Preview => {
                    output.destination = if wanted == Wanted::Window { Destination::Window } else { Destination::Preview };
                    output.awaited_screen = None;
                }
            }
        }
        if screens.is_empty() || monitors.is_empty() {
            return Vec::new();
        }
        // The others first: each keeps the screen it has or waits for.
        let mut claims: Vec<Option<ScreenId>> = show.outputs.iter().filter(|o| !screens.iter().any(|(id, _)| *id == o.id)).map(|o| wanted_screen(o, monitors)).collect();
        let others = claims.len();
        claims.extend(screens.iter().map(|(_, screen)| Some(screen.clone())));
        let found = find_screens(&claims, monitors);
        let mut notes = Vec::new();
        for ((id, screen), place) in screens.into_iter().zip(found.into_iter().skip(others)) {
            let Some(output) = show.outputs.iter_mut().find(|o| o.id == id) else { continue };
            match place.and_then(|i| monitors.get(i).map(|m| (i, m))) {
                Some((index, monitor)) => {
                    output.destination = Destination::Monitor(index);
                    output.awaited_screen = None;
                    output.screen_is((monitor.width, monitor.height));
                }
                None => {
                    output.destination = Destination::Preview;
                    notes.push(format!("sortie « {} » : l'écran « {} » n'est pas libre ou pas branché, elle attend en aperçu", output.name, screen.name));
                    output.awaited_screen = Some(screen);
                }
            }
        }
        notes
    }
}
