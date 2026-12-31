//! The changes a show accepts. Each one is checked, applied, and returns
//! its exact opposite, which puts everything back when a later one of the
//! same `Batch` is refused.
//!
//! The window builds commands on user actions (patch view, a fixture's
//! card, add dialog, GDTF import, Interfaces view's destinations) and
//! gives them to `Show::apply`. All on the window's thread.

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
    /// Puts a fixture in another mode of its type (an index), where it is:
    /// refused when its channels no longer fit there (checked as for
    /// `AddFixture`). Its values stay; those the mode has no channel for
    /// do nothing.
    SetMode(FixtureId, usize),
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
    /// Puts another description in the place of type `index`, for every
    /// fixture that uses it. `modes`: those that change mode with it (by
    /// their number, an index in the new type); the others keep theirs.
    /// Refused when one of them would not fit where it is any more
    /// (checked as for `AddFixture`), or would have no mode. Values stay,
    /// as for `SetMode`.
    ReplaceType { index: usize, fixture_type: FixtureType, modes: Vec<(FixtureId, usize)> },
    /// Replaces the network card and every destination, once checked.
    SetOutputs(OutputSettings),
    /// Several changes as one: all applied, or none.
    Batch(Vec<Command>),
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
            Command::SetMode(id, mode) => {
                let current = self.fixture(id)?;
                let changed = Fixture { mode, ..current.clone() };
                self.patch.check(&changed)?;
                let previous = current.mode;
                self.replace(changed);
                Ok(Command::SetMode(id, previous))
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
                check_modes(&fixture_type)?;
                self.patch.types.push(fixture_type);
                Ok(Command::RemoveLastType)
            }
            Command::RemoveLastType => self.remove_last_type(),
            Command::ReplaceType { index, fixture_type, modes } => self.replace_type(index, fixture_type, &modes),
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

    /// Every fixture of the type is checked against the patch as it would
    /// be: two neighbours of the type may both grow.
    fn replace_type(&mut self, index: usize, fixture_type: FixtureType, modes: &[(FixtureId, usize)]) -> Result<Command, PatchError> {
        check_modes(&fixture_type)?;
        let mut patch = self.patch.clone();
        let place = patch.types.get_mut(index).ok_or(PatchError::UnknownType(index))?;
        let previous = std::mem::replace(place, fixture_type);
        let mut before = Vec::new();
        for (id, mode) in modes {
            let fixture = patch.fixtures.iter_mut().find(|f| f.id == *id && f.fixture_type == index).ok_or(PatchError::UnknownFixture(*id))?;
            before.push((*id, std::mem::replace(&mut fixture.mode, *mode)));
        }
        for fixture in patch.fixtures.iter().filter(|f| f.fixture_type == index) {
            patch.check(fixture)?;
        }
        self.patch = patch;
        // Last change first: a number given twice goes back to its first.
        before.reverse();
        Ok(Command::ReplaceType { index, fixture_type: previous, modes: before })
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

/// The same rule the show file's reader applies: a type accepted here can
/// always be saved and opened again.
fn check_modes(fixture_type: &FixtureType) -> Result<(), PatchError> {
    match fixture_type.modes.iter().find_map(|m| m.check().err().map(|why| (m.name.clone(), why))) {
        Some((mode, why)) => Err(PatchError::BrokenMode { mode, why }),
        None => Ok(()),
    }
}
