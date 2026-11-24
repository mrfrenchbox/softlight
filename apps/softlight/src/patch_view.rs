//! The "Patch" view: every fixture of the real patch, with its number,
//! name, type, mode, DMX address and the canvas tab it lives in. Adding
//! (from a built-in type or a GDTF file), removing and re-addressing are
//! undoable here. Addresses apply when a number is let go, so the
//! addresses passed through on the way are never sent light. Live locks
//! the patch (`Show::patch_editable`): those buttons are greyed, with a
//! hint.
//!
//! `patch_view` is drawn by `DesignApp::central_view` (`main.rs`) every
//! frame while the Patch view is shown, on the window's thread. Each frame
//! the table reads the patch's fixture list in place, after one pass over
//! the canvas elements for the « Canevas » column; a change asked by a row
//! is applied once the table is drawn. The add dialog is not drawn here
//! but by `DesignApp::draw_panels`, whatever the view (`add_fixtures`).

use std::collections::HashMap;

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::{Address, Command, FixtureId};

use crate::add_fixtures::AddDialog;
use crate::edit_rules::PATCH_LOCKED;
use crate::model::{Kind, Show};
use crate::patch_bridge::{address_text, kind_label};
use crate::theme;

/// What the Patch view keeps between frames. Reset when another show is
/// put in place (`DesignApp::replace_show`).
#[derive(Debug, Default)]
pub struct PatchViewState {
    /// Selected fixtures, in the order they were clicked.
    selection: Vec<FixtureId>,
    /// The add dialog, while it is open.
    pub add: Option<AddDialog>,
    /// Last message: text, whether it is an error.
    pub message: Option<(String, bool)>,
}

/// The canvas tabs whose elements drive one patch fixture.
#[derive(Debug, Default, Clone, Copy)]
struct Tabs {
    /// An element in Lyres drives it.
    moving: bool,
    /// An element in Fixes drives it.
    fixed: bool,
}

impl Tabs {
    /// The « Canevas » column's text, without allocating.
    const fn label(self) -> &'static str {
        match (self.moving, self.fixed) {
            (true, true) => "Lyres, Fixes",
            (true, false) => kind_label(Kind::MovingHead),
            (false, true) => kind_label(Kind::LedBar),
            (false, false) => "—",
        }
    }
}

/// For each patch fixture number, the canvas tabs driving it: one pass
/// over the elements.
fn tabs_by_number(show: &Show) -> HashMap<u32, Tabs> {
    let mut tabs: HashMap<u32, Tabs> = HashMap::new();
    for element in &show.elements {
        let Some(number) = element.fixture else { continue };
        let entry = tabs.entry(number).or_default();
        match element.kind {
            Kind::MovingHead => entry.moving = true,
            Kind::LedBar => entry.fixed = true,
        }
    }
    tabs
}

/// The view: toolbar, last message, then the table (or a hint while the
/// patch is empty). `show` is only read: the Live lock and the canvas
/// column.
pub fn patch_view(ui: &mut Ui, show: &Show, patch: &mut sl_show::Show, state: &mut PatchViewState) {
    state.selection.retain(|id| patch.patch().fixture(*id).is_some());
    let editable = show.patch_editable();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(theme::UNIT * 2.0);
        ui.horizontal(|ui| {
            ui.add_space(theme::UNIT * 3.0);
            ui.vertical(|ui| {
                toolbar(ui, patch, state, editable);
                if !editable {
                    ui.label(RichText::new(PATCH_LOCKED).small().color(theme::TEXT_FAINT));
                }
                if let Some((text, error)) = &state.message {
                    ui.label(RichText::new(text).color(if *error { theme::DANGER } else { theme::TEXT_MUTED }));
                }
                ui.add_space(theme::UNIT);
                if patch.patch().fixtures.is_empty() {
                    ui.label(RichText::new("Aucun projecteur dans le patch. « Ajouter » : un type intégré ou le fichier GDTF du fabricant ; ils apparaissent aussi sur le canevas, dans l'onglet choisi.").color(theme::TEXT_FAINT));
                } else {
                    table(ui, show, patch, state, editable);
                }
            });
        });
    });
}

/// Title and count, Ajouter (the add dialog, on a « Lyre basique »; its
/// canvas tab follows the type chosen), Retirer (the selection), undo and
/// redo; all greyed while the patch is locked (`editable` off).
fn toolbar(ui: &mut Ui, patch: &mut sl_show::Show, state: &mut PatchViewState, editable: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{}  Patch · {} projecteur(s)", icon::PLUGS_CONNECTED, patch.patch().fixtures.len())).heading());
        ui.add_space(theme::UNIT * 2.0);
        if ui.add_enabled(editable, egui::Button::new(format!("{} Ajouter", icon::PLUS))).on_disabled_hover_text(PATCH_LOCKED).clicked() {
            state.add = Some(AddDialog::new(patch, Kind::MovingHead));
        }
        let remove = egui::Button::new(format!("{} Retirer", icon::TRASH));
        if ui
            .add_enabled(editable && !state.selection.is_empty(), remove)
            .on_hover_text("Retirer la sélection du patch ; sur le canevas, ils restent « hors patch » jusqu'à Annuler")
            .clicked()
        {
            let commands = state.selection.iter().map(|id| Command::RemoveFixture(*id)).collect();
            apply(patch, Command::Batch(commands), state);
            state.selection.clear();
        }
        if ui.add_enabled(editable && patch.can_undo(), egui::Button::new(icon::ARROW_COUNTER_CLOCKWISE)).on_hover_text("Annuler la dernière modification du patch").clicked() {
            patch.undo();
        }
        if ui.add_enabled(editable && patch.can_redo(), egui::Button::new(icon::ARROW_CLOCKWISE)).on_hover_text("Refaire").clicked() {
            patch.redo();
        }
    });
}

