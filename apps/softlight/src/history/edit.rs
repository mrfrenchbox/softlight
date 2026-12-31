//! The pieces a step of the history is made of, each a « before » and an
//! « after » of one part of the show, small and exact: a value
//! (`Pair`), the settings of a state that changed (`StateEdit`), and a
//! list whose items changed in place or were added and taken out
//! (`ListEdit`). What a list's items keep when they are put back, the
//! part that is not the history's to change, is said by `Item::put`.
//!
//! Made when a gesture ends (`step::diff`), read when it is undone or
//! redone; on the window's thread, under the application's lock.

use serde::Serialize;

use crate::model::{Cell, Cue, Element, Group, Scene};
use crate::outputs::Output;
use crate::state::{Setting, State, Value};
use crate::show_timeline::ShowTimeline;
use crate::surfaces::Surface;
use crate::timeline::{Lane, Timeline};

/// Undoing or redoing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// Back to how it was before the gesture.
    Undo,
    /// Again as the gesture left it.
    Redo,
}

/// One part as it was before a gesture, and after.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair<T> {
    /// Before the gesture.
    pub before: T,
    /// After it.
    pub after: T,
}

impl<T> Pair<T> {
    /// What the part becomes going `way`.
    pub const fn to(&self, way: Way) -> &T {
        match way {
            Way::Undo => &self.before,
            Way::Redo => &self.after,
        }
    }

    /// What the part is before going `way`.
    pub const fn from(&self, way: Way) -> &T {
        match way {
            Way::Undo => &self.after,
            Way::Redo => &self.before,
        }
    }
}

/// `Some` pair when the two differ (`same`).
pub fn pair<T: Clone + PartialEq + Serialize>(before: &T, after: &T) -> Option<Pair<T>> {
    (!same(before, after)).then(|| Pair { before: before.clone(), after: after.clone() })
}

/// Whether two values are the same, as the show file would say: equal, or
/// written the same way (a number that is not a number is never equal to
/// itself, but it saves the same, and must not be a change forever).
pub fn same<T: PartialEq + Serialize>(a: &T, b: &T) -> bool {
    a == b || matches!((serde_json::to_string(a), serde_json::to_string(b)), (Ok(x), Ok(y)) if x == y)
}

/// One setting's change.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// The setting.
    pub setting: Setting,
    /// Its value before and after; `None`: not set.
    pub value: Pair<Option<Value>>,
}

/// The settings of a state that changed.
pub type StateEdit = Vec<Change>;

/// The settings that differ between two states, in order.
pub fn state_edit(before: &State, after: &State) -> StateEdit {
    if before == after {
        return Vec::new();
    }
    let mut changes = Vec::new();
    let differs = |a: Option<&Value>, b: Option<&Value>| match (a, b) {
        (Some(a), Some(b)) => !same(a, b),
        (None, None) => false,
        _ => true,
    };
    for (setting, value) in before.iter() {
        let now = after.get(*setting);
        if differs(Some(value), now) {
            changes.push(Change { setting: *setting, value: Pair { before: Some(value.clone()), after: now.cloned() } });
        }
    }
    for (setting, value) in after.iter().filter(|(s, _)| !before.contains(**s)) {
        changes.push(Change { setting: *setting, value: Pair { before: None, after: Some(value.clone()) } });
    }
    changes
}

/// Writes each setting of `edit` as it is going `way`.
pub fn put_state(state: &mut State, edit: &StateEdit, way: Way) {
    for change in edit {
        match change.value.to(way) {
            Some(value) => state.set(change.setting, value.clone()),
            None => state.remove(change.setting),
        }
    }
}

/// An item of a list the history keeps: how it compares, and how one is
/// put back.
pub trait Item: Clone + PartialEq + Serialize {
    /// What one item's change keeps.
    type Edit: Clone + std::fmt::Debug;

    /// The change from `before` to `after`, if they differ.
    fn edit(before: &Self, after: &Self) -> Option<Self::Edit>;

