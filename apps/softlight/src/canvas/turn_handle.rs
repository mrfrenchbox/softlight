//! The round handle that turns what is selected on the plan, by steps of
//! 15° (Alt: freely): beside a bar (`bar_handles.rs`), and above the
//! surface or the mask selected, with its angle. A surface turns around its
//! middle, with its picture, its holes and its fine warp
//! (`surfaces/turn.rs`).
//!
//! A surface's handle turns with it, so it is always on the way up from its
//! middle. When that place is out of the view or under the toolbar (a mask
//! over a whole projector often is), it comes back towards the middle until
//! it can be seen and grabbed; a surface whose middle is out of the view
//! may show none: « Tourner » in the inspector stays. Shown only while the
//! surface may be reshaped (`Show::can_edit_on_plan`), so never in Live nor
//! when it is locked.
//!
//! Called by `canvas::canvas` every frame while the Canvas view is shown,
//! on the window's thread: `handle_at` in its hit test, `drag` on each
//! frame of a drag, `draw` after the fixtures.

use egui::{CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};

use crate::canvas_draw::Transform;
use crate::edit_rules::PlanItem;
use crate::layers::surface_visible;
use crate::model::{Focus, Show, normalized, snapped};
use crate::surfaces::Surface;
use crate::theme;

/// Distance from what it turns to the middle of the handle, in screen
/// points.
pub(super) const GAP: f32 = 24.0;
/// Radius of the handle, in points.
const RADIUS: f32 = 6.0;
/// Distance at which it can be grabbed, in points.
pub(super) const GRAB: f32 = 7.0;
/// Room kept between the handle's middle and the view's edges or the
/// toolbar, in points.
const ROOM: f32 = RADIUS + 4.0;
/// From the handle's middle to its angle written beside it, in points.
const LABEL_AWAY: f32 = RADIUS + 6.0;
/// Room around the angle, in points.
const LABEL_PADDING: Vec2 = Vec2::new(4.0, 1.0);
/// Steps of a turn, in degrees (Alt: none).
const STEP: f32 = 15.0;

/// The angle that brings the handle of something around `middle` towards
/// `pointer`, by steps unless `free` (Alt); none on the middle itself.
pub(super) fn angle_toward(middle: Pos2, pointer: Pos2, free: bool) -> Option<f32> {
    let toward = pointer - middle;
    if toward.length() < f32::EPSILON || !toward.is_finite() {
        return None;
    }
    // At 0° the handle is above: a quarter turn back from the right.
    let angle = toward.angle().to_degrees() + 90.0;
    Some(if free { normalized(angle) } else { snapped(angle, STEP) })
}

/// The handle at `at` and its line from the edge of what it turns, brighter
/// under the pointer.
pub(super) fn draw_round(painter: &Painter, edge: Pos2, at: Pos2, hovered: bool) {
    painter.line_segment([edge, at], Stroke::new(1.0, theme::ACCENT));
    painter.circle_filled(at, RADIUS, theme::BG_PANEL);
    painter.circle_stroke(at, RADIUS, Stroke::new(if hovered { 2.5 } else { 1.5 }, theme::ACCENT));
}

/// The surface whose handle is shown: the one selected, seen on the plan
/// and free to be reshaped.
fn handled(show: &Show) -> Option<(usize, &Surface)> {
    let Focus::Surface(index) = show.focus else { return None };
    let surface = show.surfaces.get(index)?;
    (surface_visible(show, index) && show.can_edit_on_plan(PlanItem::Surface(index))).then_some((index, surface))
}

/// From where to where the line leaving `from` towards `way` crosses
/// `area`, as distances along it: nowhere when the first is the greater.
fn crossing(area: Rect, from: Pos2, way: Vec2) -> (f32, f32) {
    let (a, b) = ((area.min - from) / way, (area.max - from) / way);
    (a.min(b).max_elem(), a.max(b).min_elem())
}

