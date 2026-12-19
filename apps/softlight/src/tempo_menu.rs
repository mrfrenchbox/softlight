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
    if ui.add(button).on_hover_text(hint).clicked() {
        show.set_auto(!show.auto.on);
    }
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
    for (source, label, hint) in [
        (Source::Manual, "Manuel", "Tap (touche T), BPM saisi, ou horloge MIDI"),
        (Source::Computer, "Son du PC", "Le son que joue cet ordinateur (lecteur, logiciel de mix)"),
        (Source::Input, "Entrée son", "Une entrée ligne ou un micro"),
    ] {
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
    let mut on = show.auto.on;
    if ui.checkbox(&mut on, "Enchaîner les scènes sur le tempo").changed() {
        show.set_auto(on);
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
