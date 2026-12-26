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
//! One rule both ways: « Supprimer » (or the Delete key) takes the
//! selected fixtures out of the patch and off the plan, through the same
//! question, undo step and refusals as on the plan (`fixture_delete`).
//! « Dépatcher » only takes the address away: the fixture stays in the
//! patch and on the plan. The plan's fixtures « hors patch » are listed
//! under the table, where they can be deleted too (`off_patch.rs`). Live
//! locks the patch (`Show::patch_editable`): those buttons are greyed,
//! with a hint.
//!
//! `patch_view` is drawn by `DesignApp::central_view` (`main.rs`) every
//! frame while the Patch view is shown, on the window's thread. Each frame
//! the table reads the patch's fixture list in place, after one pass over
//! the canvas elements for the « Canevas » column; a change asked by a row
//! is applied once the table is drawn. The add dialog is not drawn here
//! but by `DesignApp::draw_panels`, whatever the view (`add_fixtures`).

pub mod address;
pub mod dip;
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
    /// Selected fixtures, in the order they were clicked.
    selection: Vec<FixtureId>,
    /// The add dialog, while it is open.
    pub add: Option<AddDialog>,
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
/// patch is empty) and the plan's fixtures « hors patch ». `show` is only
/// read: the Live lock, the canvas column and the fixtures off the patch.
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
                off_patch::section(ui, show, patch.patch(), editable);
            });
        });
    });
}

/// Title and count, Ajouter (the add dialog, on a « Lyre basique »; its
/// canvas tab follows the type chosen), Supprimer (the selection, from the
/// patch and the plan; the Delete key too). Undo and redo are the show's
/// (Ctrl+Z, Ctrl+Y, ☰ menu). Greyed while the patch is locked.
fn toolbar(ui: &mut Ui, patch: &sl_show::Show, state: &mut PatchViewState, editable: bool) {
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
        let remove = egui::Button::new(format!("{} Supprimer", icon::TRASH)).shortcut_text("Suppr");
        let clicked = ui
            .add_enabled(editable && !state.selection.is_empty(), remove)
            .on_hover_text("Supprime la sélection du patch et du plan, comme « Supprimer » sur le plan : même question, Ctrl+Z les remet. Pour garder un projecteur sur le plan sans adresse : « Dépatcher » sur sa ligne.")
            .on_disabled_hover_text(if editable { "Sélectionne d'abord des projecteurs (clic sur leur numéro ou leur nom ; Ctrl ou Maj pour en ajouter)" } else { PATCH_LOCKED })
            .clicked();
        // The Delete key, unless a field or a question has the keyboard.
        let free = !ui.ctx().egui_wants_keyboard_input() && ui.ctx().memory(|m| m.top_modal_layer().is_none());
        let key = editable && free && crate::keys::delete_key_pressed(ui.ctx());
        if (clicked || key) && !state.selection.is_empty() {
            crate::fixture_delete::request_from_patch(ui.ctx(), state.selection.iter().copied());
        }
    });
}

/// The table, read from the patch in place, under its column titles; the
/// change a row asked for (an address, patch or unpatch) is applied after
/// it.
fn table(ui: &mut Ui, show: &Show, patch: &mut sl_show::Show, state: &mut PatchViewState, editable: bool) {
    let tabs = tabs_by_number(show);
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
            select_cells(ui, state, fixture);
            let footprint = type_cells(ui, read, fixture, show.real_types.drives_laser(fixture.id.0));
            let row = Row { fixture, footprint, editable, warning: warnings.get(&fixture.id).map(String::as_str) };
            if let Some(change) = address_cells(ui, read, state, &row) {
                asked = Some(change);
            }
            let on_canvas = tabs.get(&fixture.id.0).copied().unwrap_or_default();
            ui.label(if on_canvas.moving || on_canvas.fixed { RichText::new(on_canvas.label()) } else { RichText::new(on_canvas.label()).color(theme::TEXT_FAINT) });
            warning_cell(ui, state, &row);
            ui.end_row();
        }
    });
    state.warnings = cache;
    if let Some(command) = asked.filter(|_| editable) {
        apply(patch, command, state);
    }
}

