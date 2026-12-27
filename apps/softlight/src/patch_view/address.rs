//! The Patch view's address columns: « Univers » and « Adresse » (1 to
//! 512) edited as two numbers, applied when let go; the channels a fixture
//! takes (« 17 → 64, 48 canaux »); and what is wrong with an address,
//! said next to its row (two fixtures on the same channels, a fixture
//! running past channel 512). An address that would be wrong is never
//! applied: the row says why and the field goes back.
//!
//! Called by `patch_view::table` for each row, every frame the Patch view
//! is shown, and by the fixtures' card (`inspector_fixtures/card.rs`), on
//! the window's thread. The warnings of the whole patch are worked out
//! once per patch revision (`Warnings`), not every frame.

use std::collections::HashMap;

use egui::Ui;
use sl_show::{Address, Fixture, FixtureId, Patch, PatchError};

/// « 17 → 64, 48 canaux »: where a fixture's channels start and end (a
/// fixture not patched: only how many).
#[must_use]
pub fn span_text(address: Option<Address>, footprint: u16) -> String {
    let count = if footprint <= 1 { "1 canal".to_owned() } else { format!("{footprint} canaux") };
    match address {
        Some(a) if footprint <= 1 => format!("{}, {count}", a.channel),
        Some(a) => format!("{} → {}, {count}", a.channel, u32::from(a.channel) + u32::from(footprint) - 1),
        None => count,
    }
}

/// What would be wrong with `fixture` at `at`, in French for its row:
/// `None` when the address is fine.
#[must_use]
pub fn problem(patch: &Patch, fixture: &Fixture, at: Address) -> Option<String> {
    let candidate = Fixture { address: Some(at), ..fixture.clone() };
    match patch.check(&candidate) {
        Ok(()) => None,
        Err(PatchError::OutOfUniverse { footprint, address, .. }) => Some(out_of_universe(address, footprint)),
        Err(PatchError::Overlap { with, .. }) => Some(overlap(patch, with)),
        Err(other) => Some(other.to_string()),
    }
}

/// A fixture running past channel 512 (or at universe or channel 0).
fn out_of_universe(at: Address, footprint: u16) -> String {
    if at.universe == 0 || at.channel == 0 {
        return "Univers et adresse commencent à 1".to_owned();
    }
    let last = u32::from(at.channel) + u32::from(footprint.max(1)) - 1;
    format!("Dépasse l'univers : finirait au canal {last} (512 au plus)")
}

/// Two fixtures on the same channels: names the other one and where it is.
fn overlap(patch: &Patch, with: FixtureId) -> String {
    let Some(other) = patch.fixture(with) else { return format!("Chevauche le n° {}", with.0) };
    let footprint = patch.mode_of(other).map_or(1, sl_show::Mode::footprint);
    let place = other.address.map_or_else(String::new, |a| format!(" (univers {}, {})", a.universe, span_text(Some(a), footprint)));
    format!("Chevauche le n° {} « {} »{place}", with.0, other.name)
}

/// What is wrong with each patched fixture where it is, by number (a show
/// file written elsewhere may hold what the patch view would refuse).
#[must_use]
pub fn warnings(patch: &Patch) -> HashMap<FixtureId, String> {
    patch.fixtures.iter().filter_map(|f| f.address.and_then(|at| problem(patch, f, at)).map(|why| (f.id, why))).collect()
}

/// The patch's warnings, worked out again only when the patch changed.
#[derive(Debug, Default)]
pub struct Warnings {
    /// The patch revision they were worked out for.
    revision: Option<u64>,
    /// By fixture number.
    by_fixture: HashMap<FixtureId, String>,
}

impl Warnings {
    /// The warnings of `patch` as it is now.
    pub fn of(&mut self, patch: &sl_show::Show) -> &HashMap<FixtureId, String> {
        if self.revision != Some(patch.revision()) {
            self.by_fixture = warnings(patch.patch());
            self.revision = Some(patch.revision());
        }
        &self.by_fixture
    }
}

