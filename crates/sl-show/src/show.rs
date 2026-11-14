//! The show, changed only through commands. Each command is checked, then
//! applied, and its exact opposite is kept so it can be undone (and
//! redone). Dragging a slider makes many small changes of one value: they
//! count as one step to undo.

use crate::fixture_type::Attribute;
use crate::patch::{Address, Fixture, FixtureId, Patch, PatchError};
use crate::render::{Values, render};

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
    undo: Vec<Command>,
    redo: Vec<Command>,
}

impl Show {
    /// An empty show with the built-in fixture types, master at full.
    #[must_use]
    pub fn new() -> Self {
        Self { patch: Patch { types: crate::builtin::types(), fixtures: Vec::new() }, master: 1.0, ..Self::default() }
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
            self.undo.push(inverse);
            if self.undo.len() > HISTORY_LIMIT {
                self.undo.remove(0);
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
        let source = if undoing { &mut self.undo } else { &mut self.redo };
        let Some(command) = source.pop() else { return false };
        // An inverse was valid when recorded and the show has only changed
        // through the history since, so it applies again.
        match self.execute(command) {
            Ok(opposite) => {
                if undoing { self.redo.push(opposite) } else { self.undo.push(opposite) }
                true
            }
            Err(_) => false,
        }
    }

    /// A value changed again on the same attribute keeps the first undo
    /// step, so one slider drag is undone at once.
    fn merges_with_last(&self, command: &Command) -> bool {
        let (Command::SetValue { fixture, attribute, .. }, Some(Command::SetValue { fixture: last_fixture, attribute: last_attribute, .. })) = (command, self.undo.last()) else {
            return false;
        };
        fixture == last_fixture && attribute == last_attribute && self.redo.is_empty()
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
                self.master = level.clamp(0.0, 1.0);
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
