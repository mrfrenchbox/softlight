//! Undo and redo for the whole show: one list of steps (Ctrl+Z, Ctrl+Y or
//! Ctrl+Maj+Z, the ☰ menu), for everything saved in the show that does
//! not play: the plan, surfaces, cut-outs, media and their settings,
//! effects, scenes, cues, timelines, groups, outputs and their
//! calibration, the patch, MIDI assignments, notes, palettes, the motor
//! speeds of the fixture types, and the live settings
//! the inspector changes.
//!
//! How it works: the history keeps a snapshot of the show as it last
//! noted it (`snapshot.rs`; the live state is noted by the show itself,
//! `model/noted.rs`, since what plays writes it too). When a gesture is
//! over (`gesture.rs`: a button let go, a field left, an arrow released)
//! it compares the show with it, and what differs is one step
//! (`step.rs`): each part with its before and after, small (the settings
//! that changed, the items of a list that changed, added or taken out).
//! Comparing costs a fraction of a millisecond on a large show, and only
//! when something happened; nothing is compared while nothing happens.
//! The patch (`sl_show::Show`) is kept as copies shared between steps.
//!
//! What never is a step, and never changes when one is undone or redone:
//! what plays. Launching a scene or a cue, Go, the master, the blackout,
//! the tempo, a fade in progress, what a controller holds. Undoing never
//! cuts what plays: a step that would take away a running cue, the
//! running scene with its animation, or a media on a surface, is refused
//! with a line in the status bar; in Live, so is a step that changes the
//! plan or the patch (Live keeps them as they are). The rule for the live
//! state is in `model/noted.rs`. At most 200 steps, and about 64 MB.
//! Opening another show starts a new history.
//!
//! Owned by `DesignApp` (`history`); everything here runs on the window's
//! thread, under the application's lock: `look` when a gesture ends,
//! `undo` and `redo` on the user's request, `forget_played` before each;
//! `look_named` after each setting of the AI (`ai_bridge`), one step each.

mod edit;
mod gesture;
mod labels;
mod midi_edit;
mod snapshot;
mod stack;
mod step;
mod window;

use std::sync::Arc;

use crate::model::{Show, Played};
use crate::output_window::Monitor;
pub use edit::Way;
use edit::{ListEdit, Pair};
pub use gesture::{Signs, Start, Watch};
use snapshot::{Now, Snapshot};
use stack::Stack;
use step::Step;

/// What an undo or a redo did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// There was nothing to undo or redo.
    Nothing,
    /// Done: the step's name, and what else the status bar should say.
    Done { label: String, notes: Vec<String> },
    /// Not done, and why (French, for the status bar).
    Refused(String),
}

/// The history of one show (see the module's header).
#[derive(Debug)]
pub struct History {
    /// The steps to undo and to redo.
    steps: Stack<Step>,
    /// The show as last noted.
    base: Snapshot,
    /// The show as it was when a press began a gesture while a field was
    /// typed in (`gesture::Start::KeepAside`).
    aside: Option<Snapshot>,
    /// When the window's gestures begin and end.
    pub watch: Watch,
}

impl History {
    /// A new history for `show` and `patch`, with nothing to undo.
    pub fn new(show: &mut Show, patch: &sl_show::Show, monitors: &[Monitor]) -> Self {
        show.note_live();
        show.take_played();
        let patch = Arc::new(patch.clone());
        let base = Snapshot::of(&Now::of(show, &patch, monitors));
        Self { steps: Stack::default(), base, aside: None, watch: Watch::default() }
    }

    /// The name of the step Ctrl+Z would undo.
    #[must_use]
    pub fn next_undo(&self) -> Option<&str> {
        self.steps.next_undo().map(|s| s.label.as_str())
    }

    /// The name of the step Ctrl+Y would redo.
    #[must_use]
    pub fn next_redo(&self) -> Option<&str> {
        self.steps.next_redo().map(|s| s.label.as_str())
    }

