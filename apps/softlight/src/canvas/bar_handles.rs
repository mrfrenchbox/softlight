//! The handles of the one fixed fixture selected on the plan (a LED bar, a
//! tube, a PAR): a square beyond each corner stretches it, the opposite
//! corner staying in place (length and thickness); a round handle beside
//! its long side turns it, by steps of 15° (Alt: freely). Several fixtures
//! selected move together and show no handles. They appear only while the
//! bar may be reshaped (`Show::can_edit_on_plan`: Edit mode, the tab about
//! it, no lock), so Live never shows them.
//!
//! Called by `canvas::canvas` every frame while the Canvas view is shown,
//! on the window's thread: `handle_at` in its hit test, `drag` on each
//! frame of a drag, `draw` and `draw_drag` after the fixtures.

use egui::{Align2, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};

use crate::canvas_draw::{self, OnScreen, Transform};
use crate::edit_rules::PlanItem;
use crate::model::{Focus, Kind, Show, side_signs};
use crate::theme;

/// Distance from the bar's long side to the centre of its turning handle,
/// in screen points.
const TURN_GAP: f32 = 24.0;
/// Radius of the turning handle, in points.
const TURN_RADIUS: f32 = 6.0;
/// How far beyond its corner a corner handle sits, diagonally, in points:
/// the bar itself stays free for moving it.
const CORNER_OUT: f32 = 5.0;
/// Side of a corner handle, in points.
const CORNER_SIDE: f32 = 8.0;
/// Distance at which a handle can be grabbed, in points.
const GRAB: f32 = 7.0;
/// Steps of a turn, in degrees (Alt: none).
const TURN_STEP: f32 = 15.0;

/// A handle of the selected bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarHandle {
    /// A corner (0..4, as `model::Bar::corners`): stretches it.
    Corner(usize),
    /// The round handle beside it: turns it.
    Turn,
}

/// The one fixed fixture whose handles are shown: selected alone while
/// fixtures have the focus, and free to be reshaped.
#[must_use]
pub fn handled(show: &Show) -> Option<usize> {
    if show.focus != Focus::Fixtures || show.selection.len() != 1 {
        return None;
    }
    let index = *show.selection.iter().next()?;
    let fixed = show.elements.get(index).is_some_and(|e| e.kind == Kind::LedBar);
    (fixed && show.can_edit_on_plan(PlanItem::Fixture(index))).then_some(index)
}

/// The way out of corner `k` of `body`, diagonally: a unit vector.
fn outward(body: OnScreen, k: usize) -> Vec2 {
    let (along, across) = side_signs(k);
    (body.axis * along + body.across() * across).normalized()
}

/// Where the handles of `body` are on screen: beyond its four corners, and
/// the turning handle beside its top side (before turning).
fn places(body: OnScreen) -> ([Pos2; 4], Pos2) {
    let corners = body.corners();
    let handles = [0, 1, 2, 3].map(|k| corners[k] + outward(body, k) * CORNER_OUT);
    (handles, body.center - body.across() * (body.half.y + TURN_GAP))
}

/// The handle of the selected bar under `pointer` (screen points), if any:
/// the turning handle first, then the nearest corner.
#[must_use]
pub fn handle_at(show: &Show, t: Transform, pointer: Pos2) -> Option<(usize, BarHandle)> {
    let index = handled(show)?;
    let (corners, turn) = places(canvas_draw::plan_box(show, index, t)?);
    if turn.distance(pointer) <= GRAB {
        return Some((index, BarHandle::Turn));
    }
    (0..4)
        .map(|k| (k, corners[k].distance(pointer)))
        .filter(|(_, d)| *d <= GRAB)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, _)| (index, BarHandle::Corner(k)))
}

