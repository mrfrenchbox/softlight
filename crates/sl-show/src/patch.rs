//! The patch: which fixtures exist, of which type and mode, and where they
//! sit in the DMX universes. Every change is checked: a fixture must fit
//! in its universe and must not share channels with another one.
//!
//! On the window's thread: `check` runs when a command adds, restores or
//! readdresses a fixture or changes its mode (`command.rs`) and for each
//! fixture of a show file being read (`sl-store`); `first_free` when the
//! add dialog looks for room in one universe, `room_for` when fixtures
//! already there have to go elsewhere; `mode_of` for every fixture on each
//! frame (the renderer). The checks compare against every other fixture:
//! fine at a show's size.

use crate::fixture_type::{FixtureType, Mode};

/// A fixture's number, as on a console (101, 102…). Stable when others are
/// added or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FixtureId(pub u32);

/// Where a fixture starts: universe (1 and up) and channel (1..=512).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Address {
    /// softlight's universe number, 1 and up.
    pub universe: u16,
    /// The fixture's first channel, 1..=512.
    pub channel: u16,
}

/// Where a fixture stands on the plan, in metres from the stage's centre:
/// `x` towards stage left as seen from the audience, `y` upstage.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Position {
    /// Metres towards stage left.
    pub x: f32,
    /// Metres upstage.
    pub y: f32,
}

impl Position {
    /// The same position with anything that is not a number set to 0, so
    /// a bad value never reaches the show or its file.
    #[must_use]
    pub fn finite(self) -> Self {
        let keep = |v: f32| if v.is_finite() { v } else { 0.0 };
        Self { x: keep(self.x), y: keep(self.y) }
    }
}

/// A fixture in the show.
#[derive(Debug, Clone, PartialEq)]
pub struct Fixture {
    /// Its number, unique in the show.
    pub id: FixtureId,
    /// The name the user gave it.
    pub name: String,
    /// Index into the show's fixture types.
    pub fixture_type: usize,
    /// Index into that type's modes.
    pub mode: usize,
    /// `None`: in the show but not sent anywhere yet.
    pub address: Option<Address>,
    /// Where it stands on the plan.
    pub position: Position,
}

/// Why a patch change is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchError {
    /// No fixture type at this index.
    UnknownType(usize),
    /// The type (`fixture_type`, an index) has no mode at index `mode`.
    UnknownMode { fixture_type: usize, mode: usize },
    /// No fixture has this number.
    UnknownFixture(FixtureId),
    /// Another fixture already has this number.
    IdTaken(FixtureId),
    /// Universe 0, channel 0, or a fixture that runs past channel 512
    /// (the fixture `id`, the `address` asked, its `footprint` in channels).
    OutOfUniverse { id: FixtureId, address: Address, footprint: u16 },
    /// Two fixtures would share channels: `id` would overlap `with`.
    Overlap { id: FixtureId, with: FixtureId },
    /// A fixture type cannot be removed while fixtures use it (or while
    /// types added after it remain).
    TypeInUse(usize),
    /// More output routes than the engine sends.
    TooManyRoutes(usize),
    /// A USB destination for universe 0, or for an output a box cannot
    /// have (see `sl_engine::MAX_PORTS`); `port` counts from 0.
    BadUsbRoute { universe: u16, port: u8 },
    /// A fixture type with a mode that breaks `Mode::check`: the mode's
    /// name and the reason.
    BrokenMode { mode: String, why: crate::fixture_type::ModeError },
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownType(t) => write!(f, "type de projecteur {t} inconnu"),
            Self::UnknownMode { fixture_type, mode } => write!(f, "mode {mode} inconnu pour le type {fixture_type}"),
            Self::UnknownFixture(id) => write!(f, "projecteur {} inconnu", id.0),
            Self::IdTaken(id) => write!(f, "le numéro {} est déjà pris", id.0),
            Self::OutOfUniverse { id, address, footprint } => write!(
                f,
                "le projecteur {} ({footprint} canaux) ne tient pas à l'adresse {}.{:03}",
                id.0, address.universe, address.channel
            ),
            Self::Overlap { id, with } => write!(f, "le projecteur {} chevaucherait le projecteur {}", id.0, with.0),
            Self::TypeInUse(t) => write!(f, "le type de projecteur {t} est encore utilisé"),
            Self::TooManyRoutes(n) => write!(f, "{n} destinations de sortie, c'est plus que le moteur n'en envoie"),
            Self::BadUsbRoute { universe, port } => write!(f, "destination USB impossible (univers {universe}, sortie {})", u16::from(*port) + 1),
            Self::BrokenMode { mode, why } => write!(f, "le mode « {mode} » ne tient pas ({why}) : type refusé"),
        }
    }
}

