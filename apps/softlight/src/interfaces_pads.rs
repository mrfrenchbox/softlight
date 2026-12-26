//! The « Manettes » section of the Interfaces view: each gamepad plugged
//! in, how softlight reads it (through the system, or directly as HID),
//! its switch, a light at each change, and a live view of its sticks,
//! triggers and buttons; then what each part of a pad does (the « Lyres »
//! preset, editable, saved with the show) and how to go back to it.
//!
//! `pads_section` is called by `interfaces_view::interfaces` every frame
//! while that view is open, on the window's thread. It reads what the
//! background threads found (`Pads::rows`) and changes the show's map
//! (`Show::midi_map.pads`), which the next tick follows; a change there is
//! a step of the undo history.

use egui::{Color32, RichText, Sense, Stroke, Ui, Vec2};
use egui_phosphor::regular as icon;
use sl_gamepad::{Button, Source, Stick, Trigger};

use crate::interfaces_view::{heading, hint};
use crate::model::Show;
use crate::pads::mapping::{PRESET, PadAction, PadInput, PadMap};
use crate::pads::{Pads, Row};
use crate::theme;

/// The live view: a stick's circle, a trigger's bar.
const STICK: f32 = 22.0;
const TRIGGER: Vec2 = Vec2::new(10.0, 44.0);
/// Width of an input's name in the map.
const INPUT_WIDTH: f32 = 190.0;

/// The section (see the module's header).
pub fn pads_section(ui: &mut Ui, show: &mut Show, pads: &Pads) {
    let rows = pads.rows(show);
    heading(ui, icon::GAME_CONTROLLER, "Manettes", rows.len());
    for problem in pads.problems() {
        ui.label(RichText::new(problem).color(theme::DANGER));
    }
    for row in &rows {
        pad(ui, show, row);
    }
    if rows.is_empty() {
        hint(ui, "Aucune manette. Branche-la en USB ou associe-la en Bluetooth (PS5 : maintenir Create et PS) : elle apparaît ici en une seconde. Avec DS4Windows ou DSX, softlight voit la manette Xbox virtuelle qu'ils créent.");
    }
    mapping(ui, show);
    hint(ui, "Assigner un réglage à la manette : clic droit sur un réglage de l'inspecteur, « Assigner au MIDI », puis un bouton ou une gâchette (comme pour le MIDI). Les sticks tournent les lyres sélectionnées : plus on pousse, plus elles vont vite.");
}

/// One pad: its light, name, how it is read, its switch, its live view.
fn pad(ui: &mut Ui, show: &mut Show, row: &Row) {
    ui.add_space(theme::UNIT * 0.5);
    ui.horizontal(|ui| {
        let (dot, response) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        let color = if !row.on {
            theme::TEXT_FAINT
        } else if row.lit {
            theme::ACCENT
        } else {
            theme::OK
        };
        ui.painter().circle_filled(dot.center(), if row.lit { 5.0 } else { 4.0 }, color);
        response.on_hover_text("S'allume à chaque mouvement de la manette");
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(&row.name).strong());
            let how = match row.source {
                Source::System => "lue par le système",
                Source::Hid => "lue en direct (HID)",
            };
            let state = if row.on { how.to_owned() } else { format!("éteinte : softlight l'ignore · {how}") };
            ui.label(RichText::new(state).small().color(theme::TEXT_MUTED));
        });
        ui.add_space(theme::UNIT);
        let mut on = row.on;
        if ui.checkbox(&mut on, "Utilisée").on_hover_text("Éteinte : ses boutons et ses sticks ne font plus rien dans ce show").changed() {
            show.midi_map.pads.set_on(&row.name, on);
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(theme::UNIT * 2.5);
        live_view(ui, row);
    });
}

