//! Drawing of the canvas: the stage and its grid (its step follows the
//! zoom, `canvas/view.rs`), LED bars, moving heads with their beams (the
//! spot or the wash look, from the real type: `Show::fixture_look`),
//! selection and hover outlines, the lasso. Surfaces and output
//! frames are drawn by their own modules. The canvas doubles as a live
//! view: every fixture shows its real output. Zoomed far out, a LED bar
//! becomes one stroke and every fixture stays at least a dot.
//!
//! The drawing functions are called by `canvas::canvas` every frame while
//! the Canvas view is shown, on the window's thread; every fixture is
//! drawn again each frame. `Transform` and `Scene` also serve the output
//! windows (`output_window`, `output_view`) and the output preview of the
//! inspector (`inspector_output`).

use egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

use crate::canvas::view;
use crate::fixtures::Attribute;
use crate::layers::Layers;
use crate::model::{Element, Kind, Show};
use crate::real_types::Look;
use crate::state::Setting;
use crate::theme;

/// Pixels per LED bar.
const BAR_PIXELS: usize = 10;
/// Below this width of one bar pixel, in screen points, a bar is drawn as
/// one stroke of a single colour.
const MIN_CELL_POINTS: f32 = 3.0;
/// The smallest side of a fixture on screen, in points: far out, every
/// fixture stays a dot that can be seen, clicked and lassoed.
const MIN_FIXTURE_POINTS: f32 = 4.0;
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
    /// Where the stage's 0, 0 corner (top left) lands on the screen.
    pub origin: Pos2,
    /// Screen points per stage metre.
    pub zoom: f32,
}

impl Transform {
    /// A stage point, in metres, to its screen position.
    #[must_use]
    pub fn to_screen(self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.zoom
    }

    /// A screen position to the stage point under it, in metres.
    #[must_use]
    pub fn to_stage(self, p: Pos2) -> Pos2 {
        Pos2::ZERO + (p - self.origin) / self.zoom
    }
}

/// Everything that changes how an element is outlined this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Highlight {
    /// In the selection, while fixtures have the focus: accent outline.
    pub selected: bool,
    /// Under the pointer: thin outline.
    pub hovered: bool,
    /// Flashing for « Localiser » (right-click menu): pulsing outline.
    pub locating: bool,
}

/// What every drawing function needs for one frame.
#[derive(Debug, Clone, Copy)]
pub struct Scene<'a> {
    /// The show; fixtures are drawn from its output state (`Show::output`).
    pub show: &'a Show,
    /// The pictures computed on the graphics card: surfaces show them,
    /// pixel-mapped fixtures take their colour from them.
    pub layers: &'a Layers,
    /// Stage metres to the points of this drawing.
    pub t: Transform,
    /// egui's clock, in seconds: strobe, prism and gobo rotation.
    pub time: f64,
}

impl Scene<'_> {
    /// Colour of a fixture at a stage position: the canvas picture there if
    /// its pixel mapping is on (black where no surface plays), otherwise
    /// its own colour.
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

/// The stage (`stage`: its size in metres) with the grid that suits the
/// zoom (`view::grid`: light lines, brighter ones at the next step) and its
/// caption below, which counts the `outside` things lying beyond it. Only
/// the lines inside both the view and the stage are drawn, so a huge stage
/// costs no more. The view's own background is the central panel's fill
/// (`BG_CANVAS`, main.rs): not painted again here, a whole layer of pixels
/// saved each frame (it counts on a weak or software graphics card).
pub fn draw_background(painter: &Painter, rect: Rect, t: Transform, stage: Vec2, outside: usize) {
    let on_screen = Rect::from_min_max(t.to_screen(Pos2::ZERO), t.to_screen(Pos2::ZERO + stage));
    painter.rect_filled(on_screen, CornerRadius::same(4), Color32::from_rgb(0x15, 0x16, 0x1A));
    let grid = view::grid(t.zoom);
    if let Some(grid) = grid {
        // The part of the stage in view, in metres.
        let shown = Rect::from_min_max(t.to_stage(rect.min), t.to_stage(rect.max)).intersect(view::stage_rect(stage));
        draw_grid_lines(painter, t, shown, grid);
    }
    painter.rect_stroke(on_screen, CornerRadius::same(4), Stroke::new(1.0, theme::BORDER), StrokeKind::Outside);
    painter.text(on_screen.left_bottom() + Vec2::new(0.0, 6.0), Align2::LEFT_TOP, view::caption(stage, grid, outside), theme::small_font(), theme::TEXT_FAINT);
}