    /// Changes `self` as it is going `way`.
    fn put(&mut self, edit: &Self::Edit, way: Way);

    /// What an item weighs in memory, about.
    fn weight(&self) -> usize {
        serde_json::to_string(self).map_or(0, |text| text.len())
    }
}

impl Item for Group {
    type Edit = Pair<Self>;

    fn edit(before: &Self, after: &Self) -> Option<Self::Edit> {
        pair(before, after)
    }

    fn put(&mut self, edit: &Self::Edit, way: Way) {
        *self = edit.to(way).clone();
    }
}

impl Item for Surface {
    type Edit = Pair<Self>;

    fn edit(before: &Self, after: &Self) -> Option<Self::Edit> {
        pair(before, after)
    }

    fn put(&mut self, edit: &Self::Edit, way: Way) {
        *self = edit.to(way).clone();
    }
}

impl Item for Element {
    type Edit = Pair<Self>;

    /// The address label follows the patch on its own: not a change.
    fn edit(before: &Self, after: &Self) -> Option<Self::Edit> {
        if before == after {
            return None;
        }
        let mut labelled = after.clone();
        labelled.address.clone_from(&before.address);
        pair(before, &labelled).map(|_| Pair { before: before.clone(), after: after.clone() })
    }

    fn put(&mut self, edit: &Self::Edit, way: Way) {
        let address = std::mem::take(&mut self.address);
        *self = edit.to(way).clone();
        self.address = address;
    }
}

impl Item for Output {
    type Edit = Pair<Self>;

    /// Where it is sent is the history's apart (`step::Screens`): the
    /// system numbers screens its own way. What the system says of its
    /// screen is not a change either.
    fn edit(before: &Self, after: &Self) -> Option<Self::Edit> {
        if before == after {
            return None;
        }
        pair(before, &with_screen_of(after, before)).map(|_| Pair { before: before.clone(), after: after.clone() })
    }

    fn put(&mut self, edit: &Self::Edit, way: Way) {
        *self = with_screen_of(edit.to(way), self);
    }
}

/// `output` sent where `other` is, as the system knows it now.
fn with_screen_of(output: &Output, other: &Output) -> Output {
    let mut sent = output.clone();
    sent.destination = other.destination;
    sent.awaited_screen.clone_from(&other.awaited_screen);
    sent.screen_pixels = other.screen_pixels;
    if let (Some(wall), Some(theirs)) = (&mut sent.led, &other.led) {
        wall.input = theirs.input;
    }
    sent
}

/// What changed of a scene or a cue: each part on its own, so a fade time
/// a controller moved meanwhile stays.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipEdit {
    /// Its name.
    pub name: Option<Pair<String>>,
    /// Its settings.
    pub state: StateEdit,
    /// Its animation.
    pub timeline: Option<Pair<Timeline>>,
    /// A scene's fade time, in seconds.
    pub fade: Option<Pair<f32>>,
    /// Its place and colour in the banks.
    pub cell: Option<Pair<Option<Cell>>>,
}

impl ClipEdit {
    fn of(name: (&String, &String), state: (&State, &State), timeline: (&Timeline, &Timeline), fade: Option<Pair<f32>>, cell: Option<Pair<Option<Cell>>>) -> Option<Self> {
        let edit = Self { name: pair(name.0, name.1), state: state_edit(state.0, state.1), timeline: pair(timeline.0, timeline.1), fade, cell };
        (edit.name.is_some() || !edit.state.is_empty() || edit.timeline.is_some() || edit.fade.is_some() || edit.cell.is_some()).then_some(edit)
    }

    fn put(&self, name: &mut String, state: &mut State, timeline: &mut Timeline, way: Way) {
        if let Some(pair) = &self.name {
            pair.to(way).clone_into(name);
        }
        put_state(state, &self.state, way);
        if let Some(pair) = &self.timeline {
            *timeline = pair.to(way).clone();
        }
    }
}

