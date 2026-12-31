//! The "Patch" view: every fixture of the real patch, one row each under
//! column titles (N°, Nom, Type, Mode, Univers, Adresse, Canaux, Canevas),
//! the address edited as two labelled numbers with the channels it takes
//! (« 17 → 64, 48 canaux ») and what is wrong with it next to the row
//! (`address.rs`). Adding (from a built-in type or a GDTF file) and
//! re-addressing are each one step of the show's undo history
//! (`history.rs`: Ctrl+Z, the ☰ menu). Addresses apply when a number is
//! let go, so the addresses passed through on the way are never sent
//! light; an address that would overlap another fixture or run past
//! channel 512 is not applied, its row says why. « DIP » shows the
//! switches to push up on the fixture for its address (`dip.rs`).
//!
//! One selection for the plan, the lists and this view
//! (`Show::selection`): a click on a row's number or name selects the
//! fixture everywhere, and the inspector shows its card, where its name
//! and its mode change (`inspector_fixtures/card.rs`). « Localiser », on
//! each row, makes it flash on the plan.
//!
//! One rule both ways: « Supprimer » (or the Delete key, `keys.rs`) takes
//! the selected fixtures out of the patch and off the plan, through the
//! same question, undo step and refusals as on the plan
//! (`fixture_delete`). « Dépatcher » only takes the address away: the
//! fixture stays in the patch and on the plan. A fixture of the patch that
//! is on no plan (an old show) cannot be selected: its row has its own
//! « Supprimer ». The plan's fixtures « hors patch » are listed under the
//! table, where they can be deleted too (`off_patch.rs`). Live locks the
//! patch (`Show::patch_editable`): those buttons are greyed, with a hint;
//! selecting and locating still work.
//!
//! `patch_view` is drawn by `DesignApp::central_view` (`main_panels.rs`)
//! every frame while the Patch view is shown, on the window's thread. Each
//! frame the table reads the patch's fixture list in place, after one pass
//! over the canvas elements for the « Canevas » column; the address change
//! asked by a row is applied once the table is drawn. The add dialog is not
//! drawn here but by `DesignApp::draw_panels`, whatever the view
//! (`add_fixtures`).

pub mod address;
pub mod dip;
mod map;
mod off_patch;

use std::collections::HashMap;

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::{Address, Command, FixtureId};

use crate::add_fixtures::AddDialog;
use crate::edit_rules::PATCH_LOCKED;
use crate::model::{Kind, Show};
use crate::patch_bridge::kind_label;
use crate::theme;

pub use address::span_text;

/// The table's column titles, in order.
const COLUMNS: [&str; 10] = ["N°", "Nom", "Type", "Mode", "Univers", "Adresse", "Canaux", "", "Canevas", ""];

/// What the Patch view keeps between frames. Reset when another show is
/// put in place (`DesignApp::replace_show`).
#[derive(Debug, Default)]
pub struct PatchViewState {
    /// The add dialog, while it is open.
    pub add: Option<AddDialog>,
    /// The map of a universe, above the table.
    map: map::MapState,
    /// Last message: text, whether it is an error.
    pub message: Option<(String, bool)>,
    /// The last address refused, said next to its row until the next
    /// change: fixture, why.
    refused: Option<(FixtureId, String)>,
    /// What is wrong in the patch, by fixture (worked out per revision).
    warnings: address::Warnings,
    /// The address switches the user said are broken.
    broken: dip::Broken,
}

/// The plan's fixtures that drive each fixture of the patch, by its
/// number.
type OnPlan = HashMap<u32, Vec<usize>>;

/// `OnPlan` as the plan is now: one pass over the elements.
fn on_plan(show: &Show) -> OnPlan {
    let mut plan = OnPlan::new();
    for (index, element) in show.elements.iter().enumerate() {
        if let Some(number) = element.fixture {
            plan.entry(number).or_default().push(index);
        }
    }
    plan
}

/// The tabs where these fixtures of the plan are, for « Canevas ».
fn tabs(show: &Show, fixtures: &[usize]) -> &'static str {
    let has = |kind| fixtures.iter().any(|i| show.elements.get(*i).is_some_and(|e| e.kind == kind));
    match (has(Kind::MovingHead), has(Kind::LedBar)) {
        (true, true) => "Lyres, Fixes",
        (true, false) => kind_label(Kind::MovingHead),
        (false, true) => kind_label(Kind::LedBar),
        (false, false) => "—",
    }
}

