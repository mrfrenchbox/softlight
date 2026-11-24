//! The show, changed only through commands (see `command.rs`), with undo
//! and redo. One gesture (a slider drag, a fixture dragged on the plan, a
//! typed name) makes many small changes of one thing: they count as one
//! step to undo, until the interface says the gesture ended.
//!
//! The window holds one `Show` and calls it on its own thread: `apply` on
//! each user change, `undo` and `redo` from the patch view's buttons,
//! `data` on each save and recovery copy (a full copy of the patch: cheap
//! at a show's size).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::command::Command;
use crate::outputs::OutputSettings;
use crate::patch::{Patch, PatchError};
use crate::render::{Values, render, unit};

/// Most steps kept to undo.
const HISTORY_LIMIT: usize = 500;

/// Revisions are numbered across every show of the program, so a newly
/// opened show never has the same revision as the one it replaces (what
/// was sent for one would otherwise pass for the other).
static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

/// A revision number never handed out before in this run.
fn next_revision() -> u64 {
    NEXT_REVISION.fetch_add(1, Ordering::Relaxed)
}

/// Everything a show holds, without its history: what a show file stores.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShowData {
    /// Fixture types and fixtures.
    pub patch: Patch,
    /// Values set on the fixtures' attributes, 0..=1.
    pub values: Values,
    /// Master level, 0..=1: it scales every intensity.
    pub master: f32,
    /// The network card and where each universe is sent.
    pub outputs: OutputSettings,
}

/// A show being worked on: its content (as in [`ShowData`]) and the
/// history to undo and redo. Its fields change only through
/// [`Show::apply`], [`Show::undo`] and [`Show::redo`].
#[derive(Debug, Clone, Default)]
pub struct Show {
    pub(crate) patch: Patch,
    pub(crate) values: Values,
    /// Kept within 0..=1.
    pub(crate) master: f32,
    pub(crate) outputs: OutputSettings,
    /// The opposite of each step, oldest first; at most `HISTORY_LIMIT`.
    undo: VecDeque<Command>,
    /// The opposite of each undone step, the next one to redo last.
    /// Emptied by any new change.
    redo: Vec<Command>,
    /// Whether the next command may merge into the last undo step.
    gesture_open: bool,
    /// A number that changes with every change, undo or redo, and is
    /// never shared by two shows: the window compares it to know whether
    /// there are unsaved changes (`apps/softlight/src/session.rs`).
    revision: u64,
}

impl Show {
    /// An empty show with the built-in fixture types, master at full.
    #[must_use]
    pub fn new() -> Self {
        Self::from_data(ShowData { patch: Patch { types: crate::builtin::types(), fixtures: Vec::new() }, master: 1.0, ..ShowData::default() })
    }

    /// A show as it was saved, with nothing to undo yet.
    #[must_use]
    pub fn from_data(data: ShowData) -> Self {
        Self { patch: data.patch, values: data.values, master: unit(data.master), outputs: data.outputs, revision: next_revision(), ..Self::default() }
    }

    /// A copy of the show's content, to save it.
    #[must_use]
    pub fn data(&self) -> ShowData {
        ShowData { patch: self.patch.clone(), values: self.values.clone(), master: self.master, outputs: self.outputs.clone() }
    }

    /// Fixture types and fixtures, read-only (change them with commands).
    #[must_use]
    pub const fn patch(&self) -> &Patch {
        &self.patch
    }

    /// Values set on the fixtures' attributes, 0..=1.
    #[must_use]
    pub const fn values(&self) -> &Values {
        &self.values
    }

    /// Master level, 0..=1.
    #[must_use]
    pub const fn master(&self) -> f32 {
        self.master
    }

    /// The network card and every destination; the window reads them on
    /// each of its frames while the DMX output is on.
    #[must_use]
    pub const fn outputs(&self) -> &OutputSettings {
        &self.outputs
    }

