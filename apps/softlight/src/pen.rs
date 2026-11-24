//! The point-by-point drawing tool: click to place points, click the first
//! point again (or Entrée, double-clic, clic droit) to close. Points snap to
//! the points already placed, to the corners and warp points of every
//! surface and to the corners of cut-outs, so shapes join cleanly; Maj
//! keeps the edge horizontal or vertical. A quad closes by itself on the
//! fourth click. The outline being drawn is also shown on the real outputs
//! when "Curseur sur les sorties" is on.
//!
//! Driven by the plan (`canvas`), on the window's thread: `interact` every
//! frame while the tool is on, `draw` every frame. The points placed are
//! kept in stage metres, in `show.aids.draft`.

use egui::{Align2, Key, Painter, Pos2, Rect, Response, Stroke, Ui, Vec2};

use crate::canvas_draw::Transform;
use crate::model::{Focus, PenTarget, Show};
use crate::surfaces::{Cutout, Shape, Surface};
use crate::theme;

/// Snapping distance, in screen points.
const SNAP: f32 = 10.0;

/// Handles clicks and keys while the tool is active.
pub fn interact(ui: &Ui, response: &Response, show: &mut Show, t: Transform) {
    let Some(target) = show.aids.pen else { return };
    if !show.layout_editable() {
        show.aids.cancel_pen();
        return;
    }
    // Keys typed in a text field (renaming a surface) are not for the tool.
    let typing = ui.ctx().egui_wants_keyboard_input();
    let (enter, back, escape, shift) = ui.input(|i| {
        (i.key_pressed(Key::Enter) && !typing, i.key_pressed(Key::Backspace) && !typing, i.key_pressed(Key::Escape), i.modifiers.shift)
    });
    if escape {
        show.aids.cancel_pen();
        return;
    }
    if back {
        show.aids.draft.pop();
    }
    // The second click of a double-click is not added as a point, so
    // finishing here keeps every point placed.
    if enter || response.secondary_clicked() || response.double_clicked() {
        finish(show, target);
        return;
    }
    if !response.clicked() {
        return;
    }
    let Some(pointer) = response.interact_pointer_pos() else { return };
    let draft = &show.aids.draft;
    if draft.len() >= 3 && t.to_screen(draft[0]).distance(pointer) <= SNAP {
        finish(show, target);
        return;
    }
    let point = snap(show, t, pointer, shift);
    show.aids.draft.push(point);
    if target == PenTarget::Quad && show.aids.draft.len() == 4 {
        finish(show, target);
    }
}

/// Where a click lands: on a nearby corner if any, else on the pointer,
/// optionally kept on the horizontal or vertical of the last point.
fn snap(show: &Show, t: Transform, pointer: Pos2, axis_lock: bool) -> Pos2 {
    let near = snap_targets(show).into_iter().map(|p| (p, t.to_screen(p).distance(pointer))).filter(|(_, d)| *d <= SNAP).min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((p, _)) = near {
        return p;
    }
    let mut p = t.to_stage(pointer);
    if axis_lock && let Some(last) = show.aids.draft.last() {
        if (p.x - last.x).abs() > (p.y - last.y).abs() {
            p.y = last.y;
        } else {
            p.x = last.x;
        }
    }
    p
}

/// Corners a new point can snap to.
fn snap_targets(show: &Show) -> Vec<Pos2> {
    let mut points: Vec<Pos2> = show.aids.draft.clone();
    for surface in &show.surfaces {
        points.extend(surface.shape.handles());
        points.extend(surface.warp_points());
        for cutout in &surface.cutouts {
            points.extend(cutout.points.iter().map(|uv| surface.local_to_stage(*uv)));
        }
    }
    points
}

