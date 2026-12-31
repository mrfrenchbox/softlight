//! Drawing of the canvas: the stage and its grid (its step follows the
//! zoom, `canvas/view.rs`), LED bars, moving heads with their beams (the
//! spot or the wash look, from the real type: `Show::fixture_look`),
//! lasers with their fan of rays (`canvas_laser.rs`),
//! selection and hover outlines, the lasso. Surfaces and output
//! frames are drawn by their own modules, bars too (`canvas_bar`, turned
//! as they lie: `model::Bar`). The canvas doubles as a live view: every
//! fixture shows its real output. Zoomed far out, a LED bar becomes one
//! stroke and every fixture stays at least a dot. `OnScreen` is a
//! fixture's body on the screen, turned for a bar: drawing, hit testing
//! and the lasso all use it.
//!
//! The drawing functions are called by `canvas::canvas` every frame while
//! the Canvas view is shown, on the window's thread; every fixture is
//! drawn again each frame. `Transform` and `Scene` also serve the output
//! windows (`output_window`, `output_view`) and the output preview of the
//! inspector (`inspector_output`).

use egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

use crate::canvas::view;
use crate::canvas_bar;
use crate::fixtures::Attribute;
use crate::layers::Layers;
use crate::model::{Element, Kind, Show};
use crate::pixel_map::PixelMap;
use crate::real_types::Look;
use crate::state::Setting;
use crate::theme;

/// The smallest side of a fixture on screen, in points: far out, every
/// fixture stays a dot that can be seen, clicked and lassoed.
const MIN_FIXTURE_POINTS: f32 = 4.0;
/// Radius of fixture bodies, in metres.
const SPOT_RADIUS: f32 = 0.32;
const WASH_RADIUS: f32 = 0.4;
/// Beam length drawn for moving heads, in metres.
const BEAM_LENGTH: f32 = 3.2;
/// The furthest a moving head draws anything from its body, in metres: its
/// longest beam (1.25 times `BEAM_LENGTH`, `draw_beams`), and the pattern of
/// a gobo around its end.
const BEAM_REACH: f32 = BEAM_LENGTH * 1.25 * 1.3;
/// Room kept around a fixture's body for its name, below it and as wide as
/// a long one, in screen points: nothing of it is cut while out of view.
const LABEL_ROOM: Vec2 = Vec2::new(200.0, 32.0);
/// Zoom (pixels per metre) above which fixture names are shown.
const LABEL_ZOOM: f32 = 38.0;
/// Room between a fixture and its outline, in screen points.
const OUTLINE_GAP: f32 = 3.0;
/// Body colour of fixtures.
pub const BODY: Color32 = Color32::from_rgb(0x2A, 0x2C, 0x31);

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

/// The room a fixture takes on the plan, in stage metres: for a bar, the
/// upright rectangle around it once turned (`model::Bar`). A moving head's
/// size follows its look (`Show::fixture_look`): the wash body is wider.
#[must_use]
pub fn element_body(element: &Element, look: Look) -> Rect {
    let size = match (element.kind, look) {
        (Kind::LedBar, _) => return element.bar.bounds(element.pos),
        (Kind::MovingHead, Look::Spot) => Vec2::splat(SPOT_RADIUS * 2.0),
        (Kind::MovingHead, Look::Wash) => Vec2::splat(WASH_RADIUS * 2.0),
    };
    Rect::from_center_size(element.pos, size)
}

/// A fixture's body on the screen: its centre, half its length and
/// thickness, and the direction of its length (a turned bar; to the right
/// for a moving head). Drawing, hit testing, the lasso and outlines all
/// use it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnScreen {
    /// Its centre, in screen points.
    pub center: Pos2,
    /// Half its length (along `axis`) and half its thickness, in points.
    pub half: Vec2,
    /// The direction of its length: a unit vector.
    pub axis: Vec2,
}

impl OnScreen {
    /// The direction across it, a quarter turn clockwise from `axis`.
    #[must_use]
    pub fn across(self) -> Vec2 {
        Vec2::new(-self.axis.y, self.axis.x)
    }

    /// Its four corners, clockwise from the one that is top left before
    /// turning (as `model::Bar::corners`).
    #[must_use]
    pub fn corners(self) -> [Pos2; 4] {
        [0, 1, 2, 3].map(|k| {
            let (along, across) = crate::model::side_signs(k);
            self.center + self.axis * (along * self.half.x) + self.across() * (across * self.half.y)
        })
    }