/// Moves `handle` of fixture `index` with the pointer (`pointer`, in screen
/// points): a corner stretches the bar, its opposite corner staying; the
/// turning handle turns it towards the pointer, by `TURN_STEP` unless
/// `free` (Alt). Nothing if the bar may not be reshaped now.
pub fn drag(show: &mut Show, (index, handle): (usize, BarHandle), pointer: Pos2, t: Transform, free: bool) {
    if !show.can_edit_on_plan(PlanItem::Fixture(index)) {
        return;
    }
    let look = show.fixture_look(index);
    let Some(element) = show.elements.get_mut(index) else { return };
    match handle {
        BarHandle::Corner(k) => {
            // The handle sits beyond the corner: the corner is that far
            // back from the pointer, so it does not jump when grabbed.
            let body = canvas_draw::element_box(element, look, t);
            let corner = t.to_stage(pointer - outward(body, k) * CORNER_OUT);
            (element.pos, element.bar) = element.bar.with_corner_at(element.pos, k, corner);
        }
        BarHandle::Turn => {
            let toward = t.to_stage(pointer) - element.pos;
            if toward.length() < f32::EPSILON || !toward.is_finite() {
                return;
            }
            // The handle is a quarter turn back from the bar's length.
            let angle = toward.angle().to_degrees() + 90.0;
            let angle = if free { angle } else { crate::model::snapped(angle, TURN_STEP) };
            element.bar = element.bar.turned_to(angle);
        }
    }
}

/// The handles of the selected bar, `hovered` brighter.
pub fn draw(painter: &Painter, show: &Show, t: Transform, hovered: Option<BarHandle>) {
    let Some((index, body)) = handled(show).and_then(|i| Some((i, canvas_draw::plan_box(show, i, t)?))) else { return };
    // Moved by a big timeline: its place on the plan is what is reshaped.
    if show.element_move(index).is_some() {
        let [a, b, c, d] = body.corners();
        painter.extend(egui::Shape::dashed_line(&[a, b, c, d, a], Stroke::new(1.0, theme::ACCENT), 6.0, 4.0));
    }
    let (corners, turn) = places(body);
    let width = |h: BarHandle| if hovered == Some(h) { 2.5 } else { 1.5 };
    let side = body.center - body.across() * body.half.y;
    painter.line_segment([side, turn], Stroke::new(1.0, theme::ACCENT));
    painter.circle_filled(turn, TURN_RADIUS, theme::BG_PANEL);
    painter.circle_stroke(turn, TURN_RADIUS, Stroke::new(width(BarHandle::Turn), theme::ACCENT));
    for (k, corner) in corners.into_iter().enumerate() {
        let grow = if hovered == Some(BarHandle::Corner(k)) { 2.0 } else { 0.0 };
        painter.rect_filled(Rect::from_center_size(corner, Vec2::splat(CORNER_SIDE + grow)), CornerRadius::same(1), theme::ACCENT);
    }
}

