//! The "Patch" view: every fixture of the real patch, with its number,
//! name, type, mode, DMX address and the canvas tab it lives in. Adding
//! (from a built-in type or a GDTF file), removing and re-addressing are
//! undoable here. Addresses apply when a number is let go, so the
//! addresses passed through on the way are never sent light.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::{Address, Command, FixtureId};

use crate::add_fixtures::AddDialog;
use crate::model::{Kind, Show};
use crate::patch_bridge::{address_text, kind_label};
use crate::theme;

#[derive(Debug, Default)]
pub struct PatchViewState {
    /// Selected fixtures, in the order they were clicked.
    selection: Vec<FixtureId>,
    pub add: Option<AddDialog>,
    /// Last message: text, whether it is an error.
    pub message: Option<(String, bool)>,
}

pub fn patch_view(ui: &mut Ui, show: &Show, patch: &mut sl_show::Show, state: &mut PatchViewState) {
    state.selection.retain(|id| patch.patch().fixture(*id).is_some());
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(theme::UNIT * 2.0);
        ui.horizontal(|ui| {
            ui.add_space(theme::UNIT * 3.0);
            ui.vertical(|ui| {
                toolbar(ui, patch, state);
                if let Some((text, error)) = &state.message {
                    ui.label(RichText::new(text).color(if *error { theme::DANGER } else { theme::TEXT_MUTED }));
                }
                ui.add_space(theme::UNIT);
                if patch.patch().fixtures.is_empty() {
                    ui.label(RichText::new("Aucun projecteur dans le patch. « Ajouter » : un type intégré ou le fichier GDTF du fabricant ; ils apparaissent aussi sur le canevas, dans l'onglet choisi.").color(theme::TEXT_FAINT));
                } else {
                    table(ui, show, patch, state);
                }
            });
        });
    });
}

fn toolbar(ui: &mut Ui, patch: &mut sl_show::Show, state: &mut PatchViewState) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{}  Patch · {} projecteur(s)", icon::PLUGS_CONNECTED, patch.patch().fixtures.len())).heading());
        ui.add_space(theme::UNIT * 2.0);
        if ui.button(format!("{} Ajouter", icon::PLUS)).clicked() {
            state.add = Some(AddDialog::new(patch, Kind::Spot));
        }
        let remove = egui::Button::new(format!("{} Retirer", icon::TRASH));
        if ui.add_enabled(!state.selection.is_empty(), remove).on_hover_text("Retirer la sélection du patch ; sur le canevas, ils restent « hors patch » jusqu'à Annuler").clicked() {
            let commands = state.selection.iter().map(|id| Command::RemoveFixture(*id)).collect();
            apply(patch, Command::Batch(commands), state);
            state.selection.clear();
        }
        if ui.add_enabled(patch.can_undo(), egui::Button::new(icon::ARROW_COUNTER_CLOCKWISE)).on_hover_text("Annuler la dernière modification du patch").clicked() {
            patch.undo();
        }
        if ui.add_enabled(patch.can_redo(), egui::Button::new(icon::ARROW_CLOCKWISE)).on_hover_text("Refaire").clicked() {
            patch.redo();
        }
    });
}

fn table(ui: &mut Ui, show: &Show, patch: &mut sl_show::Show, state: &mut PatchViewState) {
    let rows: Vec<sl_show::Fixture> = patch.patch().fixtures.clone();
    egui::Grid::new("patch").striped(true).num_columns(6).spacing([theme::UNIT * 2.0, theme::UNIT * 0.75]).show(ui, |ui| {
        for title in ["N°  Nom", "Type", "Mode", "Adresse", "", "Canevas"] {
            ui.label(RichText::new(title).small().color(theme::TEXT_MUTED));
        }
        ui.end_row();
        for fixture in rows {
            row(ui, show, patch, state, &fixture);
            ui.end_row();
        }
    });
}

