//! Adding fixtures: a type (built in, or read from the manufacturer's GDTF
//! file), a mode, how many, their numbers, and where they start in DMX.
//! They are addressed one after the other, moving on to the next universe
//! when one is full, and placed in a row on the plan. One undo step.

use std::path::Path;

use egui::{Context, RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::{Address, Command, Fixture, FixtureId, Position, Show};

use super::{Message, UiState};
use crate::session::Session;
use crate::theme;

/// Room between two new fixtures on the plan, in metres.
const SPACING: f32 = 1.0;
/// Distance between rows of fixtures added at different times.
const ROW_GAP: f32 = 1.5;
const MAX_COUNT: u32 = 512;

#[derive(Debug, Clone)]
pub struct AddDialog {
    fixture_type: usize,
    mode: usize,
    count: u32,
    first_id: u32,
    name: String,
    patched: bool,
    start: Address,
    /// What the last GDTF import had to say.
    warnings: Vec<String>,
}

impl AddDialog {
    #[must_use]
    pub fn new(show: &Show) -> Self {
        let next_id = show.patch().fixtures.iter().map(|f| f.id.0).max().map_or(101, |m| m.saturating_add(1));
        let mut dialog = Self { fixture_type: 0, mode: 0, count: 1, first_id: next_id, name: String::new(), patched: true, start: Address { universe: 1, channel: 1 }, warnings: Vec::new() };
        dialog.choose_type(show, 0);
        dialog
    }

    fn choose_type(&mut self, show: &Show, index: usize) {
        self.fixture_type = index;
        self.mode = 0;
        self.name = show.patch().types.get(index).map(|t| t.name.clone()).unwrap_or_default();
        self.find_room(show);
    }

    fn footprint(&self, show: &Show) -> u16 {
        show.patch().types.get(self.fixture_type).and_then(|t| t.modes.get(self.mode)).map_or(1, sl_show::Mode::footprint)
    }

    /// Moves the start to the first free place in its universe for all the
    /// fixtures, or for one if they do not all fit.
    fn find_room(&mut self, show: &Show) {
        let footprint = self.footprint(show);
        let all = u16::try_from(u32::from(footprint) * self.count).unwrap_or(u16::MAX);
        if let Some(found) = show.patch().first_free(self.start.universe, all).or_else(|| show.patch().first_free(self.start.universe, footprint)) {
            self.start = found;
        }
    }

    /// The fixtures to add: numbers, names, addresses, places on the plan.
    fn fixtures(&self, show: &Show) -> Vec<Fixture> {
        let footprint = self.footprint(show);
        let row = show.patch().fixtures.iter().map(|f| f.position.y).fold(None, |top: Option<f32>, y| Some(top.map_or(y, |t| t.max(y))));
        let y = row.map_or(0.0, |top| top + ROW_GAP);
        #[allow(clippy::cast_precision_loss)] // at most 512 fixtures
        let left = -((self.count.saturating_sub(1)) as f32) * SPACING / 2.0;
        let mut address = self.start;
        (0..self.count)
            .map(|i| {
                if u32::from(address.channel) + u32::from(footprint) - 1 > u32::from(sl_dmx::DMX_SLOT_COUNT) {
                    address = Address { universe: address.universe.saturating_add(1), channel: 1 };
                }
                let here = address;
                address.channel = address.channel.saturating_add(footprint);
                let name = if self.count > 1 { format!("{} {}", self.name, i + 1) } else { self.name.clone() };
                #[allow(clippy::cast_precision_loss)] // at most 512 fixtures
                let x = left + i as f32 * SPACING;
                Fixture { id: FixtureId(self.first_id.saturating_add(i)), name, fixture_type: self.fixture_type, mode: self.mode, address: self.patched.then_some(here), position: Position { x, y } }
            })
            .collect()
    }
}

/// Shows the dialog while one is open.
pub fn add_dialog(ctx: &Context, session: &mut Session, state: &mut UiState) {
    let Some(mut dialog) = state.add.take() else { return };
    let mut open = true;
    let mut done = false;
    egui::Window::new("Ajouter des projecteurs").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
        done = contents(ui, session, state, &mut dialog);
    });
    if open && !done {
        state.add = Some(dialog);
    }
}

