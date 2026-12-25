//! The top bar's « Son » menu, beside « Vidéo »: the switch of the videos'
//! sound, the general volume and the output (preferences of this
//! computer), with what the speaker says (`sound.rs`): the output in use,
//! what is wrong, and the files heard.
//!
//! Drawn every frame on the window's thread, in the top bar's
//! right-to-left row.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_audio::{FileSound, Said};

use crate::sound::{Choice, Sound};
use crate::theme;

/// Width of the menu.
const MENU_WIDTH: f32 = 320.0;

/// The speaker button and its menu; changes `sound` at once.
pub fn menu_button(ui: &mut Ui, sound: &mut Sound, video_on: bool) {
    let on = sound.choice().on;
    let said = if on { sound.said() } else { Said::default() };
    let (glyph, color, hint) = match (on, &said.trouble) {
        (false, _) => (icon::SPEAKER_SLASH, theme::TEXT_FAINT, "Son des vidéos éteint. Cliquer pour l'allumer et choisir la sortie.".to_owned()),
        (true, Some(why)) => (icon::SPEAKER_X, theme::DANGER, format!("Pas de son : {why}")),
        (true, None) if video_on => (icon::SPEAKER_HIGH, theme::OK, "Son des vidéos allumé".to_owned()),
        (true, None) => (icon::SPEAKER_LOW, theme::TEXT_MUTED, "Son des vidéos allumé : il s'entend quand « Vidéo » est envoyée".to_owned()),
    };
    let opened = ui.menu_button(RichText::new(glyph).color(color), |ui| {
        ui.set_width(MENU_WIDTH);
        if let Some(choice) = choice_section(ui, sound.choice(), &said) {
            sound.choose(choice);
            sound.list_devices();
        }
        if on {
            files_section(ui, &said);
        }
        ui.label(RichText::new("Le noir coupe la lumière et l'image, pas le son. Une vidéo en accéléré, au ralenti ou en aller-retour est muette.").small().color(theme::TEXT_FAINT));
    });
    if opened.response.on_hover_text(hint).clicked() {
        // The outputs of this computer are listed afresh.
        sound.list_devices();
    }
}

/// The switch, the volume and the output; the new choice when one changed.
fn choice_section(ui: &mut Ui, now: &Choice, said: &Said) -> Option<Choice> {
    let mut choice = now.clone();
    ui.checkbox(&mut choice.on, RichText::new("Son des vidéos").strong()).on_hover_text("Chaque vidéo garde son son. Le volume se règle aussi par surface et par média, dans « Lecture ».");
    ui.add_enabled_ui(choice.on, |ui| {
        ui.horizontal(|ui| {
            ui.label("Volume général");
            ui.add(egui::Slider::new(&mut choice.volume, 0..=100).suffix(" %").clamping(egui::SliderClamping::Edits));
        });
        let shown = choice.device.clone().unwrap_or_else(|| "Sortie du système".to_owned());
        egui::ComboBox::from_id_salt("sortie-son").width(MENU_WIDTH - 24.0).selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut choice.device, None, "Sortie du système");
            for device in &said.devices {
                ui.selectable_value(&mut choice.device, Some(device.clone()), device);
            }
        });
    });
    if let Some(why) = &said.trouble {
        ui.colored_label(theme::DANGER, why);
    } else if let Some(device) = &said.device {
        ui.label(RichText::new(format!("Joue sur : {device}")).small().color(theme::TEXT_MUTED));
    }
    (choice != *now).then_some(choice)
}

/// The videos that should be heard, and those that cannot.
fn files_section(ui: &mut Ui, said: &Said) {
    let mut files: Vec<_> = said.files.iter().collect();
    files.sort_by_key(|(path, _)| path.as_path());
    for (path, sound) in files {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        let (text, color) = match sound {
            FileSound::Playing => (format!("{}  {name}", icon::SPEAKER_HIGH), theme::TEXT_MUTED),
            FileSound::None => (format!("{}  {name} : pas de son dans ce fichier", icon::SPEAKER_NONE), theme::TEXT_FAINT),
            FileSound::Unreadable(why) => (format!("{}  {name} : {why}", icon::WARNING), theme::WARN),
        };
        ui.label(RichText::new(text).small().color(color));
    }
}