/// The sticks, triggers and buttons as they are now.
fn live_view(ui: &mut Ui, row: &Row) {
    trigger(ui, row.state.trigger(Trigger::L2), "L2");
    stick(ui, row.state.stick(Stick::Left));
    stick(ui, row.state.stick(Stick::Right));
    trigger(ui, row.state.trigger(Trigger::R2), "R2");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(3.0);
        for button in Button::ALL.into_iter().filter(|b| !matches!(b, Button::L2 | Button::R2)) {
            let held = row.state.pressed(button);
            let text = RichText::new(button.short()).small().color(if held { Color32::BLACK } else { theme::TEXT_MUTED });
            let chip = egui::Button::new(text).fill(if held { theme::ACCENT } else { Color32::TRANSPARENT }).sense(Sense::hover());
            ui.add(chip).on_hover_text(button.label());
        }
    });
}

/// A stick: its circle and where it is (past its dead zone).
fn stick(ui: &mut Ui, [x, y]: [f32; 2]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(STICK * 2.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.circle_stroke(rect.center(), STICK - 1.0, Stroke::new(1.0, theme::TEXT_FAINT));
    let at = rect.center() + Vec2::new(x, -y) * (STICK - 4.0);
    painter.circle_filled(at, 4.0, if x != 0.0 || y != 0.0 { theme::ACCENT } else { theme::TEXT_MUTED });
}

/// A trigger: a bar filled from the bottom.
fn trigger(ui: &mut Ui, depth: f32, name: &str) {
    let (rect, response) = ui.allocate_exact_size(TRIGGER, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_stroke(rect, 2.0, Stroke::new(1.0, theme::TEXT_FAINT), egui::StrokeKind::Inside);
    let mut filled = rect;
    filled.set_top(rect.bottom() - rect.height() * depth.clamp(0.0, 1.0));
    painter.rect_filled(filled, 2.0, theme::ACCENT);
    response.on_hover_text(format!("{name} : {:.0} %", depth * 100.0));
}

/// What each part of a pad does, editable, and the preset.
fn mapping(ui: &mut Ui, show: &mut Show) {
    ui.add_space(theme::UNIT);
    let title = format!("Assignations des manettes : {}", show.midi_map.pads.name());
    egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt("pad-mapping").default_open(false).show(ui, |ui| {
        for input in PadInput::all() {
            binding_row(ui, show, input);
        }
        ui.add_space(theme::UNIT * 0.5);
        let preset = PadMap::preset();
        let changed = show.midi_map.pads.bindings != preset.bindings;
        if ui.add_enabled(changed, egui::Button::new(format!("Revenir au préréglage « {PRESET} »"))).on_hover_text("Les assignations d'origine ; les manettes éteintes le restent").clicked() {
            show.midi_map.pads.bindings = preset.bindings;
        }
    });
}

/// One input and its action, chosen from those that fit it.
fn binding_row(ui: &mut Ui, show: &mut Show, input: PadInput) {
    let current = show.midi_map.pads.action(input).clone();
    let label_of = |action: &PadAction| action.label(|t| show.midi_label(t));
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.add_sized([INPUT_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new(input.label()).color(theme::TEXT_MUTED)).truncate());
        egui::ComboBox::from_id_salt(("pad-binding", input)).width(260.0).selected_text(label_of(&current)).show_ui(ui, |ui| {
            let mut offered = PadAction::choices(input);
            if matches!(current, PadAction::Target(_)) {
                offered.push(current.clone());
            }
            for action in offered {
                let text = label_of(&action);
                if ui.selectable_label(action == current, text).clicked() {
                    chosen = Some(action);
                }
            }
        });
    });
    if let Some(action) = chosen.filter(|a| *a != current) {
        show.midi_map.pads.set(input, action);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_input_offers_what_it_does_now() {
        // The map's actions are always among the choices of their input
        // (a learnt setting is added to its own list).
        let map = PadMap::preset();
        for binding in &map.bindings {
            assert!(PadAction::choices(binding.input).contains(&binding.action), "{:?}", binding.input);
        }
    }
}