impl std::error::Error for PatchError {}

/// Every fixture of the show and the types they use.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Patch {
    /// Fixture types; fixtures refer to them by index, so types are only
    /// added at the end and removed from the end.
    pub types: Vec<FixtureType>,
    /// Every fixture, in the order the patch view lists them.
    pub fixtures: Vec<Fixture>,
}

impl Patch {
    /// The mode a fixture uses.
    pub fn mode_of(&self, fixture: &Fixture) -> Result<&Mode, PatchError> {
        let fixture_type = self.types.get(fixture.fixture_type).ok_or(PatchError::UnknownType(fixture.fixture_type))?;
        fixture_type.modes.get(fixture.mode).ok_or(PatchError::UnknownMode { fixture_type: fixture.fixture_type, mode: fixture.mode })
    }

    /// The fixture with number `id`, if any (a linear search).
    #[must_use]
    pub fn fixture(&self, id: FixtureId) -> Option<&Fixture> {
        self.fixtures.iter().find(|f| f.id == id)
    }

    /// Checks that `candidate` could be in the patch (replacing the fixture
    /// with the same id, if any).
    pub fn check(&self, candidate: &Fixture) -> Result<(), PatchError> {
        let footprint = self.mode_of(candidate)?.footprint();
        let Some(address) = candidate.address else { return Ok(()) };
        let wanted = span(address.channel, footprint);
        if address.universe == 0 || address.channel == 0 || wanted.1 > u32::from(sl_dmx::DMX_SLOT_COUNT) {
            return Err(PatchError::OutOfUniverse { id: candidate.id, address, footprint });
        }
        for other in self.fixtures.iter().filter(|f| f.id != candidate.id) {
            let Some(taken) = self.taken(other, address.universe) else { continue };
            if overlaps(wanted, taken) {
                return Err(PatchError::Overlap { id: candidate.id, with: other.id });
            }
        }
        Ok(())
    }

    /// The first free start channel for `footprint` channels in `universe`
    /// (1 and up), by the same rules as [`Patch::check`].
    #[must_use]
    pub fn first_free(&self, universe: u16, footprint: u16) -> Option<Address> {
        self.first_free_beside(universe, footprint, &[])
    }

    /// Where fixtures taking `footprints` channels each could go, one after
    /// the other (`in_a_row`): the first free start of `universe`, else of
    /// the universes after it. `moving` are left aside: the fixtures being
    /// moved, which free their channels. A row that fits in a universe
    /// stays in one; a longer one starts at a universe's first channel.
    /// `None`: no universe is left for it.
    #[must_use]
    pub fn room_for(&self, universe: u16, footprints: &[u16], moving: &[FixtureId]) -> Option<Address> {
        let total: u32 = footprints.iter().map(|f| u32::from((*f).max(1))).sum();
        let in_one = u16::try_from(total).ok().filter(|total| *total <= sl_dmx::DMX_SLOT_COUNT);
        let from = universe.max(1);
        // The universe after the last one used is free.
        let used = self.fixtures.iter().filter_map(|f| f.address).map(|a| a.universe).max().unwrap_or(0);
        (from..=used.saturating_add(1).max(from)).find_map(|universe| match in_one {
            Some(total) => self.first_free_beside(universe, total, moving),
            None => Some(Address { universe, channel: 1 }).filter(|start| self.is_free_row(*start, footprints, moving)),
        })
    }

    /// `first_free`, the fixtures `moving` left aside.
    fn first_free_beside(&self, universe: u16, footprint: u16, moving: &[FixtureId]) -> Option<Address> {
        if universe == 0 {
            return None;
        }
        let taken = self.taken_beside(universe, moving);
        (1..=sl_dmx::DMX_SLOT_COUNT).map(|channel| Address { universe, channel }).find(|address| fits(span(address.channel, footprint), &taken))
    }

    /// Whether fixtures taking `footprints` channels each fit one after the
    /// other from `start`, the fixtures `moving` left aside.
    fn is_free_row(&self, start: Address, footprints: &[u16], moving: &[FixtureId]) -> bool {
        let row: Vec<(Address, u16)> = in_a_row(start, footprints.iter().copied()).zip(footprints.iter().copied()).collect();
        // Past the last universe, the row would come back over itself.
        row.is_sorted_by(|a, b| a.0 < b.0)
            && row.chunk_by(|a, b| a.0.universe == b.0.universe).all(|part| {
                let taken = part.first().map_or_else(Vec::new, |(at, _)| self.taken_beside(at.universe, moving));
                part.iter().all(|(at, footprint)| fits(span(at.channel, *footprint), &taken))
            })
    }

