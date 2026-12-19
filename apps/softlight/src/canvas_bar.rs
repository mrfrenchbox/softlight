//! A fixed fixture (LED bar, tube, PAR) drawn on the plan as it lies
//! (`model::Bar`): turned, stretched, its pixels from pixel 1's end, each
//! in the colour it sends (`pixel_map::cell_point`, the very points of its
//! DMX). Zoomed far out, it becomes one stroke. Selected, a small « 1 »
//! beside it shows where its pixel 1 is.
//!
//! Called by `canvas_draw::draw_element` every frame while the Canvas view
//! is shown, on the window's thread, for each bar in view.

use egui::{Align2, Color32, Mesh, Painter, Pos2, Shape, Stroke, Vec2};

use crate::canvas_draw::{OnScreen, Scene};
use crate::model::Element;
use crate::pixel_map::{self, PixelMap};
use crate::theme;

/// Pixels drawn for a LED bar « hors patch » (the demo's): a patched bar
/// is drawn with its type's pixels.
const UNPATCHED_BAR_PIXELS: u16 = 10;
/// Half the dark gap between two pixels of a bar, in screen points.
const BAR_GAP: f32 = 0.5;
/// Below this width of one bar pixel, in screen points, the pixels are
/// drawn touching each other, without the gap between them.
const MIN_GAP_POINTS: f32 = 3.0;
/// Below this width of one bar pixel, in screen points, a bar is drawn as
/// one stroke of a single colour.
const MIN_PIXEL_POINTS: f32 = 1.0;
/// The dark edge around a bar, in screen points.
const EDGE: f32 = 1.5;
/// How far beyond pixel 1's end its « 1 » is written, in screen points.
const FIRST_PIXEL_MARK: f32 = 8.0;
/// The dark body behind the pixels.
const BACK: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0D);

/// The pixels of the fixture `index` drawn as a bar: its type's, 0 for a
/// patched bar of one colour (an RGB par, a bar in « une couleur », cells
/// that only dim the one colour of the whole), the demo's ten « hors patch ».
#[must_use]
pub fn bar_pixels(show: &crate::model::Show, index: usize) -> u16 {
    show.real_types.of(index).map_or(UNPATCHED_BAR_PIXELS, |real| real.light.distinct())
}

/// How a bar `length` points long with `pixels` pixels is drawn: in how
/// many cells, and whether a thin gap separates them. One stroke for a bar
/// of one colour, and, zoomed far out, when a pixel would be thinner than
/// `MIN_PIXEL_POINTS`.
#[must_use]
pub fn bar_cells(length: f32, pixels: u16) -> (u16, bool) {
    let cell = length / f32::from(pixels.max(1));
    if pixels <= 1 || cell < MIN_PIXEL_POINTS { (1, false) } else { (pixels, cell >= MIN_GAP_POINTS) }
}

/// The corners of the part of `body` from `from` to `to` along its length
/// (points from its left end before turning), across its whole thickness,
/// clockwise like the body's own corners.
#[must_use]
fn slice(body: OnScreen, from: f32, to: f32) -> [Pos2; 4] {
    let across = body.across() * body.half.y;
    let start = body.center - body.axis * body.half.x;
    let (a, b) = (start + body.axis * from, start + body.axis * to);
    [a - across, b - across, b + across, a + across]
}

/// Adds a filled four-cornered shape to a mesh.
fn add_quad(mesh: &mut Mesh, corners: [Pos2; 4], color: Color32) {
    #[allow(clippy::cast_possible_truncation)] // a bar's few hundred vertices
    let first = mesh.vertices.len() as u32;
    for corner in corners {
        mesh.colored_vertex(corner, color);
    }
    mesh.add_triangle(first, first + 1, first + 2);
    mesh.add_triangle(first, first + 2, first + 3);
}