/// Where the handle of `surface` is in `view` (screen points), and where
/// its line starts: on the outline, above its middle.
fn place(surface: &Surface, t: Transform, view: Rect) -> Option<[Pos2; 2]> {
    let around = surface.around();
    let (middle, up) = (t.to_screen(around.middle()), around.up());
    let top = around.size().y / 2.0;
    let mut reach = top * t.zoom + GAP;
    let (enters, leaves) = crossing(view.shrink(ROOM), middle, up);
    reach = reach.min(leaves);
    let (below, beyond) = crossing(super::toolbar_area(view).expand(ROOM), middle, up);
    if (below..beyond).contains(&reach) {
        reach = below;
    }
    // Nearer to the middle, a small gesture would turn it by a lot.
    let shown = reach >= enters.max(GAP);
    shown.then(|| [middle + up * edge_above(surface).unwrap_or(top) * t.zoom, middle + up * reach])
}

/// How far above its middle, in metres, the outline of `surface` is; none
/// when nothing of it is there (the gap of a « U »).
fn edge_above(surface: &Surface) -> Option<f32> {
    let around = surface.around();
    let outline: Vec<Vec2> = surface.stage_outline().into_iter().map(|p| around.offset(p)).collect();
    let next = outline.iter().cycle().skip(1);
    let crossed = outline.iter().zip(next).filter(|(a, b)| (a.x < 0.0) != (b.x < 0.0)).map(|(a, b)| -(a.y + (b.y - a.y) * a.x / (a.x - b.x)));
    crossed.filter(|above| *above > 0.0).reduce(f32::max)
}

/// The surface whose handle is under `pointer` (screen points), if any.
pub(super) fn handle_at(show: &Show, t: Transform, view: Rect, pointer: Pos2) -> Option<usize> {
    let (index, surface) = handled(show)?;
    let [_, at] = place(surface, t, view)?;
    (at.distance(pointer) <= GRAB).then_some(index)
}

/// Turns surface `index` so that its handle goes towards `pointer` (screen
/// points), by steps unless `free` (Alt). Nothing if it may not be reshaped
/// now.
pub(super) fn drag(show: &mut Show, index: usize, pointer: Pos2, t: Transform, free: bool) {
    let middle = show.surfaces.get(index).filter(|_| show.can_edit_on_plan(PlanItem::Surface(index))).map(|s| s.around().middle());
    if let Some(angle) = middle.and_then(|middle| angle_toward(middle, t.to_stage(pointer), free)) {
        show.turn_surface(index, angle);
    }
}

/// An angle as it is read beside the handle: -0.3° is « 0° », not « -0° ».
fn written(angle: f32) -> String {
    format!("{}°", angle.round() + 0.0)
}

/// The handle of the surface selected and its angle, `hovered` brighter.
pub(super) fn draw(painter: &Painter, show: &Show, t: Transform, view: Rect, hovered: bool) {
    let Some((_, surface)) = handled(show) else { return };
    let Some([edge, at]) = place(surface, t, view) else { return };
    draw_round(painter, edge, at, hovered);
    // Away from the surface while the view has room there, on a background:
    // a picture may play under it.
    let angle = painter.layout_no_wrap(written(surface.turn), theme::small_font(), theme::TEXT);
    let size = angle.size() + LABEL_PADDING * 2.0;
    let (left, right) = (at.x - LABEL_AWAY - size.x, at.x + LABEL_AWAY);
    let to_the_right = if at.x < edge.x { left < view.left() } else { right + size.x <= view.right() };
    let label = Rect::from_min_size(Pos2::new(if to_the_right { right } else { left }, at.y - size.y / 2.0), size);
    painter.rect_filled(label, CornerRadius::same(2), theme::BG_PANEL);
    painter.galley(label.min + LABEL_PADDING, angle, theme::TEXT);
}

#[cfg(test)]
mod tests;