/// The view: toolbar, last message, then the table (or a hint while the
/// patch is empty) and the plan's fixtures « hors patch ».
pub fn patch_view(ui: &mut Ui, show: &mut Show, patch: &mut sl_show::Show, state: &mut PatchViewState) {
    let editable = show.patch_editable();
    // Sideways too: on a small screen the last columns are past the edge.
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(theme::UNIT * 2.0);
        ui.horizontal(|ui| {
            ui.add_space(theme::UNIT * 3.0);
            ui.vertical(|ui| {
                toolbar(ui, show, patch, state, editable);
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
                    let plan = on_plan(show);
                    map::universe_map(ui, show, patch.patch(), &plan, &mut state.map);
                    ui.add_space(theme::UNIT);
                    table(ui, show, patch, state, (&plan, editable));
                }
                off_patch::section(ui, show, patch.patch(), editable);
            });
        });
    });
}

/// Title and count, Ajouter (the add dialog, on a « Lyre basique »; its
/// canvas tab follows the type chosen), Supprimer (the selection, from the
/// patch and the plan, as the Delete key: `keys::deletes_fixtures`). Undo
/// and redo are the show's (Ctrl+Z, Ctrl+Y, ☰ menu). Greyed while the
/// patch is locked.
fn toolbar(ui: &mut Ui, show: &Show, patch: &sl_show::Show, state: &mut PatchViewState, editable: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{}  Patch · {} projecteur(s)", icon::PLUGS_CONNECTED, patch.patch().fixtures.len())).heading());
        ui.add_space(theme::UNIT * 2.0);
        if ui.add_enabled(editable, egui::Button::new(format!("{} Ajouter", icon::PLUS))).on_disabled_hover_text(PATCH_LOCKED).clicked() {
            state.add = Some(AddDialog::new(patch, Kind::MovingHead));
        }
        ui.separator();
        ui.label(RichText::new("Rapide").small().color(theme::TEXT_MUTED));
        if ui.add_enabled(editable, egui::Button::new("4 Lyres")).on_hover_text("Ouvre l'ajout avec 4 lyres basiques déjà choisies").clicked() {
            state.add = Some(AddDialog::quick(patch, Kind::MovingHead, 4));
        }
        if ui.add_enabled(editable, egui::Button::new("2 Barres")).on_hover_text("Ouvre l'ajout avec 2 barres LED RGB déjà choisies").clicked() {
            state.add = Some(AddDialog::quick(patch, Kind::LedBar, 2));
        }
        if ui.add_enabled(editable, egui::Button::new("4 Pars")).on_hover_text("Ouvre l'ajout avec 4 projecteurs LED RGB déjà choisis").clicked() {
            state.add = Some(AddDialog::quick(patch, Kind::LedBar, 4));
        }
        let selected = crate::keys::deletes_fixtures(show);
        let count = if selected { format!(" ({})", show.selection.len()) } else { String::new() };
        let remove = egui::Button::new(format!("{} Supprimer{count}", icon::TRASH)).shortcut_text("Suppr");
        let clicked = ui
            .add_enabled(editable && selected, remove)
            .on_hover_text("Supprime la sélection du patch et du plan, comme « Supprimer » sur le plan : même question, Ctrl+Z les remet. Pour garder un projecteur sur le plan sans adresse : « Dépatcher » sur sa ligne.")
            .on_disabled_hover_text(if editable { "Sélectionne d'abord des projecteurs (clic sur leur numéro ou leur nom ; Ctrl ou Maj pour en ajouter)" } else { PATCH_LOCKED })
            .clicked();
        if clicked {
            crate::fixture_delete::request(ui.ctx(), show.selection.iter().copied());
        }
        ui.separator();
        let export = ui.button(format!("{} Exporter en 3D", icon::CUBE)).on_hover_text("Le plan des projecteurs en fichier MVR, à ouvrir dans BlenderDMX pour voir le show en 3D. La hauteur de chacun se règle dans l'inspecteur, section « En 3D »");
        if export.clicked() {
            crate::export_3d::export_with_dialog(ui.ctx());
        }
        if ui.button(format!("{} Vue 3D", icon::CUBE_FOCUS)).on_hover_text(crate::view_3d::TIP).clicked() {
            crate::view_3d::ask(ui.ctx());
        }
    });
}