fn row(ui: &mut Ui, show: &Show, patch: &mut sl_show::Show, state: &mut PatchViewState, fixture: &sl_show::Fixture) {
    let selected = state.selection.contains(&fixture.id);
    if ui.selectable_label(selected, format!("{:>4}  {}", fixture.id.0, fixture.name)).clicked() {
        let modifiers = ui.input(|i| i.modifiers);
        match (modifiers.command || modifiers.shift, selected) {
            (true, true) => state.selection.retain(|s| *s != fixture.id),
            (true, false) => state.selection.push(fixture.id),
            (false, _) => state.selection = vec![fixture.id],
        }
    }
    let kind = patch.patch().types.get(fixture.fixture_type);
    ui.label(kind.map_or_else(|| "type inconnu".to_owned(), |t| format!("{} {}", t.manufacturer, t.name)));
    match kind.and_then(|t| t.modes.get(fixture.mode)) {
        Some(mode) if !crate::patch_bridge::light_controllable(mode) => {
            ui.label(RichText::new(format!("{} {} ({} can.)", icon::WARNING, mode.name, mode.footprint())).color(theme::WARN))
                .on_hover_text("Ni gradateur, ni couleur, ni blanc dans ce mode : softlight ne peut pas régler sa lumière (ni le master ni le noir n'agissent). Choisis un autre mode si le projecteur en a un.");
        }
        Some(mode) => {
            ui.label(format!("{} ({} can.)", mode.name, mode.footprint()));
        }
        None => {
            ui.label("");
        }
    }
    address_cell(ui, patch, state, fixture);
    let on_canvas: Vec<&str> = show.elements.iter().filter(|e| e.fixture == Some(fixture.id.0)).map(|e| kind_label(e.kind)).collect();
    ui.label(if on_canvas.is_empty() { RichText::new("—").color(theme::TEXT_FAINT) } else { RichText::new(on_canvas.join(", ")) });
}

/// Universe and channel, applied when let go; patch or unpatch.
fn address_cell(ui: &mut Ui, patch: &mut sl_show::Show, state: &mut PatchViewState, fixture: &sl_show::Fixture) {
    match fixture.address {
        Some(address) => {
            ui.horizontal(|ui| {
                let id = ui.id().with(("adresse", fixture.id));
                let universe = settled_number(ui, id.with("u"), address.universe, 1..=u16::MAX);
                let channel = settled_number(ui, id.with("c"), address.channel, 1..=sl_dmx::DMX_SLOT_COUNT);
                if universe.is_some() || channel.is_some() {
                    let moved = Address { universe: universe.unwrap_or(address.universe), channel: channel.unwrap_or(address.channel) };
                    apply(patch, Command::SetAddress(fixture.id, Some(moved)), state);
                }
            });
            if ui.small_button("Dépatcher").on_hover_text("Garder le projecteur sans adresse DMX").clicked() {
                apply(patch, Command::SetAddress(fixture.id, None), state);
            }
        }
        None => {
            ui.label(RichText::new(address_text(None)).color(theme::TEXT_FAINT));
            if ui.small_button("Patcher").on_hover_text("À la première adresse libre de l'univers 1").clicked() {
                let footprint = patch.patch().mode_of(fixture).map_or(1, sl_show::Mode::footprint);
                match patch.patch().first_free(1, footprint) {
                    Some(address) => apply(patch, Command::SetAddress(fixture.id, Some(address)), state),
                    None => state.message = Some(("plus de place dans l'univers 1 : choisis l'adresse à la main".to_owned(), true)),
                }
            }
        }
    }
}

/// Applies a patch change as its own undo step; a refusal (two fixtures
/// on the same channels…) is shown.
fn apply(patch: &mut sl_show::Show, command: Command, state: &mut PatchViewState) {
    patch.end_gesture();
    state.message = patch.apply(command).err().map(|e| (e.to_string(), true));
    patch.end_gesture();
}

/// A number edited by dragging or typing, given back only once the
/// gesture ends (drag released, field left).
fn settled_number(ui: &mut Ui, id: egui::Id, current: u16, range: std::ops::RangeInclusive<u16>) -> Option<u16> {
    let mut value = ui.data_mut(|d| d.get_temp::<u16>(id)).unwrap_or(current);
    let response = ui.add(egui::DragValue::new(&mut value).range(range));
    let ended = response.drag_stopped() || response.lost_focus() || (response.changed() && !response.dragged() && !response.has_focus());
    if ended {
        ui.data_mut(|d| d.remove::<u16>(id));
        return (value != current).then_some(value);
    }
    if response.changed() {
        ui.data_mut(|d| d.insert_temp(id, value));
    }
    None
}
