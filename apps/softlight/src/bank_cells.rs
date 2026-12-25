//! One cell of the banks: how a scene or a cue looks (name, colour, lit
//! while it plays), where it can be dropped, and its settings in the
//! inspector (colour, bank).
//!
//! Drawn by `scenes_ui.rs` every frame the banks are shown, on the
//! window's thread.

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{Cell, Clip, Mode, Show};
use crate::theme;

/// The colours a cell can take, dark enough for white text.
const COLORS: [(&str, Color32); 10] = [
    ("Vert", Color32::from_rgb(0x1F, 0x7A, 0x55)),
    ("Rouge", Color32::from_rgb(0xB3, 0x35, 0x3A)),
    ("Ocre", Color32::from_rgb(0x7A, 0x6A, 0x12)),
    ("Bleu", Color32::from_rgb(0x37, 0x5F, 0xA8)),
    ("Violet", Color32::from_rgb(0x7A, 0x43, 0xA8)),
    ("Orange", Color32::from_rgb(0xA8, 0x55, 0x18)),
    ("Turquoise", Color32::from_rgb(0x15, 0x72, 0x80)),
    ("Rose", Color32::from_rgb(0xA8, 0x37, 0x7C)),
    ("Marron", Color32::from_rgb(0x6B, 0x4C, 0x36)),
    ("Gris", Color32::from_rgb(0x4D, 0x52, 0x5C)),
];
/// Outline of a cell that plays.
const PLAYING: Stroke = Stroke { width: 3.0, color: Color32::WHITE };
const PADDING: f32 = 7.0;
/// Room of the orange band that tells a scene from a cue.
const SCENE_BAND: f32 = 4.0;
/// Room kept at the right for the small signs (held, animated…).
const SIGNS_WIDTH: f32 = 18.0;

/// A cell's colour: its own, or its column's for a cue, grey for a scene.
fn color(cell: Cell, clip: Clip) -> Color32 {
    tint(cell, clip).unwrap_or(theme::BG_CARD)
}

/// The same, `None` for the plain grey (the phones' page has its own).
pub fn tint(cell: Cell, clip: Clip) -> Option<Color32> {
    let own = cell.color.and_then(|c| COLORS.get(usize::from(c)));
    match (own, clip) {
        (Some((_, color)), _) => Some(*color),
        (None, Clip::Cue(_)) => Some(COLORS[cell.column % COLORS.len()].1),
        (None, Clip::Scene(_)) => None,
    }
}

/// What a cell shows.
pub struct Look<'a> {
    pub name: &'a str,
    /// Small signs at the right (`icon`s), one above the other.
    pub signs: Vec<&'static str>,
    pub playing: bool,
    /// Open in the inspector or the timeline.
    pub open: bool,
    /// A scene changed since it was saved.
    pub modified: bool,
}

