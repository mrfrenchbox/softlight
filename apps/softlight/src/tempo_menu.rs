//! The top bar's tempo menu and « Auto » button, beside the BPM
//! (`bars::tempo`):
//! - « Source du tempo »: Manuel, Son du PC or Entrée son, and the device
//!   (the system's default unless one is chosen), with what the listening
//!   thread says (`listen.rs`). A preference of this computer;
//! - « Enchaînement auto »: on or off, every how many beats, and how long
//!   it waits after a hand took over (`model/auto_advance.rs`). The
//!   button shows it on, and the seconds left while a hand holds it.
//!
//! Drawn every frame on the window's thread, in the top bar's
//! right-to-left row.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_beat::{Choice, Source};

use crate::listen::{self, Listen};
use crate::model::{AUTO_BEATS_RANGE, AUTO_PAUSE_RANGE, Show};
use crate::theme;

/// Beats offered as buttons.
const QUICK_BEATS: [u32; 4] = [8, 16, 32, 64];
/// The sources, with their names and what each listens to: the menu's
/// choices, and the names the AI bridge takes (`ai_bridge/computer.rs`).
pub const SOURCES: [(Source, &str, &str); 3] = [
    (Source::Manual, "Manuel", "Tap (touche T), BPM saisi, ou horloge MIDI"),
    (Source::Computer, "Son du PC", "Le son que joue cet ordinateur (lecteur, logiciel de mix)"),
    (Source::Input, "Entrée son", "Une entrée ligne ou un micro"),
];
/// Width of the menu.
const MENU_WIDTH: f32 = 340.0;

/// The « Auto » button: switches the rotation on or off.
pub fn auto_button(ui: &mut Ui, show: &mut Show) {
    let text = match (show.auto.on, show.auto_waits_for()) {
        (true, Some(left)) => format!("{} Auto · {:.0} s", icon::REPEAT, left.ceil()),
        _ => format!("{} Auto", icon::REPEAT),
    };
    let button = egui::Button::selectable(show.auto.on, RichText::new(text));
    let hint = format!(
        "Enchaînement auto : les scènes se suivent sur un temps, tous les {} temps, dans l'ordre du show. Lancer une scène ou bouger un réglage à la main le met en pause {:.0} s. Réglages dans le menu à côté.",
        show.auto.settings.beats, show.auto.settings.pause
    );
    let button = ui.add(button).on_hover_text(hint);
    if !show.auto.on {
        egui::Popup::menu(&button).show(|ui| {
            if let Some(sure) = confirm(ui) {
                show.set_auto(sure);
            }
        });
    } else if button.clicked() {
        show.set_auto(false);
    }
}

/// Asks before the rotation starts: whether it was agreed to, once
/// answered.
fn confirm(ui: &mut Ui) -> Option<bool> {
    ui.colored_label(theme::WARN, "L'auto va changer les scènes toute seule. Confirmer ?");
    ui.horizontal(|ui| {
        let yes = ui.button("Oui, lancer").clicked().then_some(true);
        yes.or(ui.button("Non").clicked().then_some(false))
    })
    .inner
}

/// The menu of the tempo's source and of the rotation.
pub fn menu_button(ui: &mut Ui, show: &mut Show, listen: &mut Listen) {
    let (_, problem) = listen::describe(&listen.status);
    let glyph = match listen.choice.source {
        Source::Manual => icon::WAVEFORM,
        Source::Computer => icon::SPEAKER_HIGH,
        Source::Input => icon::MICROPHONE,
    };
    let color = if problem && listen.choice.source != Source::Manual { theme::WARN } else { theme::TEXT_MUTED };
    let opened = ui.menu_button(RichText::new(glyph).color(color), |ui| {
        ui.set_width(MENU_WIDTH);
        source_section(ui, listen);
        ui.separator();
        auto_section(ui, show);
        ui.separator();
        preferences_section(ui, show);
    });
    // Opened: the devices of this computer are listed afresh.
    if opened.response.clicked() {
        listen.ask_devices();
    }
    opened.response.on_hover_text("Source du tempo (Manuel, Son du PC, Entrée son) et enchaînement auto des scènes");
}

/// « Source du tempo »: the source, its device, what is heard.
fn source_section(ui: &mut Ui, listen: &mut Listen) {
    ui.label(RichText::new("SOURCE DU TEMPO").small().strong().color(theme::TEXT_MUTED));
    let current = listen.choice.source;
    for (source, label, hint) in SOURCES {
        if ui.radio(current == source, label).on_hover_text(hint).clicked() && current != source {
            listen.choose(Choice { source, device: None });
        }
    }
    if current != Source::Manual {
        device_list(ui, listen);
    }
    let (text, problem) = listen::describe(&listen.status);
    ui.label(RichText::new(text).small().color(if problem { theme::WARN } else { theme::TEXT_MUTED }));
    if current != Source::Manual {
        ui.label(
            RichText::new("Le tempo suit le son dès qu'il est sûr ; le Tap place alors seulement le premier temps de la mesure. Si le son s'arrête, le dernier tempo reste.")
                .small()
                .color(theme::TEXT_FAINT),
        );
    }
}