/// The table, read from the patch in place, under its column titles; the
/// change a row asked for (an address, patch or unpatch) is applied after
/// it.
fn table(ui: &mut Ui, show: &mut Show, patch: &mut sl_show::Show, state: &mut PatchViewState, (plan, editable): (&OnPlan, bool)) {
    // Taken out while the rows borrow the state.
    let mut cache = std::mem::take(&mut state.warnings);
    let warnings = cache.of(patch);
    let mut asked = None;
    egui::Grid::new("patch").striped(true).num_columns(COLUMNS.len()).spacing([theme::UNIT * 2.0, theme::UNIT * 0.75]).show(ui, |ui| {
        for title in COLUMNS {
            ui.label(RichText::new(title).small().strong().color(theme::TEXT_MUTED));
        }
        ui.end_row();
        let read = patch.patch();
        for fixture in &read.fixtures {
            let driving = plan.get(&fixture.id.0).map_or(&[][..], Vec::as_slice);
            select_cells(ui, show, fixture, driving);
            let footprint = type_cells(ui, read, fixture, show.real_types.drives_laser(fixture.id.0));
            let row = Row { fixture, footprint, editable, warning: warnings.get(&fixture.id).map(String::as_str) };
            if let Some(change) = address_cells(ui, read, state, &row) {
                asked = Some(change);
            }
            plan_cell(ui, show, &row, driving);
            warning_cell(ui, state, &row);
            ui.end_row();
        }
    });
    state.warnings = cache;
    if let Some(command) = asked.filter(|_| editable) {
        apply(patch, command, state);
    }
}

/// Number and name, each a cell that selects the plan's fixtures `driving`
/// this one. On no plan, there is nothing to select: greyed.
fn select_cells(ui: &mut Ui, show: &mut Show, fixture: &sl_show::Fixture, driving: &[usize]) {
    let number = format!("{:>4}", fixture.id.0);
    for text in [&number, &fixture.name] {
        if driving.is_empty() {
            ui.add_enabled(false, egui::Button::selectable(false, text)).on_disabled_hover_text("Dans le patch, mais pas sur le plan : rien ne le pilote");
        } else {
            selecting_text(ui, show, driving, text);
        }
    }
}

/// A text that selects these fixtures of the plan.
fn selecting_text(ui: &mut Ui, show: &mut Show, fixtures: &[usize], text: &str) {
    let selected = fixtures.iter().any(|i| show.is_selected(*i));
    if ui.selectable_label(selected, text).clicked() {
        show.click_fixtures(fixtures, adding(ui));
    }
}

/// Whether a click adds to the selection, or takes out of it: Ctrl or
/// Shift held, as on the plan.
fn adding(ui: &Ui) -> bool {
    ui.input(|i| i.modifiers.command || i.modifiers.shift)
}

/// A row's « Localiser », which makes these fixtures of the plan flash.
fn locate_button(ui: &mut Ui, show: &mut Show, fixtures: &[usize]) {
    if crate::widgets::icon_button(ui, icon::CROSSHAIR, "Localiser : le faire clignoter sur le plan", false).clicked() {
        show.select_unless_selected(fixtures);
        crate::fixture_menu::locate(ui.ctx(), show, fixtures.iter().copied());
    }
}

/// « Canevas »: « Localiser » and the tab where the fixture is; for one on
/// no plan, « Supprimer ».
fn plan_cell(ui: &mut Ui, show: &mut Show, row: &Row<'_>, driving: &[usize]) {
    ui.horizontal(|ui| {
        if !driving.is_empty() {
            locate_button(ui, show, driving);
            ui.label(tabs(show, driving));
            return;
        }
        ui.label(RichText::new("—").color(theme::TEXT_FAINT));
        let delete = egui::Button::new(RichText::new("Supprimer").small());
        if ui.add_enabled(row.editable, delete).on_hover_text("Le retirer du patch : il n'est pas sur le plan, rien ne le pilote").on_disabled_hover_text(PATCH_LOCKED).clicked() {
            crate::fixture_delete::request_from_patch(ui.ctx(), [row.fixture.id]);
        }
    });
}

/// Type and mode (warned when its light cannot be set; a laser's is, by
/// its shutter and the « Laser » switch). Returns how many channels the
/// fixture takes (1 when its type is unknown).
fn type_cells(ui: &mut Ui, patch: &sl_show::Patch, fixture: &sl_show::Fixture, laser: bool) -> u16 {
    let kind = patch.types.get(fixture.fixture_type);
    ui.label(kind.map_or_else(|| "type inconnu".to_owned(), |t| format!("{} {}", t.manufacturer, t.name)));
    match kind.and_then(|t| t.modes.get(fixture.mode)) {
        Some(mode) if laser => {
            ui.label(format!("{} · laser", mode.name)).on_hover_text("Coupé tant que le bouton « Laser » de la barre du haut n'est pas allumé ; son obturateur suit son intensité.");
            mode.footprint()
        }
        Some(mode) if !crate::patch_bridge::light_controllable(mode) => {
            ui.label(RichText::new(format!("{} {}", icon::WARNING, mode.name)).color(theme::WARN))
                .on_hover_text("Ni gradateur, ni couleur, ni blanc dans ce mode : softlight ne peut pas régler sa lumière (ni le master ni le noir n'agissent). Choisis un autre mode dans sa fiche, à droite, s'il en a un.");
            mode.footprint()
        }
        Some(mode) => {
            ui.label(&mode.name);
            mode.footprint()
        }
        None => {
            ui.label("");
            1
        }
    }
}

