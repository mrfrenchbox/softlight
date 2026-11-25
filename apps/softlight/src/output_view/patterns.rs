//! Test patterns shown instead of an output's content: a grid to line up
//! projectors (keystone, focus, overlap), full white, colour bars, and an
//! LED wall's cabinets, each numbered, to check the cabling.
//!
//! Drawn by `output_view` into the output's picture, through its `Sink`
//! (so the keystone bends them too), once per frame and view, on the
//! window's thread. The cabinet pattern draws one label per cabinet (4096
//! at most).

use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};

use crate::output_warp::Sink;
use crate::outputs::{Output, Pattern};

/// Cells across the grid test pattern.
const GRID_CELLS: usize = 16;
/// Eight colour bars, from white to black.
const BARS: [Color32; 8] = [
    Color32::WHITE,
    Color32::YELLOW,
    Color32::from_rgb(0, 255, 255),
    Color32::GREEN,
    Color32::from_rgb(255, 0, 255),
    Color32::RED,
    Color32::BLUE,
    Color32::BLACK,
];
/// Cabinet colours: two side by side, or one above the other, never match
/// (column + 2 × row, among six).
const CABINET_COLORS: [Color32; 6] = [
    Color32::from_rgb(0x8C, 0x1C, 0x1C),
    Color32::from_rgb(0x1C, 0x6E, 0x2A),
    Color32::from_rgb(0x1C, 0x3C, 0x8C),
    Color32::from_rgb(0x7A, 0x5A, 0x10),
    Color32::from_rgb(0x5E, 0x1C, 0x7A),
    Color32::from_rgb(0x10, 0x6A, 0x6E),
];
/// Smallest text of the pattern, in points: smaller could not be read, and a
/// big wall would write thousands of them each frame.
const SMALLEST: f32 = 7.0;
/// Largest cabinet number, in points.
const LARGEST: f32 = 64.0;
/// A cabinet's number, in its smaller side; its place (column, row), in its
/// number.
const NUMBER_IN_CABINET: f32 = 1.0 / 3.0;
const PLACE_IN_NUMBER: f32 = 0.35;

/// Draws `output`'s test pattern into `r`, its picture.
pub(super) fn draw(sink: &Sink, output: &Output, r: Rect) {
    match output.settings.pattern {
        Pattern::White => sink.rect_filled(r, Color32::WHITE),
        Pattern::Bars => draw_bars(sink, r),
        Pattern::Grid => draw_grid(sink, output, r),
        Pattern::Cabinets => draw_cabinets(sink, output, r),
        Pattern::Off => {}
    }
}

fn draw_bars(sink: &Sink, r: Rect) {
    #[allow(clippy::cast_precision_loss)] // 8 bars
    let w = r.width() / BARS.len() as f32;
    for (i, color) in BARS.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)] // 8 bars
        let left = r.left() + w * i as f32;
        sink.rect_filled(Rect::from_min_size(Pos2::new(left, r.top()), Vec2::new(w + 1.0, r.height())), *color);
    }
}

