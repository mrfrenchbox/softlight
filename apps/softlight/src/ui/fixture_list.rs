//! The "Projecteurs" tab: every fixture of the show with its number,
//! name and address; click to select (Ctrl, Shift for several), add and
//! remove fixtures.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::{Address, Command};

use super::add_fixtures::AddDialog;
use super::{Message, UiState};
use crate::session::Session;
use crate::theme;

/// "1.001", or a dash when not patched.
#[must_use]
pub fn address_text(address: Option<Address>) -> String {
    address.map_or_else(|| "—".to_owned(), |a| format!("{}.{:03}", a.universe, a.channel))
}

pub fn fixture_list(ui: &mut Ui, session: &mut Session, state: &mut UiState) {
    ui.horizontal(|ui| {
        if ui.button(format!("{} Ajouter", icon::PLUS)).on_hover_text("Ajouter des projecteurs au patch").clicked() {
            state.add = Some(AddDialog::new(&session.show));
        }
        let can_remove = !state.selection.is_empty();
        if ui.add_enabled(can_remove, egui::Button::new(format!("{} Supprimer", icon::TRASH))).on_hover_text("Retirer la sélection du patch (Suppr) ; Ctrl+Z pour revenir").clicked() {
            remove_selection(session, state);
        }
    });
    ui.add_space(theme::UNIT * 0.5);
    let patch = session.show.patch();
    if patch.fixtures.is_empty() {
        ui.label(RichText::new("Aucun projecteur. « Ajouter » pour en mettre dans le patch, depuis un type intégré ou un fichier GDTF du fabricant.").color(theme::TEXT_FAINT));
        return;
    }
    let mut clicked = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for fixture in &patch.fixtures {
            let selected = state.selection.contains(&fixture.id);
            let type_name = patch.types.get(fixture.fixture_type).map_or("type inconnu", |t| t.name.as_str());
            let text = format!("{:>4}   {}", fixture.id.0, fixture.name);
            let response = ui
                .add(egui::Button::selectable(selected, text).right_text(address_text(fixture.address)).min_size(egui::vec2(ui.available_width(), theme::ROW_HEIGHT)))
                .on_hover_text(type_name);
            if response.clicked() {
                clicked = Some(fixture.id);
            }
        }
    });
    if let Some(id) = clicked {
        let modifiers = ui.input(|i| i.modifiers);
        state.click(id, modifiers);
    }
}

/// Removes the selected fixtures in one undo step.
pub fn remove_selection(session: &mut Session, state: &mut UiState) {
    if state.selection.is_empty() {
        return;
    }
    let count = state.selection.len();
    let commands = state.selection.iter().map(|id| Command::RemoveFixture(*id)).collect();
    if super::apply(&mut session.show, Command::Batch(commands), &mut state.message) {
        state.selection.clear();
        state.message = Some(Message::info(format!("{count} projecteur(s) retiré(s) du patch (Ctrl+Z pour annuler)")));
    }
}