/// Turns the outline into a surface or a cut-out, then leaves the tool.
/// A quad needs its four corners: closing earlier keeps drawing.
fn finish(show: &mut Show, target: PenTarget) {
    if target == PenTarget::Quad && show.aids.draft.len() < 4 {
        return;
    }
    let points = std::mem::take(&mut show.aids.draft);
    show.aids.pen = None;
    if points.len() < 3 {
        return;
    }
    match target {
        PenTarget::Cutout(index) => {
            if let Some(surface) = show.surfaces.get_mut(index) {
                let local = points.iter().map(|p| surface.stage_to_local(*p)).collect();
                surface.cutouts.push(Cutout { points: local });
                show.focus = Focus::Surface(index);
            }
        }
        PenTarget::Quad | PenTarget::Shape => {
            let shape = shape_from(points);
            let name = format!("{} {}", shape.kind_label(), show.surfaces.len() + 1);
            show.add_surface(Surface::new(&name, shape));
        }
    }
}

/// Four points make a quad (corners put in order), three a triangle, more a
/// free shape.
#[must_use]
pub fn shape_from(points: Vec<Pos2>) -> Shape {
    match points.len() {
        3 => Shape::Triangle([points[0], points[1], points[2]]),
        4 => Shape::Quad(quad_corners([points[0], points[1], points[2], points[3]])),
        _ => Shape::Polygon(points),
    }
}

/// Orders four corners top-left, top-right, bottom-right, bottom-left,
/// whatever order they were clicked in.
#[must_use]
pub fn quad_corners(mut c: [Pos2; 4]) -> [Pos2; 4] {
    let center = Pos2::new(c.iter().map(|p| p.x).sum::<f32>() / 4.0, c.iter().map(|p| p.y).sum::<f32>() / 4.0);
    c.sort_by(|a, b| (a.y - center.y).atan2(a.x - center.x).total_cmp(&(b.y - center.y).atan2(b.x - center.x)));
    let first = (0..4).min_by(|i, j| (c[*i].x + c[*i].y).total_cmp(&(c[*j].x + c[*j].y))).unwrap_or(0);
    c.rotate_left(first);
    c
}

/// Draws the outline in progress, the rubber band to the pointer and a hint.
pub fn draw(painter: &Painter, show: &Show, t: Transform, rect: Rect) {
    let Some(target) = show.aids.pen else { return };
    let draft: Vec<Pos2> = show.aids.draft.iter().map(|p| t.to_screen(*p)).collect();
    let stroke = Stroke::new(2.0, theme::ACCENT);
    let mut line = draft.clone();
    if let Some(pointer) = show.aids.pointer {
        line.push(t.to_screen(pointer));
    }
    if line.len() >= 2 {
        painter.add(egui::Shape::line(line, stroke));
    }
    for (i, p) in draft.iter().enumerate() {
        let closing = i == 0 && draft.len() >= 3;
        painter.circle_filled(*p, if closing { 7.0 } else { 4.0 }, theme::ACCENT);
    }
    let what = match target {
        PenTarget::Quad => "Quad : clique ses 4 coins",
        PenTarget::Shape => "Forme libre : clique chaque point, reclique le premier pour fermer",
        PenTarget::Cutout(_) => "Découpe : clique le contour de la partie à ne pas projeter",
    };
    let hint = format!("{what} · Maj : bord droit · Retour arrière : enlever le dernier point · Entrée : fermer · Échap : annuler");
    painter.text(rect.center_bottom() - Vec2::new(0.0, theme::UNIT * 4.0), Align2::CENTER_BOTTOM, hint, theme::small_font(), theme::ACCENT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quad_corners_are_put_in_order() {
        let tl = Pos2::new(0.0, 0.0);
        let tr = Pos2::new(4.0, 0.2);
        let br = Pos2::new(4.2, 3.0);
        let bl = Pos2::new(0.1, 3.1);
        assert_eq!(quad_corners([br, tl, bl, tr]), [tl, tr, br, bl]);
    }

    #[test]
    fn point_counts_choose_the_shape() {
        let p = |x: f32, y: f32| Pos2::new(x, y);
        assert!(matches!(shape_from(vec![p(0.0, 0.0), p(1.0, 0.0), p(0.0, 1.0)]), Shape::Triangle(_)));
        assert!(matches!(shape_from(vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)]), Shape::Quad(_)));
        assert!(matches!(shape_from(vec![p(0.0, 0.0), p(1.0, 0.0), p(2.0, 1.0), p(1.0, 2.0), p(0.0, 1.0)]), Shape::Polygon(_)));
    }
}
