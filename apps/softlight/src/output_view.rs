//! What one output sends, drawn into a rectangle: its zone of the canvas
//! with every surface in it (or a test pattern), then the output's
//! calibration — rotation and flips, soft edges on four sides where
//! projectors overlap, level, black level — and last the keystone, which
//! bends all of it in perspective (`output_warp`). An LED wall sent pixel
//! for pixel sits at its place in its processor's picture, unscaled. The
//! same drawing is used for the inspector preview and for the real
//! full-screen output, so what you see is what is projected. Why plain
//! egui blending is exact for the soft edges and the black level:
//! `outputs::calibration`.
//!
//! Called once per frame for each view of an output, on the window's
//! thread: the output inspector's preview (`inspector_output`) and each
//! output window (`output_window::show_windows`). Each call builds the
//! mesh of every visible surface again (`surface_draw::surface_mesh`),
//! and cuts it finer when a keystone bends the picture.

#[cfg(test)]
mod gpu_tests;
mod patterns;

use egui::epaint::Vertex;
use egui::{Align2, Color32, CornerRadius, FontId, Mesh, Painter, Pos2, Rect, Stroke, Vec2};

use crate::canvas_draw::{Scene, Transform};
use crate::layers::surface_visible;
use crate::output_warp::{Keystoned, Sink};
use crate::outputs::{Output, OutputKind, OutputSettings, Pattern, Side, ramp_stops};
use crate::surface_draw::surface_mesh;

/// Colour of editing aids on the projection: visible on any content.
const AID: Color32 = Color32::from_rgb(0x4C, 0xFF, 0xB4);
/// Tallest piece of a soft edge along its side once bent, in points.
const RAMP_ROW: f32 = 64.0;
/// Most pieces along a bent soft edge.
const MAX_RAMP_ROWS: f32 = 32.0;
/// Smallest and largest radius of a keystone handle, in points: small in
/// the inspector's preview, large enough to find on a wall.
pub const HANDLE_RADIUS: f32 = 9.0;
const HANDLE_RADIUS_MAX: f32 = 30.0;
/// Handle radii in the height of the view.
const HANDLES_IN_HEIGHT: f32 = 50.0;
/// Colours of the keystone handles, the same as the grid pattern's
/// corners: top-left red, top-right green, bottom-right blue, bottom-left
/// yellow, so a corner on the wall is found in the inspector.
pub const CORNER_COLORS: [Color32; 4] = [Color32::RED, Color32::GREEN, Color32::BLUE, Color32::YELLOW];

/// Draws output `output` into `target`, on black painted first: for the
/// preview box, or any place that is not black already.
pub fn draw(painter: &Painter, scene: &Scene<'_>, output: &Output, target: Rect) {
    painter.with_clip_rect(target).rect_filled(target, CornerRadius::ZERO, Color32::BLACK);
    draw_on_black(painter, scene, output, target);
}

/// Draws output `output` into `target`, which is black already: an
/// output's own window, which the graphics card clears to black before
/// each frame (`output_window::show_windows`). One whole layer of pixels
/// less per output window and per frame than `draw`.
pub fn draw_on_black(painter: &Painter, scene: &Scene<'_>, output: &Output, target: Rect) {
    let view = OutputMapping::new(output, target);
    // Only the output's picture is drawn: nothing from outside its zone
    // shows in the black bars when the screen has another shape.
    let mut sink = Sink::new(painter, target, view.picture, view.keystone(output));
    let s = output.settings;
    let aids = scene.show.aids.on_outputs && scene.show.layout_editable();
    if s.pattern == Pattern::Off {
        for index in (0..scene.show.surfaces.len()).filter(|i| surface_visible(scene.show, *i)) {
            sink.mesh(output_mesh(scene, &view, index));
        }
        // Never on the real projection during a show (Live mode).
        if aids {
            draw_aids(&sink, scene, &view);
        }
    } else {
        patterns::draw(&sink, output, view.picture);
    }
    draw_soft_edges(&mut sink, &s, view.picture);
    if s.brightness < 1.0 {
        sink.rect_filled(view.picture, Color32::from_black_alpha(alpha(1.0 - s.brightness)));
    }
    draw_black_level(&sink, &s, view.picture);
    if aids && output.kind == OutputKind::Projector {
        draw_keystone_handles(&painter.with_clip_rect(target), output, target, None);
    }
}

