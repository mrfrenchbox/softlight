//! The plan's view: « Tout voir » (the stage and everything placed, even
//! beside it), the zoom limits, the wheel, the trackpad and the grid step.
//! Pure functions of the view rectangle (screen points), the stage size
//! (metres, the show's `Show::stage`) and the show, so they are tested
//! without a window.
//!
//! `canvas::canvas` calls `show_all`, `frame` and `navigate` every frame on
//! the window's thread; `canvas_draw::draw_background` and the plan's
//! toolbar read the grid step and the caption. « Tout voir » and the zoom
//! floor walk every fixture, surface outline and output zone: only when a
//! framing is asked or the zoom changes, never on a still frame. The
//! caption's count of what lies outside the stage (`outside_stage`) walks
//! them every frame, without allocating.

use std::ops::RangeInclusive;

use egui::{Pos2, Rect, Vec2};

use crate::canvas_draw::{self, Transform};
use crate::model::Show;
use crate::theme;

/// Margin around « Tout voir » (and the opening view), in screen points:
/// clears the plan's toolbar and leaves room for the caption.
pub const SHOW_ALL_MARGIN: f32 = theme::UNIT * 6.0;
/// Margin around « Zoomer sur la surface », in screen points.
pub const SURFACE_MARGIN: f32 = theme::UNIT * 8.0;
/// The closest zoom, in screen points per metre (2.5 mm per point), shared
/// by the wheel, the pinch, « Tout voir » and « Zoomer sur la surface ».
pub const CEILING: f32 = 400.0;
/// The farthest zoom anything may reach, in screen points per metre: only
/// a broken file (things placed tens of kilometres away) gets near it.
pub const ABSOLUTE_FLOOR: f32 = 0.001;
/// The wheel always zooms out at least this far (today's old floor).
const FLOOR_AT_MOST: f32 = 10.0;
/// The wheel zooms out until « Tout voir » is this many times smaller: the
/// whole plan then fits in a quarter of the view, in width and in height.
const FLOOR_SHARE: f32 = 4.0;
/// Coordinates beyond this many metres from the stage corner are ignored
/// by « Tout voir »: they can only come from a damaged file.
const FAR: f32 = 100_000.0;
/// Zoom change per scrolled point of a mouse wheel.
const ZOOM_PER_SCROLL: f32 = 0.0015;
/// Grid steps in metres, finest first: 10 cm up to 50 km.
const GRID_STEPS: [f32; 12] = [0.1, 0.5, 1.0, 5.0, 10.0, 50.0, 100.0, 500.0, 1000.0, 5000.0, 10_000.0, 50_000.0];
/// Grid lines are at least this many screen points apart; at today's
/// opening zoom (about 42 points per metre) that keeps a line every metre.
const GRID_SPACING: f32 = 25.0;
/// Most grid lines drawn across one axis, whatever happens: a guard, the
/// spacing already keeps it to the view's size divided by 25 points.
const MAX_GRID_LINES: i64 = 2000;

/// The stage rectangle, in metres from its lointain-jardin corner.
#[must_use]
pub fn stage_rect(stage: Vec2) -> Rect {
    Rect::from_min_size(Pos2::ZERO, stage)
}

/// Whether a stage point can be framed: a number, closer than `FAR`.
fn framable(p: Pos2) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.x.abs() <= FAR && p.y.abs() <= FAR
}

/// What « Tout voir » frames, in stage metres: the stage, every fixture's
/// body, every surface's outline on stage (hidden ones too: they come back
/// in other scenes) and every output zone. Points that are not numbers or
/// are absurdly far are left out, so the view always stays finite.
#[must_use]
pub fn content_bounds(show: &Show, stage: Vec2) -> Rect {
    let mut bounds = stage_rect(stage);
    let mut add = |p: Pos2| {
        if framable(p) {
            bounds.extend_with(p);
        }
    };
    for (index, element) in show.elements.iter().enumerate() {
        let body = canvas_draw::element_body(element, show.fixture_look(index));
        add(body.min);
        add(body.max);
    }
    for surface in &show.surfaces {
        surface.stage_outline().into_iter().for_each(&mut add);
    }
    for output in &show.outputs {
        add(output.region.min);
        add(output.region.max);
    }
    bounds
}

/// A zoom kept between the absolute floor and the ceiling; a value that is
/// not a number becomes the floor.
fn bounded(zoom: f32) -> f32 {
    if zoom.is_nan() { ABSOLUTE_FLOOR } else { zoom.clamp(ABSOLUTE_FLOOR, CEILING) }
}

