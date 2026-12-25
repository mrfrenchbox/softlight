//! The big timelines' list (choose, name, copy, delete) and the settings
//! of the one looked at: its clock, its length, what it does at its end.
//!
//! Drawn every frame by `timelines_ui.rs`, on the window's thread. In Live
//! another one can be chosen, nothing else changes.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use super::{TimelinesPanel, songs, timecode_menu};
use crate::model::{MAX_TIMELINES, Show};
use crate::show_timeline::{AtEnd, BAR, Clock, MAX_LENGTH, MIN_LENGTH, TimecodeSource, Unit};
use crate::theme;

/// The name of the one looked at, and the list of all.
pub fn list_menu(ui: &mut Ui, show: &mut Show, state: &mut TimelinesPanel, editable: bool) {
    let TimelinesPanel { open, songs, .. } = state;
    let title = format!("{}  {}  {}", icon::CHART_LINE_UP, show.timelines.get(*open).map_or("?", |t| t.name.as_str()), icon::CARET_DOWN);
    // Typing the name must not close it.
    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    egui::containers::menu::MenuButton::new(RichText::new(title).strong()).config(config).ui(ui, |ui| {
        ui.set_min_width(240.0);
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for index in 0..show.timelines.len() {
                let mark = if show.running_at(index).is_some() { icon::PLAY } else { "    " };
                if ui.selectable_label(index == *open, format!("{mark}  {}", show.timelines[index].name)).clicked() {
                    *open = index;
                    ui.close();
                }
            }
        });
        if !editable {
            return;
        }
        ui.separator();
        if let Some(timeline) = show.timelines.get_mut(*open) {
            ui.horizontal(|ui| {
                ui.label("Nom :");
                ui.add(egui::TextEdit::singleline(&mut timeline.name).desired_width(160.0));
            });
        }
        if ui.button(format!("{}  Nouvelle avec un morceau…", icon::MUSIC_NOTES)).clicked() {
            songs.choose(ui.ctx(), None);
            ui.close();
        }
        if ui.button(format!("{}  Dupliquer", icon::COPY)).clicked() {
            show.duplicate_timeline(*open);
            *open = (*open + 1).min(show.timelines.len() - 1);
            ui.close();
        }
        let running = show.running_at(*open).is_some();
        let delete = egui::Button::new(RichText::new(format!("{}  Supprimer cette timeline", icon::TRASH)).color(theme::DANGER));
        if ui.add_enabled(!running, delete).on_disabled_hover_text("Elle joue : arrête-la d'abord").clicked() {
            show.delete_timeline(*open);
            ui.close();
        }
    });
    if editable && ui.add_enabled(show.timelines.len() < MAX_TIMELINES, egui::Button::new(icon::PLUS)).on_hover_text("Nouvelle grande timeline").clicked() {
        *open = show.new_timeline().unwrap_or(*open);
    }
}

/// Its clock, its length and its end.
pub fn settings(ui: &mut Ui, show: &mut Show, state: &mut TimelinesPanel, editable: bool) {
    let TimelinesPanel { open, songs, timecode, .. } = state;
    let index = *open;
    let (bpm, current) = (show.bpm, show.timecode);
    let has_next = index + 1 < show.timelines.len();
    // Another clock under a timeline that plays would make it jump.
    let running = show.running_at(index).is_some();
    let Some(timeline) = show.timelines.get_mut(index) else { return };
    ui.add_enabled_ui(editable, |ui| {
        ui.add_enabled_ui(!running, |ui| {
            let mut clock = None;
            egui::ComboBox::from_id_salt("horloge").selected_text(clock_name(&timeline.clock)).show_ui(ui, |ui| {
                for choice in [Clock::Tempo, Clock::seconds(), Clock::Timecode { source: TimecodeSource::Midi, offset: 0.0 }] {
                    let current = std::mem::discriminant(&choice) == std::mem::discriminant(&timeline.clock);
                    if ui.selectable_label(current, clock_name(&choice)).clicked() && !current {
                        clock = Some(choice);
                    }
                }
            })
            .response
            .on_hover_text("Ce qui fait avancer la timeline")
            .on_disabled_hover_text(if running { "Arrête la timeline pour changer son horloge" } else { "En Édition seulement" });
            if let Some(clock) = clock {
                timeline.set_clock(clock, bpm);
            }
        });
        songs::button(ui, songs, timeline, (index, running));
        timecode_menu::button(ui, timecode, timeline, current);
        length_field(ui, &mut timeline.length, timeline.clock.unit());
        egui::ComboBox::from_id_salt("fin").selected_text(format!("À la fin : {}", end_name(timeline.at_end))).width(170.0).show_ui(ui, |ui| {
            for end in [AtEnd::Stop, AtEnd::Go, AtEnd::Next, AtEnd::Loop] {
                let note = if end == AtEnd::Next && !has_next { " (aucune après)" } else { "" };
                ui.selectable_value(&mut timeline.at_end, end, format!("{}{note}", end_name(end)));
            }
        });
    });
    ui.add_enabled_ui(editable, |ui| launcher(ui, show, index));
}