    /// The upright rectangle around it.
    #[must_use]
    pub fn bounds(self) -> Rect {
        Rect::from_points(&self.corners())
    }

    /// A screen point in its own frame: how far along its length and
    /// across it from its centre.
    #[must_use]
    pub fn local(self, p: Pos2) -> Vec2 {
        let d = p - self.center;
        Vec2::new(d.dot(self.axis), d.dot(self.across()))
    }

    /// Whether `p` is on it, `margin` points around it included, and at
    /// least `least` points across on each side, however thin it is.
    #[must_use]
    pub fn reaches(self, p: Pos2, margin: f32, least: f32) -> bool {
        let local = self.local(p);
        let reach = (self.half + Vec2::splat(margin)).max(Vec2::splat(least / 2.0));
        local.x.abs() <= reach.x && local.y.abs() <= reach.y
    }

    /// Whether it touches the upright rectangle `area` (separating axes:
    /// they touch unless one of the four sides' directions sets them apart).
    #[must_use]
    pub fn touches(self, area: Rect) -> bool {
        let mine = self.corners();
        let theirs = [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom()];
        let span = |points: &[Pos2; 4], n: Vec2| {
            points.iter().map(|p| p.to_vec2().dot(n)).fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
        };
        [Vec2::X, Vec2::Y, self.axis, self.across()].into_iter().all(|n| {
            let (a, b) = (span(&mine, n), span(&theirs, n));
            a.0 <= b.1 && b.0 <= a.1
        })
    }
}

/// An element's body on the screen: its real size, turned for a bar, but
/// never under `MIN_FIXTURE_POINTS` on a side, so a fixture far out stays
/// a dot that can be seen and clicked.
#[must_use]
pub fn element_box(element: &Element, look: Look, t: Transform) -> OnScreen {
    let (size, axis) = match element.kind {
        Kind::LedBar => (element.bar.size(), element.bar.axis()),
        Kind::MovingHead => (element_body(element, look).size(), Vec2::X),
    };
    let size = (size * t.zoom).max(Vec2::splat(MIN_FIXTURE_POINTS));
    OnScreen { center: t.to_screen(element.pos), half: size / 2.0, axis }
}

/// Screen-space rectangle an element occupies, upright around its body
/// (`element_box`): for knowing whether it is in view and where its name
/// goes.
#[must_use]
pub fn element_rect(element: &Element, look: Look, t: Transform) -> Rect {
    element_box(element, look, t).bounds()
}

/// `element_box` of the show's fixture `index` where it is now (nothing if
/// there is none).
#[must_use]
pub fn fixture_box(show: &Show, index: usize, t: Transform) -> Option<OnScreen> {
    show.element_out(index).map(|e| element_box(&e, show.fixture_look(index), t))
}

/// The same at its place on the plan, where a hand reshapes it.
#[must_use]
pub fn plan_box(show: &Show, index: usize, t: Transform) -> Option<OnScreen> {
    show.elements.get(index).map(|e| element_box(e, show.fixture_look(index), t))
}

/// Whether a fixture whose body is at `rect` (on screen, at `zoom` points
/// per metre) can be seen in `view`: its body, its outline and its name,
/// and for a moving head its beams, which reach beyond.
#[must_use]
fn in_view(view: Rect, rect: Rect, kind: Kind, zoom: f32) -> bool {
    let beams = if kind == Kind::MovingHead { BEAM_REACH * zoom } else { 0.0 };
    view.intersects(rect.expand(beams).expand2(LABEL_ROOM))
}

