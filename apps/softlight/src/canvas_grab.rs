//! Grabbing and placing corners precisely on the plan: large grab areas,
//! corners of any surface reachable without selecting it first, a hint of
//! what is under the pointer, a magnet to other corners and to the corners
//! and centres of output zones (with alignment guides), a fine mode, and
//! arrow keys to nudge.
//!
//! Called by `canvas::canvas` every frame while the Canvas view is shown,
//! on the window's thread: `corner_at` in its hit test, `nudge`, the two
//! drawings, and `snap` on each frame of a drag (it lists every snap point
//! of the show again: cheap for a show's few hundred points).
//! `GRAB_RADIUS` also sizes the grab areas of `surface_draw`.

use egui::{Align2, Color32, Key, Painter, Pos2, Stroke, Ui, Vec2};

use crate::canvas_draw::Transform;
use crate::layers::surface_visible;
use crate::model::Show;
use crate::theme;

/// Distance at which a corner can be grabbed, in screen points.
pub const GRAB_RADIUS: f32 = 12.0;
/// Distance at which a dragged corner snaps to another point.
const SNAP_RADIUS: f32 = 10.0;
/// Distance at which it aligns with another point's x or y.
const ALIGN_RADIUS: f32 = 6.0;
/// Share of the pointer's movement applied in fine mode (Ctrl).
pub const FINE: f32 = 0.2;
/// Arrow-key step, in screen points (Shift: ten times more).
const NUDGE: f32 = 1.0;
const NUDGE_BIG: f32 = 10.0;
/// Colour of snapping guides.
const GUIDE: Color32 = Color32::from_rgb(0x4C, 0xFF, 0xB4);

/// A point being placed: a corner, a cut-out point or a warp point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grab {
    /// A handle of a surface's shape: surface (index in `show.surfaces`),
    /// handle (index in `shape.handles()`).
    Corner(usize, usize),
    /// A point of a cut-out: surface, cut-out (index in `cutouts`), point
    /// (index in its `points`, kept in the surface's own 0..1 frame).
    Cutout(usize, usize, usize),
    /// A point of the fine warp grid: surface, point (index in
    /// `warp_points()`).
    Warp(usize, usize),
}

impl Grab {
    /// The surface the point belongs to: index in `show.surfaces`.
    #[must_use]
    pub const fn surface(self) -> usize {
        match self {
            Self::Corner(s, _) | Self::Cutout(s, _, _) | Self::Warp(s, _) => s,
        }
    }

    /// Where the point is now, on the plan.
    #[must_use]
    pub fn position(self, show: &Show) -> Option<Pos2> {
        let surface = show.surfaces.get(self.surface())?;
        match self {
            Self::Corner(_, h) => surface.shape.handles().get(h).copied(),
            Self::Cutout(_, c, p) => surface.cutouts.get(c).and_then(|c| c.points.get(p)).map(|uv| surface.local_to_stage(*uv)),
            Self::Warp(_, p) => surface.warp_points().get(p).copied(),
        }
    }

    /// Moves the point to a plan position; a locked surface (or one in a
    /// locked group) stays as it is.
    pub fn place(self, show: &mut Show, to: Pos2) {
        if show.is_locked(crate::edit_rules::PlanItem::Surface(self.surface())) {
            return;
        }
        let Some(surface) = show.surfaces.get_mut(self.surface()) else { return };
        match self {
            Self::Corner(_, h) => surface.shape.set_handle(h, to),
            Self::Cutout(_, c, p) => {
                let uv = surface.stage_to_local(to).clamp(Pos2::new(-0.5, -0.5), Pos2::new(1.5, 1.5));
                if let Some(point) = surface.cutouts.get_mut(c).and_then(|c| c.points.get_mut(p)) {
                    *point = uv;
                }
            }
            Self::Warp(_, p) => surface.set_warp_point(p, to),
        }
    }
}