impl Item for Scene {
    type Edit = ClipEdit;

    fn edit(before: &Self, after: &Self) -> Option<Self::Edit> {
        if before == after {
            return None;
        }
        ClipEdit::of((&before.name, &after.name), (&before.state, &after.state), (&before.timeline, &after.timeline), pair(&before.fade, &after.fade), pair(&before.cell, &after.cell))
    }

    fn put(&mut self, edit: &Self::Edit, way: Way) {
        edit.put(&mut self.name, &mut self.state, &mut self.timeline, way);
        if let Some(fade) = &edit.fade {
            self.fade = *fade.to(way);
        }
        if let Some(cell) = &edit.cell {
            self.cell = *cell.to(way);
        }
    }

    fn weight(&self) -> usize {
        state_weight(&self.state) + timeline_weight(&self.timeline)
    }
}

impl Item for Cue {
    type Edit = ClipEdit;

    fn edit(before: &Self, after: &Self) -> Option<Self::Edit> {
        if before == after {
            return None;
        }
        ClipEdit::of((&before.name, &after.name), (&before.state, &after.state), (&before.timeline, &after.timeline), None, pair(&before.cell, &after.cell))
    }

    fn put(&mut self, edit: &Self::Edit, way: Way) {
        edit.put(&mut self.name, &mut self.state, &mut self.timeline, way);
        if let Some(cell) = &edit.cell {
            self.cell = *cell.to(way);
        }
    }

    fn weight(&self) -> usize {
        state_weight(&self.state) + timeline_weight(&self.timeline)
    }
}

impl Item for ShowTimeline {
    type Edit = Pair<Self>;

    fn edit(before: &Self, after: &Self) -> Option<Self::Edit> {
        pair(before, after)
    }

    fn put(&mut self, edit: &Self::Edit, way: Way) {
        *self = edit.to(way).clone();
    }

    fn weight(&self) -> usize {
        lanes_weight(&self.lanes) + (self.blocks.len() + self.markers.len()) * SETTING_BYTES
    }
}

/// Bytes one setting of a state takes, about (its key, its value, the
/// tree's own).
pub const SETTING_BYTES: usize = 96;
/// Bytes one key of a timeline takes, about.
const KEY_BYTES: usize = 48;

/// What a state weighs in memory, about.
pub fn state_weight(state: &State) -> usize {
    state.len() * SETTING_BYTES
}

fn timeline_weight(timeline: &Timeline) -> usize {
    lanes_weight(&timeline.lanes)
}

fn lanes_weight(lanes: &[Lane]) -> usize {
    lanes.iter().map(|lane| lane.keys.len() * KEY_BYTES + SETTING_BYTES).sum()
}

/// How a list changed.
#[derive(Debug, Clone)]
pub enum ListEdit<T: Item> {
    /// The same items, some changed in place: (place, change).
    InPlace(Vec<(usize, T::Edit)>),
    /// At place `at`, the run `before` was taken out, or the run `after`
    /// put in (one of the two is empty); the other items kept their order,
    /// some changed in place: `changed`, numbered as after the gesture.
    Splice { at: usize, before: Vec<T>, after: Vec<T>, changed: Vec<(usize, T::Edit)> },
    /// Items taken out from several places (`removed`; `places` numbered
    /// as before the gesture), or put in at several places (`places`
    /// numbered as after it), the others left as they were: fixtures
    /// deleted from anywhere in the list. `items` follow `places`;
    /// `changed` is empty when `list_edit` makes one.
    Scattered { places: Vec<usize>, items: Vec<T>, removed: bool, changed: Vec<(usize, T::Edit)> },
}

/// Above this many item comparisons, a run added or taken out among
/// changed items is only looked for at both ends of the changed part.
const SEARCH_LIMIT: usize = 100_000;