    /// A copy of the patch, shared with the steps: the one noted if it did
    /// not change, otherwise a new one.
    fn shared_patch(&self, patch: &sl_show::Show) -> Arc<sl_show::Show> {
        if patch.revision() == self.base.patch.revision() {
            return Arc::clone(&self.base.patch);
        }
        Arc::new(patch.clone())
    }

    /// Whether the patch changed since it was last noted: a patch change is
    /// made in one go (a command), its step is noted at once.
    #[must_use]
    pub fn patch_changed(&self, patch: &sl_show::Show) -> bool {
        patch.revision() != self.base.patch.revision()
    }

    /// Compares the show with what was noted: what differs is a new step
    /// (nothing can be redone after it). Returns whether there was one.
    pub fn look(&mut self, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor]) -> bool {
        let launched = self.forget_played(show);
        let shared = self.shared_patch(patch);
        let now = Now::of(show, &shared, monitors);
        let found = step::diff(&self.base, show.noted_live(), &now, launched);
        if let Some(step) = &found {
            self.base.take(step, &now);
        }
        self.base.current = now.current;
        drop(now);
        if let Some(step) = found {
            show.note_live();
            self.steps.push(step);
            return true;
        }
        false
    }

    /// `look`, its step (if any) named `label` instead of what it changed:
    /// a request of the AI's, in its words (`ai_bridge`).
    pub fn look_named(&mut self, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor], label: &str) -> bool {
        let found = self.look(show, patch, monitors);
        if found && let Some(step) = self.steps.undo_mut().next_back() {
            label.clone_into(&mut step.label);
        }
        found
    }

    /// Makes `change` a step of its own: what is pending is noted before
    /// it, and what it changed at once.
    pub fn one_step<T>(&mut self, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor], change: impl FnOnce(&mut Show) -> T) -> T {
        self.look(show, patch, monitors);
        let done = change(show);
        self.look(show, patch, monitors);
        done
    }

    /// The library entries the next undo takes away, if it takes some away
    /// (« Annuler l'ajout », `media_add.rs`).
    #[must_use]
    pub fn next_undo_adds(&self) -> Option<std::ops::Range<usize>> {
        let edit = self.steps.next_undo()?.library.as_ref().filter(|l| !l.stayed)?;
        Some(edit.at..edit.at + edit.added.len())
    }

    /// Keeps the show as it is aside: a press begins a gesture while a
    /// field is typed in (`gesture::Start::KeepAside`).
    pub fn keep_aside(&mut self, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor]) {
        self.forget_played(show);
        let shared = self.shared_patch(patch);
        self.aside = Some(Snapshot::of(&Now::of(show, &shared, monitors)));
    }

    /// The press kept the field (a click inside it): what was kept aside
    /// is forgotten, the typing goes on.
    pub fn drop_aside(&mut self) {
        self.aside = None;
    }

    /// A field was left: what was typed is a step of its own, as the show
    /// was kept aside before the press that left it (or as it is now).
    pub fn field_left(&mut self, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor]) {
        let Some(aside) = self.aside.take() else {
            self.look(show, patch, monitors);
            return;
        };
        // A scene launched since the press: the live state kept aside is
        // no longer the gesture's; only the rest of it is its step, and
        // the live state noted since (the scene's) stays.
        let launched = self.forget_played(show);
        let materials = show.materials_dir.clone();
        let mut then = aside.now(&materials);
        let noted = show.noted_live();
        if launched {
            (then.live, then.held) = noted;
        }
        let found = step::diff(&self.base, noted, &then, launched);
        if let Some(step) = &found {
            self.base.take(step, &then);
        }
        drop(then);
        if let Some(step) = found {
            if !launched {
                show.note_live_as(aside.live.clone(), aside.held.clone());
            }
            self.steps.push(step);
        }
    }

    /// Takes what played since the last look (`Show::take_played`) and
    /// forgets, in every step, what can no longer be undone or redone
    /// without making the light jump: every live setting after a scene
    /// launch, the settings a controller moved, the fade times it set.
    /// Steps left with nothing go. Returns whether a scene was launched.
    pub fn forget_played(&mut self, show: &mut Show) -> bool {
        let played = show.take_played();
        if played.is_empty() {
            return false;
        }
        for (index, fade) in played.fades.iter().filter_map(|i| show.scenes.get(*i).map(|s| (*i, s.fade))) {
            if let Some(scene) = self.base.scenes.get_mut(index) {
                scene.fade = fade;
            }
        }
        if played.launched {
            self.base.current = show.current_scene;
        }
        if played.learned {
            // Kept assignment by assignment in the steps: an older step
            // undone never takes it away (`midi_edit.rs`).
            self.base.midi = show.midi_map.clone();
        }
        forget(&mut self.steps, &played);
        played.launched
    }

    /// The library changed from elsewhere (the user's materials folder, a
    /// HAP copy made by « Convertir en HAP »): not a step. What can be
    /// redone stays, except a step that puts media back at the end of the
    /// library and those after it, whose places are now taken.
    pub fn library_read(&mut self, show: &Show) {
        let texts: Vec<String> = show.library.iter().map(|m| crate::document::media_text(m, &show.materials_dir)).collect();
        if texts == self.base.media_texts {
            return;
        }
        let grew = show.library.len() > self.base.library.len();
        self.base.library.clone_from(&show.library);
        self.base.media_texts = texts;
        if grew {
            self.steps.forget_redo_through(|step| step.library.as_ref().is_some_and(|l| !l.stayed));
        }
    }

    /// The screens were listed again: outputs followed their screens, which
    /// is not a step. Only where they are sent is noted: a gesture on an
    /// output going on stays the user's.
    pub fn screens_listed(&mut self, show: &Show, monitors: &[Monitor]) {
        for noted in &mut self.base.outputs {
            if let Some(output) = show.outputs.iter().find(|o| o.id == noted.id) {
                noted.destination = output.destination;
                noted.awaited_screen.clone_from(&output.awaited_screen);
                noted.screen_pixels = output.screen_pixels;
                if let (Some(wall), Some(now)) = (&mut noted.led, &output.led) {
                    wall.input = now.input;
                }
            }
        }
        self.base.screens = snapshot::screens(&show.outputs, monitors);
    }

    /// Undoes the last step (what is pending is noted first).
    pub fn undo(&mut self, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor]) -> Answer {
        self.step(show, patch, monitors, Way::Undo)
    }

    /// Redoes the last step undone.
    pub fn redo(&mut self, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor]) -> Answer {
        self.step(show, patch, monitors, Way::Redo)
    }

    fn step(&mut self, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor], way: Way) -> Answer {
        self.look(show, patch, monitors);
        let taken = if way == Way::Undo { self.steps.take_undo() } else { self.steps.take_redo() };
        let Some(mut step) = taken else { return Answer::Nothing };
        if !step.fits(show, way) {
            // The show changed behind the history's back: nothing is put.
            *self = Self::new(show, patch, monitors);
            return Answer::Refused("Historique d'annulation incohérent avec le show : il repart de zéro".to_owned());
        }
        if let Some(why) = step.refusal(show, way) {
            if way == Way::Undo { self.steps.keep_undo(step) } else { self.steps.keep_redo(step) }
            return Answer::Refused(why);
        }
        let notes = step.put(show, patch, monitors, way);
        let label = step.label.clone();
        if way == Way::Undo { self.steps.undone(step) } else { self.steps.redone(step) }
        self.renote(show, patch, monitors);
        Answer::Done { label, notes }
    }

    /// Notes the whole show as it is now (after an undo or a redo).
    fn renote(&mut self, show: &mut Show, patch: &sl_show::Show, monitors: &[Monitor]) {
        show.note_live();
        let patch = Arc::new(patch.clone());
        self.base = Snapshot::of(&Now::of(show, &patch, monitors));
    }
}

