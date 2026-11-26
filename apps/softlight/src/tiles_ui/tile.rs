//! One tile of the Palettes panel: a square with what it shows (a colour,
//! a gobo's picture, a level, or an icon) and its name under it; framed
//! in the accent colour with a small check badge when it is active on the
//! selection; dimmed when no fixture it would reach can do it.
//!
//! Drawn by `tiles_ui::palettes_panel` for every tile, every frame the
//! panel is shown, on the window's thread.

use egui::epaint::text::{LayoutJob, TextWrapping};
use egui::{Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2};
use egui_phosphor::regular as icon;

use crate::inspector_fixtures::thumbnails;
use crate::real_types::courses::Way;
use crate::theme;
use crate::tiles::moves::Pattern;
use crate::tiles::{Action, Family, Tile, ZoomRole};

/// A tile's size.
pub const SIZE: Vec2 = Vec2::new(84.0, 60.0);
/// Space around a tile's picture.
const MARGIN: f32 = 6.0;
/// Height of the name under the picture.
const LABEL_HEIGHT: f32 = 16.0;
/// Radius of the active badge.
const BADGE: f32 = 7.0;

/// How a tile is drawn this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Clickable, not active.
    Idle,
    /// Its settings are what the live state holds.
    Active,
    /// No fixture it would reach can do it.
    Unreachable,
}

/// Draws `tile` and returns its response and how it looks; `look` is asked
/// only when the tile is on screen (working it out reads every target), so
/// a tile scrolled away costs nothing and gives `None`.
pub fn tile_button(ui: &mut Ui, tile: &Tile, look: impl FnOnce() -> Look) -> (Response, Option<Look>) {
    let (rect, response) = ui.allocate_exact_size(SIZE, Sense::click());
    if !ui.is_rect_visible(rect) {
        return (response, None);
    }
    let look = look();
    let painter = ui.painter_at(rect.expand(1.0));
    let fill = if response.hovered() && look != Look::Unreachable { theme::BG_HOVER } else { theme::BG_CARD };
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
    let picture = Rect::from_min_max(rect.min + Vec2::splat(MARGIN), pos2(rect.max.x - MARGIN, rect.max.y - LABEL_HEIGHT - 2.0));
    draw_picture(ui, &painter, tile, picture);
    let text_color = if look == Look::Unreachable { theme::TEXT_FAINT } else { theme::TEXT };
    let mut job = LayoutJob::simple_singleline(tile.label.clone(), theme::small_font(), text_color);
    job.wrap = TextWrapping::truncate_at_width(rect.width() - MARGIN);
    let galley = painter.layout_job(job);
    let at = pos2(rect.center().x - galley.size().x / 2.0, rect.max.y - LABEL_HEIGHT);
    painter.galley(at, galley, text_color);
    let stroke = match look {
        Look::Active => Stroke::new(2.0, theme::ACCENT),
        Look::Idle | Look::Unreachable => Stroke::new(1.0, theme::BORDER),
    };
    painter.rect_stroke(rect, CornerRadius::same(theme::RADIUS), stroke, StrokeKind::Inside);
    if look == Look::Active {
        let center = pos2(rect.max.x - BADGE - 2.0, rect.min.y + BADGE + 2.0);
        painter.circle_filled(center, BADGE, theme::ACCENT);
        painter.text(center, Align2::CENTER_CENTER, icon::CHECK, theme::small_font(), theme::BG_PANEL);
    }
    if look == Look::Unreachable {
        painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), Color32::from_black_alpha(110));
    }
    (response, Some(look))
}

/// What a tile shows above its name.
fn draw_picture(ui: &Ui, painter: &egui::Painter, tile: &Tile, area: Rect) {
    let rounding = CornerRadius::same(4);
    if let Some(color) = tile.color {
        painter.rect_filled(area, rounding, color);
        return;
    }
    if let Some(texture) = tile.picture.as_ref().and_then(|p| thumbnails::texture(ui.ctx(), p)) {
        let side = area.width().min(area.height());
        let square = Rect::from_center_size(area.center(), Vec2::splat(side));
        painter.circle_filled(square.center(), side / 2.0, Color32::BLACK);
        painter.image(texture.id(), square, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        return;
    }
    if let Action::Intensity(level) = tile.action {
        painter.rect_filled(area, rounding, theme::BG_PANEL);
        let lit = Rect::from_min_max(pos2(area.min.x, area.max.y - area.height() * level), area.max);
        painter.rect_filled(lit, rounding, theme::dim(Color32::from_rgb(255, 236, 200), 0.25 + level * 0.75));
        return;
    }
    painter.text(area.center(), Align2::CENTER_CENTER, glyph(tile), egui::FontId::proportional(22.0), theme::TEXT_MUTED);
}

/// The icon of a tile that has no colour, picture or level.
fn glyph(tile: &Tile) -> &'static str {
    match &tile.action {
        Action::Position(_) => icon::CROSSHAIR_SIMPLE,
        Action::Move(pattern) => match pattern {
            Pattern::Circle => icon::CIRCLE_NOTCH,
            Pattern::Eight => icon::INFINITY,
            Pattern::PanWave | Pattern::TiltWave => icon::WAVE_SINE,
            Pattern::Ballyhoo => icon::SPIRAL,
            Pattern::Drift => icon::SHUFFLE,
        },
        Action::Rotate(_, Way::Stop, _) => icon::STOP,
        Action::Rotate(_, Way::Left, _) => icon::ARROW_COUNTER_CLOCKWISE,
        Action::Rotate(_, Way::Right, _) => icon::ARROW_CLOCKWISE,
        Action::Shutter(_) => icon::LIGHTNING,
        Action::Prism(_) => icon::TRIANGLE,
        Action::Frost(_) => icon::CLOUD,
        Action::Zoom(ZoomRole::Narrow) => icon::ARROWS_IN,
        Action::Zoom(ZoomRole::Middle) => icon::ARROWS_HORIZONTAL,
        Action::Zoom(ZoomRole::Wide) => icon::ARROWS_OUT,
        Action::Program { .. } => icon::PLAY,
        Action::Palette(_) => icon::BOOKMARK_SIMPLE,
        Action::Named { .. } if tile.family == Family::Gobo => icon::CIRCLE_DASHED,
        Action::Named { .. } | Action::Mix(_) | Action::Intensity(_) => icon::SWATCHES,
    }
}