/// How `before` became `after`, if it changed: in place when the lengths
/// are the same; otherwise one run added or taken out where it leaves the
/// fewest items changed in place (a gesture that deletes a scene and
/// renames a later one is a deletion and a renaming, so what plays
/// follows the right items).
pub fn list_edit<T: Item>(before: &[T], after: &[T]) -> Option<ListEdit<T>> {
    if before.len() == after.len() {
        let changed: Vec<(usize, T::Edit)> = before.iter().zip(after).enumerate().filter_map(|(i, (b, a))| T::edit(b, a).map(|e| (i, e))).collect();
        return (!changed.is_empty()).then_some(ListEdit::InPlace(changed));
    }
    let removing = before.len() > after.len();
    let (long, short) = if removing { (before, after) } else { (after, before) };
    let at = run_place(long, short);
    let run = long.len() - short.len();
    let counterpart = |i: usize| if i < at { i } else { i + run };
    let mut changed = Vec::new();
    for (i, item) in short.iter().enumerate() {
        let other = &long[counterpart(i)];
        let found = if removing { T::edit(other, item).map(|e| (i, e)) } else { T::edit(item, other).map(|e| (counterpart(i), e)) };
        changed.extend(found);
    }
    if !changed.is_empty()
        && let Some(places) = scattered(long, short)
    {
        // Several runs, nothing changed in place: what each item is
        // follows exactly (fixtures deleted from here and there).
        let items = places.iter().map(|p| long[*p].clone()).collect();
        return Some(ListEdit::Scattered { places, items, removed: removing, changed: Vec::new() });
    }
    let block = long[at..at + run].to_vec();
    let (before, after) = if removing { (block, Vec::new()) } else { (Vec::new(), block) };
    Some(ListEdit::Splice { at, before, after, changed })
}

/// The places of `long` that `short` lacks, when `short` is `long` with
/// only those items taken out (the first match of each item is taken: two
/// equal items are told apart by nothing). `None` otherwise.
fn scattered<T: PartialEq>(long: &[T], short: &[T]) -> Option<Vec<usize>> {
    let mut next = 0;
    let mut places = Vec::with_capacity(long.len() - short.len());
    for (index, item) in long.iter().enumerate() {
        if short.get(next) == Some(item) {
            next += 1;
        } else {
            places.push(index);
        }
    }
    (next == short.len()).then_some(places)
}

/// Whether a scattered edit takes its items out going `way` (or puts them
/// back).
const fn takes_out(removed: bool, way: Way) -> bool {
    removed == matches!(way, Way::Redo)
}

/// Where the run of `long` that `short` lacks is: the place that leaves
/// the fewest other items different, the first such place (plain equality
/// is enough to choose).
fn run_place<T: PartialEq>(long: &[T], short: &[T]) -> usize {
    let run = long.len() - short.len();
    let prefix = long.iter().zip(short).take_while(|(l, s)| l == s).count();
    let suffix = long.iter().rev().zip(short.iter().rev()).take(short.len() - prefix).take_while(|(l, s)| l == s).count();
    let last = short.len() - suffix;
    if prefix == last {
        return prefix;
    }
    let differing = |k: usize| (prefix..last).filter(|i| long[if *i < k { *i } else { *i + run }] != short[*i]).count();
    let span = last - prefix;
    let candidates: Vec<usize> = if span.saturating_mul(span) > SEARCH_LIMIT { vec![prefix, last] } else { (prefix..=last).collect() };
    candidates.into_iter().min_by_key(|k| (differing(*k), *k)).unwrap_or(prefix)
}