/// Forgets in `steps` what `played` makes impossible to undo or redo (see
/// `History::forget_played`). Settings and scenes are followed from step
/// to step through each one's renumbering.
fn forget(steps: &mut Stack<Step>, played: &Played) {
    if played.launched {
        let clear = |step: &mut Step| {
            step.live.clear();
            step.gone.clear();
            step.current = None;
        };
        steps.undo_mut().for_each(clear);
        steps.redo_mut().for_each(clear);
    }
    let (settings, fades) = (played.settings.clone(), played.fades.clone());
    let (mut s, mut f) = (settings.clone(), fades.clone());
    for step in steps.undo_mut().rev() {
        forget_in(step, &s, &f);
        let back = step.renumbering(Way::Undo);
        s = s.iter().filter_map(|x| back.setting(*x)).collect();
        f = f.iter().filter_map(|i| back.scenes.place(*i)).collect();
    }
    let (mut s, mut f) = (settings, fades);
    for step in steps.redo_mut().rev() {
        let forward = step.renumbering(Way::Redo);
        s = s.iter().filter_map(|x| forward.setting(*x)).collect();
        f = f.iter().filter_map(|i| forward.scenes.place(*i)).collect();
        forget_in(step, &s, &f);
    }
    steps.retain(|step| !step.is_empty());
}

