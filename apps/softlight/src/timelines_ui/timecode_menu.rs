//! The menu beside the clock of a big timeline that follows a timecode:
//! where it comes from, what is received, the sound input, and the
//! timecode at which the timeline starts.
//!
//! `TimecodeView` is what the panel knows of `crate::timecode`: filled by
//! `DesignApp::side_panels` before the panel is drawn, and read after it for
//! what the user chose. Drawn every frame, on the window's thread.

use std::time::Instant;

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use crate::show_timeline::{Clock, ShowTimeline, TimecodeSource};
use crate::theme;
use crate::timecode::{Current, Timecodes};

/// Timecodes go up to 24 hours.
const DAY: f64 = 86_400.0;

const SOURCES: [(TimecodeSource, &str, &str); 3] = [
    (TimecodeSource::Midi, "MIDI (MTC)", "MIDI"),
    (TimecodeSource::ArtNet, "Réseau (Art-Net)", "Art-Net"),
    (TimecodeSource::Sound, "Entrée son (LTC)", "Entrée son"),
];

/// What is received, and what the user chose (see the module's header).
#[derive(Debug, Default)]
pub struct TimecodeView {
    /// Each source of `SOURCES`: what it says, whether all is well.
    said: [(String, bool); 3],
    device: Option<String>,
    inputs: Vec<String>,
    /// The inputs of this computer are to be listed.
    pub list_inputs: bool,
    /// The input just chosen.
    pub chosen: Option<Option<String>>,
}

impl TimecodeView {
    /// Before the panel is drawn.
    pub fn see(&mut self, timecodes: &Timecodes, inputs: &[String]) {
        let now = Instant::now();
        self.said = SOURCES.map(|(source, ..)| timecodes.describe(source, now));
        self.device.clone_from(timecodes.device());
        if self.inputs != inputs {
            self.inputs = inputs.to_vec();
        }
    }
}

/// The button and its menu; nothing for another clock.
pub fn button(ui: &mut Ui, view: &mut TimecodeView, timeline: &mut ShowTimeline, current: Current) {
    let Clock::Timecode { source, offset } = &mut timeline.clock else { return };
    let index = SOURCES.iter().position(|(known, ..)| known == source).unwrap_or(0);
    let well = view.said[index].1;
    let title = RichText::new(format!("{}  {}  {}", icon::CLOCK, SOURCES[index].2, icon::CARET_DOWN)).color(if well { theme::OK } else { theme::WARN });
    // The fields must not close it.
    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let (button, _) = egui::containers::menu::MenuButton::new(title).config(config).ui(ui, |ui| {
        ui.set_width(320.0);
        ui.label(RichText::new("Le timecode vient de").small().color(theme::TEXT_MUTED));
        for (known, name, _) in SOURCES {
            ui.radio_value(source, known, name);
        }
        let index = SOURCES.iter().position(|(known, ..)| known == source).unwrap_or(0);
        let (said, well) = &view.said[index];
        ui.label(RichText::new(said).color(if *well { theme::OK } else { theme::WARN }));
        if *source == TimecodeSource::Sound {
            input_list(ui, view);
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("La timeline commence à");
            ui.add(egui::DragValue::new(offset).speed(1.0).range(0.0..=DAY).custom_formatter(|v, _| written(v)).custom_parser(parsed)).on_hover_text("Heures : minutes : secondes du timecode au début de la timeline. Souvent 1:00:00 pour le premier morceau, 2:00:00 pour le deuxième…");
        });
        let here = current.of(*source).map(|heard| heard.position);
        let take = ui.add_enabled(here.is_some(), egui::Button::new(format!("{}  Commencer au timecode reçu maintenant", icon::CROSSHAIR)));
        if let (true, Some(here)) = (take.clicked(), here) {
            *offset = here.clamp(0.0, DAY);
        }
        ui.label(RichText::new("Si le timecode s'arrête, la timeline reste où elle est : rien ne s'éteint.").small().color(theme::TEXT_FAINT));
    });
    let index = SOURCES.iter().position(|(known, ..)| known == source).unwrap_or(0);
    if button.on_hover_text(&view.said[index].0).clicked() {
        view.list_inputs = true;
    }
}

fn input_list(ui: &mut Ui, view: &mut TimecodeView) {
    let mut device = view.device.clone();
    let shown = device.clone().unwrap_or_else(|| "Entrée du système".to_owned());
    egui::ComboBox::from_id_salt("entree-timecode").width(280.0).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(&mut device, None, "Entrée du système");
        for input in &view.inputs {
            ui.selectable_value(&mut device, Some(input.clone()), input);
        }
    });
    if device != view.device {
        view.chosen = Some(device);
    }
}

/// « 1:02:03.5 »; the tenths only when there are some.
fn written(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0).round();
    let (hours, rest) = ((tenths / 36_000.0).floor(), tenths % 36_000.0);
    let (minutes, rest) = ((rest / 600.0).floor(), rest % 600.0);
    let tenth = rest % 10.0;
    let end = if tenth > 0.0 { format!(".{tenth:.0}") } else { String::new() };
    format!("{hours:.0}:{minutes:02.0}:{:02.0}{end}", (rest / 10.0).floor())
}

/// « 1:02:03 », « 62:03 » or « 3723 », in seconds.
fn parsed(text: &str) -> Option<f64> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut seconds = 0.0;
    for part in parts {
        let number = part.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)?;
        seconds = seconds * 60.0 + number;
    }
    Some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_is_typed_and_read_in_hours() {
        assert_eq!([3600.0, 3723.5, 59.96, 0.0].map(written), ["1:00:00", "1:02:03.5", "0:01:00", "0:00:00"]);
        assert_eq!(["1:00:00", "1:02:03,5", "62:03", "7", "a", "1:2:3:4"].map(parsed), [Some(3600.0), Some(3723.5), Some(3723.0), Some(7.0), None, None]);
    }
}