impl<T: Item> ListEdit<T> {
    /// Whether it can be put on `list` going `way`: the places it names
    /// are there.
    pub fn fits(&self, list: &[T], way: Way) -> bool {
        match self {
            Self::InPlace(changes) => changes.iter().all(|(i, _)| *i < list.len()),
            Self::Splice { at, before, after, changed } => {
                let there = if way == Way::Undo { after } else { before };
                let len_after = if way == Way::Undo { list.len() } else { (list.len() + after.len()).saturating_sub(before.len()) };
                at + there.len() <= list.len() && changed.iter().all(|(i, _)| *i < len_after)
            }
            Self::Scattered { places, removed, changed, .. } => {
                // Taking out, the places are in the list as it is; putting
                // back, in the list as it will be.
                let longest = if takes_out(*removed, way) { list.len() } else { list.len() + places.len() };
                places.last().is_none_or(|last| *last < longest) && changed.iter().all(|(i, _)| *i < longest)
            }
        }
    }

    /// Changes `list` going `way` (it `fits`).
    pub fn put(&self, list: &mut Vec<T>, way: Way) {
        match self {
            Self::InPlace(changes) => put_changes(list, changes, way),
            Self::Splice { at, before, after, changed } => {
                let (there, back) = if way == Way::Undo { (after, before) } else { (before, after) };
                // The changes are numbered as after the gesture.
                if way == Way::Undo {
                    put_changes(list, changed, way);
                }
                let end = (at + there.len()).min(list.len());
                list.splice((*at).min(end)..end, back.iter().cloned());
                if way == Way::Redo {
                    put_changes(list, changed, way);
                }
            }
            Self::Scattered { places, items, removed, changed } => {
                if way == Way::Undo {
                    put_changes(list, changed, way);
                }
                if takes_out(*removed, way) {
                    for place in places.iter().rev() {
                        if *place < list.len() {
                            list.remove(*place);
                        }
                    }
                } else {
                    for (place, item) in places.iter().zip(items) {
                        list.insert((*place).min(list.len()), item.clone());
                    }
                }
                if way == Way::Redo {
                    put_changes(list, changed, way);
                }
            }
        }
    }

    /// How the places of the list move going `way`.
    pub fn renumber(&self, way: Way) -> crate::model::Renumber {
        use crate::model::Renumber;
        match self {
            Self::InPlace(_) => Renumber::Same,
            Self::Splice { at, before, after, .. } => {
                let (gone, new) = if way == Way::Undo { (after.len(), before.len()) } else { (before.len(), after.len()) };
                Renumber::Splice { at: *at, gone, new }
            }
            Self::Scattered { places, removed, .. } if takes_out(*removed, way) => Renumber::Removed(places.clone()),
            Self::Scattered { places, .. } => Renumber::Inserted(places.clone()),
        }
    }

    /// Whether items were added (`Some(true)`) or taken out
    /// (`Some(false)`) by the gesture; `None`: only changed in place.
    pub fn grew(&self) -> Option<bool> {
        match self {
            Self::InPlace(_) => None,
            Self::Splice { before, after, .. } => Some(after.len() > before.len()),
            Self::Scattered { removed, .. } => Some(!removed),
        }
    }

    /// How many items were added or taken out by the gesture.
    pub fn count(&self) -> usize {
        match self {
            Self::InPlace(_) => 0,
            Self::Splice { before, after, .. } => before.len().abs_diff(after.len()),
            Self::Scattered { places, .. } => places.len(),
        }
    }

    /// The items changed in place, numbered as after the gesture.
    pub fn changed(&self) -> &[(usize, T::Edit)] {
        match self {
            Self::InPlace(changes) | Self::Splice { changed: changes, .. } | Self::Scattered { changed: changes, .. } => changes,
        }
    }

    /// The same, to forget part of them.
    pub fn changed_mut(&mut self) -> &mut Vec<(usize, T::Edit)> {
        match self {
            Self::InPlace(changes) | Self::Splice { changed: changes, .. } | Self::Scattered { changed: changes, .. } => changes,
        }
    }

    /// What it weighs in memory, about.
    pub fn weight(&self) -> usize
    where
        T::Edit: Weigh,
    {
        let changes = self.changed().iter().map(|(_, e)| e.weigh()).sum::<usize>();
        match self {
            Self::InPlace(_) => changes,
            Self::Splice { before, after, .. } => changes + before.iter().chain(after).map(Item::weight).sum::<usize>(),
            Self::Scattered { items, .. } => changes + items.iter().map(Item::weight).sum::<usize>(),
        }
    }
}

