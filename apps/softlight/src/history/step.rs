//! One step of the history: what one gesture changed, each part with its
//! « before » and « after » (`diff`), how the lists' places move when it
//! is undone or redone (`Step::renumbering`), and why it may not be now
//! (`Step::refusal`). Putting it on the show is in `step/put.rs`, its
//! name in `labels.rs`.
//!
//! Made by `History::look` when a gesture ends, on the window's thread,
//! under the application's lock.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::edit::{Change, ClipEdit, Item, ListEdit, Pair, SETTING_BYTES, Way, Weigh, list_edit, pair, state_edit};
use super::snapshot::{Now, Snapshot, Wanted};
use super::stack::Weighted;
use crate::media::Media;
use super::midi_edit::{MidiEdit, midi_edit};
use crate::model::{Cue, Element, Group, Mode, Renumber, Renumbering, Scene, Show, Stage};
use crate::outputs::Output;
use crate::real_types::new_places::NewPlaces;
use crate::state::{Setting, State, Value};
use crate::show_timeline::ShowTimeline;
use crate::surfaces::Surface;

mod put;

/// Bytes a patch copy takes per fixture, and per channel of its types.
const PATCH_FIXTURE_BYTES: usize = 160;
const PATCH_CHANNEL_BYTES: usize = 200;

/// A live setting the gesture changed, and whether it was held by hand
/// before and after (a gesture on the screen holds what it sets).
#[derive(Debug, Clone, PartialEq)]
pub struct LiveChange {
    pub change: Change,
    pub held: Pair<bool>,
}

/// A live setting that went with what it belonged to (a layer deleted),
/// kept to come back with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub setting: Setting,
    pub value: Value,
    pub held: bool,
}

/// Where one output is sent, before and after (`None`: no such output).
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenChange {
    /// The output (`Output::id`).
    pub id: u64,
    pub wanted: Pair<Option<Wanted>>,
}

/// Media added to the end of the library by a gesture.
#[derive(Debug, Clone)]
pub struct LibraryEdit {
    /// Where they start.
    pub at: usize,
    pub added: Vec<Media>,
    /// Undone while other media came after them: they stayed (`put.rs`).
    pub stayed: bool,
}

/// A library entry's settings changed by a gesture.
#[derive(Debug, Clone)]
pub struct MediaChange {
    pub index: usize,
    pub media: Pair<Media>,
}

/// What one gesture changed (see the module's header).
#[derive(Debug, Clone, Default)]
pub struct Step {
    /// What it is called in the ☰ menu and the status bar.
    pub label: String,
    /// The live settings it changed, numbered as after it.
    pub live: Vec<LiveChange>,
    /// The live settings that went with their layer, or with the channel a
    /// fixture's new mode does not have: numbered as on the side they go
    /// back to next (before it, until undone).
    pub gone: Vec<Kept>,
    pub groups: Option<ListEdit<Group>>,
    pub elements: Option<ListEdit<Element>>,
    pub surfaces: Option<ListEdit<Surface>>,
    /// Layers that changed places, (before, after), when that is all the
    /// surfaces did.
    pub moved: Vec<(usize, usize)>,
    pub outputs: Option<ListEdit<Output>>,
    pub screens: Vec<ScreenChange>,
    pub library: Option<LibraryEdit>,
    pub media: Vec<MediaChange>,
    pub scenes: Option<ListEdit<Scene>>,
    pub cues: Option<ListEdit<Cue>>,
    pub timelines: Option<ListEdit<ShowTimeline>>,
    /// The banks' names.
    pub banks: Option<Pair<Vec<String>>>,
    pub midi: Option<MidiEdit>,
    pub notes: Option<Pair<String>>,
    pub stage: Option<Pair<Stage>>,
    pub palettes: Option<Pair<Vec<crate::fixture_palettes::Palette>>>,
    /// « Vitesse des moteurs », and what a GDTF file said of a type added.
    pub motion: Option<Pair<crate::motion::MotionTable>>,
    pub patch: Option<Pair<Arc<sl_show::Show>>>,
    /// Where the attributes of the fixtures it put in another type or mode
    /// go, back (`before`) and forward (`after`).
    pub attributes: Option<Pair<Arc<NewPlaces>>>,
    /// The running scene, when a scene stored or deleted changed which
    /// one it is (`put.rs` says when it comes back).
    pub current: Option<Pair<Option<usize>>>,
    /// About how much memory it takes, in bytes.
    weight: usize,
}