    /// A number that changes with every change, undo or redo, and is never
    /// shared by two shows: equal revisions mean the same content.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Applies a command after checking it; it can then be undone. When it
    /// is refused, nothing changes, not even the revision.
    pub fn apply(&mut self, command: Command) -> Result<(), PatchError> {
        let merges = self.merges_with_last(&command);
        let inverse = self.execute(command)?;
        if !merges {
            self.undo.push_back(inverse);
            if self.undo.len() > HISTORY_LIMIT {
                self.undo.pop_front();
            }
        }
        self.redo.clear();
        self.gesture_open = true;
        self.revision = next_revision();
        Ok(())
    }

    /// The current gesture is over: the next change is a new undo step.
    pub const fn end_gesture(&mut self) {
        self.gesture_open = false;
    }

    /// Undoes the last command. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        self.step(true)
    }

    /// Redoes the last undone command. Returns whether there was one.
    pub fn redo(&mut self) -> bool {
        self.step(false)
    }

    /// Whether there is a step to undo (the patch view greys its button
    /// otherwise).
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is an undone step to redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The DMX frames of the show as it is now, from its stored values.
    /// The window does not use it: it renders the canvas' live values
    /// instead (`apps/softlight/src/patch_bridge.rs`).
    #[must_use]
    pub fn frames(&self) -> sl_engine::Frames {
        render(&self.patch, &self.values, self.master)
    }

    fn step(&mut self, undoing: bool) -> bool {
        self.gesture_open = false;
        let command = if undoing { self.undo.pop_back() } else { self.redo.pop() };
        let Some(command) = command else { return false };
        // An inverse was valid when recorded. If the show was changed behind
        // the history's back and it no longer applies, it is put back so
        // nothing is lost, and the show stays as it is.
        match self.execute(command.clone()) {
            Ok(opposite) => {
                if undoing { self.redo.push(opposite) } else { self.undo.push_back(opposite) }
                self.revision = next_revision();
                true
            }
            Err(_) => {
                if undoing { self.undo.push_back(command) } else { self.redo.push(command) }
                false
            }
        }
    }

    /// During one gesture, changing the same thing again keeps the first
    /// undo step.
    fn merges_with_last(&self, command: &Command) -> bool {
        self.gesture_open && self.redo.is_empty() && command.target().is_some_and(|t| self.undo.back().and_then(Command::target) == Some(t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin;
    use crate::fixture_type::Attribute;
    use crate::patch::{Address, Fixture, FixtureId, Position};

    fn rgb(id: u32, channel: u16) -> Fixture {
        Fixture { id: FixtureId(id), name: format!("LED {id}"), fixture_type: builtin::RGB, mode: 0, address: Some(Address { universe: 1, channel }), position: Position::default() }
    }

    fn red(show: &Show, id: u32) -> Option<f32> {
        show.values.get(FixtureId(id), &Attribute::Red)
    }

    fn set_red(id: u32, value: f32) -> Command {
        Command::SetValue { fixture: FixtureId(id), attribute: Attribute::Red, value: Some(value) }
    }

    #[test]
    fn an_invalid_command_changes_nothing() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(rgb(1, 1))).unwrap();
        assert!(show.apply(Command::AddFixture(rgb(2, 2))).is_err(), "overlap");
        assert!(show.apply(Command::AddFixture(rgb(1, 10))).is_err(), "id taken");
        assert_eq!(show.patch.fixtures.len(), 1);
    }

    #[test]
    fn every_command_can_be_undone_and_redone() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(rgb(1, 1))).unwrap();
        show.apply(Command::SetAddress(FixtureId(1), Some(Address { universe: 2, channel: 5 }))).unwrap();
        show.end_gesture();
        show.apply(Command::Rename(FixtureId(1), "Face".to_owned())).unwrap();
        assert!(show.undo());
        assert_eq!(show.patch.fixtures[0].name, "LED 1");
        assert!(show.undo());
        assert_eq!(show.patch.fixtures[0].address, Some(Address { universe: 1, channel: 1 }));
        assert!(show.redo());
        assert_eq!(show.patch.fixtures[0].address, Some(Address { universe: 2, channel: 5 }));
        assert!(show.undo() && show.undo());
        assert!(show.patch.fixtures.is_empty());
        assert!(!show.undo());
    }

    #[test]
    fn removing_a_fixture_is_undone_with_its_values_and_place() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(rgb(1, 1))).unwrap();
        show.apply(Command::AddFixture(rgb(2, 4))).unwrap();
        show.apply(set_red(1, 0.7)).unwrap();
        show.apply(Command::RemoveFixture(FixtureId(1))).unwrap();
        assert_eq!(red(&show, 1), None);
        assert!(show.undo());
        assert_eq!(show.patch.fixtures[0].id, FixtureId(1));
        assert_eq!(red(&show, 1), Some(0.7));
    }

    #[test]
    fn a_gesture_is_one_step_and_the_next_gesture_another() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(rgb(1, 1))).unwrap();
        show.end_gesture();
        for v in [0.1, 0.2, 0.3] {
            show.apply(set_red(1, v)).unwrap();
        }
        show.end_gesture();
        for v in [0.5, 0.9] {
            show.apply(set_red(1, v)).unwrap();
        }
        assert!(show.undo());
        assert_eq!(red(&show, 1), Some(0.3), "back to the end of the first drag");
        assert!(show.undo());
        assert_eq!(red(&show, 1), None, "back to before it");
        assert_eq!(show.patch.fixtures.len(), 1);
    }

    #[test]
    fn a_drag_on_several_fixtures_is_one_step() {
        let mut show = Show::new();
        show.apply(Command::Batch(vec![Command::AddFixture(rgb(1, 1)), Command::AddFixture(rgb(2, 4))])).unwrap();
        show.end_gesture();
        for v in [0.2, 0.6] {
            show.apply(Command::Batch(vec![set_red(1, v), set_red(2, v)])).unwrap();
            show.apply(Command::Batch(vec![Command::Move(FixtureId(1), Position { x: v, y: 0.0 }), Command::Move(FixtureId(2), Position { x: v, y: 1.0 })])).unwrap();
            show.end_gesture();
        }
        assert!(show.undo() && show.undo());
        assert_eq!((red(&show, 1), red(&show, 2)), (Some(0.2), Some(0.2)));
        assert!(show.undo() && show.undo());
        assert_eq!((red(&show, 1), red(&show, 2)), (None, None));
        assert_eq!(show.patch.fixtures[1].position, Position::default());
        assert!(show.undo(), "adding both is one step too");
        assert!(show.patch.fixtures.is_empty());
    }

    #[test]
    fn a_batch_applies_everything_or_nothing() {
        let mut show = Show::new();
        let clash = Command::Batch(vec![Command::AddFixture(rgb(1, 1)), set_red(1, 0.5), Command::AddFixture(rgb(2, 2))]);
        assert!(show.apply(clash).is_err());
        assert!(show.patch.fixtures.is_empty());
        assert_eq!(red(&show, 1), None);
        assert!(!show.can_undo());
    }

    #[test]
    fn a_master_drag_and_a_typed_name_are_one_step_each() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(rgb(1, 1))).unwrap();
        show.end_gesture();
        for v in [0.9, 0.5, 0.1] {
            show.apply(Command::SetMaster(v)).unwrap();
        }
        show.end_gesture();
        for name in ["F", "Fa", "Face"] {
            show.apply(Command::Rename(FixtureId(1), name.to_owned())).unwrap();
        }
        assert!(show.undo());
        assert_eq!(show.patch.fixtures[0].name, "LED 1");
        assert!(show.undo());
        assert!((show.master() - 1.0).abs() < f32::EPSILON);
        assert!(show.redo() && show.redo());
        assert_eq!(show.patch.fixtures[0].name, "Face");
    }

    #[test]
    fn an_undo_that_no_longer_applies_is_kept() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(rgb(1, 1))).unwrap();
        show.apply(Command::RemoveFixture(FixtureId(1))).unwrap();
        // Changed behind the history's back: the restore would clash.
        show.patch.fixtures.push(rgb(2, 1));
        assert!(!show.undo());
        assert!(show.can_undo(), "the step is still there");
        show.patch.fixtures.clear();
        assert!(show.undo());
        assert_eq!(show.patch.fixtures[0].id, FixtureId(1));
    }

    #[test]
    fn a_restore_never_duplicates_a_number() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(rgb(1, 1))).unwrap();
        let again = Command::RestoreFixture { index: 0, fixture: rgb(1, 100), values: Vec::new() };
        assert_eq!(show.apply(again), Err(PatchError::IdTaken(FixtureId(1))));
    }

    #[test]
    fn an_imported_type_is_removed_only_when_unused() {
        let mut show = Show::new();
        let imported = builtin::types().remove(builtin::RGB);
        show.apply(Command::AddType(imported)).unwrap();
        let index = show.patch.types.len() - 1;
        show.apply(Command::AddFixture(Fixture { fixture_type: index, ..rgb(1, 1) })).unwrap();
        assert_eq!(show.apply(Command::RemoveLastType), Err(PatchError::TypeInUse(index)));
        assert!(show.undo() && show.undo());
        assert_eq!(show.patch.types.len(), builtin::types().len());
    }

    #[test]
    fn output_settings_are_undoable() {
        let mut show = Show::new();
        let target = sl_engine::Target::ArtNet { node: std::net::Ipv4Addr::new(2, 0, 0, 10), port: sl_dmx::artnet::PortAddress::new(0).unwrap() };
        let settings = OutputSettings { routes: vec![sl_engine::Route { universe: 1, target }], ..OutputSettings::default() };
        show.apply(Command::SetOutputs(settings.clone())).unwrap();
        assert_eq!(show.outputs(), &settings);
        assert!(show.undo());
        assert!(show.outputs().routes.is_empty());
    }

    #[test]
    fn every_change_moves_the_revision() {
        let mut show = Show::new();
        let start = show.revision();
        show.apply(Command::SetMaster(0.5)).unwrap();
        let changed = show.revision();
        assert_ne!(changed, start);
        assert!(show.apply(Command::RemoveFixture(FixtureId(9))).is_err());
        assert_eq!(show.revision(), changed, "a refused command changes nothing");
        assert!(show.undo());
        assert_ne!(show.revision(), changed);
        assert_ne!(Show::new().revision(), Show::new().revision(), "two shows never share a revision");
    }

    #[test]
    fn positions_that_are_not_numbers_become_zero() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(Fixture { position: Position { x: f32::NAN, y: 2.0 }, ..rgb(1, 1) })).unwrap();
        assert_eq!(show.patch.fixtures[0].position, Position { x: 0.0, y: 2.0 });
    }

    #[test]
    fn the_history_keeps_the_latest_steps() {
        let mut show = Show::new();
        for i in 0..=u32::try_from(HISTORY_LIMIT).unwrap() {
            show.apply(Command::AddFixture(Fixture { address: None, ..rgb(i, 1) })).unwrap();
        }
        let mut undone = 0;
        while show.undo() {
            undone += 1;
        }
        assert_eq!(undone, HISTORY_LIMIT);
        assert_eq!(show.patch.fixtures.len(), 1, "the oldest step fell off");
    }

    #[test]
    fn a_new_command_clears_what_could_be_redone() {
        let mut show = Show::new();
        show.apply(Command::SetMaster(0.5)).unwrap();
        assert!(show.undo());
        show.apply(Command::SetMaster(0.2)).unwrap();
        assert!(!show.redo());
        assert!((show.master() - 0.2).abs() < f32::EPSILON);
    }

    #[test]
    fn the_show_renders_to_frames() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(rgb(1, 1))).unwrap();
        show.apply(Command::SetValue { fixture: FixtureId(1), attribute: Attribute::Green, value: Some(1.0) }).unwrap();
        show.apply(Command::SetMaster(0.0)).unwrap();
        assert_eq!(show.frames().universe(1).map(|u| u.levels.get(2)), Some(Ok(0)));
    }
}