/// Puts the in-place changes on `list` going `way`.
fn put_changes<T: Item>(list: &mut [T], changes: &[(usize, T::Edit)], way: Way) {
    for (i, edit) in changes {
        if let Some(item) = list.get_mut(*i) {
            item.put(edit, way);
        }
    }
}

/// What a change weighs in memory, about.
pub trait Weigh {
    /// In bytes.
    fn weigh(&self) -> usize;
}

impl<T: Item> Weigh for Pair<T> {
    fn weigh(&self) -> usize {
        self.before.weight() + self.after.weight()
    }
}

impl Weigh for ClipEdit {
    fn weigh(&self) -> usize {
        self.state.len() * 2 * SETTING_BYTES + self.timeline.as_ref().map_or(0, |t| timeline_weight(&t.before) + timeline_weight(&t.after))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(name: &str) -> Group {
        Group { name: name.to_owned(), kind: None, members: Vec::new(), locked: false }
    }

    fn names(list: &[Group]) -> Vec<&str> {
        list.iter().map(|g| g.name.as_str()).collect()
    }

    #[test]
    fn an_item_taken_out_is_one_splice_and_comes_back_in_its_place() {
        let before = vec![group("A"), group("B"), group("C")];
        let after = vec![group("A"), group("C")];
        let edit = list_edit(&before, &after).unwrap();
        assert!(matches!(&edit, ListEdit::Splice { at: 1, before, after, .. } if before.len() == 1 && after.is_empty()));
        let mut list = after.clone();
        assert!(edit.fits(&list, Way::Undo));
        edit.put(&mut list, Way::Undo);
        assert_eq!(names(&list), ["A", "B", "C"]);
        edit.put(&mut list, Way::Redo);
        assert_eq!(names(&list), ["A", "C"]);
        assert_eq!(edit.renumber(Way::Undo).place(1), Some(2));
    }

    #[test]
    fn items_taken_from_here_and_there_come_back_each_in_its_place() {
        let before: Vec<Group> = ["A", "B", "C", "D", "E", "F"].map(group).into();
        let after: Vec<Group> = ["A", "C", "E"].map(group).into();
        let edit = list_edit(&before, &after).unwrap();
        assert!(matches!(&edit, ListEdit::Scattered { places, removed: true, .. } if *places == [1, 3, 5]), "{edit:?}");
        assert_eq!((edit.grew(), edit.count()), (Some(false), 3));
        let mut list = after.clone();
        assert!(edit.fits(&list, Way::Undo));
        edit.put(&mut list, Way::Undo);
        assert_eq!(names(&list), ["A", "B", "C", "D", "E", "F"]);
        assert!(edit.fits(&list, Way::Redo));
        edit.put(&mut list, Way::Redo);
        assert_eq!(names(&list), ["A", "C", "E"]);
        assert_eq!(edit.renumber(Way::Redo).place(4), Some(2));
        assert_eq!(edit.renumber(Way::Undo).place(2), Some(4));
        // The other way round: items put in here and there.
        let edit = list_edit(&after, &before).unwrap();
        assert!(matches!(&edit, ListEdit::Scattered { removed: false, .. }));
        let mut list = before.clone();
        edit.put(&mut list, Way::Undo);
        assert_eq!(names(&list), ["A", "C", "E"]);
        // One run with a change beside it stays a splice and a change.
        let renamed: Vec<Group> = ["A", "X", "E", "F"].map(group).into();
        assert!(matches!(list_edit(&before, &renamed), Some(ListEdit::Splice { .. })));
    }

    #[test]
    fn items_added_at_the_end_go_and_come_back() {
        let before = vec![group("A")];
        let after = vec![group("A"), group("B"), group("C")];
        let edit = list_edit(&before, &after).unwrap();
        let mut list = after.clone();
        edit.put(&mut list, Way::Undo);
        assert_eq!(names(&list), ["A"]);
        assert!(!edit.fits(&list, Way::Undo), "not twice");
        edit.put(&mut list, Way::Redo);
        assert_eq!(names(&list), ["A", "B", "C"]);
    }

    #[test]
    fn items_changed_in_place_are_put_back_alone() {
        let before = vec![group("A"), group("B")];
        let mut after = before.clone();
        after[1].locked = true;
        let edit = list_edit(&before, &after).unwrap();
        assert!(matches!(&edit, ListEdit::InPlace(changes) if changes.len() == 1 && changes[0].0 == 1));
        assert!(list_edit(&before, &before).is_none());
        let mut list = after;
        list[0].name = "A renommé ensuite".to_owned();
        edit.put(&mut list, Way::Undo);
        assert!(!list[1].locked);
        assert_eq!(list[0].name, "A renommé ensuite", "the other item is left alone");
    }

    #[test]
    fn a_state_edit_names_each_setting_that_changed() {
        let mut before = State::default();
        before.set(Setting::SurfaceOpacity(0), Value::Number(1.0));
        before.set(Setting::FixtureIntensity(1), Value::Number(0.5));
        let mut after = before.clone();
        after.set(Setting::FixtureIntensity(1), Value::Number(0.7));
        after.remove(Setting::SurfaceOpacity(0));
        after.set(Setting::FixtureColor(2), Value::Color(egui::Color32::RED));
        let edit = state_edit(&before, &after);
        assert_eq!(edit.len(), 3);
        let mut state = after.clone();
        put_state(&mut state, &edit, Way::Undo);
        assert_eq!(state, before);
        put_state(&mut state, &edit, Way::Redo);
        assert_eq!(state, after);
    }

    #[test]
    fn a_value_that_is_not_a_number_is_not_a_change_forever() {
        let mut state = State::default();
        state.set(Setting::FixtureIntensity(0), Value::Number(f32::NAN));
        assert!(state_edit(&state, &state.clone()).is_empty());
        let mut a = group("A");
        a.members.push(crate::model::Member::Fixture(0));
        assert!(same(&f32::NAN, &f32::NAN));
        assert!(pair(&a, &a.clone()).is_none());
    }

    #[test]
    fn a_scene_keeps_a_fade_time_its_change_did_not_touch() {
        let before = Scene { name: "Intro".to_owned(), state: State::default(), timeline: Timeline::default(), fade: 1.5, skip_auto: false, cell: None };
        let mut after = before.clone();
        after.name = "Ouverture".to_owned();
        let edit = Scene::edit(&before, &after).unwrap();
        let mut scene = after;
        scene.fade = 4.0; // a controller moved it since
        scene.put(&edit, Way::Undo);
        assert_eq!((scene.name.as_str(), scene.fade), ("Intro", 4.0));
    }

    #[test]
    fn an_element_s_address_label_is_not_a_change_and_stays() {
        let before = Element { name: "Lyre".to_owned(), kind: crate::model::Kind::MovingHead, profile: crate::fixtures::SPOT, group: None, pos: egui::Pos2::ZERO, address: "U1.001".to_owned(), locked: false, fixture: Some(1), bar: crate::model::Bar::DEFAULT, laser: None, mount: crate::model::Mount::DEFAULT };
        let mut relabelled = before.clone();
        relabelled.address = "U2.001".to_owned();
        assert!(Element::edit(&before, &relabelled).is_none());
        let mut moved = relabelled.clone();
        moved.pos = egui::Pos2::new(3.0, 1.0);
        let edit = Element::edit(&before, &moved).unwrap();
        let mut element = moved;
        element.put(&edit, Way::Undo);
        assert_eq!((element.pos, element.address.as_str()), (egui::Pos2::ZERO, "U2.001"));
    }
}
