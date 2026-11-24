//! The « Contrôleurs MIDI » section of the Interfaces view: each
//! controller plugged in (and those the show knows that are not), its
//! input and output, its switch, a light that blinks at each message, its
//! profile (the one proposed from its name, or another); and « Suivre
//! l'horloge MIDI ».
//!
//! `midi_section` is called by `interfaces_view::interfaces` every frame
//! while that view is open, on the window's thread. It reads what the
//! background threads found (`Midi::rows`), and changes the show's
//! device settings (`Show::midi_map`), which the next tick follows.

use egui::{Color32, RichText, Ui};
use egui_phosphor::regular as icon;

use crate::interfaces_view::{heading, hint};
use crate::midi::{Midi, Row};
use crate::model::Show;
use crate::theme;

/// Size of the activity light.
const LIGHT: f32 = 10.0;

/// The section (see the module's header).
pub fn midi_section(ui: &mut Ui, show: &mut Show, midi: &Midi) {
    let rows = midi.rows(show);
    heading(ui, icon::PIANO_KEYS, "Contrôleurs MIDI", rows.iter().filter(|r| r.plugged).count());
    for problem in midi.problems() {
        ui.label(RichText::new(problem).color(theme::DANGER));
    }
    for row in &rows {
        device(ui, show, midi, row);
    }
    if rows.is_empty() {
        hint(ui, "Aucun contrôleur MIDI branché. Branche-le : il apparaît ici en deux secondes, sur n'importe quel port USB.");
    }
    clock(ui, show, midi);
    hint(
        ui,
        "Assigner : le piano à droite d'un réglage, ou clic droit « Assigner au MIDI », puis bouge un fader, un bouton ou un pad. Toutes les assignations : « Liste de contrôle » (panneau du bas). Sous Windows, un contrôleur ouvert ici n'est plus visible des autres logiciels : éteins-le ici pour le leur laisser.",
    );
}

/// One controller.
fn device(ui: &mut Ui, show: &mut Show, midi: &Midi, row: &Row) {
    let (color, state) = state_line(row);
    ui.add_space(theme::UNIT * 0.5);
    ui.horizontal(|ui| {
        let (dot, response) = ui.allocate_exact_size(egui::Vec2::splat(LIGHT), egui::Sense::hover());
        let light = if row.lit { theme::ACCENT } else { color };
        ui.painter().circle_filled(dot.center(), if row.lit { 5.0 } else { 4.0 }, light);
        response.on_hover_text("S'allume à chaque message reçu du contrôleur");
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(&row.name).strong());
            ui.label(RichText::new(state).small().color(theme::TEXT_MUTED));
        });
        ui.add_space(theme::UNIT);
        let mut on = row.on;
        if ui.checkbox(&mut on, "Utilisé").on_hover_text("Éteint : softlight lâche ce contrôleur, un autre logiciel peut s'en servir").changed() {
            show.midi_map.set_on(&row.name, on);
        }
        profile_choice(ui, show, midi, row);
    });
}

/// The controller's profile: the proposed one, or another by name.
fn profile_choice(ui: &mut Ui, show: &mut Show, midi: &Midi, row: &Row) {
    let mut chosen = row.chosen.clone();
    let text = if row.chosen.is_some() { row.profile.clone() } else { format!("{} (proposé)", row.profile) };
    egui::ComboBox::from_id_salt(("midi profile", &row.name)).selected_text(text).show_ui(ui, |ui| {
        ui.selectable_value(&mut chosen, None, format!("Proposé : {}", row.proposed));
        for name in midi.profile_names() {
            ui.selectable_value(&mut chosen, Some(name.to_owned()), name);
        }
    });
    if chosen != row.chosen {
        show.midi_map.set_profile(&row.name, chosen);
    }
}

/// The MIDI clock: follow it or not, and what is heard.
fn clock(ui: &mut Ui, show: &mut Show, midi: &Midi) {
    ui.add_space(theme::UNIT);
    ui.horizontal(|ui| {
        ui.checkbox(&mut show.midi_map.follow_clock, "Suivre l'horloge MIDI")
            .on_hover_text("Le tempo suit une table de mixage ou un séquenceur qui envoie l'horloge MIDI. Le Tap reprend la main dès qu'elle s'arrête.");
        let heard = match midi.clock() {
            Some((device, bpm)) => format!("{device} : {bpm:.1} BPM"),
            None => "aucune horloge reçue".to_owned(),
        };
        ui.label(RichText::new(heard).small().color(if midi.clock().is_some() { theme::OK } else { theme::TEXT_FAINT }));
    });
}

/// A controller's colour and what it is doing, in one line.
fn state_line(row: &Row) -> (Color32, String) {
    if let Some(error) = &row.error {
        return (theme::DANGER, error.clone());
    }
    if !row.on {
        return (theme::TEXT_FAINT, "éteint : softlight n'ouvre pas ce contrôleur".to_owned());
    }
    match (row.plugged, row.input, row.output) {
        (false, ..) => (theme::WARN, "pas branché : softlight le retrouve tout seul".to_owned()),
        (true, true, true) => (theme::OK, "entrée et retour".to_owned()),
        (true, true, false) => (theme::OK, "entrée seulement : pas de retour vers ses LED".to_owned()),
        (true, false, _) => (theme::TEXT_MUTED, "ouverture…".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> Row {
        Row {
            name: "APC mini mk2".to_owned(),
            plugged: true,
            input: true,
            output: true,
            error: None,
            lit: false,
            on: true,
            profile: "Akai APC mini mk2".to_owned(),
            proposed: "Akai APC mini mk2".to_owned(),
            chosen: None,
        }
    }

    #[test]
    fn each_state_says_itself() {
        assert_eq!(state_line(&row()).1, "entrée et retour");
        assert!(state_line(&Row { output: false, ..row() }).1.contains("pas de retour"));
        assert!(state_line(&Row { on: false, ..row() }).1.starts_with("éteint"));
        assert!(state_line(&Row { plugged: false, ..row() }).1.contains("pas branché"));
        let error = Row { error: Some("entrée non ouverte".to_owned()), ..row() };
        assert_eq!(state_line(&error), (theme::DANGER, "entrée non ouverte".to_owned()));
        assert_eq!(state_line(&Row { input: false, ..row() }).1, "ouverture…");
    }
}