/// Forgets in one step the live `settings` and the `fades` of scenes,
/// both numbered as after it.
fn forget_in(step: &mut Step, settings: &std::collections::BTreeSet<crate::state::Setting>, fades: &std::collections::BTreeSet<usize>) {
    step.live.retain(|c| !settings.contains(&c.change.setting));
    let Some(scenes) = &mut step.scenes else { return };
    let changes = scenes.changed_mut();
    for (index, edit) in changes.iter_mut() {
        if fades.contains(index) {
            edit.forget_fade();
        }
    }
    changes.retain(|(_, edit)| !edit.is_empty());
    if matches!(scenes, ListEdit::InPlace(changes) if changes.is_empty()) {
        step.scenes = None;
    }
}

impl Snapshot {
    /// Notes the parts `step` changed as they are `now`.
    fn take(&mut self, step: &Step, now: &Now<'_>) {
        fn part<T: Clone>(changed: bool, noted: &mut Vec<T>, now: &[T]) {
            if changed {
                now.clone_into(noted);
            }
        }
        part(step.groups.is_some(), &mut self.groups, now.groups);
        part(step.elements.is_some(), &mut self.elements, now.elements);
        part(step.surfaces.is_some(), &mut self.surfaces, now.surfaces);
        part(step.outputs.is_some() || !step.screens.is_empty(), &mut self.outputs, now.outputs);
        part(step.scenes.is_some(), &mut self.scenes, now.scenes);
        part(step.cues.is_some(), &mut self.cues, now.cues);
        part(step.timelines.is_some(), &mut self.timelines, now.timelines);
        self.screens.clone_from(&now.screens);
        if step.library.is_some() || !step.media.is_empty() {
            now.library.clone_into(&mut self.library);
            self.media_texts = now.media_texts();
        }
        if step.midi.is_some() {
            self.midi = now.midi.clone();
        }
        if let Some(Pair { after, .. }) = &step.notes {
            after.clone_into(&mut self.notes);
        }
        if let Some(Pair { after, .. }) = &step.banks {
            after.clone_into(&mut self.banks);
        }
        if let Some(Pair { after, .. }) = &step.palettes {
            after.clone_into(&mut self.palettes);
        }
        if let Some(Pair { after, .. }) = &step.motion {
            after.clone_into(&mut self.motion);
        }
        self.stage = now.stage;
        self.patch = Arc::clone(now.patch);
    }
}

#[cfg(test)]
pub(crate) mod tests;