/// The outline a new stage size would have (`area`, stage metres on
/// today's plan), dashed, before « Appliquer ». Each side is cut to the
/// view first, so a 1000 m stage seen up close draws few dashes.
pub fn draw_stage_preview(painter: &Painter, t: Transform, area: Rect) {
    let screen = Rect::from_min_max(t.to_screen(area.min), t.to_screen(area.max));
    let view = painter.clip_rect().expand(8.0);
    let (left, right) = (screen.left().max(view.left()), screen.right().min(view.right()));
    let (top, bottom) = (screen.top().max(view.top()), screen.bottom().min(view.bottom()));
    let mut sides: Vec<[Pos2; 2]> = Vec::with_capacity(4);
    for y in [screen.top(), screen.bottom()] {
        if (view.top()..=view.bottom()).contains(&y) && left < right {
            sides.push([Pos2::new(left, y), Pos2::new(right, y)]);
        }
    }
    for x in [screen.left(), screen.right()] {
        if (view.left()..=view.right()).contains(&x) && top < bottom {
            sides.push([Pos2::new(x, top), Pos2::new(x, bottom)]);
        }
    }
    let stroke = Stroke::new(1.5, theme::ACCENT);
    for side in sides {
        painter.extend(Shape::dashed_line(&side, stroke, 8.0, 5.0));
    }
}

/// The grid lines across `shown` (stage metres in view), each cut to it.
fn draw_grid_lines(painter: &Painter, t: Transform, shown: Rect, grid: view::Grid) {
    if !shown.is_positive() {
        return;
    }
    let stroke = |k: i64| {
        let color = if k % grid.every == 0 { theme::BORDER } else { Color32::from_rgb(0x1E, 0x20, 0x25) };
        Stroke::new(1.0, color)
    };
    #[allow(clippy::cast_precision_loss)] // a line number within the view
    let at = |k: i64| k as f32 * grid.step;
    for k in view::axis_lines(shown.min.x, shown.max.x, grid.step) {
        let x = at(k);
        painter.line_segment([t.to_screen(Pos2::new(x, shown.min.y)), t.to_screen(Pos2::new(x, shown.max.y))], stroke(k));
    }
    for k in view::axis_lines(shown.min.y, shown.max.y, grid.step) {
        let y = at(k);
        painter.line_segment([t.to_screen(Pos2::new(shown.min.x, y)), t.to_screen(Pos2::new(shown.max.x, y))], stroke(k));
    }
}

/// The body of a fixture on the plan, in stage metres. A moving head's
/// size follows its look (`Show::fixture_look`): the wash body is wider.
#[must_use]
pub fn element_body(element: &Element, look: Look) -> Rect {
    let size = match (element.kind, look) {
        (Kind::LedBar, _) => Vec2::new(BAR_LENGTH, 0.22),
        (Kind::MovingHead, Look::Spot) => Vec2::splat(SPOT_RADIUS * 2.0),
        (Kind::MovingHead, Look::Wash) => Vec2::splat(WASH_RADIUS * 2.0),
    };
    Rect::from_center_size(element.pos, size)
}

/// Screen-space rectangle an element occupies, for drawing, hit testing,
/// the lasso and outlines: its real size, but never under
/// `MIN_FIXTURE_POINTS` on a side, so a fixture far out stays a dot that
/// can be seen and clicked.
#[must_use]
pub fn element_rect(element: &Element, look: Look, t: Transform) -> Rect {
    let size = (element_body(element, look).size() * t.zoom).max(Vec2::splat(MIN_FIXTURE_POINTS));
    Rect::from_center_size(t.to_screen(element.pos), size)
}