/// Where the corners of `output`'s picture land in `target` with its
/// keystone (top-left, top-right, bottom-right, bottom-left).
#[must_use]
pub fn keystone_corners(output: &Output, target: Rect) -> [Pos2; 4] {
    let view = OutputMapping::new(output, target);
    output.settings.keystone.quad(view.picture, pixel_scale(output, view.picture))
}

/// Points per output pixel in `picture`, across and down.
#[must_use]
pub fn pixel_scale(output: &Output, picture: Rect) -> Vec2 {
    picture.size() / output.pixels()
}

/// Radius of the keystone handles in the view `target`: it grows with it.
fn handle_radius(target: Rect) -> f32 {
    (target.height() / HANDLES_IN_HEIGHT).clamp(HANDLE_RADIUS, HANDLE_RADIUS_MAX)
}

/// The keystone handles of `output` in the view `target`: the bent
/// picture's outline, a coloured dot on each corner (`active`: the one
/// being dragged, drawn larger) and how far it moved, in pixels.
pub fn draw_keystone_handles(painter: &Painter, output: &Output, target: Rect, active: Option<usize>) {
    let corners = keystone_corners(output, target);
    let size = handle_radius(target);
    painter.add(egui::Shape::closed_line(corners.to_vec(), Stroke::new(1.0, AID)));
    let middle = corners.iter().fold(Vec2::ZERO, |sum, c| sum + c.to_vec2()) / 4.0;
    for (i, (corner, moved)) in corners.iter().zip(output.settings.keystone.corners).enumerate() {
        let radius = if active == Some(i) { size * 1.4 } else { size };
        painter.circle(*corner, radius, CORNER_COLORS[i], Stroke::new(2.0, Color32::WHITE));
        let inward = (middle.to_pos2() - *corner).normalized() * (size * 3.5);
        let label = format!("{:+.0} ; {:+.0} px", moved.x, moved.y);
        for (shift, color) in [(Vec2::splat(1.0), Color32::BLACK), (Vec2::ZERO, Color32::WHITE)] {
            painter.text(*corner + inward + shift, Align2::CENTER_CENTER, &label, FontId::proportional(size * 1.3), color);
        }
    }
}
/// One surface as the output sends it. A surface with nothing to play is
/// pure black, so the projector sends no light there.
fn output_mesh(scene: &Scene<'_>, view: &OutputMapping, index: usize) -> Mesh {
    let mut mesh = surface_mesh(&Scene { t: view.t, ..*scene }, index, Color32::BLACK);
    view.orient_mesh(&mut mesh);
    mesh
}

/// From stage metres to the output's pixels: the zone fitted into the
/// target (or into an LED wall's place in its processor's picture), then
/// turned and flipped as the projector is hung.
struct OutputMapping {
    /// Stage metres to target points before turning: the zone fitted whole
    /// and centred.
    t: Transform,
    /// Where the picture is centred: turns and flips pivot around it.
    center: Pos2,
    /// The output's calibration; its turns and flips are used here.
    settings: OutputSettings,
    /// Where the output's picture lands in the target, after turning.
    picture: Rect,
}

impl OutputMapping {
    fn new(output: &Output, target: Rect) -> Self {
        let turned = output.settings.quarter_turns % 2 == 1;
        let place = output.placed_picture(target).unwrap_or(target);
        let size = if turned { Vec2::new(place.height(), place.width()) } else { place.size() };
        let zone = output.region;
        let zoom = (size.x / zone.width()).min(size.y / zone.height());
        let drawn = zone.size() * zoom;
        let center = place.center();
        let origin = center - drawn / 2.0 - zone.min.to_vec2() * zoom;
        let mut mapping = Self { t: Transform { origin, zoom }, center, settings: output.settings, picture: target };
        let unturned = Rect::from_center_size(center, drawn);
        mapping.picture = Rect::from_two_pos(mapping.orient(unturned.min), mapping.orient(unturned.max));
        mapping
    }