impl Weighted for Step {
    fn weight(&self) -> usize {
        self.weight
    }
}

/// The step from `base` (with the live state and holds as noted,
/// `noted`) to `now`, if anything changed. `launched`: a scene was
/// launched since `base` was noted, so the running scene is playing's.
pub fn diff(base: &Snapshot, noted: (&State, &BTreeSet<Setting>), now: &Now<'_>, launched: bool) -> Option<Step> {
    let mut step = Step {
        groups: list_edit(&base.groups, now.groups),
        elements: list_edit(&base.elements, now.elements),
        surfaces: list_edit(&base.surfaces, now.surfaces),
        outputs: list_edit(&base.outputs, now.outputs),
        screens: screen_changes(&base.screens, &now.screens),
        scenes: list_edit(&base.scenes, now.scenes),
        cues: list_edit(&base.cues, now.cues),
        timelines: list_edit(&base.timelines, now.timelines),
        banks: (base.banks != now.banks).then(|| Pair { before: base.banks.clone(), after: now.banks.to_vec() }),
        midi: midi_edit(&base.midi, now.midi),
        notes: (base.notes != now.notes).then(|| Pair { before: base.notes.clone(), after: now.notes.to_owned() }),
        stage: pair(&base.stage, &now.stage),
        palettes: (base.palettes != now.palettes).then(|| Pair { before: base.palettes.clone(), after: now.palettes.to_vec() }),
        motion: (base.motion != *now.motion).then(|| Pair { before: base.motion.clone(), after: now.motion.clone() }),
        patch: (base.patch.revision() != now.patch.revision()).then(|| Pair { before: Arc::clone(&base.patch), after: Arc::clone(now.patch) }),
        ..Step::default()
    };
    step.moved = moves(&base.surfaces, now.surfaces, step.surfaces.as_ref());
    step.attributes = step.patch.as_ref().and_then(|_| retyped(base, now));
    (step.library, step.media) = library_edit(base, now);
    let places = step.renumbering(Way::Redo);
    (step.live, step.gone) = live_edit(noted, (now.live, now.held), &places);
    if step.scenes.as_ref().is_some_and(|e| e.grew().is_some()) && !launched && base.current.and_then(|i| places.scenes.place(i)) != now.current {
        step.current = Some(Pair { before: base.current, after: now.current });
    }
    if step.is_empty() {
        return None;
    }
    step.label = super::labels::label(&step);
    step.weight = step.weigh();
    Some(step)
}

/// How each output's destination changed, by its id.
fn screen_changes(before: &[(u64, Wanted)], after: &[(u64, Wanted)]) -> Vec<ScreenChange> {
    let find = |list: &[(u64, Wanted)], id: u64| list.iter().find(|(i, _)| *i == id).map(|(_, w)| w.clone());
    let ids: BTreeSet<u64> = before.iter().chain(after).map(|(id, _)| *id).collect();
    ids.into_iter()
        .filter_map(|id| {
            let wanted = Pair { before: find(before, id), after: find(after, id) };
            (wanted.before != wanted.after).then_some(ScreenChange { id, wanted })
        })
        .collect()
}

/// Layers that only changed places: each changed surface is another
/// one's from before. Empty otherwise.
fn moves(before: &[Surface], after: &[Surface], edit: Option<&ListEdit<Surface>>) -> Vec<(usize, usize)> {
    let Some(ListEdit::InPlace(changes)) = edit else { return Vec::new() };
    let changed: Vec<usize> = changes.iter().map(|(i, _)| *i).collect();
    if changed.len() < 2 {
        return Vec::new();
    }
    let mut taken = vec![false; changed.len()];
    let mut moves = Vec::with_capacity(changed.len());
    for &from in &changed {
        let found = changed.iter().enumerate().find(|(k, to)| !taken[*k] && before.get(from).is_some_and(|b| after.get(**to) == Some(b)));
        let Some((k, to)) = found else { return Vec::new() };
        taken[k] = true;
        moves.push((from, *to));
    }
    moves
}

/// Where the attributes of the fixtures now in another type or mode go,
/// both ways, if any is.
fn retyped(base: &Snapshot, now: &Now<'_>) -> Option<Pair<Arc<NewPlaces>>> {
    let (was, is) = (base.patch.patch(), now.patch.patch());
    let forward = NewPlaces::between(&base.elements, was, is);
    (!forward.is_empty()).then(|| Pair { before: Arc::new(NewPlaces::between(now.elements, is, was)), after: Arc::new(forward) })
}