/// Shows a stage area as large as possible in the view, centred, with a
/// margin in screen points on every side.
#[must_use]
pub fn frame(view: Rect, area: Rect, margin: f32) -> Transform {
    let size = area.size().max(Vec2::splat(0.1));
    let zoom = bounded(((view.width() - margin * 2.0) / size.x).min((view.height() - margin * 2.0) / size.y));
    Transform { origin: view.center() - area.center().to_vec2() * zoom, zoom }
}

/// « Tout voir »: the stage and everything placed, with today's margin.
/// When everything is on the stage, this is the old « Recadrer la vue ».
#[must_use]
pub fn show_all(view: Rect, show: &Show, stage: Vec2) -> Transform {
    frame(view, content_bounds(show, stage), SHOW_ALL_MARGIN)
}

/// The zoom at which the stage alone fills the view: 100 % on the toolbar.
#[must_use]
pub fn stage_fill_zoom(view: Rect, stage: Vec2) -> f32 {
    frame(view, stage_rect(stage), SHOW_ALL_MARGIN).zoom
}

/// The toolbar's zoom: 100 % when the stage fills the view, one decimal
/// below 10 % so far views never read « 0 % ».
#[must_use]
pub fn zoom_label(zoom: f32, fill: f32) -> String {
    let percent = zoom / fill.max(ABSOLUTE_FLOOR) * 100.0;
    if percent < 10.0 { format!("{percent:.1} %") } else { format!("{percent:.0} %") }
}

/// How far the wheel zooms out: until the whole plan (`all`, from
/// `content_bounds`) fits in a quarter of the view in width and in height,
/// and at least as far as the old 10 points per metre.
#[must_use]
pub fn zoom_floor(view: Rect, all: Rect) -> f32 {
    let show_all = frame(view, all, SHOW_ALL_MARGIN).zoom;
    (show_all / FLOOR_SHARE).clamp(ABSOLUTE_FLOOR, FLOOR_AT_MOST)
}

/// The zoom after a wheel or pinch step of `factor`. It stays between the
/// floor and the ceiling, but never snaps back a view a framing put beyond
/// them: from there it can only go back towards the limits.
#[must_use]
pub fn step_zoom(current: f32, factor: f32, floor: f32) -> f32 {
    // max then min, not clamp: clamp panics on a bound that is not a number.
    let next = (current * factor).max(floor.min(current)).min(CEILING.max(current));
    if next.is_finite() { next } else { current }
}

/// Zooms by `factor` around a screen point, which stays over the same
/// stage point.
#[must_use]
pub fn zoom_at(t: Transform, pointer: Pos2, factor: f32, floor: f32) -> Transform {
    let under = t.to_stage(pointer);
    let zoom = step_zoom(t.zoom, factor, floor);
    Transform { origin: pointer - under.to_vec2() * zoom, zoom }
}

/// The scrolls of one frame, by kind of device.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Scrolls {
    /// Scrolls counted in points, summed: a trackpad (or an Apple Magic
    /// Mouse) moving the plan. `None`: none this frame.
    pub points: Option<Vec2>,
    /// Scrolls counted in lines or pages: a mouse wheel, which zooms.
    pub lines: bool,
}

/// Sorts the frame's scroll events by the unit the system gave them.
///
/// On a Mac, a trackpad and a Magic Mouse report precise scrolls (points);
/// a mouse wheel reports notches (lines). So two fingers pan and a wheel
/// zooms. Caveat: a Magic Mouse cannot be told from a trackpad, it pans
/// too; some mouse drivers send precise scrolls and pan as well. On
/// Windows, wheels and touchpads alike arrive as lines (winit), so the
/// wheel zooms as before. A scroll with Ctrl or ⌘ held is a zoom that egui
/// already counts in its zoom factor: it is left out here.
#[must_use]
pub fn sort_scrolls(events: &[egui::Event]) -> Scrolls {
    let mut scrolls = Scrolls::default();
    for event in events {
        if let egui::Event::MouseWheel { unit, delta, modifiers, .. } = event {
            if modifiers.command || modifiers.ctrl {
                continue;
            }
            match unit {
                egui::MouseWheelUnit::Point => scrolls.points = Some(scrolls.points.unwrap_or(Vec2::ZERO) + *delta),
                egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => scrolls.lines = true,
            }
        }
    }
    scrolls
}

/// What navigation keeps from one frame to the next.
#[derive(Debug, Clone, Copy, Default)]
pub struct Navigation {
    /// The last scroll came from a trackpad: the wheel's smoothed scroll,
    /// which goes on for a few frames after the events, does not zoom.
    trackpad: bool,
}