    /// The keystone of this view, when the corners moved and still make a
    /// true perspective.
    fn keystone(&self, output: &Output) -> Option<Keystoned> {
        let keystone = output.settings.keystone;
        if keystone.is_flat() || !keystone.fits(output.pixels()) {

            return None;
        }
        Keystoned::new(self.picture, keystone.quad(self.picture, pixel_scale(output, self.picture)))
    }

    /// Screen position of a point drawn with `t`, after rotation and flips.
    fn orient(&self, p: Pos2) -> Pos2 {
        let mut d = p - self.center;
        for _ in 0..self.settings.quarter_turns % 4 {
            d = Vec2::new(-d.y, d.x);
        }
        if self.settings.flip_h {
            d.x = -d.x;
        }
        if self.settings.flip_v {
            d.y = -d.y;
        }
        self.center + d
    }

    fn orient_mesh(&self, mesh: &mut Mesh) {
        for vertex in &mut mesh.vertices {
            vertex.pos = self.orient(vertex.pos);
        }
    }

    /// From stage metres to the output's pixels.
    fn stage_to_output(&self, p: Pos2) -> Pos2 {
        self.orient(self.t.to_screen(p))
    }
}

/// The pointer, the selected surface and the outline being drawn, so the
/// operator sees on the real projection what is being cut out.
fn draw_aids(sink: &Sink, scene: &Scene<'_>, view: &OutputMapping) {
    let show = scene.show;
    if let crate::model::Focus::Surface(index) = show.focus
        && let Some(surface) = show.surfaces.get(index)
    {
        let outline: Vec<Pos2> = surface.stage_outline().iter().map(|p| view.stage_to_output(*p)).collect();
        sink.closed_line(&outline, Stroke::new(2.0, AID));
        for handle in surface.shape.handles() {
            sink.circle_stroke(view.stage_to_output(handle), 6.0, Stroke::new(2.0, AID));
        }
        for point in surface.warp_points() {
            sink.circle_stroke(view.stage_to_output(point), 4.0, Stroke::new(1.5, crate::surface_draw::WARP));
        }
        for cutout in surface.cutout_outlines() {
            let outline: Vec<Pos2> = cutout.iter().map(|p| view.stage_to_output(*p)).collect();
            sink.closed_line(&outline, Stroke::new(2.0, crate::surface_draw::CUTOUT));
        }
    }
    let draft: Vec<Pos2> = show.aids.draft.iter().map(|p| view.stage_to_output(*p)).collect();
    if !draft.is_empty() {
        let mut line = draft.clone();
        if let Some(pointer) = show.aids.pointer {
            line.push(view.stage_to_output(pointer));
        }
        sink.line(&line, Stroke::new(2.0, AID));
        for p in &draft {
            sink.circle_filled(*p, 4.0, AID);
        }
    }
    if let Some(pointer) = show.aids.pointer {
        draw_crosshair(sink, view.stage_to_output(pointer));
    }
}

fn draw_crosshair(sink: &Sink, at: Pos2) {
    const ARM: f32 = 22.0;
    for stroke in [Stroke::new(4.0, Color32::BLACK), Stroke::new(2.0, Color32::WHITE)] {
        sink.line(&[at - Vec2::X * ARM, at + Vec2::X * ARM], stroke);
        sink.line(&[at - Vec2::Y * ARM, at + Vec2::Y * ARM], stroke);
        sink.circle_stroke(at, ARM * 0.45, stroke);
    }
}

/// Black ramps on the sides that overlap another projector, shaped by
/// each side's curve and the projector's gamma so the sum of two
/// projectors looks even (`outputs::calibration`).
fn draw_soft_edges(sink: &mut Sink, s: &OutputSettings, r: Rect) {
    let gamma = s.drawn_gamma();
    for side in Side::ALL {
        let edge = s.edges.get(side);
        let part = edge.drawn_width();
        if part <= 0.0 {
            continue;
        }
        let (depth, length) = if side.is_vertical() { (r.width() * part, r.height()) } else { (r.height() * part, r.width()) };
        let stops = ramp_stops(depth, edge, gamma);
        // Bent, a ramp is cut along its side too, so it can follow the
        // perspective; straight, one piece is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1..=32
        let rows = if sink.is_bent() { (length / RAMP_ROW).ceil().clamp(1.0, MAX_RAMP_ROWS) as usize } else { 1 };
        sink.mesh(ramp_mesh(r, side, depth, &stops, rows));
    }
}