/// The corner of any visible, unlocked surface nearest the pointer,
/// topmost surfaces first, so a corner can be grabbed without selecting
/// its surface first. Only surfaces the open tab lets move (Edit mode).
/// Returns (surface, handle), as in `Grab::Corner`.
#[must_use]
pub fn corner_at(show: &Show, t: Transform, pointer: Pos2) -> Option<(usize, usize)> {
    (0..show.surfaces.len())
        .rev()
        .filter(|i| surface_visible(show, *i) && show.can_edit_on_plan(crate::edit_rules::PlanItem::Surface(*i)))
        .flat_map(|i| show.surfaces[i].shape.handles().into_iter().enumerate().map(move |(h, p)| (i, h, p)))
        .map(|(i, h, p)| (i, h, t.to_screen(p).distance(pointer)))
        .filter(|(_, _, d)| *d <= GRAB_RADIUS)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(i, h, _)| (i, h))
}

/// Where a dragged point lands, and the guides to show.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snap {
    /// Where the point lands, on the plan (stage metres).
    pub point: Pos2,
    /// Lines (on the plan) the point snapped to.
    pub guides: Vec<[Pos2; 2]>,
}

/// Snaps `target` to the nearest other snap point (`snap_points`: of any
/// surface, its own too, or of an output zone), or else aligns it with
/// one horizontally or vertically. Distances are measured on screen, so
/// the magnet feels the same at every zoom.
#[must_use]
pub fn snap(show: &Show, moving: Grab, target: Pos2, t: Transform) -> Snap {
    let own = moving.position(show);
    let candidates: Vec<Pos2> = snap_points(show).into_iter().filter(|p| Some(*p) != own).collect();
    let screen = t.to_screen(target);
    if let Some(p) = candidates.iter().copied().filter(|p| t.to_screen(*p).distance(screen) <= SNAP_RADIUS).min_by(|a, b| t.to_screen(*a).distance(screen).total_cmp(&t.to_screen(*b).distance(screen))) {
        return Snap { point: p, guides: vec![[p, p]] };
    }
    let mut point = target;
    let mut guides = Vec::new();
    let near_x = candidates.iter().filter(|p| ((p.x - target.x) * t.zoom).abs() <= ALIGN_RADIUS).min_by(|a, b| (a.x - target.x).abs().total_cmp(&(b.x - target.x).abs()));
    if let Some(p) = near_x {
        point.x = p.x;
        guides.push([*p, point]);
    }
    let near_y = candidates.iter().filter(|p| ((p.y - target.y) * t.zoom).abs() <= ALIGN_RADIUS).min_by(|a, b| (a.y - target.y).abs().total_cmp(&(b.y - target.y).abs()));
    if let Some(p) = near_y {
        point.y = p.y;
        guides.push([*p, point]);
    }
    Snap { point, guides }
}

/// Every point a corner can snap to: corners of surfaces (and of their
/// fine warp), and the corners and centre of output zones.
fn snap_points(show: &Show) -> Vec<Pos2> {
    let mut points = Vec::new();
    for surface in &show.surfaces {
        points.extend(surface.shape.handles());
        points.extend(surface.warp_points());
    }
    for output in &show.outputs {
        let r = output.region;
        points.extend([r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.center()]);
    }
    points
}

/// Arrow keys move the chosen point by one screen point (Shift: ten), or
/// the whole surface when no point is chosen. Returns whether it moved.
pub fn nudge(ui: &Ui, show: &mut Show, active: Option<Grab>, surface: Option<usize>, t: Transform) -> bool {
    if ui.ctx().egui_wants_keyboard_input() || !show.layout_editable() {
        return false;
    }
    let (dx, dy, big) = ui.input(|i| {
        let axis = |minus: Key, plus: Key| f32::from(u8::from(i.key_pressed(plus))) - f32::from(u8::from(i.key_pressed(minus)));
        (axis(Key::ArrowLeft, Key::ArrowRight), axis(Key::ArrowUp, Key::ArrowDown), i.modifiers.shift)
    });
    if dx == 0.0 && dy == 0.0 {
        return false;
    }
    let step = Vec2::new(dx, dy) * if big { NUDGE_BIG } else { NUDGE } / t.zoom;
    let Some(index) = surface.filter(|i| show.can_edit_on_plan(crate::edit_rules::PlanItem::Surface(*i))) else { return false };
    match active.filter(|g| g.surface() == index) {
        Some(grab) => {
            if let Some(p) = grab.position(show) {
                grab.place(show, p + step);
            }
        }
        None => {
            if let Some(s) = show.surfaces.get_mut(index) {
                s.shape.translate(step);
            }
        }
    }
    true
}