/// The table, read from the patch in place; the change a row asked for
/// (an address, patch or unpatch) is applied after it.
fn table(ui: &mut Ui, show: &Show, patch: &mut sl_show::Show, state: &mut PatchViewState, editable: bool) {
    let tabs = tabs_by_number(show);
    let mut asked = None;
    egui::Grid::new("patch").striped(true).num_columns(6).spacing([theme::UNIT * 2.0, theme::UNIT * 0.75]).show(ui, |ui| {
        for title in ["N°  Nom", "Type", "Mode", "Adresse", "", "Canevas"] {
            ui.label(RichText::new(title).small().color(theme::TEXT_MUTED));
        }
        ui.end_row();
        let read = patch.patch();
        for fixture in &read.fixtures {
            select_cell(ui, state, fixture);
            type_cells(ui, read, fixture);
            if let Some(change) = address_cell(ui, read, state, (fixture, editable)) {
                asked = Some(change);
            }
            let on_canvas = tabs.get(&fixture.id.0).copied().unwrap_or_default();
            ui.label(if on_canvas.moving || on_canvas.fixed { RichText::new(on_canvas.label()) } else { RichText::new(on_canvas.label()).color(theme::TEXT_FAINT) });
            ui.end_row();
        }
    });
    if let Some(command) = asked.filter(|_| editable) {
        apply(patch, command, state);
    }
}

/// Number and name: a click selects the fixture alone; Ctrl or Shift adds
/// or removes it.
fn select_cell(ui: &mut Ui, state: &mut PatchViewState, fixture: &sl_show::Fixture) {
    let selected = state.selection.contains(&fixture.id);
    if ui.selectable_label(selected, format!("{:>4}  {}", fixture.id.0, fixture.name)).clicked() {
        let modifiers = ui.input(|i| i.modifiers);
        match (modifiers.command || modifiers.shift, selected) {
            (true, true) => state.selection.retain(|s| *s != fixture.id),
            (true, false) => state.selection.push(fixture.id),
            (false, _) => state.selection = vec![fixture.id],
        }
    }
}

/// Type and mode (warned when its light cannot be set).
fn type_cells(ui: &mut Ui, patch: &sl_show::Patch, fixture: &sl_show::Fixture) {
    let kind = patch.types.get(fixture.fixture_type);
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
}

/// Universe and channel, applied when let go; patch or unpatch (two grid
/// cells). Returns the change asked, if any; greyed unless `editable`.
fn address_cell(ui: &mut Ui, patch: &sl_show::Patch, state: &mut PatchViewState, (fixture, editable): (&sl_show::Fixture, bool)) -> Option<Command> {
    let mut asked = None;
    let small = |text: &str| egui::Button::new(RichText::new(text).small());
    match fixture.address {
        Some(address) => {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(editable, |ui| {
                    let id = ui.id().with(("adresse", fixture.id));
                    let universe = settled_number(ui, id.with("u"), address.universe, 1..=u16::MAX);
                    let channel = settled_number(ui, id.with("c"), address.channel, 1..=sl_dmx::DMX_SLOT_COUNT);
                    if universe.is_some() || channel.is_some() {
                        let moved = Address { universe: universe.unwrap_or(address.universe), channel: channel.unwrap_or(address.channel) };
                        asked = Some(Command::SetAddress(fixture.id, Some(moved)));
                    }
                });
            });
            if ui.add_enabled(editable, small("Dépatcher")).on_hover_text("Garder le projecteur sans adresse DMX").on_disabled_hover_text(PATCH_LOCKED).clicked() {
                asked = Some(Command::SetAddress(fixture.id, None));
            }
        }
        None => {
            ui.label(RichText::new(address_text(None)).color(theme::TEXT_FAINT));
            if ui.add_enabled(editable, small("Patcher")).on_hover_text("À la première adresse libre de l'univers 1").on_disabled_hover_text(PATCH_LOCKED).clicked() {
                let footprint = patch.mode_of(fixture).map_or(1, sl_show::Mode::footprint);
                match patch.first_free(1, footprint) {
                    Some(address) => asked = Some(Command::SetAddress(fixture.id, Some(address))),
                    None => state.message = Some(("plus de place dans l'univers 1 : choisis l'adresse à la main".to_owned(), true)),
                }
            }
        }
    }
    asked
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_canvas_column_is_worked_out_in_one_pass() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let head = show.kind_members(Kind::MovingHead).next().unwrap();
        let bar = show.kind_members(Kind::LedBar).next().unwrap();
        show.elements[head].fixture = Some(7);
        show.elements[bar].fixture = Some(7);
        let other = show.kind_members(Kind::LedBar).nth(1).unwrap();
        show.elements[other].fixture = Some(8);
        let tabs = tabs_by_number(&show);
        assert_eq!(tabs.get(&7).map(|t| t.label()), Some("Lyres, Fixes"));
        assert_eq!(tabs.get(&8).map(|t| t.label()), Some("Fixes"));
        assert_eq!(tabs.get(&9).copied().unwrap_or_default().label(), "—");
    }
}
