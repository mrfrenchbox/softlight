//! The little switches (« DIP ») many cheap fixtures take their address
//! from: which ones to push up for an address, and an address that does
//! without a broken one. Switches 1 to 9 are worth 1, 2, 4… 256; the tenth,
//! when there is one, chooses DMX or a built-in program and is said apart.
//!
//! `dip_button` is drawn by the Patch view for each patched row, every
//! frame, on the window's thread; the fixtures' card says the same switches
//! in a line (`raised`). The rules are pure functions. The broken switches
//! ticked are kept while softlight runs, never saved.

use std::collections::HashMap;

use egui::{PopupCloseBehavior, RichText, Ui, Vec2};
use sl_show::{Address, Fixture, FixtureId, Patch};

use crate::theme;
use crate::widgets::choice_button;

/// Switches that make the address.
const SWITCHES: u16 = 9;
/// A switch, drawn upright like the real ones.
const SWITCH_SIZE: Vec2 = Vec2::new(24.0, 34.0);

/// Broken switches by fixture: bit n is switch n + 1.
pub type Broken = HashMap<FixtureId, u16>;

/// The switches to push up for `channel`: bit n is switch n + 1.
const fn up(channel: u16) -> u16 {
    channel & ((1 << SWITCHES) - 1)
}

/// The numbers written on the switches of `bits`: « 1, 6 ».
fn numbers(bits: u16) -> String {
    let list: Vec<String> = (0..SWITCHES).filter(|n| bits & (1 << n) != 0).map(|n| (n + 1).to_string()).collect();
    list.join(", ")
}

/// « leviers 3, 5, 6 »: the switches to push up for `channel`; `None` for
/// 512, which they cannot make.
#[must_use]
pub fn raised(channel: u16) -> Option<String> {
    let bits = up(channel);
    let name = if bits.count_ones() > 1 { "leviers" } else { "levier" };
    (bits != 0).then(|| format!("{name} {}", numbers(bits)))
}

/// The first address, from the fixture's own on, then from 1, that leaves
/// the `broken` switches down, is free, and fits. Address 512 needs a
/// switch these fixtures do not have.
fn without(patch: &Patch, fixture: &Fixture, at: Address, broken: u16) -> Option<Address> {
    let last = (1 << SWITCHES) - 1;
    (at.channel..=last)
        .chain(1..at.channel)
        .filter(|channel| up(*channel) & broken == 0)
        .map(|channel| Address { universe: at.universe, channel })
        .find(|candidate| super::address::problem(patch, fixture, *candidate).is_none())
}

/// The « DIP » button of a row and what it opens. Returns the address asked
/// for, when the user takes the one that spares the broken switches.
pub fn dip_button(ui: &mut Ui, patch: &Patch, fixture: &Fixture, at: Address, broken: &mut Broken, editable: bool) -> Option<Address> {
    let mut asked = None;
    let button = ui.small_button("DIP").on_hover_text("Les petits interrupteurs à lever sur l'appareil pour cette adresse");
    egui::Popup::menu(&button).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_max_width(290.0);
        asked = switches(ui, patch, fixture, at, broken, editable);
        if asked.is_some() {
            ui.close();
        }
    });
    asked
}

/// The nine switches as they must be, those to push up in colour; a click
/// says that one is broken.
fn switches(ui: &mut Ui, patch: &Patch, fixture: &Fixture, at: Address, broken: &mut Broken, editable: bool) -> Option<Address> {
    if at.channel > up(at.channel) {
        ui.label("L'adresse 512 ne se règle pas avec 9 interrupteurs.");
        return None;
    }
    ui.label(RichText::new(format!("Adresse {} : lever {}", at.channel, numbers(up(at.channel)))).strong());
    let mut out = broken.get(&fixture.id).copied().unwrap_or(0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for n in 0..SWITCHES {
            let bit = 1 << n;
            let (raised, dead) = (up(at.channel) & bit != 0, out & bit != 0);
            let tip = if dead { "En panne (reste en bas). Clic : il marche" } else { "Clic : cet interrupteur est en panne et reste en bas" };
            let mut switch = choice_button(raised, &(n + 1).to_string()).min_size(SWITCH_SIZE);
            if dead {
                switch = switch.stroke(egui::Stroke::new(1.5, theme::DANGER));
            }
            if ui.add(switch).on_hover_text(tip).clicked() {
                out ^= bit;
            }
        }
    });
    if out == 0 { broken.remove(&fixture.id) } else { broken.insert(fixture.id, out) };
    ui.label(RichText::new("Le 10, s'il existe, choisit le mode DMX : voir la notice (souvent levé).").small().color(theme::TEXT_FAINT));
    if up(at.channel) & out == 0 {
        return None;
    }
    let Some(free) = without(patch, fixture, at, out) else {
        ui.label(RichText::new("Aucune adresse libre sans cet interrupteur dans cet univers.").color(theme::WARN));
        return None;
    };
    let text = format!("Passer à l'adresse {} (lever {})", free.channel, numbers(up(free.channel)));
    ui.add_enabled(editable, egui::Button::new(text)).on_hover_text("Libre, et sans l'interrupteur en panne").on_disabled_hover_text(crate::edit_rules::PATCH_LOCKED).clicked().then_some(free)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_show::{Position, builtin};

    fn rgb(id: u32, channel: u16) -> Fixture {
        Fixture { id: FixtureId(id), name: format!("Tube {id}"), fixture_type: builtin::RGB, mode: 0, address: Some(Address { universe: 1, channel }), position: Position::default() }
    }

    #[test]
    fn the_switches_of_an_address_are_its_powers_of_two() {
        for (channel, switches) in [(1, "1"), (33, "1, 6"), (129, "1, 8"), (257, "1, 9"), (511, "1, 2, 3, 4, 5, 6, 7, 8, 9")] {
            assert_eq!(numbers(up(channel)), switches, "{channel}");
        }
        assert_eq!(up(512), 0, "needs a tenth");
        assert_eq!([52, 1, 512].map(raised), [Some("leviers 3, 5, 6".to_owned()), Some("levier 1".to_owned()), None]);
    }

    #[test]
    fn a_broken_switch_gives_the_next_free_address_that_leaves_it_down() {
        let (tube, other) = (rgb(1, 81), rgb(2, 129));
        let patch = Patch { types: builtin::types(), fixtures: vec![tube.clone(), other] };
        let at = Address { universe: 1, channel: 81 };
        assert_eq!(numbers(up(81)), "1, 5, 7");
        // The seventh is broken: 82 to 127 need it, 128 to 131 are taken.
        assert_eq!(without(&patch, &tube, at, 1 << 6).map(|a| a.channel), Some(132));
        // With no switch left, no address.
        assert_eq!(without(&patch, &tube, at, u16::MAX), None);
        // Past the end, it looks again from the start.
        let high = Address { universe: 1, channel: 300 };
        assert_eq!(without(&patch, &tube, high, 1 << 8).map(|a| a.channel), Some(1));
    }
}