/// A ring on the point under the pointer, and the corners of the surface
/// it belongs to when that surface is not selected.
pub fn draw_hover(painter: &Painter, show: &Show, t: Transform, hover: Option<Grab>, selected: Option<usize>) {
    let Some(grab) = hover else { return };
    if Some(grab.surface()) != selected
        && let Some(surface) = show.surfaces.get(grab.surface())
    {
        for corner in surface.shape.handles() {
            painter.circle_stroke(t.to_screen(corner), 5.0, Stroke::new(1.5, theme::dim(theme::ACCENT, 0.6)));
        }
    }
    if let Some(p) = grab.position(show) {
        let c = t.to_screen(p);
        painter.circle_filled(c, 8.0, theme::dim(theme::ACCENT, 0.25));
        painter.circle_stroke(c, 8.0, Stroke::new(2.0, theme::ACCENT));
    }
}

/// While a point is dragged: snapping guides and its position in metres.
pub fn draw_drag(painter: &Painter, t: Transform, at: Pos2, guides: &[[Pos2; 2]]) {
    for [a, b] in guides {
        let (a, b) = (t.to_screen(*a), t.to_screen(*b));
        if a.distance(b) < 1.0 {
            painter.circle_stroke(a, SNAP_RADIUS, Stroke::new(1.5, GUIDE));
        } else {
            painter.extend(egui::Shape::dashed_line(&[a, b], Stroke::new(1.0, GUIDE), 4.0, 3.0));
        }
    }
    let label = format!("x {:.3} m · y {:.3} m", at.x, at.y);
    painter.text(t.to_screen(at) + Vec2::new(14.0, -14.0), Align2::LEFT_BOTTOM, label, theme::small_font(), theme::TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surfaces::{Shape, Surface};
    use std::path::Path;

    fn show_with_two_quads() -> Show {
        let mut show = Show::demo(Path::new("does-not-exist"), Path::new("does-not-exist"));
        let quad = |x: f32| Shape::Quad([Pos2::new(x, 0.0), Pos2::new(x + 1.0, 0.0), Pos2::new(x + 1.0, 1.0), Pos2::new(x, 1.0)]);
        show.surfaces = vec![Surface::new("A", quad(0.0)), Surface::new("B", quad(3.0))];
        show.outputs.clear();
        show
    }

    const T: Transform = Transform { origin: Pos2::ZERO, zoom: 100.0 };

    #[test]
    fn a_corner_of_an_unselected_surface_can_be_grabbed() {
        let show = show_with_two_quads();
        assert_eq!(corner_at(&show, T, Pos2::new(305.0, 98.0)), Some((1, 3)));
        assert_eq!(corner_at(&show, T, Pos2::new(200.0, 50.0)), None);
    }

    #[test]
    fn a_dragged_corner_snaps_to_a_nearby_corner() {
        let show = show_with_two_quads();
        let snapped = snap(&show, Grab::Corner(0, 1), Pos2::new(2.95, 0.04), T);
        assert_eq!(snapped.point, Pos2::new(3.0, 0.0));
    }

    #[test]
    fn a_dragged_corner_aligns_with_another_corners_height() {
        let show = show_with_two_quads();
        let snapped = snap(&show, Grab::Corner(0, 2), Pos2::new(2.0, 1.03), T);
        assert!((snapped.point.y - 1.0).abs() < 1e-6);
        assert!((snapped.point.x - 2.0).abs() < 1e-6);
        assert_eq!(snapped.guides.len(), 1);
    }
}