/// The scene that starts it: its place in the running order.
fn launcher(ui: &mut Ui, show: &mut Show, index: usize) {
    let Some(timeline) = show.timelines.get(index) else { return };
    let current = timeline.launched_by;
    let text = current.and_then(|i| show.scenes.get(i)).map_or_else(|| "Lancée à la main".to_owned(), |s| format!("Lancée par « {} »", songs::shortened(&s.name)));
    let mut chosen = None;
    let menu = ui.menu_button(format!("{}  {text}  {}", icon::FILM_SLATE, icon::CARET_DOWN), |ui| {
        ui.set_min_width(220.0);
        if ui.selectable_label(current.is_none(), "À la main seulement").clicked() {
            chosen = Some(None);
        }
        if ui.button(format!("{}  Nouvelle scène à son nom", icon::PLUS)).on_hover_text("Dans la banque affichée, avec la lumière de maintenant").clicked() {
            show.new_scene_for_timeline(index);
            ui.close();
        }
        ui.separator();
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for (scene, name) in show.scenes.iter().map(|s| s.name.as_str()).enumerate() {
                if ui.selectable_label(current == Some(scene), name).clicked() {
                    chosen = Some(Some(scene));
                }
            }
        });
        if chosen.is_some() {
            ui.close();
        }
    });
    menu.response.on_hover_text("Le conducteur : quand cette scène est lancée (Go, clic, MIDI, manette, téléphone), la timeline part avec elle. Lancer une autre scène l'arrête.");
    match chosen {
        Some(Some(scene)) => show.set_timeline_of_scene(scene, Some(index)),
        Some(None) => {
            if let Some(timeline) = show.timelines.get_mut(index) {
                timeline.launched_by = None;
            }
        }
        None => {}
    }
}

/// The length: in bars, or in minutes and seconds.
fn length_field(ui: &mut Ui, length: &mut f64, unit: Unit) {
    let field = match unit {
        Unit::Beats => {
            let mut bars = *length / BAR;
            let field = ui.add(egui::DragValue::new(&mut bars).speed(0.25).range(MIN_LENGTH..=MAX_LENGTH / BAR).max_decimals(2).suffix(" mes."));
            if field.changed() {
                *length = bars * BAR;
            }
            field
        }
        Unit::Seconds => {
            let field = egui::DragValue::new(length).speed(1.0).range(MIN_LENGTH..=MAX_LENGTH);
            ui.add(field.custom_formatter(|v, _| super::ground::moment(Unit::Seconds, v)).custom_parser(parsed))
        }
    };
    field.on_hover_text("Durée de la timeline : glisse, ou double-clique pour taper");
}

/// « 3:25 », « 3:25.5 » or « 205 », in seconds.
fn parsed(text: &str) -> Option<f64> {
    let number = |t: &str| t.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
    match text.split_once(':') {
        Some((minutes, seconds)) => Some(number(minutes)? * 60.0 + number(seconds)?),
        None => number(text),
    }
}

fn clock_name(clock: &Clock) -> &'static str {
    match clock {
        Clock::Tempo => "Suit le tempo",
        Clock::Seconds { .. } => "Secondes",
        Clock::Timecode { .. } => "Timecode",
    }
}

const fn end_name(end: AtEnd) -> &'static str {
    match end {
        AtEnd::Stop => "s'arrêter",
        AtEnd::Next => "timeline suivante",
        AtEnd::Go => "Go (scène suivante)",
        AtEnd::Loop => "recommencer",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_is_typed_in_minutes_or_in_seconds() {
        assert_eq!(["3:25", " 1:02,5", "205", "x", "-4"].map(parsed), [Some(205.0), Some(62.5), Some(205.0), None, None]);
    }
}
