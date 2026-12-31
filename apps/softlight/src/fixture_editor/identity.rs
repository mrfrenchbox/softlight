//! The editor's left column: the type's maker and model, whether it is a
//! laser, and its modes: which one is shown, its name, a new one, a copy,
//! one taken away.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_library::draft::DraftMode;
use sl_show::Attribute;

use super::{Open, Origin, shelf};
use crate::theme;
use crate::widgets::{icon_button, section_header};

/// The column.
pub fn column(ui: &mut Ui, open: &mut Open) {
    let field = |ui: &mut Ui, text: &mut String, label: &str, hint: &str| {
        ui.label(RichText::new(label).small().color(theme::TEXT_MUTED));
        ui.add(egui::TextEdit::singleline(text).hint_text(hint).char_limit(sl_library::course::MAX_NAME).desired_width(f32::INFINITY));
    };
    field(ui, &mut open.draft.manufacturer, "Marque", "comme sur l'étiquette");
    field(ui, &mut open.draft.name, "Modèle", "comme sur l'étiquette");
    ui.checkbox(&mut open.draft.laser, "C'est un laser").on_hover_text("Ses projecteurs restent coupés tant que « Laser » n'est pas allumé en haut");
    modes(ui, open);
    ui.add_space(theme::UNIT);
    if ui.button(format!("{} Faire une copie", icon::COPY)).on_hover_text("Un autre projecteur qui part de celui-ci : l'original reste comme il est").clicked() {
        shelf::copy(&mut open.draft);
        open.origin = Origin::default();
    }
}

/// The modes, and the name of the one shown.
fn modes(ui: &mut Ui, open: &mut Open) {
    section_header(ui, "Modes", Some(open.draft.modes.len()));
    let mut shown = open.mode;
    for (index, mode) in open.draft.modes.iter().enumerate() {
        let name = if mode.name.trim().is_empty() { "sans nom" } else { &mode.name };
        ui.add(egui::Button::selectable(index == open.mode, format!("{name} · {} canaux", mode.count())).truncate()).clicked().then(|| shown = index);
    }
    ui.horizontal(|ui| {
        if icon_button(ui, icon::PLUS, "Nouveau mode, vide", false).clicked() {
            let mut mode = DraftMode { name: free_name(open, "Mode"), ..DraftMode::default() };
            mode.add(None, &Attribute::Dimmer);
            open.draft.modes.push(mode);
            shown = open.draft.modes.len() - 1;
        }
        if icon_button(ui, icon::COPY, "Nouveau mode, copie de celui-ci", false).clicked()
            && let Some(mode) = open.mode().cloned()
        {
            let name = free_name(open, &mode.name);
            open.draft.modes.insert(open.mode + 1, DraftMode { name, was: None, ..mode });
            shown = open.mode + 1;
        }
        if open.draft.modes.len() > 1 && icon_button(ui, icon::TRASH, "Retirer ce mode de la fiche", false).clicked() {
            open.draft.modes.remove(open.mode);
            shown = open.mode.min(open.draft.modes.len() - 1);
            open.chosen = None;
        }
    });
    if shown != open.mode {
        open.mode = shown;
        open.chosen = None;
    }
    if let Some(mode) = open.draft.modes.get_mut(open.mode) {
        ui.label(RichText::new("Nom du mode").small().color(theme::TEXT_MUTED));
        ui.add(egui::TextEdit::singleline(&mut mode.name).hint_text("comme sur l'écran du projecteur").char_limit(sl_library::course::MAX_NAME).desired_width(f32::INFINITY));
    }
}

/// « Mode 2 »: the first name of that kind no mode has.
fn free_name(open: &Open, start: &str) -> String {
    let start = start.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
    let taken = |name: &String| open.draft.modes.iter().any(|m| &m.name == name);
    (2u32..).map(|n| format!("{start} {n}")).find(|name| !taken(name)).unwrap_or_default()
}