/// Media the gesture added to the end of the library, and entries whose
/// settings it changed. A new file of the user's materials folder comes
/// from the disk, not from a gesture: when one is among those added, the
/// additions are not a step (the file would only come back).
fn library_edit(base: &Snapshot, now: &Now<'_>) -> (Option<LibraryEdit>, Vec<MediaChange>) {
    let texts = now.media_texts();
    let common = base.library.len().min(now.library.len());
    let changed = (0..common)
        .filter(|i| base.media_texts.get(*i) != texts.get(*i))
        .map(|index| MediaChange { index, media: Pair { before: base.library[index].clone(), after: now.library[index].clone() } })
        .collect();
    let added = now.library.get(base.library.len()..).unwrap_or_default();
    let from_disk = added.iter().enumerate().any(|(k, m)| m.user_file().is_some_and(|file| !now.library[..base.library.len() + k].iter().any(|o| o.user_file() == Some(file))));
    let edit = (!added.is_empty() && !from_disk).then(|| LibraryEdit { at: base.library.len(), added: added.to_vec(), stayed: false });
    (edit, changed)
}

/// The live settings the gesture changed: what differs between the noted
/// live state (renumbered as the lists moved, `places`) and `now`, with
/// their holds; and what went with a deleted layer.
fn live_edit(noted: (&State, &BTreeSet<Setting>), now: (&State, &BTreeSet<Setting>), places: &Renumbering) -> (Vec<LiveChange>, Vec<Kept>) {
    let moved = noted.0.rebound(|s| places.setting(s));
    let held: BTreeSet<Setting> = noted.1.iter().filter_map(|s| places.setting(*s)).collect();
    let gone = noted.0.iter().filter(|(s, _)| places.setting(**s).is_none()).map(|(s, v)| Kept { setting: *s, value: v.clone(), held: noted.1.contains(s) }).collect();
    let live = state_edit(&moved, now.0).into_iter().map(|change| LiveChange { held: Pair { before: held.contains(&change.setting), after: now.1.contains(&change.setting) }, change }).collect();
    (live, gone)
}