fn contents(ui: &mut Ui, session: &mut Session, state: &mut UiState, dialog: &mut AddDialog) -> bool {
    choose_type(ui, session, state, dialog);
    egui::Grid::new("ajout").num_columns(2).spacing([theme::UNIT * 2.0, theme::UNIT]).show(ui, |ui| {
        ui.label("Mode");
        let modes = session.show.patch().types.get(dialog.fixture_type).map(|t| t.modes.clone()).unwrap_or_default();
        let current = modes.get(dialog.mode).map_or_else(String::new, |m| format!("{} ({} canaux)", m.name, m.footprint()));
        egui::ComboBox::from_id_salt("mode").selected_text(current).width(260.0).show_ui(ui, |ui| {
            for (index, mode) in modes.iter().enumerate() {
                ui.selectable_value(&mut dialog.mode, index, format!("{} ({} canaux)", mode.name, mode.footprint()));
            }
        });
        ui.end_row();
        ui.label("Nombre");
        ui.add(egui::DragValue::new(&mut dialog.count).range(1..=MAX_COUNT));
        ui.end_row();
        ui.label("Premier numéro");
        ui.add(egui::DragValue::new(&mut dialog.first_id).range(1..=u32::MAX - MAX_COUNT));
        ui.end_row();
        ui.label("Nom");
        ui.text_edit_singleline(&mut dialog.name);
        ui.end_row();
        ui.label("Adresse de départ");
        ui.horizontal(|ui| {
            ui.checkbox(&mut dialog.patched, "");
            ui.add_enabled(dialog.patched, egui::DragValue::new(&mut dialog.start.universe).range(1..=u16::MAX).prefix("univers "));
            ui.add_enabled(dialog.patched, egui::DragValue::new(&mut dialog.start.channel).range(1..=sl_dmx::DMX_SLOT_COUNT).prefix("canal "));
            if ui.add_enabled(dialog.patched, egui::Button::new("Première libre")).clicked() {
                dialog.find_room(&session.show);
            }
        });
        ui.end_row();
    });
    let fixtures = dialog.fixtures(&session.show);
    ui.label(RichText::new(summary(&fixtures)).color(theme::TEXT_MUTED));
    for warning in &dialog.warnings {
        ui.label(RichText::new(format!("{} {warning}", icon::WARNING)).color(theme::WARN));
    }
    ui.separator();
    if !ui.button(format!("{} Ajouter au patch", icon::PLUS)).clicked() {
        return false;
    }
    let ids: Vec<FixtureId> = fixtures.iter().map(|f| f.id).collect();
    let command = Command::Batch(fixtures.into_iter().map(Command::AddFixture).collect());
    if !super::apply(&mut session.show, command, &mut state.message) {
        return false;
    }
    state.message = Some(Message::info(format!("{} projecteur(s) ajouté(s)", ids.len())));
    state.selection = ids;
    true
}

fn choose_type(ui: &mut Ui, session: &mut Session, state: &mut UiState, dialog: &mut AddDialog) {
    ui.horizontal(|ui| {
        let types = &session.show.patch().types;
        let label = |i: usize| types.get(i).map_or_else(String::new, |t| format!("{} — {}", t.manufacturer, t.name));
        let mut chosen = dialog.fixture_type;
        egui::ComboBox::from_id_salt("type").selected_text(label(chosen)).width(300.0).show_ui(ui, |ui| {
            for index in 0..types.len() {
                ui.selectable_value(&mut chosen, index, label(index));
            }
        });
        if chosen != dialog.fixture_type {
            dialog.choose_type(&session.show, chosen);
        }
        if ui.button(format!("{} Fichier GDTF…", icon::FILE_ARROW_DOWN)).on_hover_text("Lire le fichier .gdtf du fabricant (gdtf-share.com)").clicked()
            && let Some(path) = rfd::FileDialog::new().add_filter("Fichier GDTF", &["gdtf"]).pick_file()
        {
            import_gdtf(&path, session, state, dialog);
        }
    });
}

fn import_gdtf(path: &Path, session: &mut Session, state: &mut UiState, dialog: &mut AddDialog) {
    match sl_gdtf::read_file(path) {
        Ok(description) => {
            let name = description.fixture_type.name.clone();
            if super::apply(&mut session.show, Command::AddType(description.fixture_type), &mut state.message) {
                let index = session.show.patch().types.len() - 1;
                dialog.choose_type(&session.show, index);
                dialog.warnings = description.warnings;
                state.message = Some(Message::info(format!("« {name} » lu depuis {}", path.display())));
            }
        }
        Err(e) => state.message = Some(Message::error(format!("{} : {e}", path.display()))),
    }
}

fn summary(fixtures: &[Fixture]) -> String {
    let (Some(first), Some(last)) = (fixtures.first(), fixtures.last()) else { return String::new() };
    let numbers = if first.id == last.id { format!("Numéro {}", first.id.0) } else { format!("Numéros {} à {}", first.id.0, last.id.0) };
    match (first.address, last.address) {
        (Some(a), Some(b)) => format!("{numbers}, adresses {} à {}", super::fixture_list::address_text(Some(a)), super::fixture_list::address_text(Some(b))),
        _ => format!("{numbers}, sans adresse (à patcher plus tard)"),
    }
}
