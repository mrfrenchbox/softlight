//! The « Liste de contrôle » of the bottom panel: every MIDI assignment
//! of the show, with its controller, message, behaviour (editable) and a
//! button to remove it; the target waiting for a control; « Importer les
//! assignations d'un autre show ». And the right-click menu « Assigner
//! au MIDI » of everything that has no piano button (`assign_menu`).
//!
//! `control_list` is drawn by `panels::bottom_panel` while chosen, and
//! `assign_menu` by the bars and panels around the widget it belongs to,
//! every frame, on the window's thread. They change `Show::midi_map` and
//! `Show::midi_learn` in place; the import dialog is asked for through
//! `deferred.rs` (refused in Live, like every file dialog).

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_midi::behaviour::Behaviour;

use crate::midi::assignments::behaviours_for;
use crate::midi::{Drives, MidiTarget};
use crate::model::Show;
use crate::theme;
use crate::widgets::icon_button;

/// One line of the list, as drawn.
struct Line {
    key: String,
    target: String,
    drives: Drives,
    control: String,
    behaviour: Behaviour,
    /// What it drives is not in this show (a scene deleted elsewhere…).
    missing: bool,
}

/// The control list (see the module's header).
pub fn control_list(ui: &mut Ui, show: &mut Show) {
    ui.label(RichText::new("Tout ce qui est assigné à un contrôleur. Pour en ajouter : clic droit sur un réglage ou un bouton, « Assigner au MIDI », puis bouge un contrôle.").small().color(theme::TEXT_FAINT));
    if let Some(learning) = show.midi_learn.as_ref().map(|t| show.midi_label(t)) {
        ui.label(RichText::new(format!("En apprentissage : {learning} — bouge un fader, un bouton ou un pad du contrôleur (Échap : annuler)")).color(theme::ACCENT));
    }
    import_button(ui, show);
    let lines = lines(show);
    if lines.is_empty() {
        ui.label(RichText::new("Rien d'assigné pour l'instant.").small().color(theme::TEXT_MUTED));
        return;
    }
    let mut change = None;
    egui::ScrollArea::vertical().id_salt("control list").auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new("control list").striped(true).num_columns(4).spacing([theme::UNIT * 2.0, 4.0]).show(ui, |ui| {
            for title in ["Réglage", "Contrôle", "Effet", ""] {
                ui.label(RichText::new(title).small().color(theme::TEXT_MUTED));
            }
            ui.end_row();
            for line in &lines {
                if let Some(changed) = row(ui, line) {
                    change = Some(changed);
                }
                ui.end_row();
            }
        });
    });
    match change {
        Some(Change::Behaviour(key, behaviour)) => {
            if let Some(assignment) = show.midi_map.assignments.iter_mut().find(|a| a.target.key == key) {
                assignment.behaviour = behaviour;
            }
        }
        Some(Change::Remove(key)) => show.midi_map.remove(&key),
        None => {}
    }
}

/// What a line of the list was asked.
enum Change {
    Behaviour(String, Behaviour),
    Remove(String),
}

/// The show's assignments, as the list shows them.
fn lines(show: &Show) -> Vec<Line> {
    show.midi_map
        .assignments
        .iter()
        .map(|a| Line {
            key: a.target.key.clone(),
            target: show.midi_label(&a.target),
            drives: a.target.drives.clone(),
            control: a.control.label(),
            behaviour: a.behaviour,
            missing: !a.target.drives.exists(show),
        })
        .collect()
}

/// One assignment: what it drives, its control, its behaviour, a trash.
fn row(ui: &mut Ui, line: &Line) -> Option<Change> {
    let mut change = None;
    let target = if line.missing { RichText::new(format!("{} (absent de ce show)", line.target)).color(theme::WARN) } else { RichText::new(&line.target) };
    ui.label(target);
    ui.label(RichText::new(format!("{}  {}", icon::PIANO_KEYS, line.control)).monospace());
    let mut chosen = line.behaviour;
    egui::ComboBox::from_id_salt(("midi behaviour", &line.key)).selected_text(chosen.label()).show_ui(ui, |ui| {
        for behaviour in behaviours_for(&line.drives) {
            ui.selectable_value(&mut chosen, *behaviour, behaviour.label());
        }
    });
    if chosen != line.behaviour {
        change = Some(Change::Behaviour(line.key.clone(), chosen));
    }
    if icon_button(ui, icon::TRASH, "Retirer l'assignation", false).clicked() {
        change = Some(Change::Remove(line.key.clone()));
    }
    change
}

