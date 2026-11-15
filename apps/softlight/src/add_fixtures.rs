//! Adding fixtures: a type (built in, or read from the manufacturer's GDTF
//! file), a mode, how many, their numbers, where they start in DMX, and
//! the canvas tab they go to (Lyres, Wash, Barres LED). They are addressed
//! one after the other, moving to the next universe when one is full, and
//! placed in a row on the canvas. One undo step in the patch.

use std::path::Path;

use egui::{Context, RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::{Address, Command, Fixture, FixtureId, Position};

use crate::model::{Kind, Show};
use crate::theme;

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
    kind: Kind,
    /// What the last GDTF import had to say.
    warnings: Vec<String>,
}

impl AddDialog {
    #[must_use]
    pub fn new(patch: &sl_show::Show, kind: Kind) -> Self {
        let next_id = patch.patch().fixtures.iter().map(|f| f.id.0).max().map_or(101, |m| m.saturating_add(1));
        let fixture_type = match kind {
            Kind::Spot | Kind::Wash => sl_show::builtin::MOVING_HEAD,
            Kind::LedBar => sl_show::builtin::RGB,
        };
        let mut dialog = Self { fixture_type: 0, mode: 0, count: 1, first_id: next_id, name: String::new(), patched: true, start: Address { universe: 1, channel: 1 }, kind, warnings: Vec::new() };
        dialog.choose_type(patch, fixture_type);
        dialog
    }

    fn choose_type(&mut self, patch: &sl_show::Show, index: usize) {
        self.fixture_type = index;
        self.mode = 0;
        self.name = patch.patch().types.get(index).map(|t| t.name.clone()).unwrap_or_default();
        self.find_room(patch);
    }

    fn footprint(&self, patch: &sl_show::Show) -> u16 {
        patch.patch().types.get(self.fixture_type).and_then(|t| t.modes.get(self.mode)).map_or(1, sl_show::Mode::footprint)
    }

    /// The first free start in its universe for all the fixtures, or for
    /// one if they do not all fit.
    fn find_room(&mut self, patch: &sl_show::Show) {
        let footprint = self.footprint(patch);
        let all = u16::try_from(u32::from(footprint) * self.count).unwrap_or(u16::MAX);
        if let Some(found) = patch.patch().first_free(self.start.universe, all).or_else(|| patch.patch().first_free(self.start.universe, footprint)) {
            self.start = found;
        }
    }

    /// The fixtures to add: numbers, names, consecutive addresses.
    fn fixtures(&self, patch: &sl_show::Show) -> Vec<Fixture> {
        let footprint = self.footprint(patch);
        let mut address = self.start;
        (0..self.count)
            .map(|i| {
                if u32::from(address.channel) + u32::from(footprint) - 1 > u32::from(sl_dmx::DMX_SLOT_COUNT) {
                    address = Address { universe: address.universe.saturating_add(1), channel: 1 };
                }
                let here = address;
                address.channel = address.channel.saturating_add(footprint);
                let name = if self.count > 1 { format!("{} {}", self.name, i + 1) } else { self.name.clone() };
                Fixture { id: FixtureId(self.first_id.saturating_add(i)), name, fixture_type: self.fixture_type, mode: self.mode, address: self.patched.then_some(here), position: Position::default() }
            })
            .collect()
    }
}

fn request_id() -> egui::Id {
    egui::Id::new("softlight: ajouter des projecteurs")
}

/// Asks for the dialog from anywhere (a tab of the canvas), for `kind`.
pub fn request(ctx: &Context, kind: Kind) {
    ctx.data_mut(|d| d.insert_temp(request_id(), kind));
}

/// The kind asked for since the last frame, if any.
#[must_use]
pub fn take_request(ctx: &Context) -> Option<Kind> {
    ctx.data_mut(|d| {
        let kind = d.get_temp::<Kind>(request_id());
        d.remove::<Kind>(request_id());
        kind
    })
}

/// Shows the dialog while one is open. Returns a message for the user.
pub fn add_dialog(ctx: &Context, dialog: &mut Option<AddDialog>, show: &mut Show, patch: &mut sl_show::Show) -> Option<(String, bool)> {
    let mut current = dialog.take()?;
    let mut open = true;
    let (mut message, mut added) = (None, false);
    egui::Window::new("Ajouter des projecteurs").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
        (message, added) = contents(ui, &mut current, show, patch);
    });
    if open && !added {
        *dialog = Some(current);
    }
    message
}