/// The two numbers of an address (`id` tells them from others), each a
/// widget of its own: the table's cells « Univers » and « Adresse », or
/// `named`, « univers 1 » and « adresse 52 », where no column says it.
/// `hint`: what the channel's tooltip says. Returns the address shown (as
/// being edited) and, once a number is let go, the address asked for.
pub fn address_fields(ui: &mut Ui, id: egui::Id, address: Address, hint: &str, named: bool, editable: bool) -> (Address, Option<Address>) {
    let name = |name: &'static str| if named { name } else { "" };
    let mut field = |key: &str, value: u16, most: u16, name: &str, hint: &str| {
        let number = |ui: &mut Ui| settled_number(ui, id.with(key), value, (1..=most, name), hint);
        ui.add_enabled_ui(editable, number).inner
    };
    let (universe, universe_shown) = field("u", address.universe, u16::MAX, name("univers "), "Univers DMX : 1, 2, 3…");
    let (channel, channel_shown) = field("c", address.channel, sl_dmx::DMX_SLOT_COUNT, name("adresse "), hint);
    let shown = Address { universe: universe_shown, channel: channel_shown };
    let asked = (universe.is_some() || channel.is_some()).then(|| Address { universe: universe.unwrap_or(address.universe), channel: channel.unwrap_or(address.channel) });
    (shown, asked)
}

/// A number after its name, edited by dragging or typing, given back only
/// once the gesture ends (drag released, field left); also the value shown
/// now.
fn settled_number(ui: &mut Ui, id: egui::Id, current: u16, (range, name): (std::ops::RangeInclusive<u16>, &str), hint: &str) -> (Option<u16>, u16) {
    let mut value = ui.data_mut(|d| d.get_temp::<u16>(id)).unwrap_or(current);
    let response = ui.add(egui::DragValue::new(&mut value).range(range).prefix(name)).on_hover_text(hint);
    let ended = response.drag_stopped() || response.lost_focus() || (response.changed() && !response.dragged() && !response.has_focus());
    if ended {
        ui.data_mut(|d| d.remove::<u16>(id));
        return ((value != current).then_some(value), value);
    }
    if response.changed() {
        ui.data_mut(|d| d.insert_temp(id, value));
    }
    (None, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_show::{Position, builtin};

    fn rgb(id: u32, universe: u16, channel: u16) -> Fixture {
        Fixture { id: FixtureId(id), name: format!("Barre {id}"), fixture_type: builtin::RGB, mode: 0, address: Some(Address { universe, channel }), position: Position::default() }
    }

    #[test]
    fn the_channels_column_says_where_a_fixture_starts_and_ends() {
        let at = Some(Address { universe: 1, channel: 17 });
        assert_eq!(span_text(at, 48), "17 → 64, 48 canaux");
        assert_eq!(span_text(at, 1), "17, 1 canal");
        assert_eq!(span_text(None, 11), "11 canaux");
        assert_eq!(span_text(None, 1), "1 canal");
    }

    #[test]
    fn an_overlap_or_a_fixture_past_512_is_said_next_to_its_row() {
        let patch = Patch { types: builtin::types(), fixtures: vec![rgb(1, 1, 1), rgb(2, 1, 4)] };
        let moved = rgb(2, 1, 4);
        assert_eq!(problem(&patch, &moved, Address { universe: 1, channel: 4 }), None, "where it is");
        assert_eq!(problem(&patch, &moved, Address { universe: 1, channel: 3 }).as_deref(), Some("Chevauche le n° 1 « Barre 1 » (univers 1, 1 → 3, 3 canaux)"));
        assert_eq!(problem(&patch, &moved, Address { universe: 1, channel: 511 }).as_deref(), Some("Dépasse l'univers : finirait au canal 513 (512 au plus)"));
        assert_eq!(problem(&patch, &moved, Address { universe: 2, channel: 1 }), None, "another universe is free");
        assert!(warnings(&patch).is_empty());
        // A file written elsewhere: two fixtures on the same channels.
        let wrong = Patch { types: builtin::types(), fixtures: vec![rgb(1, 1, 1), rgb(2, 1, 2), rgb(3, 1, 511)] };
        let said = warnings(&wrong);
        assert!(said.get(&FixtureId(1)).is_some_and(|w| w.contains("n° 2")) && said.get(&FixtureId(2)).is_some_and(|w| w.contains("n° 1")));
        assert!(said.get(&FixtureId(3)).is_some_and(|w| w.contains("512")));
    }

    #[test]
    fn the_warnings_are_worked_out_again_only_when_the_patch_changes() {
        let mut show = sl_show::Show::new();
        show.apply(sl_show::Command::AddFixture(rgb(1, 1, 1))).unwrap();
        let mut cached = Warnings::default();
        assert!(cached.of(&show).is_empty());
        let revision = cached.revision;
        assert!(cached.of(&show).is_empty());
        assert_eq!(cached.revision, revision);
        show.apply(sl_show::Command::AddFixture(rgb(2, 1, 4))).unwrap();
        cached.of(&show);
        assert_eq!(cached.revision, Some(show.revision()));
    }
}