/// `element_rect` of the show's fixture `index` (nothing if there is none).
#[must_use]
pub fn fixture_rect(show: &Show, index: usize, t: Transform) -> Rect {
    show.elements.get(index).map_or(Rect::NOTHING, |e| element_rect(e, show.fixture_look(index), t))
}

/// How many cells a LED bar `width` points long is drawn in: its ten
/// pixels, or one single stroke when a pixel would be thinner than
/// `MIN_CELL_POINTS` (zoomed far out).
#[must_use]
fn bar_cells(width: f32) -> usize {
    #[allow(clippy::cast_precision_loss)] // ten pixels
    let cell = width / BAR_PIXELS as f32;
    if cell < MIN_CELL_POINTS { 1 } else { BAR_PIXELS }
}

/// One fixture (`index` in `show.elements`) as it is out now: body,
/// beams, its outline for `hl`, and its name when zoomed in enough.
pub fn draw_element(painter: &Painter, scene: &Scene<'_>, index: usize, hl: Highlight) {
    let Some(element) = scene.show.elements.get(index) else { return };
    let level = scene.show.fixture_level(index);
    let look = scene.show.fixture_look(index);
    let rect = element_rect(element, look, scene.t);
    match (element.kind, look) {
        (Kind::LedBar, _) => draw_bar(painter, scene, (index, rect), level * strobe_gate(scene, index)),
        (Kind::MovingHead, Look::Spot) => draw_spot(painter, scene, (index, element), rect, level),
        (Kind::MovingHead, Look::Wash) => draw_wash(painter, scene, (index, element), rect, level),
    }
    draw_outline(painter, element.kind == Kind::MovingHead, rect, hl, scene.time);
    if scene.t.zoom > LABEL_ZOOM {
        let below = rect.center_bottom() + Vec2::new(0.0, 3.0);
        painter.text(
            below,
            Align2::CENTER_TOP,
            &element.name,
            theme::small_font(),
            theme::TEXT_FAINT,
        );
    }
}

/// A LED bar in ten pixels; with pixel mapping on, each pixel takes the
/// picture under it (`Scene::color_at`). Zoomed far out, one stroke of the
/// colour at its centre (`bar_cells`).
fn draw_bar(painter: &Painter, scene: &Scene<'_>, (index, rect): (usize, Rect), level: f32) {
    painter.rect_filled(
        rect.expand(1.5),
        CornerRadius::same(2),
        Color32::from_rgb(0x0B, 0x0B, 0x0D),
    );
    let cells = bar_cells(rect.width());
    // A gap between pixels, none in a single stroke.
    let gap = if cells == 1 { 0.0 } else { 0.5 };
    #[allow(clippy::cast_precision_loss)] // ten pixels at most
    let width = rect.width() / cells as f32;
    for pixel in 0..cells {
        #[allow(clippy::cast_precision_loss)] // ten pixels at most
        let x = rect.left() + width * pixel as f32;
        let cell = Rect::from_min_size(
            Pos2::new(x + gap, rect.top()),
            Vec2::new(width - gap * 2.0, rect.height()),
        );
        let color = scene.color_at(index, scene.t.to_stage(cell.center()));
        painter.rect_filled(cell, CornerRadius::same(1), theme::dim(color, level));
    }
}

/// A moving head with the spot look: small body, its beams. `rect`: its
/// `element_rect`.
fn draw_spot(painter: &Painter, scene: &Scene<'_>, (index, e): (usize, &Element), rect: Rect, level: f32) {
    let center = scene.t.to_screen(e.pos);
    let color = scene.color_at(index, e.pos);
    let level = level * strobe_gate(scene, index);
    if level > 0.01 {
        draw_beams(painter, scene, index, center, theme::dim(color, level));
    }
    // The body's radius, at least a visible dot (`element_rect`).
    let radius = rect.width() / 2.0;
    painter.circle_filled(center, radius, BODY);
    painter.circle_filled(center, radius * 0.6, theme::dim(color, level.max(0.08)));
}

