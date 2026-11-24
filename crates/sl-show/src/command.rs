//! The changes a show accepts. Each one is checked, applied, and returns
//! its exact opposite, which is what undo applies.
//!
//! The window builds commands on user actions (patch view, add dialog,
//! GDTF import, Interfaces view's destinations) and gives them to
//! `Show::apply`; `Show::undo` and `redo` run the stored opposites through
//! the same `execute`. All on the window's thread.

use std::collections::BTreeSet;

use crate::fixture_type::{Attribute, FixtureType};
use crate::outputs::OutputSettings;
use crate::patch::{Address, Fixture, FixtureId, PatchError, Position};
use crate::render::unit;
use crate::show::Show;

/// A change to the show.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Adds a fixture at the end of the list; refused if its number is
    /// taken or its channels do not fit (see `Patch::check`).
    AddFixture(Fixture),
    /// Removes the fixture with this number, and its values.
    RemoveFixture(FixtureId),
    /// Puts back a removed fixture, at its place in the list (`index`),
    /// with its values (each with its cell): the opposite of
    /// `RemoveFixture`.
    RestoreFixture { index: usize, fixture: Fixture, values: Vec<(u16, Attribute, f32)> },
    /// Patches a fixture at an address (checked as for `AddFixture`), or
    /// unpatches it (`None`).
    SetAddress(FixtureId, Option<Address>),
    /// Gives a fixture a new name.
    Rename(FixtureId, String),
    /// Moves a fixture on the plan (anything not a number becomes 0).
    Move(FixtureId, Position),
    /// Sets one attribute of one fixture to `value` (kept within 0..=1);
    /// `None` returns the attribute to its resting value.
    SetValue { fixture: FixtureId, attribute: Attribute, value: Option<f32> },
    /// Sets the master level (kept within 0..=1).
    SetMaster(f32),
    /// Adds a fixture type (from a GDTF file) at the end of the list.
    AddType(FixtureType),
    /// Removes the last fixture type, if no fixture uses it.
    RemoveLastType,
    /// Replaces the network card and every destination, once checked.
    SetOutputs(OutputSettings),
    /// Several changes as one: all applied, or none.
    Batch(Vec<Command>),
}

/// What a command changes, to recognise repeated changes of the same
/// thing during one gesture (a slider drag, a typed name).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Target {
    /// One attribute of one fixture.
    Value(FixtureId, Attribute),
    /// A fixture's name.
    Name(FixtureId),
    /// A fixture's place on the plan.
    Place(FixtureId),
    /// The master level.
    Master,
    /// Everything a `Batch` changes at once (a drag on several fixtures).
    Many(BTreeSet<Target>),
}

impl Command {
    /// The thing a repeatable command changes; `None` for the others.
    pub(crate) fn target(&self) -> Option<Target> {
        match self {
            Self::SetValue { fixture, attribute, .. } => Some(Target::Value(*fixture, attribute.clone())),
            Self::Rename(id, _) => Some(Target::Name(*id)),
            Self::Move(id, _) => Some(Target::Place(*id)),
            Self::SetMaster(_) => Some(Target::Master),
            Self::Batch(commands) => commands.iter().map(Self::target).collect::<Option<BTreeSet<_>>>().map(Target::Many),
            _ => None,
        }
    }
}

impl Show {
    /// Applies a command and returns its opposite; on error nothing changed.
    pub(crate) fn execute(&mut self, command: Command) -> Result<Command, PatchError> {
        match command {
            Command::AddFixture(fixture) => self.add_fixture(fixture),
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
                for (cell, attribute, value) in values {
                    self.values.set_cell(id, cell, attribute, Some(value));
                }
                Ok(Command::RemoveFixture(id))
            }
            Command::SetAddress(id, address) => {
                let current = self.fixture(id)?;
                let moved = Fixture { address, ..current.clone() };
                self.patch.check(&moved)?;
                let previous = current.address;
                self.replace(moved);
                Ok(Command::SetAddress(id, previous))
            }
            Command::Rename(id, name) => {
                let current = self.fixture(id)?;
                let previous = current.name.clone();
                self.replace(Fixture { name, ..current.clone() });
                Ok(Command::Rename(id, previous))
            }
            Command::Move(id, position) => {
                let current = self.fixture(id)?;
                let previous = current.position;
                self.replace(Fixture { position: position.finite(), ..current.clone() });
                Ok(Command::Move(id, previous))
            }
            Command::SetValue { fixture, attribute, value } => {
                self.fixture(fixture)?;
                let previous = self.values.set(fixture, attribute.clone(), value);
                Ok(Command::SetValue { fixture, attribute, value: previous })
            }
            Command::SetMaster(level) => Ok(Command::SetMaster(std::mem::replace(&mut self.master, unit(level)))),
            Command::AddType(fixture_type) => {
                // The same rule the show file's reader applies: a type
                // accepted here can always be saved and opened again.
                if let Some((mode, why)) = fixture_type.modes.iter().find_map(|m| m.check().err().map(|why| (m.name.clone(), why))) {
                    return Err(PatchError::BrokenMode { mode, why });
                }
                self.patch.types.push(fixture_type);
                Ok(Command::RemoveLastType)
            }
            Command::RemoveLastType => self.remove_last_type(),
            Command::SetOutputs(settings) => {
                settings.check()?;
                Ok(Command::SetOutputs(std::mem::replace(&mut self.outputs, settings)))
            }
            Command::Batch(commands) => self.execute_all(commands),
        }
    }

    fn fixture(&self, id: FixtureId) -> Result<&Fixture, PatchError> {
        self.patch.fixture(id).ok_or(PatchError::UnknownFixture(id))
    }

    fn add_fixture(&mut self, fixture: Fixture) -> Result<Command, PatchError> {
        if self.patch.fixture(fixture.id).is_some() {
            return Err(PatchError::IdTaken(fixture.id));
        }
        self.patch.check(&fixture)?;
        let id = fixture.id;
        self.patch.fixtures.push(Fixture { position: fixture.position.finite(), ..fixture });
        Ok(Command::RemoveFixture(id))
    }

    /// Only the last type can go: fixtures refer to types by their index,
    /// which removing another one would shift.
    fn remove_last_type(&mut self) -> Result<Command, PatchError> {
        let last = self.patch.types.len().checked_sub(1).ok_or(PatchError::UnknownType(0))?;
        if self.patch.fixtures.iter().any(|f| f.fixture_type == last) {
            return Err(PatchError::TypeInUse(last));
        }
        let removed = self.patch.types.pop().ok_or(PatchError::UnknownType(last))?;
        Ok(Command::AddType(removed))
    }

    /// Applies every command, or none: on the first refusal, those already
    /// applied are undone in reverse order.
    fn execute_all(&mut self, commands: Vec<Command>) -> Result<Command, PatchError> {
        let mut done = Vec::with_capacity(commands.len());
        for command in commands {
            match self.execute(command) {
                Ok(opposite) => done.push(opposite),
                Err(e) => {
                    for opposite in done.into_iter().rev() {
                        // Each opposite was produced from the state it now
                        // returns to, so it applies.
                        let undone = self.execute(opposite);
                        debug_assert!(undone.is_ok(), "rollback refused: {undone:?}");
                    }
                    return Err(e);
                }
            }
        }
        done.reverse();
        Ok(Command::Batch(done))
    }

    /// Puts `fixture` in place of the one with the same number, at the same
    /// place in the list.
    fn replace(&mut self, fixture: Fixture) {
        if let Some(slot) = self.patch.fixtures.iter_mut().find(|f| f.id == fixture.id) {
            *slot = fixture;
        }
    }
}