/// The mesh of one side's ramp: black, its alpha `1 − multiplier` at each
/// stop (`ramp_stops`), from the picture's edge inwards.
fn ramp_mesh(r: Rect, side: Side, depth: f32, stops: &[(f32, f32)], rows: usize) -> Mesh {
    let at = |t: f32, f: f32| match side {
        Side::Left => Pos2::new(r.left() + depth * t, r.top() + r.height() * f),
        Side::Right => Pos2::new(r.right() - depth * t, r.top() + r.height() * f),
        Side::Top => Pos2::new(r.left() + r.width() * f, r.top() + depth * t),
        Side::Bottom => Pos2::new(r.left() + r.width() * f, r.bottom() - depth * t),
    };
    let mut mesh = Mesh::default();
    for &(t, multiplier) in stops {
        let color = Color32::from_black_alpha(alpha(1.0 - multiplier));
        for row in 0..=rows {
            #[allow(clippy::cast_precision_loss)] // at most 32 rows
            let f = row as f32 / rows as f32;
            mesh.vertices.push(Vertex { pos: at(t, f), uv: egui::epaint::WHITE_UV, color });
        }
    }
    let stride = u32::try_from(rows + 1).unwrap_or(u32::MAX);
    let (columns, rows) = (u32::try_from(stops.len().saturating_sub(1)).unwrap_or(0), u32::try_from(rows).unwrap_or(0));
    for column in 0..columns {
        for row in 0..rows {
            let a = column * stride + row;
            mesh.add_triangle(a, a + stride, a + 1);
            mesh.add_triangle(a + 1, a + stride, a + stride + 1);
        }
    }
    mesh
}

/// White at the black level's alpha outside the soft edges: black rises
/// to that level, white stays white (`outputs::calibration`).
fn draw_black_level(sink: &Sink, s: &OutputSettings, picture: Rect) {
    let level = s.drawn_black_level();
    if level <= 0.0 {
        return;
    }
    if let Some(inner) = s.edges.inner(picture) {
        sink.rect_filled(inner, Color32::from_white_alpha(alpha(level)));
    }
}

