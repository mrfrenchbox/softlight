//! The show, changed only through commands. Each command is checked, then
//! applied, and its exact opposite is kept so it can be undone (and
//! redone). Dragging a slider (a value, the master) or typing a name makes
//! many small changes of one thing: they count as one step to undo.

use std::collections::VecDeque;

use crate::fixture_type::Attribute;
use crate::patch::{Address, Fixture, FixtureId, Patch, PatchError};
use crate::render::{Values, render, unit};

/// Most steps kept to undo.
const HISTORY_LIMIT: usize = 500;

/// A change to the show.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    AddFixture(Fixture),
    RemoveFixture(FixtureId),
    /// Puts back a removed fixture, at its place in the list, with its values.
    RestoreFixture { index: usize, fixture: Fixture, values: Vec<(Attribute, f32)> },
    SetAddress(FixtureId, Option<Address>),
    Rename(FixtureId, String),
    /// `None` returns the attribute to its resting value.
    SetValue { fixture: FixtureId, attribute: Attribute, value: Option<f32> },
    SetMaster(f32),
}

#[derive(Debug, Clone, Default)]
pub struct Show {
    pub patch: Patch,
    pub values: Values,
    master: f32,
    undo: VecDeque<Command>,
    redo: Vec<Command>,
}

impl Show {
    /// An empty show with the built-in fixture types, master at full.
    #[must_use]
    pub fn new() -> Self {
        Self { patch: Patch { types: crate::builtin::types(), fixtures: Vec::new() }, master: 1.0, ..Self::default() }
    }

    /// A show as it was saved, with nothing to undo yet.
    #[must_use]
    pub fn from_parts(patch: Patch, values: Values, master: f32) -> Self {
        Self { patch, values, master: unit(master), ..Self::default() }
    }

    #[must_use]
    pub const fn master(&self) -> f32 {
        self.master
    }

