//! What one output sends, drawn into a rectangle: its zone of the canvas
//! with every surface in it, then the output's calibration — rotation and
//! flips, soft edges where projectors overlap, level — or a test pattern.
//! The same drawing is used for the inspector preview and for the real
//! full-screen output, so what you see is what is projected.
//!
//! Called once per frame for each view of an output, on the window's
//! thread: the output inspector's preview (`inspector_output`) and each
//! output window (`output_window::show_windows`). Each call builds the
//! mesh of every visible surface again (`surface_draw::surface_mesh`).

use egui::epaint::Vertex;
use egui::{Align2, Color32, CornerRadius, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use crate::canvas_draw::{Scene, Transform};
use crate::layers::surface_visible;
use crate::outputs::{Output, OutputSettings, Pattern};
use crate::surface_draw::surface_mesh;

/// Slices used to draw a soft edge.
const BLEND_STEPS: usize = 32;
/// Cells across the grid test pattern.
const GRID_CELLS: usize = 16;
/// Colour of editing aids on the projection: visible on any content.
const AID: Color32 = Color32::from_rgb(0x4C, 0xFF, 0xB4);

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
    let picture = view.picture.intersect(target);
    let painter = painter.with_clip_rect(picture);
    let s = output.settings;
    if s.pattern == Pattern::Off {
        for index in (0..scene.show.surfaces.len()).filter(|i| surface_visible(scene.show, *i)) {
            painter.add(Shape::mesh(output_mesh(scene, &view, index)));
        }
        // Never on the real projection during a show (Live mode).
        if scene.show.aids.on_outputs && scene.show.layout_editable() {
            draw_aids(&painter, scene, &view);
        }
    } else {
        draw_pattern(&painter, output, picture);
    }
    draw_soft_edges(&painter, &s, picture);
    if s.brightness < 1.0 {
        painter.rect_filled(picture, CornerRadius::ZERO, Color32::from_black_alpha(alpha(1.0 - s.brightness)));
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
/// target, then turned and flipped as the projector is hung.
struct OutputMapping {
    /// Stage metres to target points before turning: the zone fitted whole
    /// and centred.
    t: Transform,
    /// The target's centre: turns and flips pivot around it.
    center: Pos2,
    /// The output's calibration; its turns and flips are used here.
    settings: OutputSettings,
    /// Where the output's picture lands in the target, after turning.
    picture: Rect,
}

impl OutputMapping {
    fn new(output: &Output, target: Rect) -> Self {
        let turned = output.settings.quarter_turns % 2 == 1;
        let size = if turned { Vec2::new(target.height(), target.width()) } else { target.size() };
        let zone = output.region;
        let zoom = (size.x / zone.width()).min(size.y / zone.height());
        let drawn = zone.size() * zoom;
        let origin = target.center() - drawn / 2.0 - zone.min.to_vec2() * zoom;
        let mut mapping = Self { t: Transform { origin, zoom }, center: target.center(), settings: output.settings, picture: target };
        let unturned = Rect::from_center_size(target.center(), drawn);
        mapping.picture = Rect::from_two_pos(mapping.orient(unturned.min), mapping.orient(unturned.max));
        mapping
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
fn draw_aids(painter: &Painter, scene: &Scene<'_>, view: &OutputMapping) {
    let show = scene.show;
    if let crate::model::Focus::Surface(index) = show.focus
        && let Some(surface) = show.surfaces.get(index)
    {
        let outline: Vec<Pos2> = surface.stage_outline().iter().map(|p| view.stage_to_output(*p)).collect();
        painter.add(Shape::closed_line(outline, Stroke::new(2.0, AID)));
        for handle in surface.shape.handles() {
            painter.circle_stroke(view.stage_to_output(handle), 6.0, Stroke::new(2.0, AID));
        }
        for point in surface.warp_points() {
            painter.circle_stroke(view.stage_to_output(point), 4.0, Stroke::new(1.5, crate::surface_draw::WARP));
        }
        for cutout in surface.cutout_outlines() {
            let outline: Vec<Pos2> = cutout.iter().map(|p| view.stage_to_output(*p)).collect();
            painter.add(Shape::closed_line(outline, Stroke::new(2.0, crate::surface_draw::CUTOUT)));
        }
    }
    let draft: Vec<Pos2> = show.aids.draft.iter().map(|p| view.stage_to_output(*p)).collect();
    if !draft.is_empty() {
        let mut line = draft.clone();
        if let Some(pointer) = show.aids.pointer {
            line.push(view.stage_to_output(pointer));
        }
        painter.add(Shape::line(line, Stroke::new(2.0, AID)));
        for p in &draft {
            painter.circle_filled(*p, 4.0, AID);
        }
    }
    if let Some(pointer) = show.aids.pointer {
        draw_crosshair(painter, view.stage_to_output(pointer));
    }
}

fn draw_crosshair(painter: &Painter, at: Pos2) {
    const ARM: f32 = 22.0;
    for stroke in [Stroke::new(4.0, Color32::BLACK), Stroke::new(2.0, Color32::WHITE)] {
        painter.line_segment([at - Vec2::X * ARM, at + Vec2::X * ARM], stroke);
        painter.line_segment([at - Vec2::Y * ARM, at + Vec2::Y * ARM], stroke);
        painter.circle_stroke(at, ARM * 0.45, stroke);
    }
}

/// Black ramps on the overlapping sides, shaped by the gamma so the sum of
/// two projectors looks even.
fn draw_soft_edges(painter: &Painter, s: &OutputSettings, r: Rect) {
    let gamma = s.blend_gamma.max(0.1);
    for (width, from_left) in [(s.blend_left, true), (s.blend_right, false)] {
        if width <= 0.0 {
            continue;
        }
        let w = r.width() * width.min(0.5);
        let mut mesh = Mesh::default();
        for step in 0..=BLEND_STEPS {
            #[allow(clippy::cast_precision_loss)] // small step counts
            let t = step as f32 / BLEND_STEPS as f32;
            let x = if from_left { r.left() + w * t } else { r.right() - w * t };
            let color = Color32::from_black_alpha(alpha(1.0 - t.powf(1.0 / gamma)));
            mesh.vertices.push(Vertex { pos: Pos2::new(x, r.top()), uv: egui::epaint::WHITE_UV, color });
            mesh.vertices.push(Vertex { pos: Pos2::new(x, r.bottom()), uv: egui::epaint::WHITE_UV, color });
        }
        for i in 0..u32::try_from(BLEND_STEPS).unwrap_or(0) {
            let a = i * 2;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 3, a + 2);
        }
        painter.add(Shape::mesh(mesh));
    }
}

fn draw_pattern(painter: &Painter, output: &Output, r: Rect) {
    match output.settings.pattern {
        Pattern::White => {
            painter.rect_filled(r, CornerRadius::ZERO, Color32::WHITE);
        }
        Pattern::Bars => {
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
            #[allow(clippy::cast_precision_loss)] // 8 bars
            let w = r.width() / BARS.len() as f32;
            for (i, color) in BARS.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)] // 8 bars
                let left = r.left() + w * i as f32;
                painter.rect_filled(Rect::from_min_size(Pos2::new(left, r.top()), Vec2::new(w + 1.0, r.height())), CornerRadius::ZERO, *color);
            }
        }
        Pattern::Grid => draw_grid(painter, output, r),
        Pattern::Off => {}
    }
}