/// 0..1 to a byte, for alpha.
fn alpha(v: f32) -> u8 {
    crate::render::byte(v.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::Layers;
    use crate::model::Show;
    use crate::outputs::{LedWall, OutputKind};
    use crate::surfaces::{Shape, Surface};
    use std::path::Path;

    fn output() -> Output {
        Output::new("A", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (1600, 900))
    }

    #[test]
    fn the_zone_fills_a_target_of_the_same_shape() {
        let target = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
        let view = OutputMapping::new(&output(), target);
        assert!(view.stage_to_output(Pos2::ZERO).distance(Pos2::ZERO) < 1e-3);
        assert!(view.stage_to_output(Pos2::new(16.0, 9.0)).distance(Pos2::new(1600.0, 900.0)) < 1e-3);
    }

    #[test]
    fn a_horizontal_flip_mirrors_the_zone() {
        let mut o = output();
        o.settings.flip_h = true;
        let target = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
        let view = OutputMapping::new(&o, target);
        assert!(view.stage_to_output(Pos2::ZERO).distance(Pos2::new(1600.0, 0.0)) < 1e-3);
    }

    #[test]
    fn a_quarter_turn_puts_the_top_left_corner_top_right() {
        let mut o = Output::new("A", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(9.0, 16.0)), (1600, 900));
        o.settings.quarter_turns = 1;
        o.region = Rect::from_min_size(Pos2::ZERO, Vec2::new(9.0, 16.0));
        let target = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
        let view = OutputMapping::new(&o, target);
        assert!(view.stage_to_output(Pos2::ZERO).distance(Pos2::new(1600.0, 0.0)) < 1e-2);
    }

    #[test]
    fn an_led_wall_sits_pixel_for_pixel_in_its_processor_s_picture() {
        let mut o = Output::new_led_wall("Mur", Pos2::new(10.0, 3.0));
        o.set_wall(LedWall { position: (200, 100), ..LedWall::new_default() });
        // Its window fills the processor's 1920 × 1080 screen.
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let view = OutputMapping::new(&o, screen);
        assert!((view.picture.min - Pos2::new(200.0, 100.0)).length() < 1e-3);
        assert!((view.picture.size() - Vec2::new(1536.0, 768.0)).length() < 1e-3, "no scaling");
        assert!(view.stage_to_output(o.region.min).distance(Pos2::new(200.0, 100.0)) < 1e-2);
        assert!(view.stage_to_output(o.region.max).distance(Pos2::new(1736.0, 868.0)) < 1e-2);
    }

    #[test]
    fn an_older_led_screen_is_still_scaled_into_its_screen() {
        let o = Output::new("Mur", OutputKind::LedScreen, Rect::from_min_size(Pos2::ZERO, Vec2::new(9.6, 4.0)), (960, 400));
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let view = OutputMapping::new(&o, screen);
        assert!((view.picture.width() - 1920.0).abs() < 1e-3 && (view.picture.height() - 800.0).abs() < 1e-3);
    }

    #[test]
    fn keystone_corners_move_by_their_pixels() {
        let mut o = output();
        o.settings.keystone.corners[1] = Vec2::new(-40.0, 20.0);
        // A preview half the output's size: 0.5 point per pixel.
        let target = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(800.0, 450.0));
        let corners = keystone_corners(&o, target);
        assert!(corners[1].distance(Pos2::new(790.0, 20.0)) < 1e-3);
        assert!(corners[0].distance(Pos2::new(10.0, 10.0)) < 1e-3);
        let view = OutputMapping::new(&o, target);
        assert!(view.keystone(&o).is_some());
        o.settings.keystone.corners[1] = Vec2::new(-2000.0, 1500.0);
        assert!(OutputMapping::new(&o, target).keystone(&o).is_none(), "an impossible keystone draws the picture straight");
    }

    #[test]
    fn keystone_handles_grow_with_the_view() {
        let view = |height: f32| Rect::from_min_size(Pos2::ZERO, Vec2::new(height * 16.0 / 9.0, height));
        assert_eq!(handle_radius(view(180.0)), HANDLE_RADIUS, "in the inspector's preview");
        assert!((handle_radius(view(1080.0)) - 21.6).abs() < 1e-3, "on a Full HD wall");
        assert_eq!(handle_radius(view(4000.0)), HANDLE_RADIUS_MAX);
    }

    #[test]
    fn a_ramp_mesh_runs_from_black_at_the_edge_to_clear_inside() {
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 500.0));
        let edge = crate::outputs::Edge { width: 0.2, curve: 2.0 };
        let stops = ramp_stops(200.0, edge, 2.2);
        let mesh = ramp_mesh(r, Side::Right, 200.0, &stops, 3);
        assert_eq!(mesh.vertices.len(), stops.len() * 4);
        let first = mesh.vertices[0];
        assert_eq!((first.pos, first.color.a()), (Pos2::new(1000.0, 0.0), 255), "black on the picture's edge");
        let last = mesh.vertices[mesh.vertices.len() - 1];
        assert_eq!((last.pos, last.color.a()), (Pos2::new(800.0, 500.0), 0), "clear where the edge ends");
        assert_eq!(mesh.indices.len(), (stops.len() - 1) * 3 * 6);
    }

    #[test]
    fn a_surface_with_nothing_to_play_sends_pure_black_in_a_blackout() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.add_surface(Surface::new("Mur", Shape::Quad([Pos2::new(2.0, 1.0), Pos2::new(8.0, 1.0), Pos2::new(8.0, 5.0), Pos2::new(2.0, 5.0)])));
        show.blackout = true;
        // No graphics card here: no surface has a picture.
        let layers = Layers::default();
        let scene = Scene { show: &show, layers: &layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: 0.0 };
        let target = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
        let mesh = output_mesh(&scene, &OutputMapping::new(&output(), target), 0);
        assert!(!mesh.vertices.is_empty());
        for vertex in &mesh.vertices {
            assert_eq!((vertex.color.r(), vertex.color.g(), vertex.color.b()), (0, 0, 0));
        }
    }
}