/// Wheel and pinch zoom around the pointer; two fingers on a trackpad,
/// the middle button, or Space + drag pan. `floor` is only computed when
/// the zoom changes. Returns whether the user moved the view.
pub fn navigate(ui: &egui::Ui, response: &egui::Response, nav: &mut Navigation, t: &mut Transform, floor: impl FnOnce() -> f32) -> bool {
    let (scroll, pinch, middle, space, delta, scrolls) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta(), i.pointer.middle_down(), i.key_down(egui::Key::Space), i.pointer.delta(), sort_scrolls(&i.events)));
    if scrolls.points.is_some() {
        nav.trackpad = true;
    } else if scrolls.lines {
        nav.trackpad = false;
    }
    let mut moved = false;
    if let Some(pointer) = response.hover_pos() {
        let wheel = if nav.trackpad { 1.0 } else { (scroll * ZOOM_PER_SCROLL).exp() };
        let factor = pinch * wheel;
        if (factor - 1.0).abs() > f32::EPSILON {
            *t = zoom_at(*t, pointer, factor, floor());
            moved = true;
        }
        if let Some(pan) = scrolls.points.filter(|p| *p != Vec2::ZERO) {
            t.origin += pan;
            moved = true;
        }
    }
    if response.hovered() && (middle || (space && response.dragged())) && delta != Vec2::ZERO {
        t.origin += delta;
        moved = true;
    }
    moved
}

/// The grid at one zoom: light lines every `step` metres, brighter ones
/// every `every` light lines (the next step up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// Metres between two lines.
    pub step: f32,
    /// One line in this many is drawn brighter.
    pub every: i64,
}

/// The finest grid whose lines stay `GRID_SPACING` points apart; `None`
/// when even the widest step would crowd (never a grey fill).
#[must_use]
pub fn grid(zoom: f32) -> Option<Grid> {
    let (step, strong) = GRID_STEPS.iter().zip(GRID_STEPS.iter().skip(1)).find(|(step, _)| **step * zoom >= GRID_SPACING)?;
    let step = *step;
    #[allow(clippy::cast_possible_truncation)] // a ratio of 2 or 5
    let every = (*strong / step).round() as i64;
    Some(Grid { step, every })
}

/// A grid step for people: « 10 cm », « 5 m », « 1 km ».
#[must_use]
pub fn grid_label(grid: Option<Grid>) -> String {
    match grid {
        None => "sans grille".to_owned(),
        Some(Grid { step, .. }) if step < 1.0 => format!("grille {} cm", (step * 100.0).round()),
        Some(Grid { step, .. }) if step < 1000.0 => format!("grille {step} m"),
        Some(Grid { step, .. }) => format!("grille {} km", step / 1000.0),
    }
}

/// How many fixtures, surfaces and output zones do not lie wholly on the
/// stage (a front truss, a side screen, what a smaller stage left out).
/// A surface counts by its shape's bounds, its warp aside.
#[must_use]
pub fn outside_stage(show: &Show, stage: Vec2) -> usize {
    // A hair of tolerance: a shape drawn on the stage edge stays on it.
    let on_stage = stage_rect(stage).expand(1e-3);
    let fixtures = show.elements.iter().enumerate().filter(|(i, e)| !on_stage.contains_rect(canvas_draw::element_body(e, show.fixture_look(*i))));
    let surfaces = show.surfaces.iter().filter(|s| !on_stage.contains_rect(s.shape.bounds()));
    let outputs = show.outputs.iter().filter(|o| !on_stage.contains_rect(o.region));
    fixtures.count() + surfaces.count() + outputs.count()
}

/// The caption under the stage; `outside`: how many things lie outside it.
#[must_use]
pub fn caption(stage: Vec2, grid: Option<Grid>, outside: usize) -> String {
    let beyond = match outside {
        0 => String::new(),
        1 => " · 1 élément hors plateau".to_owned(),
        n => format!(" · {n} éléments hors plateau"),
    };
    format!("Plateau {} × {} m · {} · public en bas · cadres bleus pointillés : zones diffusées par les sorties{beyond}", stage.x, stage.y, grid_label(grid))
}

/// The grid lines to draw across one axis, as multiples of `step`: those
/// between `from` and `to` metres (the part of the stage in view), at most
/// `MAX_GRID_LINES`. Empty when nothing is in view.
#[must_use]
pub fn axis_lines(from: f32, to: f32, step: f32) -> RangeInclusive<i64> {
    let (first, last) = ((from / step).ceil(), (to / step).floor());
    if !(first.is_finite() && last.is_finite()) || last < first {
        #[allow(clippy::reversed_empty_ranges)] // no line, on purpose
        return 1..=0;
    }
    #[allow(clippy::cast_possible_truncation)] // bounded by the stage and the view
    let (first, last) = (first as i64, last as i64);
    first..=last.min(first + MAX_GRID_LINES)
}

#[cfg(test)]
mod tests;