/// Number and name, each a cell: a click selects the fixture alone; Ctrl
/// or Shift adds or removes it.
fn select_cells(ui: &mut Ui, state: &mut PatchViewState, fixture: &sl_show::Fixture) {
    let selected = state.selection.contains(&fixture.id);
    let number = ui.selectable_label(selected, format!("{:>4}", fixture.id.0));
    let name = ui.selectable_label(selected, &fixture.name);
    if number.clicked() || name.clicked() {
        let modifiers = ui.input(|i| i.modifiers);
        match (modifiers.command || modifiers.shift, selected) {
            (true, true) => state.selection.retain(|s| *s != fixture.id),
            (true, false) => state.selection.push(fixture.id),
            (false, _) => state.selection = vec![fixture.id],
        }
    }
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
                .on_hover_text("Ni gradateur, ni couleur, ni blanc dans ce mode : softlight ne peut pas régler sa lumière (ni le master ni le noir n'agissent). Choisis un autre mode si le projecteur en a un.");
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
        if ui.add_enabled(row.editable, small("Patcher")).on_hover_text("Lui donner la première adresse libre de l'univers 1").on_disabled_hover_text(PATCH_LOCKED).clicked() {
            match patch.first_free(1, row.footprint) {
                Some(free) => return Some(Command::SetAddress(id, Some(free))),
                None => state.refused = Some((id, "Plus de place dans l'univers 1 : choisis l'adresse à la main".to_owned())),
            }
        }
        return None;
    };
    let hint = format!("Adresse de départ dans l'univers, de 1 à 512 : le projecteur prend ses {} canaux à partir d'elle", row.footprint);
    let (shown, asked) = address::address_fields(ui, ui.id().with(("adresse", id)), address, &hint, false, row.editable);
    let preview = (shown != address).then(|| address::problem(patch, row.fixture, shown)).flatten();
    let span = RichText::new(span_text(Some(shown), row.footprint));
    ui.label(if preview.is_some() { span.color(theme::WARN) } else { span });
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

    /// One frame of the view, then the deletion served as the window does.
    fn frame(ctx: &egui::Context, show: &mut Show, patch: &mut sl_show::Show, state: &mut PatchViewState, events: Vec<egui::Event>) {
        let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 800.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            patch_view(ui, show, patch, state);
            crate::fixture_delete::serve(ui.ctx(), show, patch, true);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn the_delete_key_asks_the_same_question_then_deletes_from_the_patch_and_the_plan() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        let at = |channel| Some(Address { universe: 1, channel });
        let bar = |id: u32, channel| sl_show::Fixture { id: FixtureId(id), name: format!("Barre {id}"), fixture_type: sl_show::builtin::RGB, mode: 0, address: at(channel), position: sl_show::Position::default() };
        crate::patch_bridge::add(&mut show, &mut patch, vec![bar(1, 1), bar(2, 4)], Kind::LedBar, &crate::patch_bridge::GroupChoice::Without).unwrap();
        let count = show.elements.len();
        let ctx = egui::Context::default();
        let mut state = PatchViewState { selection: vec![FixtureId(2)], ..PatchViewState::default() };
        let tap = |key: egui::Key, pressed: bool| egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        frame(&ctx, &mut show, &mut patch, &mut state, vec![tap(egui::Key::Delete, true), tap(egui::Key::Delete, false)]);
        assert!(crate::fixture_delete::asking(&ctx), "the question first");
        assert_eq!(show.elements.len(), count);
        frame(&ctx, &mut show, &mut patch, &mut state, vec![tap(egui::Key::Enter, true), tap(egui::Key::Enter, false)]);
        assert_eq!(show.elements.len(), count - 1, "off the plan");
        assert!(patch.patch().fixture(FixtureId(2)).is_none() && patch.patch().fixture(FixtureId(1)).is_some());
        frame(&ctx, &mut show, &mut patch, &mut state, Vec::new());
        assert!(state.selection.is_empty(), "the selection followed");
    }
}