/// While a handle is dragged: the bar's angle, or its length and thickness.
pub fn draw_drag(painter: &Painter, show: &Show, t: Transform, (index, handle): (usize, BarHandle)) {
    let Some(element) = show.elements.get(index) else { return };
    let label = match handle {
        BarHandle::Turn => format!("{:.0}°", element.bar.angle),
        BarHandle::Corner(_) => format!("{:.2} × {:.2} m", element.bar.length, element.bar.width),
    };
    let at = element.bar.bounds(element.pos).right_top();
    painter.text(t.to_screen(at) + Vec2::new(10.0, -10.0), Align2::LEFT_BOTTOM, label, theme::small_font(), theme::TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Bar, Mode, Tab};
    use std::path::Path;

    const T: Transform = Transform { origin: Pos2::ZERO, zoom: 100.0 };

    /// The demo with its first bar selected alone, in the Fixes tab.
    fn one_bar() -> (Show, usize) {
        let mut show = Show::demo(Path::new("x"), Path::new("x"));
        let index = show.elements.iter().position(|e| e.kind == Kind::LedBar).unwrap();
        show.tab = Tab::Fixed;
        show.focus = Focus::Fixtures;
        show.selection = std::iter::once(index).collect();
        (show, index)
    }

    fn screen_corner(show: &Show, index: usize, k: usize) -> Pos2 {
        let body = canvas_draw::fixture_box(show, index, T).unwrap();
        places(body).0[k]
    }

    #[test]
    fn only_one_bar_free_to_move_has_handles() {
        let (mut show, index) = one_bar();
        assert_eq!(handled(&show), Some(index));
        show.selection.insert(index + 1);
        assert_eq!(handled(&show), None, "two bars: they only move together");
        let (mut show, _) = one_bar();
        show.mode = Mode::Live;
        assert_eq!(handled(&show), None, "Live keeps the plan as it is");
        let (mut show, index) = one_bar();
        show.elements[index].locked = true;
        assert_eq!(handled(&show), None, "locked");
        let (mut show, _) = one_bar();
        show.tab = Tab::MovingHeads;
        assert_eq!(handled(&show), None, "another tab");
        let (mut show, _) = one_bar();
        let head = show.elements.iter().position(|e| e.kind == Kind::MovingHead).unwrap();
        show.selection = std::iter::once(head).collect();
        show.tab = Tab::MovingHeads;
        assert_eq!(handled(&show), None, "a moving head is round: nothing to turn");
    }

    #[test]
    fn a_corner_and_the_turning_handle_are_found_under_the_pointer() {
        let (show, index) = one_bar();
        let corner = screen_corner(&show, index, 2);
        assert_eq!(handle_at(&show, T, corner + Vec2::new(2.0, 2.0)), Some((index, BarHandle::Corner(2))));
        let center = T.to_screen(show.elements[index].pos);
        let turn = center - Vec2::new(0.0, 11.0 + TURN_GAP);
        assert_eq!(handle_at(&show, T, turn), Some((index, BarHandle::Turn)));
        assert_eq!(handle_at(&show, T, center), None, "the bar itself: moved, not stretched");
    }

    #[test]
    fn dragging_a_corner_stretches_the_bar_from_the_opposite_corner() {
        let (mut show, index) = one_bar();
        let before = show.elements[index].clone();
        let stays = before.bar.corners(before.pos)[0];
        // The bottom-right handle pulled 90 points (0.9 m) to the right.
        let pointer = screen_corner(&show, index, 2) + Vec2::new(90.0, 0.0);
        drag(&mut show, (index, BarHandle::Corner(2)), pointer, T, false);
        let after = &show.elements[index];
        assert!((after.bar.length - 2.0).abs() < 1e-3, "{:?}", after.bar);
        assert!((after.bar.width - before.bar.width).abs() < 1e-3);
        assert!(after.bar.corners(after.pos)[0].distance(stays) < 1e-3, "the opposite corner stays");
    }

    #[test]
    fn the_turning_handle_turns_by_15_degrees_or_freely_with_alt() {
        let (mut show, index) = one_bar();
        let center = T.to_screen(show.elements[index].pos);
        // Pointer to the right of the centre: the handle, above at 0°, has
        // gone a quarter turn clockwise.
        drag(&mut show, (index, BarHandle::Turn), center + Vec2::new(50.0, 0.0), T, false);
        assert!((show.elements[index].bar.angle - 90.0).abs() < 1e-3);
        // 37° from straight up: 30° in steps, 37° with Alt.
        let toward = Vec2::angled((37.0f32 - 90.0).to_radians()) * 50.0;
        drag(&mut show, (index, BarHandle::Turn), center + toward, T, false);
        assert!((show.elements[index].bar.angle - 30.0).abs() < 1e-3, "{}", show.elements[index].bar.angle);
        drag(&mut show, (index, BarHandle::Turn), center + toward, T, true);
        assert!((show.elements[index].bar.angle - 37.0).abs() < 1e-2);
        // The pointer on the centre: nothing to turn towards.
        drag(&mut show, (index, BarHandle::Turn), center, T, false);
        assert!((show.elements[index].bar.angle - 37.0).abs() < 1e-2);
    }

    #[test]
    fn nothing_is_reshaped_in_live() {
        let (mut show, index) = one_bar();
        show.mode = Mode::Live;
        let center = T.to_screen(show.elements[index].pos);
        drag(&mut show, (index, BarHandle::Turn), center + Vec2::new(50.0, 0.0), T, false);
        drag(&mut show, (index, BarHandle::Corner(2)), center + Vec2::new(300.0, 0.0), T, false);
        assert_eq!(show.elements[index].bar, Bar::DEFAULT);
    }
}
