//! The show, changed only through commands (see `command.rs`). Undoing is
//! the window's, for the whole show at once (`apps/softlight/src/history.rs`):
//! it keeps copies of this one.
//!
//! The window holds one `Show` and calls it on its own thread: `apply` on
//! each user change, `data` on each save and recovery copy (a full copy of
//! the patch: cheap at a show's size).

use std::sync::atomic::{AtomicU64, Ordering};

use crate::command::Command;
use crate::outputs::OutputSettings;
use crate::patch::{Patch, PatchError};
use crate::render::{Values, unit};

/// Revisions are numbered across every show of the program, so a newly
/// opened show never has the same revision as the one it replaces (what
/// was sent for one would otherwise pass for the other).
static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

/// A revision number never handed out before in this run.
fn next_revision() -> u64 {
    NEXT_REVISION.fetch_add(1, Ordering::Relaxed)
}

/// Everything a show holds: what a show file stores.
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

/// A show being worked on: its content (as in [`ShowData`]). Its fields
/// change only through [`Show::apply`].
#[derive(Debug, Clone, Default)]
pub struct Show {
    pub(crate) patch: Patch,
    pub(crate) values: Values,
    /// Kept within 0..=1.
    pub(crate) master: f32,
    pub(crate) outputs: OutputSettings,
    /// A number that changes with every change and is never shared by two
    /// different contents: the window compares it to know whether there are
    /// unsaved changes (`apps/softlight/src/session.rs`).
    revision: u64,
}

impl Show {
    /// An empty show with the built-in fixture types, master at full.
    #[must_use]
    pub fn new() -> Self {
        Self::from_data(ShowData { patch: Patch { types: crate::builtin::types(), fixtures: Vec::new() }, master: 1.0, ..ShowData::default() })
    }

