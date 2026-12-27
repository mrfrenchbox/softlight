//! Minimal dark theme for a dark venue: low-glare greys, one warm accent,
//! colours that carry meaning only (accent = selected/active, red = danger,
//! green = healthy), an 8-point spacing grid and readable type sizes.
//!
//! `apply` runs once, when the window is made (`DesignApp::new`); the
//! constants and helpers are read by every panel while it draws.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Vec2};

/// Window background behind everything, and the canvas.
pub const BG_CANVAS: Color32 = Color32::from_rgb(0x12, 0x13, 0x16);
/// Panels (side bars, top bar, grid area).
pub const BG_PANEL: Color32 = Color32::from_rgb(0x18, 0x19, 0x1D);
/// Cards, inputs, buttons at rest.
pub const BG_CARD: Color32 = Color32::from_rgb(0x21, 0x23, 0x28);
/// Hovered cards and buttons.
pub const BG_HOVER: Color32 = Color32::from_rgb(0x2B, 0x2E, 0x34);
/// Hairline separators and outlines.
pub const BORDER: Color32 = Color32::from_rgb(0x2F, 0x32, 0x39);
/// Main text.
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xE7, 0xEA);
/// Labels, secondary information.
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x9A, 0x9E, 0xA8);
/// Hints and disabled text.
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x6A, 0x6E, 0x78);
/// The single accent: selection, active cue, focus.
pub const ACCENT: Color32 = Color32::from_rgb(0xF2, 0xA9, 0x3B);
/// Accent at low opacity, for selected backgrounds.
pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(0x3C, 0x2A, 0x0F, 0xA0);
/// Danger: blackout, errors.
pub const DANGER: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
/// Healthy status.
pub const OK: Color32 = Color32::from_rgb(0x3F, 0xB9, 0x50);
/// Warning status.
pub const WARN: Color32 = Color32::from_rgb(0xD2, 0x99, 0x22);

/// Base spacing unit; every gap is a multiple of it.
pub const UNIT: f32 = 8.0;
/// Corner radius of cards and buttons.
pub const RADIUS: u8 = 6;
/// Height of a standard control row.
pub const ROW_HEIGHT: f32 = 28.0;

/// egui's monospace font, also the last font of the text: it has the
/// arrows and signs the text font lacks.
const FALLBACK_FONT: &str = "Hack";

/// egui's fonts, the icons (Phosphor), and last, for the signs the text
/// font lacks (« 1 → 11 », « univers 1 → sortie 2 »), egui's monospace
/// font: without it, the text font drew an empty box instead.
fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    if let Some(text) = fonts.families.get_mut(&FontFamily::Proportional) {
        text.push(FALLBACK_FONT.to_owned());
    }
    fonts
}

/// Applies fonts, colours and spacing to the whole application, and when a
/// field is left.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
    ctx.set_visuals(visuals());
    // A field is left as soon as something else is pressed. egui waits for
    // a click: after a drag the field kept the keyboard, the scenes' keys
    // were typed in it, and the drag was one undo step with the name.
    ctx.options_mut(|options| options.input_options.surrender_focus_on = egui::SurrenderFocusOn::Presses);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(16.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(13.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(11.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(12.5, FontFamily::Monospace),
            ),
        ]
        .into();
        let spacing = &mut style.spacing;
        spacing.item_spacing = Vec2::new(UNIT, UNIT * 0.75);
        spacing.button_padding = Vec2::new(UNIT * 1.25, UNIT * 0.5);
        spacing.interact_size = Vec2::new(UNIT * 5.0, ROW_HEIGHT);
        spacing.slider_width = 140.0;
        spacing.indent = UNIT * 2.0;
        style.visuals = visuals();
    });
}

/// egui's dark look, in these colours and corners.
fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    let radius = CornerRadius::same(RADIUS);
    v.panel_fill = BG_PANEL;
    v.window_fill = BG_PANEL;
    v.extreme_bg_color = BG_CANVAS;
    v.faint_bg_color = BG_CARD;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = radius;
    v.selection.bg_fill = ACCENT_SOFT;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = WARN;
    v.error_fg_color = DANGER;
    v.slider_trailing_fill = true;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = BG_PANEL;
    w.noninteractive.weak_bg_fill = BG_PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_MUTED);
    for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        state.corner_radius = radius;
        state.expansion = 0.0;
    }
    w.inactive.bg_fill = BG_CARD;
    w.inactive.weak_bg_fill = BG_CARD;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.hovered.bg_fill = BG_HOVER;
    w.hovered.weak_bg_fill = BG_HOVER;
    w.hovered.bg_stroke = Stroke::new(1.0, BORDER);
    w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    w.active.bg_fill = BG_HOVER;
    w.active.weak_bg_fill = BG_HOVER;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = Stroke::new(1.0, TEXT);
    w.open.bg_fill = BG_HOVER;
    w.open.weak_bg_fill = BG_HOVER;
    v
}

/// Font for small captions drawn directly with the painter.
#[must_use]
pub fn small_font() -> FontId {
    FontId::new(11.5, FontFamily::Proportional)
}

/// Font for body text drawn directly with the painter.
#[must_use]
pub fn body_font() -> FontId {
    FontId::new(13.5, FontFamily::Proportional)
}

/// Scales a colour's brightness (0..1), keeping full opacity.
#[must_use]
pub fn dim(color: Color32, level: f32) -> Color32 {
    let level = level.clamp(0.0, 1.0);
    let scale = |c: u8| {
        // Product of a byte and a 0..1 factor stays within 0..=255.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = (f32::from(c) * level).round() as u8;
        v
    };
    Color32::from_rgb(scale(color.r()), scale(color.g()), scale(color.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signs_of_the_interface_texts_have_a_font() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let mut pass = ctx.run_ui(egui::RawInput::default(), |_| {});
        pass.textures_delta.clear(); // no screen to send the letters to
        let body = FontId::new(13.5, FontFamily::Proportional);
        assert!(ctx.fonts_mut(|f| f.has_glyphs(&body, "1 → 11 · « » … – —")));
    }
}

