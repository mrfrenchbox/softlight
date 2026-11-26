//! The settings of a media, drawn from its shader's own header: a slider
//! for a number (with its real unit), a colour button, a switch, a list.
//! The same rows serve the media's defaults and a surface's own values.
//!
//! `input_rows` is called by `inspector::media_panel` (defaults) and
//! `inspector_surface::media_settings` (one surface's values), every frame
//! they are shown, on the window's thread. Every value is stored as a
//! 0..1 number (or a colour) in the live state.

use egui::{Color32, RichText, Ui};

use crate::isf::InputKind;
use crate::media::Params;
use crate::model::Show;
use crate::state::{ParamKey, Setting, Value};
use crate::theme;
use crate::widgets::{LABEL_WIDTH, origin_chip, setting_row_with};

/// One row per input of `media`'s shader. `setting` names where each
/// value is stored (the media's defaults, or one surface's own values).
pub fn input_rows(ui: &mut Ui, show: &mut Show, media: usize, defaults: &Params, setting: &dyn Fn(ParamKey) -> Setting) {
    let inputs = show.library.get(media).map(|m| m.inputs().to_vec()).unwrap_or_default();
    for (index, input) in inputs.iter().enumerate() {
        let key = setting(ParamKey::of(index));
        let default = defaults.values.get(index).copied().unwrap_or([0.0; 4]);
        match &input.kind {
            InputKind::Float { min, max, .. } => {
                let (min, max) = (*min, *max);
                setting_row_with(ui, show, &input.label, key, default[0], &move |u| format_number(min + u * (max - min)));
            }
            InputKind::Point { min, max, .. } => {
                let (min, max) = (min[0], max[0]);
                setting_row_with(ui, show, &format!("{} (X)", input.label), key, default[0], &move |u| format_number(min + u * (max - min)));
            }
            InputKind::Bool { .. } => switch_row(ui, show, &input.label, key, default[0]),
            InputKind::Long { values, labels, .. } => {
                let names: Vec<String> = values.iter().enumerate().map(|(i, v)| labels.get(i).cloned().unwrap_or_else(|| v.to_string())).collect();
                list_row(ui, show, &input.label, key, default[0], &names);
            }
            InputKind::Color { .. } => color_row(ui, show, &input.label, key, default),
            InputKind::Event => {
                ui.label(RichText::new(format!("{} : déclencheur (bientôt)", input.label)).small().color(theme::TEXT_FAINT));
            }
            InputKind::Image => {}
        }
    }
}

/// A number with as many decimals as useful.
fn format_number(v: f32) -> String {
    if v.abs() >= 100.0 {
        format!("{v:.0}")
    } else if v.abs() >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

/// A row's name, in the label column so values line up.
fn label(ui: &mut Ui, text: &str) {
    ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new(text).color(theme::TEXT_MUTED)).truncate());
}

/// An on/off input, stored as 0 or 1 (on above 0.5).
fn switch_row(ui: &mut Ui, show: &mut Show, text: &str, setting: Setting, default: f32) {
    let mut on = show.live.number(setting, default) > 0.5;
    let changed = ui
        .horizontal(|ui| {
            label(ui, text);
            let changed = ui.checkbox(&mut on, "").changed();
            origin_chip(ui, show, setting);
            changed
        })
        .inner;
    if changed {
        show.set_by_hand(setting, Value::Number(if on { 1.0 } else { 0.0 }));
    }
}

/// A choice in a list, stored as 0..1: the first entry 0, the last 1, the
/// others evenly between.
fn list_row(ui: &mut Ui, show: &mut Show, text: &str, setting: Setting, default: f32, names: &[String]) {
    if names.is_empty() {
        return;
    }
    let last = names.len() - 1;
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // short lists, clamped
    let current = ((show.live.number(setting, default).clamp(0.0, 1.0) * last as f32).round() as usize).min(last);
    let mut chosen = current;
    ui.horizontal(|ui| {
        label(ui, text);
        egui::ComboBox::from_id_salt(("list", format!("{setting:?}")))
            .selected_text(names[current].as_str())
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    ui.selectable_value(&mut chosen, i, name.as_str());
                }
            });
        origin_chip(ui, show, setting);
    });
    if chosen != current {
        #[allow(clippy::cast_precision_loss)] // short lists
        let unit = if last == 0 { 0.0 } else { chosen as f32 / last as f32 };
        show.set_by_hand(setting, Value::Number(unit));
    }
}

/// A colour input, picked without transparency.
fn color_row(ui: &mut Ui, show: &mut Show, text: &str, setting: Setting, default: [f32; 4]) {
    let [r, g, b, a] = default.map(crate::render::byte);
    let mut color = show.live.color(setting, Color32::from_rgba_unmultiplied(r, g, b, a));
    let changed = ui
        .horizontal(|ui| {
            label(ui, text);
            let changed = egui::color_picker::color_edit_button_srgba(ui, &mut color, egui::color_picker::Alpha::Opaque).changed();
            origin_chip(ui, show, setting);
            changed
        })
        .inner;
    if changed {
        show.set_by_hand(setting, Value::Color(color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_keep_useful_decimals() {
        assert_eq!(format_number(0.256), "0.26");
        assert_eq!(format_number(12.34), "12.3");
        assert_eq!(format_number(180.0), "180");
    }
}
