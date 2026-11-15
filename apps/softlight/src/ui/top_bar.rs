//! The top bar: the show's name and file menu, undo/redo, then on the
//! right what matters during a show: DMX output on/off, master, blackout.

use egui::{Button, RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::Command;

use super::{Action, Message};
use crate::session::Session;
use crate::theme;

/// What the bar needs to know about the output.
#[derive(Debug, Clone, Copy)]
pub struct OutputState {
    pub on: bool,
    /// On and still sending.
    pub healthy: bool,
    pub blackout: bool,
}

pub fn top_bar(ui: &mut Ui, session: &mut Session, output: OutputState, message: &mut Option<Message>) -> Vec<Action> {
    let mut actions = Vec::new();
    ui.horizontal_centered(|ui| {
        file_menu(ui, &mut actions);
        let title = if session.is_modified() { format!("{} •", session.title()) } else { session.title() };
        ui.label(RichText::new(title).heading()).on_hover_text(session.path().map_or_else(|| "Pas encore enregistré".to_owned(), |p| p.display().to_string()));
        ui.add_space(theme::UNIT);
        if ui.add_enabled(session.show.can_undo(), Button::new(icon::ARROW_COUNTER_CLOCKWISE)).on_hover_text("Annuler (Ctrl+Z)").clicked() {
            actions.push(Action::Undo);
        }
        if ui.add_enabled(session.show.can_redo(), Button::new(icon::ARROW_CLOCKWISE)).on_hover_text("Refaire (Ctrl+Maj+Z)").clicked() {
            actions.push(Action::Redo);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            blackout_button(ui, output.blackout, &mut actions);
            ui.add_space(theme::UNIT);
            master(ui, session, message);
            ui.add_space(theme::UNIT * 2.0);
            output_button(ui, output, &mut actions);
        });
    });
    actions
}

fn file_menu(ui: &mut Ui, actions: &mut Vec<Action>) {
    ui.menu_button(icon::LIST, |ui| {
        for (label, shortcut, action) in [
            ("Nouveau show", "Ctrl+N", Action::New),
            ("Ouvrir…", "Ctrl+O", Action::Open),
            ("Enregistrer", "Ctrl+S", Action::Save),
            ("Enregistrer sous…", "Ctrl+Maj+S", Action::SaveAs),
        ] {
            if ui.add(Button::new(label).shortcut_text(shortcut)).clicked() {
                actions.push(action);
                ui.close();
            }
        }
    });
}

fn output_button(ui: &mut Ui, output: OutputState, actions: &mut Vec<Action>) {
    let (text, fill, hint) = match (output.on, output.healthy) {
        (true, true) => (format!("{} DMX envoyé", icon::BROADCAST), theme::OK, "La sortie DMX est active. Cliquer pour l'arrêter (la lumière est coupée, les lyres restent en place)."),
        (true, false) => (format!("{} DMX EN PANNE", icon::WARNING), theme::DANGER, "La sortie s'est arrêtée toute seule : la lumière ne suit plus. Cliquer pour la redémarrer."),
        _ => (format!("{} DMX arrêté", icon::PAUSE), theme::BG_CARD, "Rien n'est envoyé aux projecteurs. Cliquer pour démarrer la sortie DMX."),
    };
    let text = RichText::new(text).color(if output.on { theme::BG_CANVAS } else { theme::TEXT });
    if ui.add(Button::new(text).fill(fill)).on_hover_text(hint).clicked() {
        actions.push(Action::ToggleOutput);
    }
}

fn master(ui: &mut Ui, session: &mut Session, message: &mut Option<Message>) {
    let mut level = session.show.master();
    let slider = egui::Slider::new(&mut level, 0.0..=1.0).show_value(false);
    let response = ui.add_sized([140.0, theme::ROW_HEIGHT], slider).on_hover_text("Master : agit sur les intensités seulement");
    if response.changed() {
        super::apply(&mut session.show, Command::SetMaster(level), message);
    }
    ui.label(format!("Master {:>3.0} %", session.show.master() * 100.0));
}

fn blackout_button(ui: &mut Ui, on: bool, actions: &mut Vec<Action>) {
    let (fill, text) = if on { (theme::DANGER, RichText::new("NOIR").strong().color(theme::TEXT)) } else { (theme::BG_CARD, RichText::new("NOIR").strong().color(theme::DANGER)) };
    let hint = if on { "Noir d'urgence actif : cliquer (ou Ctrl+B) pour rallumer" } else { "Noir d'urgence : coupe toute la lumière, les lyres restent en place (Ctrl+B)" };
    if ui.add(Button::new(text).fill(fill).min_size(egui::vec2(72.0, theme::ROW_HEIGHT))).on_hover_text(hint).clicked() {
        actions.push(Action::ToggleBlackout);
    }
}
