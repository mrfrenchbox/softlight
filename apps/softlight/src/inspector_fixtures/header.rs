//! The head of the fixture inspector: the name (or how many), the real
//! type in grey (« Générique · Lyre basique · Standard · 11 canaux », or
//! « Profil type Spot hybride · hors patch »), or for a selection of
//! several models one chip per model (« MegaPointe × 16 · MAC Aura XB ×
//! 24 »: a click keeps only that model in the selection, Maj + clic takes
//! it out), a warning when softlight cannot set a fixture's light, one
//! lock for the whole selection, « Supprimer » (plan and patch,
//! `fixture_delete`), and « Revenir à la scène ».
//!
//! Drawn by `fixtures_panel` every frame while fixtures have the focus, on
//! the window's thread.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use super::rules;
use crate::fixture_models::models_of;
use crate::model::{Origin, Show, fixture_of};
use crate::sidebar::kind_icon;
use crate::theme;
use crate::widgets::choice_button;

/// The header for the current selection (nothing when it is empty).
pub fn header(ui: &mut Ui, show: &mut Show) {
    let selected = show.selection_in_order();
    let Some(e) = selected.first().and_then(|i| show.elements.get(*i)) else { return };
    let title = if selected.len() == 1 { e.name.clone() } else { format!("{} éléments", selected.len()) };
    ui.label(RichText::new(format!("{}  {title}", kind_icon(e.kind))).heading());
    type_line(ui, show, &selected);
    let dark = rules::without_light(show, &selected);
    if dark > 0 {
        ui.label(RichText::new(format!("{} Ni gradateur, ni couleur, ni blanc : softlight ne règle pas la lumière de {}", icon::WARNING, rules::fixtures_text(dark, selected.len()))).small().color(theme::WARN));
    }
    let mut locked = selected.iter().all(|i| show.elements.get(*i).is_some_and(|e| e.locked));
    let mut delete = false;
    ui.horizontal(|ui| {
        if ui.checkbox(&mut locked, "Verrouiller la position sur le plan").changed() {
            for i in &selected {
                if let Some(e) = show.elements.get_mut(*i) {
                    e.locked = locked;
                }
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let button = egui::Button::new(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::DANGER)).small();
            delete = ui
                .add_enabled(show.patch_editable(), button)
                .on_hover_text("Retire la sélection du plan et du patch (Suppr ; Ctrl+Z pour annuler)")
                .on_disabled_hover_text(crate::edit_rules::DELETE_LOCKED)
                .clicked();
        });
    });
    if delete {
        crate::fixture_delete::request(ui.ctx(), selected.iter().copied());
    }
    let modified = show
        .live
        .iter()
        // The selection's own set (a tree): no list scan per live setting.
        .filter(|(s, _)| fixture_of(**s).is_some_and(|i| show.selection.contains(&i)))
        .any(|(s, _)| matches!(show.origin(*s), Origin::Modified | Origin::ByHand));
    if modified {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Changé depuis la scène").small().color(theme::ACCENT));
            if ui.small_button("Revenir à la scène").clicked() {
                show.revert_selection();
            }
        });
    }
    ui.separator();
}

/// The grey line under the title: the real type (or profile) of a single
/// model, otherwise the chips of the models present.
fn type_line(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    let models = models_of(show, selected);
    if models.len() < 2 {
        let first = selected.first().copied().unwrap_or_default();
        ui.label(RichText::new(show.type_line(first)).small().color(theme::TEXT_FAINT));
        return;
    }
    let mut picked: Option<(Vec<usize>, bool)> = None;
    ui.horizontal_wrapped(|ui| {
        for model in &models {
            let text = format!("{} × {}", model.label, model.members.len());
            let tip = format!("{}\nClic : ne garder que ceux-ci · Maj + clic : les retirer de la sélection", model.tooltip);
            if ui.add(choice_button(false, &text).small()).on_hover_text(tip).clicked() {
                picked = Some((model.members.clone(), ui.input(|i| i.modifiers.shift)));
            }
        }
    });
    if let Some((members, remove)) = picked {
        rules::narrow(&mut show.selection, &members, remove);
    }
}