/// Grid, circle, diagonals and centre cross: shows keystone, focus and
/// overlap at a glance.
fn draw_grid(painter: &Painter, output: &Output, r: Rect) {
    let thin = Stroke::new(1.0, Color32::from_gray(200));
    let thick = Stroke::new(3.0, Color32::WHITE);
    for i in 0..=GRID_CELLS {
        #[allow(clippy::cast_precision_loss)] // 16 cells
        let f = i as f32 / GRID_CELLS as f32;
        let x = r.left() + r.width() * f;
        let y = r.top() + r.height() * f;
        painter.line_segment([Pos2::new(x, r.top()), Pos2::new(x, r.bottom())], thin);
        painter.line_segment([Pos2::new(r.left(), y), Pos2::new(r.right(), y)], thin);
    }
    painter.line_segment([r.left_top(), r.right_bottom()], thin);
    painter.line_segment([r.right_top(), r.left_bottom()], thin);
    painter.line_segment([r.center_top(), r.center_bottom()], thick);
    painter.line_segment([r.left_center(), r.right_center()], thick);
    painter.circle_stroke(r.center(), r.height().min(r.width()) * 0.45, thick);
    painter.rect_stroke(r.shrink(1.5), CornerRadius::ZERO, thick, egui::StrokeKind::Inside);
    let corners = [(r.left_top(), Color32::RED), (r.right_top(), Color32::GREEN), (r.right_bottom(), Color32::BLUE), (r.left_bottom(), Color32::YELLOW)];
    let side = r.height() / GRID_CELLS as f32;
    for (corner, color) in corners {
        let cell = Rect::from_center_size(corner, Vec2::splat(side * 2.0)).intersect(r);
        painter.rect_filled(cell, CornerRadius::ZERO, color);
    }
    let (w, h) = output.resolution;
    let size = (r.height() / 18.0).max(10.0);
    let label = format!("{}\n{w} × {h}", output.name);
    painter.text(r.center() + Vec2::new(0.0, r.height() * 0.2), Align2::CENTER_CENTER, label, FontId::proportional(size), Color32::WHITE);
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
    use crate::outputs::OutputKind;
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