/// Whether the plan draws `attribute` for fixture `index`. A patched
/// fixture: only what its real type has, so a strobe, a prism or a frost
/// stored before stays in the file but no longer blinks or bends its beam.
/// A fixture « hors patch »: as before, iris and gobo by its profile, the
/// rest always.
fn drawn(show: &Show, index: usize, attribute: Attribute) -> bool {
    if show.real_types.of(index).is_some() {
        return show.has_attribute(index, attribute);
    }
    match attribute {
        Attribute::Iris | Attribute::Gobo1 => show.has_attribute(index, attribute),
        _ => true,
    }
}

/// The beam attributes the plan draws for a fixture (`drawn`): those it
/// does not draw are open iris, no frost, no prism, no gobo.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BeamParts {
    /// 1 = open. An iris nothing sets is drawn open: its direction (0 open
    /// or closed) depends on the fixture, unknown until channel ranges
    /// are read.
    iris: f32,
    /// Diffusion, 0..1.
    frost: f32,
    /// The beam split in three.
    prism: bool,
    /// The gobo wheel, 0 for none.
    gobo: f32,
}

/// What `draw_beams` draws of fixture `index`.
fn beam_parts(show: &Show, index: usize) -> BeamParts {
    let value = |a: Attribute| if drawn(show, index, a) { show.attr(index, a) } else { 0.0 };
    let set = show.output.contains(Setting::Attr(index, Attribute::Iris));
    let iris = if set && drawn(show, index, Attribute::Iris) { show.attr(index, Attribute::Iris) } else { 1.0 };
    BeamParts { iris, frost: value(Attribute::Frost), prism: value(Attribute::Prism) > 0.5, gobo: value(Attribute::Gobo1) }
}

/// Beam(s) of a moving head from its attributes: pan sets the direction,
/// tilt the length, zoom (and iris, frost) the width, prism splits it in
/// three, a gobo draws its pattern at the end.
fn draw_beams(painter: &Painter, scene: &Scene<'_>, index: usize, center: Pos2, color: Color32) {
    let show = scene.show;
    let parts = beam_parts(show, index);
    let angle = -std::f32::consts::FRAC_PI_2 + (show.attr(index, Attribute::Pan) - 0.5) * 2.6;
    let length = BEAM_LENGTH * (0.35 + show.attr(index, Attribute::Tilt) * 0.9) * scene.t.zoom;
    let width = (0.03 + show.attr(index, Attribute::Zoom) * 0.3) * (0.3 + 0.7 * parts.iris);
    let alpha = 0.3 - parts.frost * 0.15;
    let spread: &[f32] = if parts.prism { &[-0.22, 0.0, 0.22] } else { &[0.0] };
    #[allow(clippy::cast_possible_truncation)] // rotation phase only
    let prism_turn = (scene.time as f32) * (show.attr(index, Attribute::PrismRotation) - 0.5) * 2.0;
    for offset in spread {
        let direction = Vec2::angled(angle + offset * (1.0 + prism_turn.sin() * 0.3));
        let tip = center + direction * length;
        let side = direction.rot90() * length * (width + parts.frost * 0.1);
        painter.add(Shape::convex_polygon(vec![center, tip + side, tip - side], color.gamma_multiply(alpha), Stroke::NONE));
        draw_gobo(painter, scene, (index, parts.gobo), (tip, length * width), color);
    }
}

