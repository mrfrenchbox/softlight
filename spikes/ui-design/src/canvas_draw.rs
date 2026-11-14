//! Drawing of the canvas: stage grid, LED bars, moving heads with their
//! beams, washes, selection and hover outlines. Surfaces and output frames
//! are drawn by their own modules. The canvas doubles as a live view:
//! every fixture shows its real output.

use egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

use crate::fixtures::Attribute;
use crate::layers::Layers;
use crate::model::{Element, Kind, STAGE_SIZE, Show};
use crate::state::Setting;
use crate::theme;

/// Pixels per LED bar.
const BAR_PIXELS: usize = 10;
/// Length of a LED bar, in metres.
const BAR_LENGTH: f32 = 1.1;
/// Radius of fixture bodies, in metres.
const SPOT_RADIUS: f32 = 0.32;
const WASH_RADIUS: f32 = 0.4;
/// Beam length drawn for moving heads, in metres.
const BEAM_LENGTH: f32 = 3.2;
/// Zoom (pixels per metre) above which fixture names are shown.
const LABEL_ZOOM: f32 = 38.0;
/// Body colour of fixtures.
const BODY: Color32 = Color32::from_rgb(0x2A, 0x2C, 0x31);

/// Maps stage metres to screen points.
#[derive(Debug, Clone, Copy)]
pub struct Transform {
    pub origin: Pos2,
    pub zoom: f32,
}

impl Transform {
    #[must_use]
    pub fn to_screen(self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.zoom
    }

    #[must_use]
    pub fn to_stage(self, p: Pos2) -> Pos2 {
        Pos2::ZERO + (p - self.origin) / self.zoom
    }
}

/// Everything that changes how an element is outlined this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Highlight {
    pub selected: bool,
    pub hovered: bool,
    pub locating: bool,
}

/// What every drawing function needs for one frame.
#[derive(Debug, Clone, Copy)]
pub struct Scene<'a> {
    pub show: &'a Show,
    pub layers: &'a Layers,
    pub t: Transform,
    pub time: f64,
}

impl Scene<'_> {
    /// Colour of a fixture at a stage position: the canvas picture there if
    /// its pixel mapping is on, otherwise its own colour.
    fn color_at(&self, index: usize, pos: Pos2) -> Color32 {
        let pixel_map = self.show.output.flag(Setting::FixturePixelMap(index));
        let mapped = if pixel_map {
            self.layers.canvas_color(self.show, pos)
        } else {
            None
        };
        mapped.unwrap_or_else(|| {
            if pixel_map {
                Color32::BLACK
            } else {
                self.show.fixture_color(index)
            }
        })
    }
}

pub fn draw_background(painter: &Painter, rect: Rect, t: Transform) {
    painter.rect_filled(rect, CornerRadius::ZERO, theme::BG_CANVAS);
    let stage = Rect::from_min_max(
        t.to_screen(Pos2::ZERO),
        t.to_screen(Pos2::ZERO + STAGE_SIZE),
    );
    painter.rect_filled(
        stage,
        CornerRadius::same(4),
        Color32::from_rgb(0x15, 0x16, 0x1A),
    );
    for metre in 0..=20u8 {
        let x = f32::from(metre);
        let color = if metre % 5 == 0 {
            theme::BORDER
        } else {
            Color32::from_rgb(0x1E, 0x20, 0x25)
        };
        if x <= STAGE_SIZE.x {
            painter.line_segment(
                [
                    t.to_screen(Pos2::new(x, 0.0)),
                    t.to_screen(Pos2::new(x, STAGE_SIZE.y)),
                ],
                Stroke::new(1.0, color),
            );
        }
        if x <= STAGE_SIZE.y {
            painter.line_segment(
                [
                    t.to_screen(Pos2::new(0.0, x)),
                    t.to_screen(Pos2::new(STAGE_SIZE.x, x)),
                ],
                Stroke::new(1.0, color),
            );
        }
    }
    painter.rect_stroke(
        stage,
        CornerRadius::same(4),
        Stroke::new(1.0, theme::BORDER),
        StrokeKind::Outside,
    );
    painter.text(stage.left_bottom() + Vec2::new(0.0, 6.0), Align2::LEFT_TOP, "Scène 20 × 12 m · public en bas · cadres bleus pointillés : zones diffusées par les sorties", theme::small_font(), theme::TEXT_FAINT);
}