/// One row of the table, as its cells need it.
struct Row<'a> {
    /// The fixture.
    fixture: &'a sl_show::Fixture,
    /// The channels it takes.
    footprint: u16,
    /// The patch can be changed.
    editable: bool,
    /// What is wrong where it is, if anything.
    warning: Option<&'a str>,
}

/// « Univers », « Adresse », « Canaux » and patch or unpatch (four grid
/// cells). Returns the change asked, if any; greyed unless editable. An
/// address that would be wrong is not asked: the row says why.
fn address_cells(ui: &mut Ui, patch: &sl_show::Patch, state: &mut PatchViewState, row: &Row<'_>) -> Option<Command> {
    let small = |text: &str| egui::Button::new(RichText::new(text).small());
    let id = row.fixture.id;
    let Some(address) = row.fixture.address else {
        ui.label(RichText::new("—").color(theme::TEXT_FAINT));
        ui.label(RichText::new("—").color(theme::TEXT_FAINT));
        ui.label(RichText::new(span_text(None, row.footprint)).color(theme::TEXT_MUTED));
        let patched = ui.add_enabled(row.editable, small("Patcher")).on_hover_text("Lui donner la première place libre").on_disabled_hover_text(PATCH_LOCKED).clicked();
        let free = patched.then(|| crate::fixture_change::first_place(patch, &[id], 1)).flatten();
        return free.map(|at| Command::SetAddress(id, Some(at)));
    };
    let hint = format!("Adresse de départ dans l'univers, de 1 à 512 : le projecteur prend ses {} canaux à partir d'elle", row.footprint);
    let (shown, asked) = address::address_fields(ui, ui.id().with(("adresse", id)), address, &hint, false, row.editable);
    let moved = (shown != address).then(|| address::problem(patch, row.fixture, shown));
    let span = RichText::new(span_text(Some(shown), row.footprint));
    // Said here too: on a small screen the warnings are past the edge.
    match moved.as_ref().map_or(row.warning, Option::as_deref) {
        Some(why) => ui.label(span.color(theme::WARN)).on_hover_text(why),
        None => ui.label(span),
    };
    let (spared, unpatch) = ui
        .horizontal(|ui| {
            let spared = dip::dip_button(ui, patch, row.fixture, address, &mut state.broken, row.editable);
            let unpatch = ui
                .add_enabled(row.editable, small("Dépatcher"))
                .on_hover_text("Enlever son adresse DMX : il reste dans le patch et sur le plan, sans rien recevoir. Pour l'enlever du show : « Supprimer ».")
                .on_disabled_hover_text(PATCH_LOCKED)
                .clicked();
            (spared, unpatch)
        })
        .inner;
    if unpatch {
        return Some(Command::SetAddress(id, None));
    }
    if spared.is_some() {
        return Some(Command::SetAddress(id, spared));
    }
    let wanted: Address = asked?;
    if let Some(why) = address::problem(patch, row.fixture, wanted) {
        state.refused = Some((id, why));
        return None;
    }
    Some(Command::SetAddress(id, Some(wanted)))
}

/// What is wrong with the row: the address refused last, or where it is
/// now (two fixtures on the same channels, past channel 512).
fn warning_cell(ui: &mut Ui, state: &PatchViewState, row: &Row<'_>) {
    let refused = state.refused.as_ref().filter(|(id, _)| *id == row.fixture.id).map(|(_, why)| why.as_str());
    match refused.or(row.warning) {
        Some(why) => {
            ui.label(RichText::new(format!("{} {why}", icon::WARNING)).color(theme::WARN));
        }
        None => {
            ui.label("");
        }
    }
}

/// Applies a patch change, one command (the show's history makes it a step
/// of its own: `History::patch_changed`); a refusal is shown.
fn apply(patch: &mut sl_show::Show, command: Command, state: &mut PatchViewState) {
    match patch.apply(command) {
        Ok(()) => {
            state.refused = None;
            state.message = None;
        }
        Err(e) => state.message = Some((e.to_string(), true)),
    }
}

#[cfg(test)]
mod tests;