/// The dialog's contents. Returns a message, and whether fixtures were
/// added (the dialog then closes).
fn contents(ui: &mut Ui, dialog: &mut AddDialog, show: &mut Show, patch: &mut sl_show::Show) -> (Option<(String, bool)>, bool) {
    let mut message = choose_type(ui, dialog, patch);
    let mut added = false;
    settings(ui, dialog, patch);
    let fixtures = dialog.fixtures(patch);
    ui.label(RichText::new(summary(&fixtures)).color(theme::TEXT_MUTED));
    for warning in &dialog.warnings {
        ui.label(RichText::new(format!("{} {warning}", icon::WARNING)).small().color(theme::WARN));
    }
    ui.separator();
    if ui.button(format!("{} Ajouter au patch et au canevas", icon::PLUS)).clicked() {
        let count = fixtures.len();
        message = Some(match crate::patch_bridge::add(show, patch, fixtures, dialog.kind) {
            Ok(_) => {
                added = true;
                (format!("{count} projecteur(s) ajouté(s) à l'onglet {}", crate::patch_bridge::kind_label(dialog.kind)), false)
            }
            Err(e) => (e, true),
        });
    }
    (message, added)
}

fn settings(ui: &mut Ui, dialog: &mut AddDialog, patch: &sl_show::Show) {
    egui::Grid::new("ajout").num_columns(2).spacing([theme::UNIT * 2.0, theme::UNIT]).show(ui, |ui| {
        ui.label("Mode");
        let modes = patch.patch().types.get(dialog.fixture_type).map(|t| t.modes.clone()).unwrap_or_default();
        let current = modes.get(dialog.mode).map_or_else(String::new, |m| format!("{} ({} canaux)", m.name, m.footprint()));
        egui::ComboBox::from_id_salt("mode").selected_text(current).width(280.0).show_ui(ui, |ui| {
            for (index, mode) in modes.iter().enumerate() {
                ui.selectable_value(&mut dialog.mode, index, format!("{} ({} canaux)", mode.name, mode.footprint()));
            }
        });
        ui.end_row();
        ui.label("Onglet du canevas");
        ui.horizontal(|ui| {
            for kind in [Kind::Spot, Kind::Wash, Kind::LedBar] {
                ui.selectable_value(&mut dialog.kind, kind, crate::patch_bridge::kind_label(kind));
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
                dialog.find_room(patch);
            }
        });
        ui.end_row();
    });
}

fn choose_type(ui: &mut Ui, dialog: &mut AddDialog, patch: &mut sl_show::Show) -> Option<(String, bool)> {
    let mut message = None;
    ui.horizontal(|ui| {
        let types = &patch.patch().types;
        let label = |i: usize| types.get(i).map_or_else(String::new, |t| format!("{} — {}", t.manufacturer, t.name));
        let mut chosen = dialog.fixture_type;
        egui::ComboBox::from_id_salt("type").selected_text(label(chosen)).width(320.0).show_ui(ui, |ui| {
            for index in 0..types.len() {
                ui.selectable_value(&mut chosen, index, label(index));
            }
        });
        if chosen != dialog.fixture_type {
            dialog.choose_type(patch, chosen);
        }
        if ui.button(format!("{} Fichier GDTF…", icon::FILE_ARROW_DOWN)).on_hover_text("Lire le fichier .gdtf du fabricant (gdtf-share.com)").clicked()
            && let Some(path) = rfd::FileDialog::new().add_filter("Fichier GDTF", &["gdtf"]).pick_file()
        {
            message = Some(import_gdtf(&path, dialog, patch));
        }
    });
    message
}

fn import_gdtf(path: &Path, dialog: &mut AddDialog, patch: &mut sl_show::Show) -> (String, bool) {
    match sl_gdtf::read_file(path) {
        Ok(description) => {
            let name = description.fixture_type.name.clone();
            match patch.apply(Command::AddType(description.fixture_type)) {
                Ok(()) => {
                    let index = patch.patch().types.len() - 1;
                    dialog.choose_type(patch, index);
                    dialog.warnings = description.warnings;
                    (format!("« {name} » lu depuis {}", path.display()), false)
                }
                Err(e) => (e.to_string(), true),
            }
        }
        Err(e) => (format!("{} : {e}", path.display()), true),
    }
}

fn summary(fixtures: &[Fixture]) -> String {
    let (Some(first), Some(last)) = (fixtures.first(), fixtures.last()) else { return String::new() };
    let numbers = if first.id == last.id { format!("Numéro {}", first.id.0) } else { format!("Numéros {} à {}", first.id.0, last.id.0) };
    match (first.address, last.address) {
        (Some(a), Some(b)) => format!("{numbers}, adresses {} à {}", crate::patch_bridge::address_text(Some(a)), crate::patch_bridge::address_text(Some(b))),
        _ => format!("{numbers}, sans adresse (à patcher plus tard)"),
    }
}