/// Screen-space rectangle an element occupies, for hit testing and outlines.
#[must_use]
pub fn element_rect(element: &Element, t: Transform) -> Rect {
    let size = match element.kind {
        Kind::LedBar => Vec2::new(BAR_LENGTH, 0.22),
        Kind::Spot => Vec2::splat(SPOT_RADIUS * 2.0),
        Kind::Wash => Vec2::splat(WASH_RADIUS * 2.0),
    };
    Rect::from_center_size(t.to_screen(element.pos), size * t.zoom)
}

pub fn draw_element(painter: &Painter, scene: &Scene<'_>, index: usize, hl: Highlight) {
    let element = &scene.show.elements[index];
    let level = scene.show.fixture_level(index);
    match element.kind {
        Kind::LedBar => draw_bar(painter, scene, (index, element), level * strobe_gate(scene, index)),
        Kind::Spot => draw_spot(painter, scene, (index, element), level),
        Kind::Wash => draw_wash(painter, scene, (index, element), level),
    }
    draw_outline(painter, element, scene.t, hl, scene.time);
    if scene.t.zoom > LABEL_ZOOM {
        let below = element_rect(element, scene.t).center_bottom() + Vec2::new(0.0, 3.0);
        painter.text(
            below,
            Align2::CENTER_TOP,
            &element.name,
            theme::small_font(),
            theme::TEXT_FAINT,
        );
    }
}

/// LED bars sample the picture under each of their pixels: pixel mapping.
fn draw_bar(painter: &Painter, scene: &Scene<'_>, (index, e): (usize, &Element), level: f32) {
    let rect = element_rect(e, scene.t);
    painter.rect_filled(
        rect.expand(1.5),
        CornerRadius::same(2),
        Color32::from_rgb(0x0B, 0x0B, 0x0D),
    );
    #[allow(clippy::cast_precision_loss)] // ten pixels
    let width = rect.width() / BAR_PIXELS as f32;
    for pixel in 0..BAR_PIXELS {
        #[allow(clippy::cast_precision_loss)] // ten pixels
        let x = rect.left() + width * pixel as f32;
        let cell = Rect::from_min_size(
            Pos2::new(x + 0.5, rect.top()),
            Vec2::new(width - 1.0, rect.height()),
        );
        let color = scene.color_at(index, scene.t.to_stage(cell.center()));
        painter.rect_filled(cell, CornerRadius::same(1), theme::dim(color, level));
    }
}

fn draw_spot(painter: &Painter, scene: &Scene<'_>, (index, e): (usize, &Element), level: f32) {
    let t = scene.t;
    let center = t.to_screen(e.pos);
    let color = scene.color_at(index, e.pos);
    let level = level * strobe_gate(scene, index);
    if level > 0.01 {
        draw_beams(painter, scene, index, center, theme::dim(color, level));
    }
    painter.circle_filled(center, SPOT_RADIUS * t.zoom, BODY);
    painter.circle_filled(center, SPOT_RADIUS * t.zoom * 0.6, theme::dim(color, level.max(0.08)));
}

/// Beam(s) of a moving head from its attributes: pan sets the direction,
/// tilt the length, zoom (and iris, frost) the width, prism splits it in
/// three, a gobo draws its pattern at the end.
fn draw_beams(painter: &Painter, scene: &Scene<'_>, index: usize, center: Pos2, color: Color32) {
    let show = scene.show;
    let angle = -std::f32::consts::FRAC_PI_2 + (show.attr(index, Attribute::Pan) - 0.5) * 2.6;
    let length = BEAM_LENGTH * (0.35 + show.attr(index, Attribute::Tilt) * 0.9) * scene.t.zoom;
    let iris = if show.elements[index].profile.has(Attribute::Iris) { show.attr(index, Attribute::Iris) } else { 1.0 };
    let width = (0.03 + show.attr(index, Attribute::Zoom) * 0.3) * (0.3 + 0.7 * iris);
    let frost = show.attr(index, Attribute::Frost);
    let alpha = 0.3 - frost * 0.15;
    let prism = show.attr(index, Attribute::Prism) > 0.5;
    let spread: &[f32] = if prism { &[-0.22, 0.0, 0.22] } else { &[0.0] };
    #[allow(clippy::cast_possible_truncation)] // rotation phase only
    let prism_turn = (scene.time as f32) * (show.attr(index, Attribute::PrismRotation) - 0.5) * 2.0;
    for offset in spread {
        let direction = Vec2::angled(angle + offset * (1.0 + prism_turn.sin() * 0.3));
        let tip = center + direction * length;
        let side = direction.rot90() * length * (width + frost * 0.1);
        painter.add(Shape::convex_polygon(vec![center, tip + side, tip - side], color.gamma_multiply(alpha), Stroke::NONE));
        draw_gobo(painter, scene, index, (tip, length * width), color);
    }
}