/// One fixture (`index` in `show.elements`) as it is out now: body,
/// beams, its outline for `hl`, and its name when zoomed in enough. Nothing
/// is worked out for one outside the view: a pixel-mapped bar asks the
/// picture for each of its pixels. `pixels`: the canvas pictures, what it
/// asks (`PixelMap::fixture_color`), the very function its DMX is made with
/// (`patch_bridge/light.rs`): what is drawn is what is sent.
pub fn draw_element(painter: &Painter, scene: &Scene<'_>, pixels: &PixelMap<'_>, index: usize, hl: Highlight) {
    let Some(element) = scene.show.element_out(index) else { return };
    let element = element.as_ref();
    let look = scene.show.fixture_look(index);
    let rect = element_rect(element, look, scene.t);
    // A laser's rays reach as far as a moving head's beams.
    let laser = scene.show.is_laser(index);
    if !in_view(painter.clip_rect(), rect, if laser { Kind::MovingHead } else { element.kind }, scene.t.zoom) {
        return;
    }
    let level = scene.show.fixture_level(index);
    let body = element_box(element, look, scene.t);
    match (element.kind, look) {
        _ if laser => crate::canvas_laser::draw_laser(painter, scene, pixels, (index, element), body, level * strobe_gate(scene.show, scene.time, index)),
        (Kind::LedBar, _) => canvas_bar::draw_bar(painter, scene, pixels, (index, element), body, level * strobe_gate(scene.show, scene.time, index)),
        (Kind::MovingHead, Look::Spot) => draw_spot(painter, scene, pixels, (index, element), rect, level),
        (Kind::MovingHead, Look::Wash) => draw_wash(painter, scene, pixels, (index, element), rect, level),
    }
    draw_outline(painter, element.kind == Kind::MovingHead, body, hl, scene.time);
    if hl.selected && element.kind == Kind::LedBar {
        canvas_bar::draw_first_pixel(painter, scene, (index, element), body);
    }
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

/// A moving head with the spot look: small body, its beams. `rect`: its
/// `element_rect`.
fn draw_spot(painter: &Painter, scene: &Scene<'_>, map: &PixelMap<'_>, (index, e): (usize, &Element), rect: Rect, level: f32) {
    let center = scene.t.to_screen(e.pos);
    let color = map.fixture_color(index, e.pos);
    let level = level * strobe_gate(scene.show, scene.time, index);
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
pub struct BeamParts {
    /// 1 = open. An iris nothing sets is drawn open: its direction (0 open
    /// or closed) depends on the fixture, unknown until channel ranges
    /// are read.
    pub iris: f32,
    /// Diffusion, 0..1.
    pub frost: f32,
    /// The beam split in three.
    pub prism: bool,
    /// The gobo wheel, 0 for none.
    pub gobo: f32,
}

/// What `draw_beams` draws of fixture `index`; the 3D view too
/// (`view_3d/room.rs`).
#[must_use]
pub fn beam_parts(show: &Show, index: usize) -> BeamParts {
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
    // Pan and tilt where the head's motor is, not where the DMX asks it.
    let angle = -std::f32::consts::FRAC_PI_2 + (show.drawn_attr(index, Attribute::Pan) - 0.5) * 2.6;
    let length = BEAM_LENGTH * (0.35 + show.drawn_attr(index, Attribute::Tilt) * 0.9) * scene.t.zoom;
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

/// 1 or 0: strobe chops the light at the rate the fixture's shutter gives
/// (`Show::plan_strobe`: a patched fixture's real flashes per second), at
/// `time` on egui's clock.
#[must_use]
pub fn strobe_gate(show: &Show, time: f64, index: usize) -> f32 {
    let rate = match show.plan_strobe(index) {
        crate::real_types::Flash::Steady => return 1.0,
        crate::real_types::Flash::Dark => return 0.0,
        crate::real_types::Flash::Rate(hz) => f64::from(hz),
    };
    if (time * rate).fract() < 0.3 { 1.0 } else { 0.0 }
}

/// A moving head with the wash look: wider body and a soft halo around it.
/// `rect`: its `element_rect`.
fn draw_wash(painter: &Painter, scene: &Scene<'_>, map: &PixelMap<'_>, (index, e): (usize, &Element), rect: Rect, level: f32) {
    // The body's radius, at least a visible dot (`element_rect`).
    let radius = rect.width() / 2.0;
    let center = scene.t.to_screen(e.pos);
    let color = map.fixture_color(index, e.pos);
    let level = level * strobe_gate(scene.show, scene.time, index);
    if level > 0.01 {
        draw_beams(painter, scene, index, center, theme::dim(color, level));
        painter.circle_filled(center, radius * 1.6, theme::dim(color, level).gamma_multiply(0.18));
    }
    painter.circle_filled(center, radius, BODY);
    painter.circle_filled(center, radius * 0.7, theme::dim(color, level.max(0.08)));
}

/// The outline `hl` asks for around a fixture's `body` (`element_box`):
/// round for a moving head, along the bar for a bar.
fn draw_outline(painter: &Painter, round: bool, body: OnScreen, hl: Highlight, time: f64) {
    let body = OnScreen { half: body.half + Vec2::splat(OUTLINE_GAP), ..body };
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
        painter.circle_stroke(body.center, body.half.x, stroke);
    } else {
        painter.add(Shape::closed_line(body.corners().to_vec(), stroke));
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
        Element { name: "Projecteur".to_owned(), kind, profile, group: None, pos: Pos2::new(10.0, 6.0), address: "—".to_owned(), locked: false, fixture: None, bar: crate::model::Bar::DEFAULT, laser: None, mount: crate::model::Mount::DEFAULT }
    }

    #[test]
    fn a_turned_bar_is_hit_and_lassoed_along_itself() {
        // A 1.1 m bar at 45°, 100 points per metre, centred at (1000, 600).
        let mut bar = fixture(Kind::LedBar, BAR);
        bar.bar = crate::model::Bar::DEFAULT.turned_to(45.0);
        let t = Transform { origin: Pos2::ZERO, zoom: 100.0 };
        let body = element_box(&bar, Look::Wash, t);
        let along = Vec2::new(1.0, 1.0).normalized();
        assert!(body.reaches(body.center + along * 50.0, 0.0, 0.0), "on the bar, towards its end");
        assert!(!body.reaches(body.center + Vec2::new(50.0, -50.0) * 0.5, 4.0, 16.0), "beside it, in its upright rectangle");
        assert!(body.reaches(body.center + body.across() * 14.0, 4.0, 16.0), "11 + 4 points across");
        // The lasso: an empty corner of the upright rectangle does not catch it.
        let corner = Rect::from_min_size(body.bounds().min, Vec2::splat(6.0));
        assert!(body.bounds().intersects(corner) && !body.touches(corner));
        assert!(body.touches(Rect::from_center_size(body.center, Vec2::splat(4.0))));
        assert!(body.touches(Rect::from_min_size(body.center + along * 50.0, Vec2::splat(30.0))), "its end");
    }

    #[test]
    fn only_what_can_be_seen_is_drawn() {
        let view = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let at = |x: f32, y: f32| Rect::from_center_size(Pos2::new(x, y), Vec2::new(50.0, 10.0));
        assert!(in_view(view, at(400.0, 300.0), Kind::LedBar, 40.0));
        assert!(in_view(view, at(-20.0, 300.0), Kind::LedBar, 40.0), "half in");
        assert!(in_view(view, at(-150.0, 300.0), Kind::LedBar, 40.0), "its name may show");
        assert!(in_view(view, at(400.0, -20.0), Kind::LedBar, 40.0), "its name is below it");
        assert!(!in_view(view, at(-300.0, 300.0), Kind::LedBar, 40.0));
        assert!(!in_view(view, at(400.0, 700.0), Kind::LedBar, 40.0));
        // A moving head's beams reach beyond its body: 5.2 m, so 208 points
        // at 40 per metre, 1040 at 200.
        assert!(in_view(view, at(400.0, 790.0), Kind::MovingHead, 40.0));
        assert!(!in_view(view, at(400.0, 860.0), Kind::MovingHead, 40.0));
        assert!(in_view(view, at(400.0, 1600.0), Kind::MovingHead, 200.0));
        assert!(!in_view(view, at(400.0, 1700.0), Kind::MovingHead, 200.0));
        // The gobo's pattern too: 0.33 × 0.78 of the beam beyond its end.
        const { assert!(BEAM_REACH >= BEAM_LENGTH * 1.25 * 1.26) };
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
        sl_show::FixtureType { manufacturer: "Test".to_owned(), name: "T".to_owned(), modes: vec![mode("M", &layout)], wheels: Vec::new() }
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
        let width = |i: usize| fixture_box(&demo, i, t).map(|b| b.half.x * 2.0);
        assert!((width(8).unwrap() - 80.0).abs() < 1e-3, "the first wash");
        assert!((width(0).unwrap() - 64.0).abs() < 1e-3, "the first spot");
        assert_eq!(fixture_box(&demo, 999, t), None);
    }
}