impl Step {
    /// Whether it changes nothing (left so by what playing wrote since).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
            && self.gone.is_empty()
            && self.groups.is_none()
            && self.elements.is_none()
            && self.surfaces.is_none()
            && self.outputs.is_none()
            && self.screens.is_empty()
            && self.library.is_none()
            && self.media.is_empty()
            && self.scenes.is_none()
            && self.cues.is_none()
            && self.timelines.is_none()
            && self.banks.is_none()
            && self.midi.is_none()
            && self.notes.is_none()
            && self.stage.is_none()
            && self.palettes.is_none()
            && self.motion.is_none()
            && self.patch.is_none()
    }

    /// Where the lists' places go when it is put `way`.
    #[must_use]
    pub fn renumbering(&self, way: Way) -> Renumbering {
        fn of<T: Item>(edit: Option<&ListEdit<T>>, way: Way) -> Renumber {
            edit.map_or(Renumber::Same, |e| e.renumber(way))
        }
        let surfaces = if self.moved.is_empty() {
            of(self.surfaces.as_ref(), way)
        } else {
            let forward = Renumber::Moved(self.moved.clone());
            if way == Way::Undo { forward.inverse() } else { forward }
        };
        let media = match &self.library {
            Some(edit) if !edit.stayed => {
                let (gone, new) = if way == Way::Undo { (edit.added.len(), 0) } else { (0, edit.added.len()) };
                Renumber::Splice { at: edit.at, gone, new }
            }
            _ => Renumber::Same,
        };
        Renumbering {
            attributes: self.attributes.as_ref().map(|places| Arc::clone(places.to(way))),
            surfaces,
            fixtures: of(self.elements.as_ref(), way),
            media,
            scenes: of(self.scenes.as_ref(), way),
            cues: of(self.cues.as_ref(), way),
            timelines: of(self.timelines.as_ref(), way),
            groups: of(self.groups.as_ref(), way),
            outputs: of(self.outputs.as_ref(), way),
        }
    }

    /// Why it cannot be put `way` now, in French for the status bar:
    /// Live keeps the plan and the patch as they are, and what plays
    /// (a cue, a scene's animation, a media) never goes from under the
    /// light. `None`: it can.
    #[must_use]
    pub fn refusal(&self, show: &Show, way: Way) -> Option<String> {
        let (verb, it) = if way == Way::Undo { ("annuler", "l'annuler") } else { ("refaire", "le refaire") };
        if show.mode == Mode::Live && self.locked_in_live() {
            return Some(format!("« {} » touche au plan, au patch ou aux sorties, verrouillés en Live : repasse en Édition (touche E) pour {it}", self.label));
        }
        if show.mode == Mode::Live
            && let Some(what) = self.changes_what_plays(show, way)
        {
            return Some(format!("« {} » change {what}, qui joue : repasse en Édition (touche E) pour {it}", self.label));
        }
        let places = self.renumbering(way);
        if let Some(cue) = show.active_cues.iter().map(|(i, _)| *i).find(|i| places.cues.place(*i).is_none()) {
            let name = show.cues.get(cue).map_or("?", |c| c.name.as_str());
            return Some(format!("La cue « {name} » joue : arrête-la avant de {verb} « {} »", self.label));
        }
        if let Some(timeline) = show.running_timeline().filter(|r| places.timelines.place(r.index).is_none()).and_then(|r| show.timelines.get(r.index)) {
            return Some(format!("La grande timeline « {} » joue : arrête-la avant de {verb} « {} »", timeline.name, self.label));
        }
        if let Some(scene) = show.current_scene.filter(|i| places.scenes.place(*i).is_none()).and_then(|i| show.scenes.get(i)).filter(|s| !s.timeline.lanes.is_empty()) {
            return Some(format!("La scène « {} » joue son animation : lance-en une autre avant de {verb} « {} »", scene.name, self.label));
        }
        let playing = |m: usize| show.output.iter().chain(show.live.iter()).any(|(_, v)| plays(v, m));
        let media = (0..show.library.len()).find(|m| places.media.place(*m).is_none() && playing(*m));
        media.map(|m| format!("« {} » joue sur une surface : change-la de média avant de {verb} « {} »", show.library[m].name, self.label))
    }

    /// The running scene or a running cue whose settings or animation it
    /// changes, named for the status bar (its name or fade time are not
    /// what plays).
    fn changes_what_plays(&self, show: &Show, way: Way) -> Option<String> {
        let forward = self.renumbering(Way::Redo);
        if let Some(scene) = show.current_scene.filter(|i| plays_changed(self.scenes.as_ref(), *i, way, |x| forward.scenes.place(x))) {
            return Some(format!("la scène « {} »", show.scenes.get(scene).map_or("?", |s| s.name.as_str())));
        }
        let timeline = show.running_timeline().map(|r| r.index).filter(|index| {
            let after = if way == Way::Undo { Some(*index) } else { forward.timelines.place(*index) };
            self.timelines.as_ref().is_some_and(|edit| edit.changed().iter().any(|(i, _)| Some(*i) == after))
        });
        if let Some(timeline) = timeline.and_then(|i| show.timelines.get(i)) {
            return Some(format!("la grande timeline « {} »", timeline.name));
        }
        let cue = show.active_cues.iter().map(|(i, _)| *i).find(|i| plays_changed(self.cues.as_ref(), *i, way, |x| forward.cues.place(x)))?;
        Some(format!("la cue « {} »", show.cues.get(cue).map_or("?", |c| c.name.as_str())))
    }

    /// Whether it changes what Live keeps fixed: the stage, the patch (DMX
    /// routes included), a surface's or an output's shape and calibration,
    /// where an output is sent and whether it is on (Ctrl+Z never opens nor
    /// closes a projector's window during a show), a fixture's place,
    /// layers, outputs or fixtures added or taken out. Names, padlocks and
    /// groups are not.
    #[must_use]
    pub fn locked_in_live(&self) -> bool {
        let patched = self.patch.is_some() || !self.screens.is_empty();
        let surfaces = !self.moved.is_empty() || geometry(self.surfaces.as_ref(), |s: &mut Surface, a: &Surface| {
            s.name.clone_from(&a.name);
            s.locked = a.locked;
        });
        let outputs = geometry(self.outputs.as_ref(), |o: &mut Output, a: &Output| {
            o.name.clone_from(&a.name);
            o.locked = a.locked;
        });
        let fixtures = geometry(self.elements.as_ref(), |e: &mut Element, a: &Element| {
            e.name.clone_from(&a.name);
            e.locked = a.locked;
            e.group = a.group;
        });
        self.stage.is_some() || patched || surfaces || outputs || fixtures
    }

    /// About how much memory it takes, in bytes.
    fn weigh(&self) -> usize {
        fn list<T: Item>(edit: Option<&ListEdit<T>>) -> usize
        where
            T::Edit: Weigh,
        {
            edit.map_or(0, ListEdit::weight)
        }
        let live = (self.live.len() * 2 + self.gone.len()) * SETTING_BYTES;
        let lists = list(self.groups.as_ref()) + list(self.elements.as_ref()) + list(self.surfaces.as_ref()) + list(self.outputs.as_ref()) + list(self.scenes.as_ref()) + list(self.cues.as_ref()) + list(self.timelines.as_ref());
        let midi = self.midi.as_ref().map_or(0, |m| m.assignments.len() * SETTING_BYTES * 4);
        let notes = self.notes.as_ref().map_or(0, |n| n.before.len() + n.after.len()) + self.palettes.as_ref().map_or(0, |p| (p.before.len() + p.after.len()) * SETTING_BYTES * 8);
        let banks = self.banks.as_ref().map_or(0, |b| b.before.iter().chain(&b.after).map(String::len).sum());
        let media = (self.media.len() + self.library.as_ref().map_or(0, |l| l.added.len())) * SETTING_BYTES * 8;
        // The patch before is the previous step's after: counted once.
        let patch = self.patch.as_ref().map_or(0, |p| patch_weight(&p.after));
        live + lists + midi + notes + banks + media + patch
    }
}