/// Grid, circle, diagonals and centre cross: shows keystone, focus and
/// overlap at a glance. Its coloured corners match the keystone handles.
fn draw_grid(sink: &Sink, output: &Output, r: Rect) {
    let thin = Stroke::new(1.0, Color32::from_gray(200));
    let thick = Stroke::new(3.0, Color32::WHITE);
    for i in 0..=GRID_CELLS {
        #[allow(clippy::cast_precision_loss)] // 16 cells
        let f = i as f32 / GRID_CELLS as f32;
        let x = r.left() + r.width() * f;
        let y = r.top() + r.height() * f;
        sink.line(&[Pos2::new(x, r.top()), Pos2::new(x, r.bottom())], thin);
        sink.line(&[Pos2::new(r.left(), y), Pos2::new(r.right(), y)], thin);
    }
    sink.line(&[r.left_top(), r.right_bottom()], thin);
    sink.line(&[r.right_top(), r.left_bottom()], thin);
    sink.line(&[r.center_top(), r.center_bottom()], thick);
    sink.line(&[r.left_center(), r.right_center()], thick);
    sink.circle_stroke(r.center(), r.height().min(r.width()) * 0.45, thick);
    sink.rect_stroke_inside(r.shrink(1.5), thick);
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    #[allow(clippy::cast_precision_loss)] // 16 cells
    let side = r.height() / GRID_CELLS as f32;
    for (corner, color) in corners.into_iter().zip(super::CORNER_COLORS) {
        let cell = Rect::from_center_size(corner, Vec2::splat(side * 2.0)).intersect(r);
        sink.rect_filled(cell, color);
    }
    let (w, h) = output.resolution;
    let size = (r.height() / 18.0).max(10.0);
    let label = format!("{}\n{w} × {h}", output.name);
    sink.text(r.center() + Vec2::new(0.0, r.height() * 0.2), Align2::CENTER_CENTER, label, FontId::proportional(size), Color32::WHITE);
}

/// Every cabinet of the wall in its own colour, outlined, with its number
/// (row by row from the top left) and, when there is room, its column and
/// row. The cabinets are the picture's pixels as the processor sees them.
fn draw_cabinets(sink: &Sink, output: &Output, r: Rect) {
    let wall = output.wall();
    let scale = super::pixel_scale(output, r);
    let outline = Stroke::new(1.0, Color32::WHITE);
    for cabinet in wall.cabinets() {
        let cell = Rect::from_min_size(r.min + cabinet.pixels.min.to_vec2() * scale, cabinet.pixels.size() * scale);
        let shade = usize::try_from(cabinet.column + 2 * cabinet.row).unwrap_or(0) % CABINET_COLORS.len();
        sink.rect_filled(cell, CABINET_COLORS[shade]);
        sink.rect_stroke_inside(cell, outline);
        let (number, place) = label_sizes(cell.size());
        if let Some(size) = number {
            sink.text(cell.center(), Align2::CENTER_CENTER, cabinet.number, FontId::proportional(size), Color32::WHITE);
            if let Some(small) = place {
                let text = format!("C{} · R{}", cabinet.column, cabinet.row);
                sink.text(cell.center() + Vec2::new(0.0, size * 0.9), Align2::CENTER_TOP, text, FontId::proportional(small), Color32::from_gray(220));
            }
        }
    }
}
/// The text sizes of a cabinet drawn at `size` points: its number, and its
/// column and row under it; `None` for one too small to be read.
fn label_sizes(size: Vec2) -> (Option<f32>, Option<f32>) {
    let readable = |text: f32| (text >= SMALLEST).then_some(text);
    let number = readable((size.min_elem() * NUMBER_IN_CABINET).min(LARGEST));
    (number, number.and_then(|n| readable(n * PLACE_IN_NUMBER)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_label_is_smaller_than_can_be_read() {
        let sizes = |side: f32| label_sizes(Vec2::new(side * 2.0, side));
        assert_eq!(sizes(20.9), (None, None), "a number under 7 points is not written");
        assert_eq!(sizes(21.0), (Some(7.0), None), "its place would be smaller still");
        let (number, place) = sizes(60.0);
        assert!(number == Some(20.0) && place.is_some_and(|p| (p - 7.0).abs() < 1e-4));
        assert_eq!(sizes(1000.0).0, Some(LARGEST));
    }
    #[test]
    fn neighbouring_cabinets_never_share_a_colour() {
        let shade = |column: u32, row: u32| (column + 2 * row) as usize % CABINET_COLORS.len();
        for row in 1..8 {
            for column in 1..8 {
                assert_ne!(shade(column, row), shade(column + 1, row));
                assert_ne!(shade(column, row), shade(column, row + 1));
            }
        }
    }
}
