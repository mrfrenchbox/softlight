//! The right-click of a setting's row, and the marks in front of its name
//! (sketch B of the right column, chosen by the user on 25 December 2026).
//! The MIDI and tempo buttons used to sit at the end of every row, where a
//! column of 340 points cut them off; they are put away in the right-click
//! of the row's name and controls, so the name and the slider have the
//! room: assign to MIDI or the pad (`midi_list::entries`), start or stop
//! the tempo effect, pin the row at the top of the fixtures' inspector
//! (`inspector_fixtures/pins.rs`). What drives a row still shows, without
//! taking any width: a piano in front of its name while a control drives
//! it or one is awaited, a metronome while its tempo effect runs; the
//! name's hover says which control, and what the right-click does. A
//! running effect is also stopped from under its settings
//! (`widgets::stop_effect_button`).
//!
//! The menus open under `right_click`'s rule (on the release, even after a
//! slip of the mouse): they are the only way to a row's MIDI and tempo.
//!
//! Used by the rows of `widgets.rs` and of `inspector_fixtures`, every
//! frame, on the window's thread.

use egui::text::{LayoutJob, TextFormat};
use egui::{Response, Sense, Ui};
use egui_phosphor::regular as icon;

use crate::model::{MidiTarget, Show};
use crate::theme;
use crate::widgets::{FX_COLOR, LABEL_WIDTH};

/// What a row's right-click offers besides MIDI: its tempo effect
/// (`Some(running)`) and its pin (`Some(pinned)`); `None`: not offered.
#[derive(Debug, Clone, Copy, Default)]
pub struct Offer {
    pub tempo: Option<bool>,
    pub pin: Option<bool>,
}

/// What was chosen in a row's right-click; its MIDI entries act by
/// themselves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Chosen {
    /// « Effet au tempo » or « Arrêter l'effet au tempo ».
    pub tempo: bool,
    /// « Épingler en haut » or « Ne plus épingler ».
    pub pin: bool,
}

/// The hint shown while a row awaits a MIDI control.
const LEARNING: &str = "Bouge un fader, un bouton ou un pad du contrôleur… (Échap : annuler)";

/// A row's name in the label column, after the marks of what drives
/// `target`'s setting: the piano while a control drives it (MIDI or the
/// pad) or one is awaited, the metronome while its tempo effect runs
/// (`offer.tempo`). Muted, cut short when too long (the hover then shows
/// it whole), it answers the right-click; its hover says what drives it
/// and what the right-click does.
pub fn name(ui: &mut Ui, show: &Show, text: &str, target: &MidiTarget, offer: Offer) -> Response {
    let learning = show.midi_learning(&target.key);
    let midi = show.midi_for(&target.key);
    let pad = show.midi_map.pads.input_of(&target.key);
    let running = offer.tempo == Some(true);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = LayoutJob::default();
    if learning || midi.is_some() || pad.is_some() {
        job.append(&format!("{} ", icon::PIANO_KEYS), 0.0, TextFormat::simple(font.clone(), theme::ACCENT));
    }
    if running {
        job.append(&format!("{} ", icon::METRONOME), 0.0, TextFormat::simple(font.clone(), FX_COLOR));
    }
    job.append(text, 0.0, TextFormat::simple(font, theme::TEXT_MUTED));
    let mut tip: Vec<String> = Vec::new();
    if learning {
        tip.push(LEARNING.to_owned());
    } else if midi.is_some() || pad.is_some() {
        let on = midi.into_iter().map(|control| format!("Assigné à {control}")).chain(pad.map(|input| format!("manette : {}", input.label())));
        tip.push(on.collect::<Vec<_>>().join(" · "));
    }
    if running {
        tip.push("Un effet au tempo fait bouger ce réglage".to_owned());
    }
    tip.push(right_click_tip(offer));
    let label = egui::Label::new(job).truncate().selectable(false).sense(Sense::click());
    ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], label).on_hover_text(tip.join("\n"))
}

/// What the right-click of a row offering `offer` does.
fn right_click_tip(offer: Offer) -> String {
    let mut does = vec!["assigner au MIDI"];
    if offer.tempo.is_some() {
        does.push("effet au tempo");
    }
    if offer.pin.is_some() {
        does.push("épingler en haut");
    }
    format!("Clic droit : {}", does.join(", "))
}

/// The right-click of a row whose name and controls answer as `line`.
pub fn menu(line: &Response, show: &mut Show, target: &MidiTarget, offer: Offer) -> Chosen {
    let mut chosen = Chosen::default();
    crate::right_click::widget_menu(line, |ui| {
        if crate::midi_list::entries(ui, show, target) {
            ui.close();
        }
        if let Some(running) = offer.tempo {
            let (label, tip) = if running {
                ("Arrêter l'effet au tempo", "Le réglage reprend ce que la scène, une cue ou la timeline lui donnent")
            } else {
                ("Effet au tempo", "Fait bouger ce réglage avec le tempo")
            };
            chosen.tempo = ui.button(format!("{}  {label}", icon::METRONOME)).on_hover_text(tip).clicked();
        }
        if let Some(pinned) = offer.pin {
            chosen.pin = pin_entry(ui, pinned);
        }
        if chosen != Chosen::default() {
            ui.close();
        }
    });
    chosen
}

/// The right-click of a section's title in the fixtures' inspector:
/// pin it at the top, or no more. Returns whether it was chosen.
pub fn section_menu(title: &Response, pinned: bool) -> bool {
    let mut chosen = false;
    crate::right_click::widget_menu(title, |ui| {
        chosen = pin_entry(ui, pinned);
        if chosen {
            ui.close();
        }
    });
    chosen
}

/// « Épingler en haut », or « Ne plus épingler » when `pinned`.
fn pin_entry(ui: &mut Ui, pinned: bool) -> bool {
    let (glyph, label) = if pinned { (icon::PUSH_PIN_SLASH, "Ne plus épingler") } else { (icon::PUSH_PIN, "Épingler en haut") };
    ui.button(format!("{glyph}  {label}")).on_hover_text("En haut de l'inspecteur des projecteurs, au-dessus des sections repliées ; gardé par cet ordinateur").clicked()
}
