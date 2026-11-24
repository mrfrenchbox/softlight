//! The patch: which fixtures exist, of which type and mode, and where they
//! sit in the DMX universes. Every change is checked: a fixture must fit
//! in its universe and must not share channels with another one.
//!
//! On the window's thread: `check` runs when a command adds, restores or
//! readdresses a fixture (`command.rs`) and for each fixture of a show
//! file being read (`sl-store`); `first_free` when the add dialog or the
//! patch view looks for room; `mode_of` for every fixture on each frame
//! (the renderer). The checks compare against every other fixture: fine
//! at a show's size.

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
        if universe == 0 {
            return None;
        }
        (1..=sl_dmx::DMX_SLOT_COUNT).map(|channel| Address { universe, channel }).find(|address| {
            let wanted = span(address.channel, footprint);
            wanted.1 <= u32::from(sl_dmx::DMX_SLOT_COUNT) && self.fixtures.iter().all(|f| self.taken(f, universe).is_none_or(|taken| !overlaps(wanted, taken)))
        })
    }

    /// The channels a patched fixture takes in `universe`, first and last.
    /// A fixture whose type is broken still holds at least its first
    /// channel, so one broken fixture never blocks the rest of a universe.
    fn taken(&self, fixture: &Fixture, universe: u16) -> Option<(u32, u32)> {
        let address = fixture.address.filter(|a| a.universe == universe)?;
        Some(span(address.channel, self.mode_of(fixture).map_or(1, Mode::footprint)))
    }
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