    /// A show as it was saved.
    #[must_use]
    pub fn from_data(data: ShowData) -> Self {
        Self { patch: data.patch, values: data.values, master: unit(data.master), outputs: data.outputs, revision: next_revision() }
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

    /// A number that changes with every change: equal revisions mean the
    /// same content.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Applies a command after checking it. When it is refused, nothing
    /// changes, not even the revision.
    pub fn apply(&mut self, command: Command) -> Result<(), PatchError> {
        self.execute(command)?;
        self.revision = next_revision();
        Ok(())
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

    /// « LED RGBW »: 4 channels in its first mode, 5 in its second.
    fn rgbw(id: u32, channel: u16) -> Fixture {
        Fixture { fixture_type: builtin::RGBW, ..rgb(id, channel) }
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
    fn a_mode_changes_where_the_fixture_is_or_not_at_all() {
        let mut show = Show::new();
        for fixture in [rgbw(1, 1), rgbw(2, 5), rgbw(3, 509)] {
            show.apply(Command::AddFixture(fixture)).unwrap();
        }
        show.apply(set_red(2, 0.7)).unwrap();
        let (before, revision) = (show.data(), show.revision());
        let address = Address { universe: 1, channel: 509 };
        assert_eq!(show.apply(Command::SetMode(FixtureId(1), 1)), Err(PatchError::Overlap { id: FixtureId(1), with: FixtureId(2) }), "5 channels do not fit before 5");
        assert_eq!(show.apply(Command::SetMode(FixtureId(3), 1)), Err(PatchError::OutOfUniverse { id: FixtureId(3), address, footprint: 5 }));
        assert_eq!(show.apply(Command::SetMode(FixtureId(2), 2)), Err(PatchError::UnknownMode { fixture_type: builtin::RGBW, mode: 2 }));
        assert_eq!(show.apply(Command::SetMode(FixtureId(9), 0)), Err(PatchError::UnknownFixture(FixtureId(9))));
        assert_eq!((show.data(), show.revision()), (before, revision));
        // Where there is room, only the mode changes.
        show.apply(Command::SetMode(FixtureId(2), 1)).unwrap();
        assert_eq!(show.patch.fixture(FixtureId(2)), Some(&Fixture { mode: 1, ..rgbw(2, 5) }));
        assert_eq!(red(&show, 2), Some(0.7));
    }

    #[test]
    fn a_batch_applies_everything_or_nothing() {
        let mut show = Show::new();
        let clash = Command::Batch(vec![Command::AddFixture(rgb(1, 1)), set_red(1, 0.5), Command::AddFixture(rgb(2, 2))]);
        assert!(show.apply(clash).is_err());
        assert!(show.patch.fixtures.is_empty());
        assert_eq!(red(&show, 1), None);
    }

    #[test]
    fn a_refused_batch_puts_everything_back() {
        let mut show = Show::new();
        let (types, target) = (show.patch.types.len(), sl_engine::Target::ArtNet { node: std::net::Ipv4Addr::new(2, 0, 0, 10), port: sl_dmx::artnet::PortAddress::new(0).unwrap() });
        for command in [Command::AddFixture(rgb(1, 1)), Command::AddFixture(rgb(2, 4)), Command::AddFixture(rgbw(3, 10)), set_red(1, 0.7)] {
            show.apply(command).unwrap();
        }
        let (before, revision) = (show.data(), show.revision());
        let refused = Command::Batch(vec![
            set_red(1, 0.2),
            Command::Rename(FixtureId(1), "Face".to_owned()),
            Command::Move(FixtureId(1), Position { x: 1.0, y: 2.0 }),
            Command::SetAddress(FixtureId(1), Some(Address { universe: 2, channel: 5 })),
            Command::SetMode(FixtureId(3), 1),
            Command::SetMaster(0.3),
            Command::AddType(builtin::types().remove(builtin::RGB)),
            Command::RemoveLastType,
            Command::ReplaceType { index: builtin::RGBW, fixture_type: two_modes(4, 6), modes: vec![(FixtureId(3), 0), (FixtureId(3), 1)] },
            Command::SetOutputs(OutputSettings { routes: vec![sl_engine::Route { universe: 1, target }], ..OutputSettings::default() }),
            Command::RemoveFixture(FixtureId(1)),
            Command::RemoveFixture(FixtureId(9)),
        ]);
        assert!(show.apply(refused).is_err(), "fixture 9 is nowhere");
        assert_eq!(show.data(), before, "fixture 1 at its place in the list, with its values");
        assert_eq!((show.revision(), show.patch.types.len()), (revision, types));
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
        show.apply(Command::RemoveFixture(FixtureId(1))).unwrap();
        show.apply(Command::RemoveLastType).unwrap();
        assert_eq!(show.patch.types.len(), builtin::types().len());
    }

    /// A type of two modes, of so many 8-bit channels each.
    fn two_modes(first: usize, second: usize) -> crate::FixtureType {
        let of = |name: &str, count: usize| crate::fixture_type::mode(name, &vec![(Attribute::Dimmer, crate::Resolution::Coarse, crate::fixture_type::Home::ZERO); count]);
        crate::FixtureType { manufacturer: "Essai".to_owned(), name: "Deux modes".to_owned(), modes: vec![of("A", first), of("B", second)], wheels: Vec::new() }
    }

    #[test]
    fn a_type_is_replaced_under_its_fixtures_when_they_all_still_fit() {
        let mut show = Show::new();
        show.apply(Command::AddType(two_modes(3, 5))).unwrap();
        let index = show.patch.types.len() - 1;
        for (id, channel) in [(1, 1), (2, 6)] {
            show.apply(Command::AddFixture(Fixture { fixture_type: index, ..rgb(id, channel) })).unwrap();
        }
        show.apply(set_red(1, 0.5)).unwrap();
        let replace = |fixture_type, modes| Command::ReplaceType { index, fixture_type, modes };
        let before = show.data();
        assert_eq!(show.apply(replace(two_modes(6, 6), Vec::new())), Err(PatchError::Overlap { id: FixtureId(1), with: FixtureId(2) }));
        assert!(matches!(show.apply(replace(crate::FixtureType { modes: Vec::new(), ..two_modes(1, 1) }, Vec::new())), Err(PatchError::UnknownMode { .. })));
        assert_eq!(show.apply(Command::ReplaceType { index: 99, fixture_type: two_modes(1, 1), modes: Vec::new() }), Err(PatchError::UnknownType(99)));
        assert_eq!(show.apply(replace(two_modes(3, 5), vec![(FixtureId(9), 1)])), Err(PatchError::UnknownFixture(FixtureId(9))));
        assert_eq!(show.data(), before, "refused: nothing changed");
        show.apply(replace(two_modes(6, 5), vec![(FixtureId(1), 1)])).unwrap();
        assert_eq!((show.patch.types[index].clone(), show.patch.fixtures[0].mode, show.patch.fixtures[1].mode), (two_modes(6, 5), 1, 0));
        assert_eq!(red(&show, 1), Some(0.5), "values stay");
    }

    #[test]
    fn output_settings_are_replaced_whole() {
        let mut show = Show::new();
        let target = sl_engine::Target::ArtNet { node: std::net::Ipv4Addr::new(2, 0, 0, 10), port: sl_dmx::artnet::PortAddress::new(0).unwrap() };
        let settings = OutputSettings { routes: vec![sl_engine::Route { universe: 1, target }], ..OutputSettings::default() };
        show.apply(Command::SetOutputs(settings.clone())).unwrap();
        assert_eq!(show.outputs(), &settings);
        show.apply(Command::SetOutputs(OutputSettings::default())).unwrap();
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
        assert_ne!(Show::new().revision(), Show::new().revision(), "two shows never share a revision");
    }

    #[test]
    fn positions_that_are_not_numbers_become_zero() {
        let mut show = Show::new();
        show.apply(Command::AddFixture(Fixture { position: Position { x: f32::NAN, y: 2.0 }, ..rgb(1, 1) })).unwrap();
        assert_eq!(show.patch.fixtures[0].position, Position { x: 0.0, y: 2.0 });
    }
}