    /// Applies a command after checking it; it can then be undone.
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
        Ok(())
    }

    /// Undoes the last command. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        self.step(true)
    }

    /// Redoes the last undone command. Returns whether there was one.
    pub fn redo(&mut self) -> bool {
        self.step(false)
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// The DMX frames of the show as it is now.
    #[must_use]
    pub fn frames(&self) -> sl_engine::Frames {
        render(&self.patch, &self.values, self.master)
    }

    fn step(&mut self, undoing: bool) -> bool {
        let command = if undoing { self.undo.pop_back() } else { self.redo.pop() };
        let Some(command) = command else { return false };
        // An inverse was valid when recorded. If the show was changed behind
        // the history's back and it no longer applies, it is put back so
        // nothing is lost, and the show stays as it is.
        match self.execute(command.clone()) {
            Ok(opposite) => {
                if undoing { self.redo.push(opposite) } else { self.undo.push_back(opposite) }
                true
            }
            Err(_) => {
                if undoing { self.undo.push_back(command) } else { self.redo.push(command) }
                false
            }
        }
    }

    /// Changing the same thing again keeps the first undo step, so one
    /// slider drag or one typed name is undone at once.
    fn merges_with_last(&self, command: &Command) -> bool {
        if !self.redo.is_empty() {
            return false;
        }
        match (command, self.undo.back()) {
            (Command::SetValue { fixture, attribute, .. }, Some(Command::SetValue { fixture: last_fixture, attribute: last_attribute, .. })) => {
                fixture == last_fixture && attribute == last_attribute
            }
            (Command::SetMaster(_), Some(Command::SetMaster(_))) => true,
            (Command::Rename(id, _), Some(Command::Rename(last_id, _))) => id == last_id,
            _ => false,
        }
    }

    /// Applies a command and returns its opposite.
    fn execute(&mut self, command: Command) -> Result<Command, PatchError> {
        match command {
            Command::AddFixture(fixture) => {
                if self.patch.fixture(fixture.id).is_some() {
                    return Err(PatchError::IdTaken(fixture.id));
                }
                self.patch.check(&fixture)?;
                let id = fixture.id;
                self.patch.fixtures.push(fixture);
                Ok(Command::RemoveFixture(id))
            }
            Command::RemoveFixture(id) => {
                let index = self.patch.fixtures.iter().position(|f| f.id == id).ok_or(PatchError::UnknownFixture(id))?;
                let fixture = self.patch.fixtures.remove(index);
                let values = self.values.of(id);
                self.values.clear(id);
                Ok(Command::RestoreFixture { index, fixture, values })
            }
            Command::RestoreFixture { index, fixture, values } => {
                if self.patch.fixture(fixture.id).is_some() {
                    return Err(PatchError::IdTaken(fixture.id));
                }
                self.patch.check(&fixture)?;
                let id = fixture.id;
                self.patch.fixtures.insert(index.min(self.patch.fixtures.len()), fixture);
                for (attribute, value) in values {
                    self.values.set(id, attribute, Some(value));
                }
                Ok(Command::RemoveFixture(id))
            }
            Command::SetAddress(id, address) => {
                let current = self.patch.fixture(id).ok_or(PatchError::UnknownFixture(id))?;
                let moved = Fixture { address, ..current.clone() };
                self.patch.check(&moved)?;
                let previous = current.address;
                self.replace(moved);
                Ok(Command::SetAddress(id, previous))
            }
            Command::Rename(id, name) => {
                let current = self.patch.fixture(id).ok_or(PatchError::UnknownFixture(id))?;
                let previous = current.name.clone();
                self.replace(Fixture { name, ..current.clone() });
                Ok(Command::Rename(id, previous))
            }
            Command::SetValue { fixture, attribute, value } => {
                if self.patch.fixture(fixture).is_none() {
                    return Err(PatchError::UnknownFixture(fixture));
                }
                let previous = self.values.set(fixture, attribute.clone(), value);
                Ok(Command::SetValue { fixture, attribute, value: previous })
            }
            Command::SetMaster(level) => {
                let previous = self.master;
                self.master = unit(level);
                Ok(Command::SetMaster(previous))
            }
        }
    }

    fn replace(&mut self, fixture: Fixture) {
        if let Some(slot) = self.patch.fixtures.iter_mut().find(|f| f.id == fixture.id) {
            *slot = fixture;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin;

    fn rgb(id: u32, channel: u16) -> Fixture {
        Fixture { id: FixtureId(id), name: format!("LED {id}"), fixture_type: builtin::RGB, mode: 0, address: Some(Address { universe: 1, channel }) }
    }

    fn red(show: &Show, id: u32) -> Option<f32> {
        show.values.get(FixtureId(id), &Attribute::Red)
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
        show.apply(Command::SetValue { fixture: FixtureId(1), attribute: Attribute::Red, value: Some(0.7) }).unwrap();
        show.apply(Command::RemoveFixture(FixtureId(1))).unwrap();
        assert_eq!(red(&show, 1), None);
        assert!(show.undo());
        assert_eq!(show.patch.fixtures[0].id, FixtureId(1));
        assert_eq!(red(&show, 1), Some(0.7));
    }

    #[test]
    fn a_slider_drag_is_one_step_to_undo() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(rgb(1, 1))).unwrap();
        for v in [0.1, 0.2, 0.3, 0.9] {
            show.apply(Command::SetValue { fixture: FixtureId(1), attribute: Attribute::Red, value: Some(v) }).unwrap();
        }
        assert!(show.undo());
        assert_eq!(red(&show, 1), None, "back to before the drag");
        assert_eq!(show.patch.fixtures.len(), 1);
    }

    #[test]
    fn a_master_drag_and_a_typed_name_are_one_step_each() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(rgb(1, 1))).unwrap();
        for v in [0.9, 0.5, 0.1] {
            show.apply(Command::SetMaster(v)).unwrap();
        }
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
