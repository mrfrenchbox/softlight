//! Shared building blocks, so every panel looks and behaves the same:
//! section headers, icon buttons, status chips and the parameter row.

use egui::{Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{Show, Source};
use crate::theme;

/// Width of the label column in parameter rows, so values line up.
const LABEL_WIDTH: f32 = 84.0;
/// Size of square icon buttons.
const ICON_BUTTON: f32 = 26.0;

/// A quiet section title with an optional count on the right.
pub fn section_header(ui: &mut Ui, title: &str, count: Option<usize>) {
    ui.add_space(theme::UNIT * 0.5);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title.to_uppercase())
                .small()
                .strong()
                .color(theme::TEXT_MUTED),
        );
        if let Some(count) = count {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(count.to_string())
                        .small()
                        .color(theme::TEXT_FAINT),
                );
            });
        }
    });
    ui.add_space(theme::UNIT * 0.25);
}

/// A frameless square button with an icon and a tooltip naming the action
/// and its shortcut, if any.
pub fn icon_button(ui: &mut Ui, glyph: &str, tooltip: &str, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ICON_BUTTON), Sense::click());
    let fill = if active {
        theme::ACCENT_SOFT
    } else if response.hovered() {
        theme::BG_HOVER
    } else {
        Color32::TRANSPARENT
    };
    let color = if active {
        theme::ACCENT
    } else {
        theme::TEXT_MUTED
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(15.0),
        color,
    );
    response.on_hover_text(tooltip)
}

/// A framed option button: clearly clickable at rest, accent when chosen.
pub fn choice_button(selected: bool, label: &str) -> egui::Button<'static> {
    let (fill, color) = if selected {
        (theme::ACCENT_SOFT, theme::ACCENT)
    } else {
        (theme::BG_CARD, theme::TEXT)
    };
    egui::Button::new(egui::RichText::new(label.to_owned()).color(color)).fill(fill)
}

/// A small rounded label, coloured by meaning.
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::small_font(), color);
    let size = galley.size() + Vec2::new(theme::UNIT * 1.25, theme::UNIT * 0.5);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(9), theme::dim(color, 0.18));
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

/// Label and colour of a value source chip.
#[must_use]
pub const fn source_style(source: Source) -> (&'static str, Color32) {
    match source {
        Source::Manual => ("Manuel", theme::ACCENT),
        Source::Look => ("Look", theme::TEXT_MUTED),
        Source::Video => ("Vidéo", Color32::from_rgb(0x8B, 0x7C, 0xF6)),
        Source::Effect => ("Effet", Color32::from_rgb(0x4C, 0xB4, 0xE6)),
    }
}

/// One parameter: label, slider, value, where the value comes from, and its
/// MIDI assignment. Right-click opens "learn MIDI" and related actions.
pub fn param_row(ui: &mut Ui, show: &mut Show, label: &str, value: &mut f32, source: Source) {
    let learning = show.midi_learn.as_deref() == Some(label);
    let row = ui.horizontal(|ui| {
        ui.add_sized(
            [LABEL_WIDTH, theme::ROW_HEIGHT],
            egui::Label::new(egui::RichText::new(label).color(theme::TEXT_MUTED)).truncate(),
        );
        let slider = egui::Slider::new(value, 0.0..=1.0).show_value(false);
        ui.add(slider);
        ui.label(
            egui::RichText::new(format!("{:>3.0} %", *value * 100.0))
                .monospace()
                .color(theme::TEXT),
        );
        let (text, color) = source_style(source);
        chip(ui, text, color).on_hover_text("D'où vient la valeur affichée");
        if let Some(control) = show.midi_for(label) {
            chip(
                ui,
                &format!("{} {control}", icon::PIANO_KEYS),
                theme::TEXT_MUTED,
            )
            .on_hover_text("Assigné à un contrôle MIDI. Clic droit pour changer.");
        }
    });
    let response = ui.interact(row.response.rect, ui.id().with(label), Sense::click());
    if learning {
        draw_learning_outline(ui, row.response.rect);
    }
    response
        .on_hover_text("Clic droit : assigner au MIDI, revenir à la grille")
        .context_menu(|ui| {
            param_menu(ui, show, label);
        });
}

fn param_menu(ui: &mut Ui, show: &mut Show, label: &str) {
    if ui
        .button(format!("{}  Apprendre MIDI", icon::PIANO_KEYS))
        .clicked()
    {
        show.midi_learn = Some(label.to_owned());
        ui.close();
    }
    if show.midi_for(label).is_some()
        && ui
            .button(format!("{}  Retirer le MIDI", icon::TRASH))
            .clicked()
    {
        show.midi_map.retain(|(p, _)| p != label);
        ui.close();
    }
    ui.separator();
    if ui
        .button(format!("{}  Revenir à la grille", icon::ARROWS_CLOCKWISE))
        .clicked()
    {
        ui.close();
    }
}

fn draw_learning_outline(ui: &Ui, rect: Rect) {
    let pulse = (ui.input(|i| i.time) * 4.0).sin().abs();
    #[allow(clippy::cast_possible_truncation)] // a 0..1 animation factor
    let color = theme::dim(theme::ACCENT, 0.4 + 0.6 * pulse as f32);
    ui.painter().rect_stroke(
        rect.expand(3.0),
        CornerRadius::same(theme::RADIUS),
        Stroke::new(1.5, color),
        StrokeKind::Outside,
    );
    ui.painter().text(
        rect.right_top() + Vec2::new(0.0, -2.0),
        Align2::RIGHT_BOTTOM,
        "Bouge un contrôle MIDI… (touche M pour simuler)",
        theme::small_font(),
        theme::ACCENT,
    );
}

/// A large, centred message for views that are not built yet.
pub fn empty_state(ui: &mut Ui, glyph: &str, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.3);
        ui.label(
            egui::RichText::new(glyph)
                .size(40.0)
                .color(theme::TEXT_FAINT),
        );
        ui.add_space(theme::UNIT);
        ui.label(egui::RichText::new(title).heading().color(theme::TEXT));
        ui.label(egui::RichText::new(hint).color(theme::TEXT_MUTED));
    });
}