/// « Importer les assignations d'un autre show… »: refused in Live, like
/// every file dialog.
fn import_button(ui: &mut Ui, show: &Show) {
    let button = egui::Button::new(format!("{}  Importer les assignations d'un autre show…", icon::DOWNLOAD_SIMPLE));
    let asked = ui
        .add_enabled(show.file_actions_allowed(), button)
        .on_hover_text("Reprend les assignations MIDI d'un fichier de show : chacune remplace celle du même réglage ici")
        .on_disabled_hover_text(crate::edit_rules::FILE_ACTION_LOCKED)
        .clicked();
    if asked {
        crate::deferred::ask(ui.ctx(), crate::deferred::Ask::ImportMidi);
    }
}

/// The right-click menu of a control that is no setting's row (master,
/// noir, Go, Tap…): assign it to a MIDI control, say what it is on, take
/// it off; it opens on the release, even after a slip (`right_click`).
/// `target` is only made when the menu is open.
pub fn assign_menu(response: &egui::Response, show: &mut Show, target: impl FnOnce() -> MidiTarget) {
    crate::right_click::widget_menu(response, |ui| {
        if entries(ui, show, &target()) {
            ui.close();
        }
    });
}

/// What can be done about `target`'s MIDI control: in the right-click
/// menus (`assign_menu`, a setting's row in `row_menu.rs`), and in the
/// inspector of a scene. Says the pad's button too, which « Assigner »
/// may take (the first control touched). Returns whether one was chosen.
pub fn entries(ui: &mut Ui, show: &mut Show, target: &MidiTarget) -> bool {
    let assigned = show.midi_for(&target.key);
    if let Some(control) = &assigned {
        ui.label(RichText::new(format!("{}  {control}", icon::PIANO_KEYS)).small().color(theme::TEXT_MUTED));
    }
    if let Some(input) = show.midi_map.pads.input_of(&target.key) {
        ui.label(RichText::new(format!("{}  manette : {}", icon::GAME_CONTROLLER, input.label())).small().color(theme::TEXT_MUTED));
    }
    if show.midi_learning(&target.key) {
        ui.label(RichText::new("Bouge un fader, un bouton ou un pad du contrôleur… (Échap : annuler)").small().color(theme::ACCENT));
    }
    let label = if assigned.is_some() { "Réassigner au MIDI" } else { "Assigner au MIDI" };
    let assign = ui.button(format!("{}  {label}", icon::PIANO_KEYS)).clicked();
    if assign {
        show.midi_learn = Some(target.clone());
    }
    let remove = assigned.is_some() && ui.button(format!("{}  Retirer l'assignation", icon::TRASH)).clicked();
    if remove {
        show.midi_map.remove(&target.key);
    }
    assign || remove
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::assignments::ControlRef;
    use crate::state::Setting;
    use sl_midi::control::ControlKind;
    use std::path::Path;

    #[test]
    fn the_list_says_what_each_control_drives_and_what_is_gone() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.store_scene();
        show.scenes[0].name = "Intro".to_owned();
        let pad = |number| ControlRef { device: Some("APC mini mk2".to_owned()), channel: 1, kind: ControlKind::Note, number };
        show.midi_map.assign(MidiTarget::scene(0), pad(36), Behaviour::Trigger, |_| String::new());
        show.midi_map.assign(MidiTarget::of(Setting::SurfaceOpacity(4)), pad(37), Behaviour::Toggle, |_| String::new());
        let lines = lines(&show);
        assert_eq!((lines[0].target.as_str(), lines[0].control.as_str(), lines[0].missing), ("Scène « Intro »", "APC mini mk2 · Note 36 · canal 1", false));
        assert!(lines[1].missing, "the surface is not in this show");
    }
}