/// A gobo pattern (ring of dots) at the beam end, turning with its
/// rotation; `gobo` is the wheel's value as drawn (`BeamParts::gobo`).
fn draw_gobo(painter: &Painter, scene: &Scene<'_>, (index, gobo): (usize, f32), (tip, radius): (Pos2, f32), color: Color32) {
    if gobo < 0.05 {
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

/// 1 or 0: strobe chops the light at a rate set by the strobe attribute
/// (never for a patched fixture: `drawn`).
fn strobe_gate(scene: &Scene<'_>, index: usize) -> f32 {
    let strobe = if drawn(scene.show, index, Attribute::Strobe) { scene.show.attr(index, Attribute::Strobe) } else { 0.0 };
    if strobe < 0.05 {
        return 1.0;
    }
    let rate = 2.0 + f64::from(strobe) * 18.0;
    if (scene.time * rate).fract() < 0.3 { 1.0 } else { 0.0 }
}

/// A moving head with the wash look: wider body and a soft halo around it.
/// `rect`: its `element_rect`.
fn draw_wash(painter: &Painter, scene: &Scene<'_>, (index, e): (usize, &Element), rect: Rect, level: f32) {
    // The body's radius, at least a visible dot (`element_rect`).
    let radius = rect.width() / 2.0;
    let center = scene.t.to_screen(e.pos);
    let color = scene.color_at(index, e.pos);
    let level = level * strobe_gate(scene, index);
    if level > 0.01 {
        draw_beams(painter, scene, index, center, theme::dim(color, level));
        painter.circle_filled(center, radius * 1.6, theme::dim(color, level).gamma_multiply(0.18));
    }
    painter.circle_filled(center, radius, BODY);
    painter.circle_filled(center, radius * 0.7, theme::dim(color, level.max(0.08)));
}

/// The outline `hl` asks for around a fixture's `rect` (`element_rect`):
/// round for a moving head, square for a bar.
fn draw_outline(painter: &Painter, round: bool, rect: Rect, hl: Highlight, time: f64) {
    let rect = rect.expand(3.0);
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

/// The lasso's rectangle, between two screen points.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{BAR, SPOT, WASH};

    fn fixture(kind: Kind, profile: crate::fixtures::Profile) -> Element {
        Element { name: "Projecteur".to_owned(), kind, profile, group: None, pos: Pos2::new(10.0, 6.0), address: "—".to_owned(), locked: false, fixture: None }
    }

    #[test]
    fn a_bar_far_out_is_one_stroke() {
        // 1.1 m: ten pixels at today's 42 points per metre, one stroke once
        // a pixel would be under 3 points (about 27 points per metre).
        let bar = fixture(Kind::LedBar, BAR);
        let at = |zoom: f32| bar_cells(element_rect(&bar, Look::Wash, Transform { origin: Pos2::ZERO, zoom }).width());
        assert_eq!(at(42.0), BAR_PIXELS);
        assert_eq!(at(28.0), BAR_PIXELS);
        assert_eq!(at(12.7), 1);
        assert_eq!(at(0.5), 1);
    }

    #[test]
    fn every_fixture_keeps_a_minimum_size_on_screen() {
        for (e, look) in [(fixture(Kind::MovingHead, SPOT), Look::Spot), (fixture(Kind::MovingHead, WASH), Look::Wash), (fixture(Kind::LedBar, BAR), Look::Wash)] {
            let far = element_rect(&e, look, Transform { origin: Pos2::ZERO, zoom: 0.5 });
            assert!(far.width() >= MIN_FIXTURE_POINTS && far.height() >= MIN_FIXTURE_POINTS, "{look:?}: {far:?}");
            assert!(far.center().distance(Pos2::new(5.0, 3.0)) < 1e-4, "centred on the fixture");
            // Close up, the real size.
            let near = element_rect(&e, look, Transform { origin: Pos2::ZERO, zoom: 100.0 });
            assert!((near.size() - element_body(&e, look).size() * 100.0).length() < 1e-3);
        }
        // Drawing, hit testing and the lasso all use `element_rect`: a
        // spot 2 points per metre still catches a click 2 points off centre.
        let spot = fixture(Kind::MovingHead, SPOT);
        let t = Transform { origin: Pos2::ZERO, zoom: 2.0 };
        assert!(element_rect(&spot, Look::Spot, t).contains(t.to_screen(spot.pos) + Vec2::new(1.9, 0.0)));
    }

    /// A show with one patched fixture of `ty` (added to a new patch).
    fn patched(ty: sl_show::FixtureType) -> Show {
        use crate::patch_bridge::{GroupChoice, add};
        let mut show = Show::empty(std::path::Path::new("x"));
        let mut patch = sl_show::Show::new();
        patch.apply(sl_show::Command::AddType(ty)).unwrap();
        let index = patch.patch().types.len() - 1;
        let fixture = sl_show::Fixture { id: sl_show::FixtureId(1), name: "L".to_owned(), fixture_type: index, mode: 0, address: None, position: sl_show::Position::default() };
        add(&mut show, &mut patch, vec![fixture], Kind::MovingHead, &GroupChoice::Without).unwrap();
        crate::real_types::sync(&mut show, &patch);
        show
    }

    /// A type with these attributes, each 8 bits, resting at zero.
    fn type_with(attributes: &[sl_show::Attribute]) -> sl_show::FixtureType {
        use sl_show::fixture_type::{Home, Resolution, mode};
        let layout: Vec<_> = attributes.iter().map(|a| (a.clone(), Resolution::Coarse, Home::ZERO)).collect();
        sl_show::FixtureType { manufacturer: "Test".to_owned(), name: "T".to_owned(), modes: vec![mode("M", &layout)] }
    }

    /// Strobe, prism, frost, iris (0.2) and gobo stored for fixture `i`.
    fn store_beam_settings(show: &mut Show, i: usize) {
        use crate::state::Value;
        for (a, v) in [(Attribute::Strobe, 0.9), (Attribute::Prism, 0.9), (Attribute::Frost, 0.9), (Attribute::Iris, 0.2), (Attribute::Gobo1, 0.9)] {
            show.output.set(Setting::Attr(i, a), Value::Number(v));
        }
    }

    #[test]
    fn a_patched_type_draws_only_what_it_has() {
        use sl_show::Attribute as Real;
        // Pan, tilt, dimmer and a gobo: no prism, frost, iris or strobe.
        let mut show = patched(type_with(&[Real::Pan, Real::Tilt, Real::Dimmer, Real::Gobo1]));
        store_beam_settings(&mut show, 0);
        assert_eq!(beam_parts(&show, 0), BeamParts { iris: 1.0, frost: 0.0, prism: false, gobo: 0.9 });
        assert!(!drawn(&show, 0, Attribute::Strobe), "a stored strobe no longer blinks");
        // Out of the patch, the demo draws what is stored, as before.
        let mut demo = Show::demo(std::path::Path::new("x"), std::path::Path::new("x"));
        store_beam_settings(&mut demo, 0);
        store_beam_settings(&mut demo, 8);
        assert_eq!(beam_parts(&demo, 0), BeamParts { iris: 0.2, frost: 0.9, prism: true, gobo: 0.9 }, "a demo spot");
        assert_eq!(beam_parts(&demo, 8), BeamParts { iris: 1.0, frost: 0.9, prism: true, gobo: 0.0 }, "a demo wash: its profile has no iris nor gobo");
        assert!(drawn(&demo, 0, Attribute::Strobe));
    }

    #[test]
    fn an_iris_nothing_sets_is_drawn_open() {
        use crate::state::Value;
        let mut show = patched(type_with(&[sl_show::Attribute::Pan, sl_show::Attribute::Iris]));
        assert!(show.attr(0, Attribute::Iris).abs() < 1e-6, "its channel rests at 0");
        assert!((beam_parts(&show, 0).iris - 1.0).abs() < 1e-6, "drawn open all the same");
        show.output.set(Setting::Attr(0, Attribute::Iris), Value::Number(0.3));
        assert!((beam_parts(&show, 0).iris - 0.3).abs() < 1e-6);
    }

    #[test]
    fn a_wash_look_gets_the_wash_body_and_hit_box() {
        let head = fixture(Kind::MovingHead, WASH);
        assert!((element_body(&head, Look::Wash).width() - 0.8).abs() < 1e-5);
        assert!((element_body(&head, Look::Spot).width() - 0.64).abs() < 1e-5);
        // The demo's washes are drawn as washes, its spots as spots.
        let demo = Show::demo(std::path::Path::new("x"), std::path::Path::new("x"));
        let t = Transform { origin: Pos2::ZERO, zoom: 100.0 };
        assert!((fixture_rect(&demo, 8, t).width() - 80.0).abs() < 1e-3, "the first wash");
        assert!((fixture_rect(&demo, 0, t).width() - 64.0).abs() < 1e-3, "the first spot");
        assert_eq!(fixture_rect(&demo, 999, t), Rect::NOTHING);
    }
}