    /// The channels taken in `universe`, first and last of each fixture,
    /// the fixtures `moving` left aside.
    fn taken_beside(&self, universe: u16, moving: &[FixtureId]) -> Vec<(u32, u32)> {
        self.fixtures.iter().filter(|f| !moving.contains(&f.id)).filter_map(|f| self.taken(f, universe)).collect()
    }

    /// The channels a patched fixture takes in `universe`, first and last.
    /// A fixture whose type is broken still holds at least its first
    /// channel, so one broken fixture never blocks the rest of a universe.
    #[must_use]
    pub fn taken(&self, fixture: &Fixture, universe: u16) -> Option<(u32, u32)> {
        let address = fixture.address.filter(|a| a.universe == universe)?;
        Some(span(address.channel, self.mode_of(fixture).map_or(1, Mode::footprint)))
    }
}

/// Start addresses of fixtures placed one after the other from `start`,
/// each taking its number of channels; in the next universe when one is
/// full. Worked out as it goes, checked against nothing.
pub fn in_a_row(start: Address, footprints: impl IntoIterator<Item = u16>) -> impl Iterator<Item = Address> {
    let mut next = start;
    footprints.into_iter().map(move |footprint| {
        if span(next.channel, footprint).1 > u32::from(sl_dmx::DMX_SLOT_COUNT) {
            next = Address { universe: next.universe.saturating_add(1), channel: 1 };
        }
        let here = next;
        next.channel = next.channel.saturating_add(footprint.max(1));
        here
    })
}

/// Whether the channels `wanted` (first and last) fit in a universe where
/// these are taken.
fn fits(wanted: (u32, u32), taken: &[(u32, u32)]) -> bool {
    wanted.1 <= u32::from(sl_dmx::DMX_SLOT_COUNT) && !taken.iter().any(|other| overlaps(wanted, *other))
}

/// First and last channel of `footprint` channels from `first`; an empty
/// footprint still takes its start channel.
fn span(first: u16, footprint: u16) -> (u32, u32) {
    let first = u32::from(first);
    (first, first + u32::from(footprint.max(1)) - 1)
}