/// A scene or a cue in its cell. It can be dragged to another cell, but
/// not in Live: a click that slips must launch, not tidy.
pub fn filled(ui: &Ui, rect: Rect, show: &Show, clip: Clip, look: &Look<'_>) -> Response {
    let sense = if show.mode == Mode::Live { Sense::click() } else { Sense::click_and_drag() };
    let response = ui.interact(rect, ui.id().with(("cell", clip_id(clip))), sense);
    if response.dragged_by(egui::PointerButton::Primary) {
        response.dnd_set_drag_payload(clip);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    let fill = color(show.cell(clip).unwrap_or_default(), clip);
    let fill = if response.hovered() { fill.lerp_to_gamma(Color32::WHITE, 0.12) } else { fill };
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let radius = CornerRadius::same(theme::RADIUS);
    painter.rect_filled(rect, radius, fill);
    if look.playing {
        painter.rect_stroke(rect, radius, PLAYING, StrokeKind::Inside);
    } else if look.open {
        painter.rect_stroke(rect, radius, Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
    }
    let is_scene = matches!(clip, Clip::Scene(_));
    if is_scene {
        let band = Rect::from_min_max(rect.left_top() + Vec2::new(4.0, 6.0), rect.left_bottom() + Vec2::new(7.0, -6.0));
        painter.rect_filled(band, CornerRadius::same(1), theme::ACCENT);
    }
    let left = if is_scene { PADDING + SCENE_BAND } else { PADDING };
    let name = match (look.playing, is_scene) {
        (true, _) => format!("{} {}", icon::PLAY, look.name),
        (false, true) => format!("{} {}", icon::FILM_SLATE, look.name),
        (false, false) => look.name.to_owned(),
    };
    let galley = painter.layout_job(name_job(name, rect.width() - left - PADDING - if look.signs.is_empty() { 0.0 } else { SIGNS_WIDTH }));
    painter.galley(egui::pos2(rect.left() + left, rect.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
    for (k, sign) in look.signs.iter().enumerate() {
        painter.text(rect.right_top() + Vec2::new(-5.0, 4.0 + 15.0 * k as f32), Align2::RIGHT_TOP, sign, theme::small_font(), Color32::from_white_alpha(200));
    }
    if look.modified {
        painter.circle_filled(rect.right_bottom() - Vec2::splat(9.0), 3.5, theme::WARN);
    }
    response
}

/// A name on two lines at most, cut with « … ».
fn name_job(name: String, width: f32) -> LayoutJob {
    let mut job = LayoutJob::single_section(name, TextFormat { font_id: theme::body_font(), color: Color32::WHITE, ..TextFormat::default() });
    job.wrap = TextWrapping { max_width: width.max(8.0), max_rows: 2, ..TextWrapping::default() };
    job
}

/// An empty cell: an outline, a little brighter under the pointer.
pub fn empty(ui: &Ui, rect: Rect, id: (usize, usize)) -> Response {
    let response = ui.interact(rect, ui.id().with(("empty cell", id)), Sense::click());
    let fill = if response.hovered() { theme::BG_HOVER } else { Color32::TRANSPARENT };
    ui.painter().rect(rect, CornerRadius::same(theme::RADIUS), fill, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
    response
}

/// The scene or the cue dropped on `response` this frame; the cell is
/// outlined while one is held over it.
pub fn dropped(ui: &Ui, response: &Response) -> Option<Clip> {
    if response.dnd_hover_payload::<Clip>().is_some() {
        ui.painter().rect_stroke(response.rect, CornerRadius::same(theme::RADIUS), Stroke::new(2.0, theme::ACCENT), StrokeKind::Inside);
    }
    response.dnd_release_payload::<Clip>().map(|clip| *clip)
}

fn clip_id(clip: Clip) -> (bool, usize) {
    match clip {
        Clip::Scene(i) => (true, i),
        Clip::Cue(i) => (false, i),
    }
}

/// In the inspector of a scene or a cue: its colour, and its bank when
/// there are several.
pub fn settings(ui: &mut Ui, show: &mut Show, clip: Clip) {
    let Some(cell) = show.cell(clip) else { return };
    let mut wanted = cell.color;
    ui.horizontal_wrapped(|ui| {
        ui.label("Couleur :");
        let plain = if matches!(clip, Clip::Cue(_)) { "Celle de sa colonne" } else { "Sans couleur" };
        if swatch(ui, color(Cell { color: None, ..cell }, clip), "A", cell.color.is_none()).on_hover_text(plain).clicked() {
            wanted = None;
        }
        for (index, (name, value)) in (0_u8..).zip(COLORS) {
            if swatch(ui, value, "", cell.color == Some(index)).on_hover_text(name).clicked() {
                wanted = Some(index);
            }
        }
    });
    if wanted != cell.color
        && let Some(cell) = show.cell_mut(clip)
    {
        cell.color = wanted;
    }
    if show.banks.len() < 2 {
        return;
    }
    let mut bank = cell.bank;
    ui.horizontal(|ui| {
        ui.label("Banque :");
        egui::ComboBox::from_id_salt("bank of the cell").selected_text(show.banks.get(bank).map_or("?", String::as_str)).show_ui(ui, |ui| {
            for (index, name) in show.banks.iter().enumerate() {
                ui.selectable_value(&mut bank, index, name);
            }
        });
    });
    show.move_to_bank(clip, bank);
}

fn swatch(ui: &mut Ui, color: Color32, letter: &str, chosen: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
    let radius = CornerRadius::same(4);
    ui.painter().rect_filled(rect, radius, color);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, letter, theme::small_font(), Color32::WHITE);
    if chosen || response.hovered() {
        ui.painter().rect_stroke(rect, radius, Stroke::new(2.0, if chosen { Color32::WHITE } else { theme::TEXT_MUTED }), StrokeKind::Inside);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_with_no_colour_or_an_unknown_one_takes_its_column_s() {
        let cell = Cell { column: 12, color: Some(200), ..Cell::default() };
        assert_eq!(color(cell, Clip::Cue(0)), COLORS[2].1);
        assert_eq!(color(cell, Clip::Scene(0)), theme::BG_CARD);
        assert_eq!(color(Cell { color: Some(1), ..cell }, Clip::Cue(0)), COLORS[1].1);
    }
}