/// The devices of the source chosen: the system's default, then each by
/// name; one chosen but unplugged stays listed.
fn device_list(ui: &mut Ui, listen: &mut Listen) {
    let source = listen.choice.source;
    let mut names = match source {
        Source::Computer => listen.devices.computer.clone(),
        _ => listen.devices.inputs.clone(),
    };
    if let Some(chosen) = &listen.choice.device
        && !names.contains(chosen)
    {
        names.push(chosen.clone());
    }
    ui.indent("tempo-devices", |ui| {
        if ui.radio(listen.choice.device.is_none(), "Par défaut du système").clicked() {
            listen.choose(Choice { source, device: None });
        }
        for name in names {
            if ui.radio(listen.choice.device.as_ref() == Some(&name), &name).clicked() {
                listen.choose(Choice { source, device: Some(name) });
            }
        }
    });
}

/// « Enchaînement auto »: on or off, beats per scene, the pause.
fn auto_section(ui: &mut Ui, show: &mut Show) {
    ui.label(RichText::new("ENCHAÎNEMENT AUTO").small().strong().color(theme::TEXT_MUTED));
    let on = show.auto.on;
    let hint = if on {
        "Désactiver l'enchaînement auto : les scènes ne se suivent plus toutes seules."
    } else {
        "Activer l'enchaînement auto : les scènes se suivent sur le tempo, tous les N beats. Une confirmation s'affiche avant."
    };
    if ui.add(egui::Button::selectable(show.auto.on, RichText::new(if on { "⏹ Arrêter l'auto" } else { "▶ Lancer l'auto" }))).on_hover_text(hint).clicked() {
        if !on {
            show.auto.confirm_pending = true;
        } else {
            show.set_auto(false);
        }
    }
    if show.auto.confirm_pending
        && let Some(sure) = confirm(ui)
    {
        show.set_auto(sure);
    }
    ui.horizontal(|ui| {
        ui.label("Tous les");
        ui.add(egui::DragValue::new(&mut show.auto.settings.beats).range(AUTO_BEATS_RANGE).speed(0.2).suffix(" temps"));
        for beats in QUICK_BEATS {
            if ui.selectable_label(show.auto.settings.beats == beats, beats.to_string()).clicked() {
                show.auto.settings.beats = beats;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("Pause après une reprise en main");
        ui.add(egui::DragValue::new(&mut show.auto.settings.pause).range(AUTO_PAUSE_RANGE).speed(0.5).fixed_decimals(0).suffix(" s"));
    });
    ui.label(
        RichText::new("Ordre : celui de la liste des scènes. Pour en laisser une de côté : double-clic sur la scène, puis décocher « Dans l'enchaînement auto ». Toujours arrêté à l'ouverture d'un show.")
            .small()
            .color(theme::TEXT_FAINT),
    );
}

/// Préférences de cet ordinateur : mode invité et délai de reprise.
pub(crate) fn preferences_section(ui: &mut Ui, show: &mut Show) {
    ui.label(RichText::new("PRÉFÉRENCES").small().strong().color(theme::TEXT_MUTED));
    ui.separator();
    let mut guest = show.guest_mode;
    if ui.checkbox(&mut guest, "Mode invité (la manette est restreinte)").changed() {
        show.guest_mode = guest;
    }
    if guest {
        ui.horizontal(|ui| {
            ui.label("Reprise après :");
            ui.add(egui::DragValue::new(&mut show.guest_auto_resume_seconds).range(5..=600).speed(1.0).fixed_decimals(0).suffix(" s"));
            ui.label("5 s minimum pour avoir le temps de reprendre la manette.");
        });
    }
    ui.label(
        RichText::new("En mode invité, la manette ne peut pas lever le noir, changer de show, toucher au patch ni quitter. Quand l'invité lâche, le show reprend seul après le délai choisi.")
            .small()
            .color(theme::TEXT_FAINT),
    );
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use egui::{Event, PointerButton, Pos2, Rect, Vec2};

    use super::*;

    /// Where a text is drawn.
    fn place_of(output: &egui::FullOutput, text: &str) -> Option<Pos2> {
        fn find(shape: &egui::Shape, text: &str) -> Option<Pos2> {
            match shape {
                egui::Shape::Text(t) if t.galley.text().contains(text) => Some(t.visual_bounding_rect().center()),
                egui::Shape::Vec(list) => list.iter().find_map(|s| find(s, text)),
                _ => None,
            }
        }
        output.shapes.iter().find_map(|s| find(&s.shape, text))
    }

    #[test]
    fn the_auto_button_asks_before_it_starts_and_stops_at_once() {
        let ctx = egui::Context::default();
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut time = 0.0;
        let mut click = |show: &mut Show, text: &str| {
            let mut frame = |events: Vec<Event>| {
                time += 0.05;
                let input = egui::RawInput { time: Some(time), events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(500.0))), ..Default::default() };
                let mut output = ctx.run_ui(input, |ui| auto_button(ui, show));
                output.textures_delta.clear();
                output
            };
            frame(Vec::new());
            let pos = place_of(&frame(Vec::new()), text).unwrap_or_else(|| panic!("« {text} » not drawn"));
            for pressed in [true, false] {
                frame(vec![Event::PointerMoved(pos), Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }]);
            }
            frame(Vec::new());
        };
        click(&mut show, "Auto");
        assert!(!show.auto.on, "it asks first");
        click(&mut show, "Non");
        assert!(!show.auto.on);
        click(&mut show, "Auto");
        click(&mut show, "Oui, lancer");
        assert!(show.auto.on);
        click(&mut show, "Auto");
        assert!(!show.auto.on, "stopping asks nothing");
    }
}