/// Whether two channel ranges (first and last, both included) share a
/// channel.
const fn overlaps(a: (u32, u32), b: (u32, u32)) -> bool {
    a.0 <= b.1 && b.0 <= a.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin;

    fn patch() -> Patch {
        Patch { types: builtin::types(), fixtures: Vec::new() }
    }

    fn fixture(id: u32, ty: usize, universe: u16, channel: u16) -> Fixture {
        Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode: 0, address: Some(Address { universe, channel }), position: Position::default() }
    }

    #[test]
    fn a_fixture_must_fit_in_its_universe() {
        let p = patch();
        let rgb = builtin::RGB;
        assert!(p.check(&fixture(1, rgb, 1, 510)).is_ok());
        assert!(matches!(p.check(&fixture(1, rgb, 1, 511)), Err(PatchError::OutOfUniverse { .. })));
        assert!(matches!(p.check(&fixture(1, rgb, 0, 1)), Err(PatchError::OutOfUniverse { .. })));
        assert!(matches!(p.check(&fixture(1, rgb, 1, 0)), Err(PatchError::OutOfUniverse { .. })));
    }

    #[test]
    fn two_fixtures_cannot_share_a_channel() {
        let mut p = patch();
        p.fixtures.push(fixture(1, builtin::RGB, 1, 1)); // channels 1-3
        assert_eq!(p.check(&fixture(2, builtin::RGB, 1, 3)), Err(PatchError::Overlap { id: FixtureId(2), with: FixtureId(1) }));
        assert!(p.check(&fixture(2, builtin::RGB, 1, 4)).is_ok());
        assert!(p.check(&fixture(2, builtin::RGB, 2, 1)).is_ok(), "another universe");
        assert!(p.check(&fixture(1, builtin::RGB, 1, 2)).is_ok(), "moving a fixture over itself");
    }

    #[test]
    fn the_first_free_address_skips_used_channels() {
        let mut p = patch();
        p.fixtures.push(fixture(1, builtin::RGB, 1, 1));
        p.fixtures.push(fixture(2, builtin::RGB, 1, 7));
        assert_eq!(p.first_free(1, 3), Some(Address { universe: 1, channel: 4 }));
        assert_eq!(p.first_free(1, 4), Some(Address { universe: 1, channel: 10 }));
    }

    #[test]
    fn the_first_free_address_follows_the_same_rules_as_the_check() {
        let mut p = patch();
        p.fixtures.push(fixture(1, builtin::RGB, 1, 508)); // 508-510
        assert_eq!(p.first_free(1, 3), Some(Address { universe: 1, channel: 1 }));
        p.fixtures.push(fixture(2, builtin::DIMMER, 1, 1));
        assert_eq!(p.first_free(1, 512), None, "no room left for a full universe");
        assert_eq!(p.first_free(0, 1), None, "universe 0 does not exist");
        let found = p.first_free(1, 3).unwrap();
        assert!(p.check(&Fixture { address: Some(found), ..fixture(3, builtin::RGB, 1, 1) }).is_ok());
    }

    #[test]
    fn room_is_looked_for_as_if_the_fixtures_being_moved_were_gone() {
        let mut p = patch();
        for (id, channel) in [(1, 1), (2, 4), (3, 7)] {
            p.fixtures.push(fixture(id, builtin::RGB, 1, channel)); // 1-9 taken
        }
        let at = |universe, channel| Some(Address { universe, channel });
        assert_eq!(p.room_for(1, &[4], &[]), at(1, 10));
        assert_eq!(p.room_for(1, &[4], &[FixtureId(2)]), at(1, 10), "it frees 3 channels only");
        assert_eq!(p.room_for(1, &[4], &[FixtureId(3)]), at(1, 7));
        assert_eq!(p.room_for(1, &[3, 3], &[FixtureId(1), FixtureId(2)]), at(1, 1), "one after the other");
        assert_eq!(p.room_for(1, &[3, 4], &[FixtureId(1), FixtureId(2)]), at(1, 10));
    }

    #[test]
    fn a_full_universe_sends_them_to_the_first_one_with_room() {
        let mut p = patch();
        p.fixtures.push(fixture(1, builtin::RGB, 1, 256));
        p.fixtures.push(fixture(2, builtin::RGB, 2, 300));
        assert_eq!(p.room_for(1, &[200, 100], &[]), Some(Address { universe: 3, channel: 1 }), "299 channels in a row at most in 1 and 2");
        assert_eq!(p.room_for(1, &[256], &[]), Some(Address { universe: 2, channel: 1 }));
        assert_eq!(p.room_for(9, &[256], &[]), Some(Address { universe: 9, channel: 1 }), "past the last one used");
        assert_eq!(p.room_for(0, &[1], &[]), Some(Address { universe: 1, channel: 1 }), "universe 0 does not exist");
        assert_eq!(p.first_free(1, 300), None, "in this universe only");
    }

    #[test]
    fn a_row_longer_than_a_universe_starts_at_its_first_channel() {
        let mut p = patch();
        p.fixtures.push(fixture(1, builtin::RGB, 1, 100));
        p.fixtures.push(fixture(2, builtin::RGB, 3, 100));
        // 20 bars of 48 channels: ten in a universe, ten in the next.
        let bars = [48; 20];
        assert_eq!(p.room_for(1, &bars, &[]), Some(Address { universe: 4, channel: 1 }), "2 is free, not 3");
        p.fixtures.retain(|f| f.id == FixtureId(1));
        assert_eq!(p.room_for(1, &bars, &[]), Some(Address { universe: 2, channel: 1 }));
        assert_eq!(p.room_for(1, &bars, &[FixtureId(1)]), Some(Address { universe: 1, channel: 1 }));
        // Only what the row takes of its last universe must be free.
        p.fixtures.push(fixture(3, builtin::RGB, 3, 481));
        assert_eq!(p.room_for(2, &bars, &[]), Some(Address { universe: 2, channel: 1 }));
        assert_eq!(p.room_for(u16::MAX, &bars, &[]), None, "no universe after the last one");
    }

    #[test]
    fn one_after_the_other_they_go_on_in_the_next_universe() {
        let at = |universe, channel| Address { universe, channel };
        let row: Vec<Address> = in_a_row(at(1, 505), [3, 5, 1, 512, 2]).collect();
        assert_eq!(row, [at(1, 505), at(1, 508), at(2, 1), at(3, 1), at(4, 1)]);
        let empty: Vec<Address> = in_a_row(at(1, 512), [0, 0]).collect();
        assert_eq!(empty, [at(1, 512), at(2, 1)], "an empty mode still takes its start channel");
    }

    #[test]
    fn a_fixture_with_a_broken_type_does_not_block_its_universe() {
        let mut p = patch();
        p.fixtures.push(Fixture { mode: 99, ..fixture(1, builtin::RGB, 1, 1) });
        assert!(p.check(&fixture(2, builtin::RGB, 1, 2)).is_ok());
        assert!(matches!(p.check(&fixture(2, builtin::RGB, 1, 1)), Err(PatchError::Overlap { .. })), "its first channel stays taken");
    }

    #[test]
    fn an_unpatched_fixture_is_always_fine() {
        let p = patch();
        let mut f = fixture(1, builtin::RGB, 1, 600);
        f.address = None;
        assert!(p.check(&f).is_ok());
    }
}