/// Whether some item of `edit` changes more than what `keep` copies over:
/// items added or taken out always do.
fn geometry<T: Item<Edit = Pair<T>>>(edit: Option<&ListEdit<T>>, keep: impl Fn(&mut T, &T)) -> bool {
    match edit {
        None => false,
        Some(ListEdit::Splice { .. } | ListEdit::Scattered { .. }) => true,
        Some(ListEdit::InPlace(changes)) => changes.iter().any(|(_, change)| {
            let mut before = change.before.clone();
            keep(&mut before, &change.after);
            T::edit(&before, &change.after).is_some()
        }),
    }
}

/// Whether putting `edit` going `way` changes the settings or the animation
/// of the scene or cue at `index` (numbered as now): a run added or taken
/// out over it, or a change of it. `forward` says where an item of before
/// the gesture is after it.
fn plays_changed<T: Item<Edit = ClipEdit>>(edit: Option<&ListEdit<T>>, index: usize, way: Way, forward: impl Fn(usize) -> Option<usize>) -> bool {
    let Some(edit) = edit else { return false };
    if let ListEdit::Splice { at, before, after, .. } = edit {
        let there = if way == Way::Undo { after.len() } else { before.len() };
        if (*at..at + there).contains(&index) {
            return true;
        }
    }
    if matches!(edit, ListEdit::Scattered { .. }) && edit.renumber(way).place(index).is_none() {
        return true;
    }
    // The changes are numbered as after the gesture.
    let after = if way == Way::Undo { Some(index) } else { forward(index) };
    edit.changed().iter().any(|(i, e)| Some(*i) == after && (!e.state.is_empty() || e.timeline.is_some()))
}

/// Whether a value plays media `m`: as the surface's media or an effect.
fn plays(value: &Value, m: usize) -> bool {
    match value {
        Value::Media(Some(media)) => *media == m,
        Value::Effects(slots) => slots.iter().any(|slot| slot.media == m),
        _ => false,
    }
}

/// What a copy of the patch takes in memory, about.
fn patch_weight(patch: &sl_show::Show) -> usize {
    let read = patch.patch();
    let channels: usize = read.types.iter().flat_map(|t| &t.modes).map(|m| m.channels.len()).sum();
    read.fixtures.len() * PATCH_FIXTURE_BYTES + channels * PATCH_CHANNEL_BYTES
}

impl ClipEdit {
    /// Forgets the fade time: a controller moved it since.
    pub fn forget_fade(&mut self) {
        self.fade = None;
    }

    /// Whether it changes nothing any more.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.state.is_empty() && self.timeline.is_none() && self.fade.is_none()
    }
}