/// A LED bar in its pixels (`bar_pixels`), each in its own colour, along
/// the bar from pixel 1's end; with pixel mapping on, each takes the
/// picture under it, where its DMX looks too (`pixel_map::cell_point`).
/// Zoomed far out, one stroke of the colour at its centre (`bar_cells`).
/// `body`: its `element_box`.
pub fn draw_bar(painter: &Painter, scene: &Scene<'_>, map: &PixelMap<'_>, (index, element): (usize, &Element), body: OnScreen, level: f32) {
    let edge = OnScreen { half: body.half + Vec2::splat(EDGE), ..body };
    painter.add(Shape::convex_polygon(edge.corners().to_vec(), BACK, Stroke::NONE));
    let pixels = bar_pixels(scene.show, index);
    let length = body.half.x * 2.0;
    let (cells, gap) = bar_cells(length, pixels);
    let line = element.pixel_line();
    let step = length / f32::from(cells);
    // Without pixel mapping, one colour for all of them.
    let one_color = (!pixel_map::mapped(scene.show, index)).then(|| scene.show.fixture_color(index));
    // Touching pixels go in one mesh: drawn as shapes side by side, each
    // would blend its own edges, leaving dark stripes between them.
    let mut touching = Mesh::default();
    for cell in 1..=cells {
        // From pixel 1's end: the right end for a reversed bar.
        let rank = if element.bar.reversed { cells - cell } else { cell - 1 };
        let (mut from, mut to) = (step * f32::from(rank), step * f32::from(rank + 1));
        if gap {
            (from, to) = (from + BAR_GAP, to - BAR_GAP);
        }
        // In a single stroke, the whole bar's colour: cell 0.
        let point = || pixel_map::cell_point(line, cells, if cells == 1 { 0 } else { cell });
        let color = theme::dim(one_color.unwrap_or_else(|| map.fixture_color(index, point())), level);
        if gap {
            painter.add(Shape::convex_polygon(slice(body, from, to).to_vec(), color, Stroke::NONE));
        } else {
            add_quad(&mut touching, slice(body, from, to), color);
        }
    }
    if !gap {
        painter.add(Shape::mesh(touching));
    }
}

/// The small « 1 » beyond pixel 1's end of a selected bar of several
/// pixels.
pub fn draw_first_pixel(painter: &Painter, scene: &Scene<'_>, (index, element): (usize, &Element), body: OnScreen) {
    if bar_pixels(scene.show, index) <= 1 {
        return;
    }
    let toward_last = if element.bar.reversed { -body.axis } else { body.axis };
    let at = body.center - toward_last * (body.half.x + FIRST_PIXEL_MARK);
    painter.text(at, Align2::CENTER_CENTER, "1", theme::small_font(), theme::ACCENT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_is_drawn_in_its_pixels_and_far_out_in_one_stroke() {
        // 1.1 m: its pixels are drawn with a gap while they are wide
        // enough, touching each other once thin, as one stroke once a
        // pixel would be under a point.
        let at = |zoom: f32, pixels: u16| bar_cells(1.1 * zoom, pixels);
        assert_eq!(at(42.0, 10), (10, true), "today's view");
        assert_eq!(at(28.0, 10), (10, true));
        assert_eq!(at(12.7, 10), (10, false));
        assert_eq!(at(0.5, 10), (1, false), "a thin line");
        assert_eq!(at(42.0, 32), (32, false), "a 32-pixel bar shows its gradient at the usual view");
        assert_eq!(at(100.0, 32), (32, true));
        assert_eq!(at(25.0, 32), (1, false), "far out, a thin line");
        assert_eq!(at(42.0, 0), (1, false), "one colour: one stroke");
        assert_eq!(at(42.0, 1), (1, false));
    }

    #[test]
    fn a_slice_runs_along_a_turned_bar() {
        // 100 × 10 points, upright: its left end (before turning) at the top.
        let body = OnScreen { center: Pos2::new(50.0, 50.0), half: Vec2::new(50.0, 5.0), axis: Vec2::new(0.0, 1.0) };
        let [a, b, c, d] = slice(body, 0.0, 25.0);
        let close = |p: Pos2, q: Pos2| p.distance(q) < 1e-4;
        assert!(close(a, Pos2::new(55.0, 0.0)) && close(b, Pos2::new(55.0, 25.0)), "{a:?} {b:?}");
        assert!(close(c, Pos2::new(45.0, 25.0)) && close(d, Pos2::new(45.0, 0.0)), "{c:?} {d:?}");
        // The whole length gives the body's own corners.
        assert!(slice(body, 0.0, 100.0).iter().zip(body.corners()).all(|(p, q)| close(*p, q)));
    }
}