/// A gobo pattern (ring of dots) at the beam end, turning with its rotation.
fn draw_gobo(painter: &Painter, scene: &Scene<'_>, index: usize, (tip, radius): (Pos2, f32), color: Color32) {
    let gobo = scene.show.attr(index, Attribute::Gobo1);
    if gobo < 0.05 || !scene.show.elements[index].profile.has(Attribute::Gobo1) {
        return;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 2 to 8 dots
    let dots = 2 + (gobo * 6.0) as usize;
    #[allow(clippy::cast_possible_truncation)] // rotation phase only
    let spin = scene.time as f32 * (scene.show.attr(index, Attribute::Gobo1Rotation) - 0.5) * 4.0;
    for d in 0..dots {
        #[allow(clippy::cast_precision_loss)] // a few dots
        let a = spin + d as f32 / dots as f32 * std::f32::consts::TAU;
        painter.circle_filled(tip + Vec2::angled(a) * radius * 0.6, (radius * 0.18).max(1.5), color.gamma_multiply(0.8));
    }
}

/// 1 or 0: strobe chops the light at a rate set by the strobe attribute.
fn strobe_gate(scene: &Scene<'_>, index: usize) -> f32 {
    let strobe = scene.show.attr(index, Attribute::Strobe);
    if strobe < 0.05 {
        return 1.0;
    }
    let rate = 2.0 + f64::from(strobe) * 18.0;
    if (scene.time * rate).fract() < 0.3 { 1.0 } else { 0.0 }
}

fn draw_wash(painter: &Painter, scene: &Scene<'_>, (index, e): (usize, &Element), level: f32) {
    let zoom = scene.t.zoom;
    let center = scene.t.to_screen(e.pos);
    let color = scene.color_at(index, e.pos);
    let level = level * strobe_gate(scene, index);
    if level > 0.01 {
        draw_beams(painter, scene, index, center, theme::dim(color, level));
        painter.circle_filled(center, WASH_RADIUS * zoom * 1.6, theme::dim(color, level).gamma_multiply(0.18));
    }
    painter.circle_filled(center, WASH_RADIUS * zoom, BODY);
    painter.circle_filled(center, WASH_RADIUS * zoom * 0.7, theme::dim(color, level.max(0.08)));
}

fn draw_outline(painter: &Painter, e: &Element, t: Transform, hl: Highlight, time: f64) {
    let rect = element_rect(e, t).expand(3.0);
    let round = matches!(e.kind, Kind::Spot | Kind::Wash);
    let stroke = if hl.locating {
        let pulse = (time * 8.0).sin().abs();
        #[allow(clippy::cast_possible_truncation)] // a 0..1 animation factor
        Stroke::new(2.5, theme::dim(Color32::WHITE, 0.4 + 0.6 * pulse as f32))
    } else if hl.selected {
        Stroke::new(2.0, theme::ACCENT)
    } else if hl.hovered {
        Stroke::new(1.0, theme::TEXT_MUTED)
    } else {
        return;
    };
    if round {
        painter.circle_stroke(rect.center(), rect.width() / 2.0, stroke);
    } else {
        painter.rect_stroke(rect, CornerRadius::same(3), stroke, StrokeKind::Outside);
    }
}

pub fn draw_lasso(painter: &Painter, from: Pos2, to: Pos2) {
    let rect = Rect::from_two_pos(from, to);
    painter.rect_filled(
        rect,
        CornerRadius::same(2),
        theme::ACCENT.gamma_multiply(0.08),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, theme::ACCENT),
        StrokeKind::Inside,
    );
}
