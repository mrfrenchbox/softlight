//! Drawing an output's picture bent by its keystone, in true perspective.
//!
//! egui draws flat triangles: a corner moved by the keystone needs the
//! picture laid in perspective (a homography, `warp::Homography`), which a
//! triangle only follows at its corners. So every textured or shaded mesh
//! is first cut to the picture (`clip`), then cut into smaller triangles
//! until each one lies within `TOLERANCE` of the true perspective, and only
//! then are its corners moved. The cut is the same for the whole mesh
//! (every triangle split the same number of times, each edge at its exact
//! middle), so two triangles sharing an edge share its points too and no
//! crack opens between them. Flat-coloured shapes need no cut: a rectangle
//! stays a four-sided shape and a line stays straight in perspective, so
//! only their points move (`Sink`).
//!
//! `Sink` is where an output view draws: straight onto the painter
//! (clipped to the picture, as before the keystone existed) or through
//! the keystone. Used by `output_view` once per frame and view, on the
//! window's thread. The work grows with the picture's bend. Measured on an
//! optimised build, for a view with a full-frame surface and eight others:
//! 0.04 ms flat; 1.5 ms with both top corners moved in by a quarter of the
//! width, 1.9 ms with four soft edges as well (kept from frame to frame,
//! `output_view/soft_edges`), 3 ms while a corner is being dragged. It is capped at `SURFACE_BUDGET` triangles per view,
//! beyond which the picture is drawn slightly less exactly rather than
//! slower; the soft edges have triangles of their own. Nothing is cut when
//! the keystone is flat.

use std::sync::Arc;

use egui::epaint::Vertex;
use egui::{Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use crate::warp::Homography;

/// Largest distance between a drawn point and its place in true
/// perspective, in points (a fifth of a pixel on most screens).
const TOLERANCE: f32 = 0.2;
/// Most times a triangle is cut in four.
const MAX_LEVEL: u32 = 6;
/// Most triangles the surfaces of one view take through the keystone.
pub const SURFACE_BUDGET: usize = 110_000;
/// Triangles of their own for the soft edges of one view, whatever the
/// surfaces took. The level and the black level need none: a rectangle
/// stays a four-sided shape.
pub const EDGE_BUDGET: usize = 40_000;
/// How far outside the picture, in points, a corner still counts as on its
/// border (rounding).
const ON_BORDER: f32 = 0.01;
/// Corners of a triangle cut by the four sides of a rectangle: seven.
const CUT_CORNERS: usize = 8;
/// Points used to draw a circle through the keystone.
const CIRCLE_POINTS: usize = 64;

/// A picture rectangle and where its corners go: the keystone of one view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keystoned {
    /// Unit square to the bent picture.
    h: Homography,
    /// The picture before bending.
    picture: Rect,
}

impl Keystoned {
    /// The perspective that takes `picture`'s corners (top-left, top-right,
    /// bottom-right, bottom-left) to `quad`; `None` when `quad` has none
    /// (crossed, flat) or `picture` is empty.
    #[must_use]
    pub fn new(picture: Rect, quad: [Pos2; 4]) -> Option<Self> {
        if !picture.is_positive() {
            return None;
        }
        Homography::square_to_quad(&quad).map(|h| Self { h, picture })
    }

    /// Where a point of the picture lands; `None` for a point so far out
    /// that it would land behind the horizon.
    #[must_use]
    pub fn apply(&self, p: Pos2) -> Option<Pos2> {
        let uv = ((p - self.picture.min) / self.picture.size()).to_pos2();
        self.h.in_front(uv).then(|| self.h.apply(uv))
    }

    /// The picture before bending.
    #[must_use]
    pub const fn picture(&self) -> Rect {
        self.picture
    }

    /// A point that is known to be in the picture (or on its border).
    fn inside(&self, p: Pos2) -> Pos2 {
        self.h.apply(((p - self.picture.min) / self.picture.size()).to_pos2())
    }
}

/// A mesh corner while it is cut: position, texture place, colour in
/// floats (so repeated cuts do not round).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Corner {
    pos: Pos2,
    uv: Pos2,
    color: [f32; 4],
}

impl Corner {
    fn of(v: &Vertex) -> Self {
        Self { pos: v.pos, uv: v.uv, color: v.color.to_array().map(f32::from) }
    }

    /// The point at `t` from `self` to `other`.
    fn toward(self, other: Self, t: f32) -> Self {
        Self {
            pos: self.pos + (other.pos - self.pos) * t,
            uv: self.uv + (other.uv - self.uv) * t,
            color: std::array::from_fn(|i| self.color[i] + (other.color[i] - self.color[i]) * t),
        }
    }

    /// The exact middle: the same whichever end is named first.
    fn middle(self, other: Self) -> Self {
        Self {
            pos: between(self.pos, other.pos),
            uv: between(self.uv, other.uv),
            color: std::array::from_fn(|i| f32::midpoint(self.color[i], other.color[i])),
        }
    }

    fn vertex(self, pos: Pos2) -> Vertex {
        let [r, g, b, a] = self.color.map(|c| crate::render::byte(c / 255.0));
        Vertex { pos, uv: self.uv, color: Color32::from_rgba_premultiplied(r, g, b, a) }
    }
}

/// One side of the picture rectangle a triangle is cut against.
#[derive(Debug, Clone, Copy)]
enum Edge {
    MinX(f32),
    MaxX(f32),
    MinY(f32),
    MaxY(f32),
}

impl Edge {
    fn keeps(self, p: Pos2) -> bool {
        match self {
            Self::MinX(x) => p.x >= x,
            Self::MaxX(x) => p.x <= x,
            Self::MinY(y) => p.y >= y,
            Self::MaxY(y) => p.y <= y,
        }
    }

    /// Where segment `a`–`b` crosses this side, computed from the end that
    /// comes first in a fixed order, so the two triangles sharing the
    /// segment get exactly the same point.
    fn crossing(self, a: Corner, b: Corner) -> Corner {
        let first = (a.pos.x, a.pos.y).partial_cmp(&(b.pos.x, b.pos.y)) != Some(std::cmp::Ordering::Greater);
        let (s, e) = if first { (a, b) } else { (b, a) };
        let (from, to, at) = match self {
            Self::MinX(x) | Self::MaxX(x) => (s.pos.x, e.pos.x, x),
            Self::MinY(y) | Self::MaxY(y) => (s.pos.y, e.pos.y, y),
        };
        let t = if (to - from).abs() > f32::EPSILON { (at - from) / (to - from) } else { 0.0 };
        let mut c = s.toward(e, t.clamp(0.0, 1.0));
        match self {
            Self::MinX(x) | Self::MaxX(x) => c.pos.x = x,
            Self::MinY(y) | Self::MaxY(y) => c.pos.y = y,
        }
        c
    }
}

/// The corners of a triangle being cut, without an allocation.
#[derive(Debug, Clone, Copy)]
struct Polygon {
    corners: [Corner; CUT_CORNERS],
    len: usize,
}

impl Polygon {
    fn of(tri: [Corner; 3]) -> Self {
        let mut polygon = Self { corners: [tri[0]; CUT_CORNERS], len: 0 };
        tri.into_iter().for_each(|c| polygon.push(c));
        polygon
    }

    /// Adds a corner (there is always room: see `CUT_CORNERS`).
    fn push(&mut self, corner: Corner) {
        if let Some(slot) = self.corners.get_mut(self.len) {
            *slot = corner;
            self.len += 1;
        }
    }

    fn as_slice(&self) -> &[Corner] {
        self.corners.get(..self.len).unwrap_or_default()
    }

    /// What is left of the polygon on the kept side of `edge`.
    fn cut(&self, edge: Edge) -> Self {
        let mut kept = Self { len: 0, ..*self };
        let corners = self.as_slice();
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            match (edge.keeps(a.pos), edge.keeps(b.pos)) {
                (true, true) => kept.push(b),
                (true, false) => kept.push(edge.crossing(a, b)),
                (false, true) => {
                    kept.push(edge.crossing(a, b));
                    kept.push(b);
                }
                (false, false) => {}
            }
        }
        kept
    }
}

/// Adds the part of a triangle inside `rect` to `out`, as a fan of
/// triangles; a triangle wholly inside as it is.
fn clip_triangle(tri: [Corner; 3], rect: Rect, out: &mut Vec<[Corner; 3]>) {
    if tri.iter().all(|c| rect.contains(c.pos)) {
        out.push(tri);
        return;
    }
    let sides = [Edge::MinX(rect.left()), Edge::MaxX(rect.right()), Edge::MinY(rect.top()), Edge::MaxY(rect.bottom())];
    let polygon = sides.into_iter().fold(Polygon::of(tri), |polygon, side| polygon.cut(side));
    if let [first, rest @ ..] = polygon.as_slice() {
        out.extend(rest.windows(2).map(|pair| [*first, pair[0], pair[1]]));
    }
}

/// The triangles of `mesh` cut to `rect`.
fn clip(mesh: &Mesh, rect: Rect) -> Vec<[Corner; 3]> {
    let corner = |i: u32| mesh.vertices.get(usize::try_from(i).unwrap_or(usize::MAX)).map(Corner::of);
    let mut out = Vec::with_capacity(mesh.indices.len() / 3);
    for t in mesh.indices.as_chunks::<3>().0 {
        if let (Some(a), Some(b), Some(c)) = (corner(t[0]), corner(t[1]), corner(t[2])) {
            clip_triangle([a, b, c], rect, &mut out);
        }
    }
    out
}

/// `mesh` bent corner by corner, its triangles as they are, when it lies
/// wholly in the picture and none of them needs a cut; `None` otherwise.
fn bend_uncut(mesh: &Mesh, k: &Keystoned) -> Option<Mesh> {
    let picture = k.picture().expand(ON_BORDER);
    if !mesh.vertices.iter().all(|v| picture.contains(v.pos)) {
        return None;
    }
    let bent: Vec<Pos2> = mesh.vertices.iter().map(|v| k.inside(v.pos)).collect();
    let flat_enough = |i: u32, j: u32| {
        let (i, j) = (usize::try_from(i).ok()?, usize::try_from(j).ok()?);
        let truth = k.inside(between(mesh.vertices.get(i)?.pos, mesh.vertices.get(j)?.pos));
        Some(truth.distance(between(*bent.get(i)?, *bent.get(j)?)) <= TOLERANCE)
    };
    let triangles = mesh.indices.as_chunks::<3>().0;
    if !triangles.iter().all(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])].into_iter().all(|(i, j)| flat_enough(i, j) == Some(true))) {
        return None;
    }
    let vertices = mesh.vertices.iter().zip(bent).map(|(v, pos)| Vertex { pos, ..*v }).collect();
    Some(Mesh { vertices, indices: mesh.indices.clone(), texture_id: mesh.texture_id })
}

/// The point halfway between two.
fn between(a: Pos2, b: Pos2) -> Pos2 {
    Pos2::new(f32::midpoint(a.x, b.x), f32::midpoint(a.y, b.y))
}
/// How many times every triangle must be cut in four so that each lies
/// within `TOLERANCE` of the true perspective: the gap at an edge's
/// middle shrinks four times with each cut.
fn level(triangles: &[[Corner; 3]], k: &Keystoned) -> u32 {
    let gap = triangles
        .iter()
        .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
        .map(|(a, b)| {
            let (pa, pb) = (k.inside(a.pos), k.inside(b.pos));
            k.inside(between(a.pos, b.pos)).distance(between(pa, pb))
        })
        .fold(0.0_f32, f32::max);
    let mut level = 0;
    let mut left = gap;
    while left > TOLERANCE && level < MAX_LEVEL {
        left /= 4.0;
        level += 1;
    }
    level
}

/// Cuts `tri` in four `level` times and adds the pieces, bent, to `out`.
fn cut_and_bend(tri: [Corner; 3], level: u32, k: &Keystoned, out: &mut Mesh) {
    if level == 0 {
        for corner in tri {
            let index = u32::try_from(out.vertices.len()).unwrap_or(u32::MAX);
            out.vertices.push(corner.vertex(k.inside(corner.pos)));
            out.indices.push(index);
        }
        return;
    }
    let [a, b, c] = tri;
    let (ab, bc, ca) = (a.middle(b), b.middle(c), c.middle(a));
    for piece in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
        cut_and_bend(piece, level - 1, k, out);
    }
}

/// `mesh` cut to the picture and bent by the keystone, with `budget`
/// triangles left for this view (lowered by what this mesh uses).
#[must_use]
pub fn bend_mesh(mesh: &Mesh, k: &Keystoned, budget: &mut usize) -> Mesh {
    if let Some(bent) = bend_uncut(mesh, k) {
        *budget = budget.saturating_sub(bent.indices.len() / 3);
        return bent;
    }
    let triangles = clip(mesh, k.picture());
    let mut level = level(&triangles, k);
    while level > 0 && triangles.len().saturating_mul(4_usize.pow(level)) > *budget {
        level -= 1;
    }
    let cost = triangles.len().saturating_mul(4_usize.pow(level));
    *budget = budget.saturating_sub(cost);
    let mut out = Mesh::with_texture(mesh.texture_id);
    out.reserve_triangles(cost);
    out.reserve_vertices(cost.saturating_mul(3));
    for tri in triangles {
        cut_and_bend(tri, level, k, &mut out);
    }
    out
}

/// Where an output view draws its picture: straight onto the painter,
/// clipped to the picture, or bent by the keystone.
pub struct Sink {
    /// Clipped to the picture (straight) or to the whole view (bent).
    painter: Painter,
    /// The keystone, when the picture is bent.
    keystone: Option<Keystoned>,
    /// Triangles left for the bent surfaces of this view.
    budget: usize,
}

impl Sink {
    /// A sink drawing into `painter`: `picture` is the output's picture in
    /// the view `target`, bent by `keystone` if given.
    #[must_use]
    pub fn new(painter: &Painter, target: Rect, picture: Rect, keystone: Option<Keystoned>) -> Self {
        let clip = if keystone.is_some() { target } else { picture.intersect(target) };
        Self { painter: painter.with_clip_rect(clip), keystone, budget: SURFACE_BUDGET }
    }

    /// The keystone that bends the picture, if any.
    #[must_use]
    pub const fn keystone(&self) -> Option<Keystoned> {
        self.keystone
    }

    /// A mesh already where it belongs on the view (a soft edge, kept).
    pub fn ready(&self, mesh: Arc<Mesh>) {
        self.painter.add(Shape::Mesh(mesh));
    }

    /// A level over a rectangle of the picture: drawn to its border exactly,
    /// with no softened fringe, which would light the black around it or
    /// leave the picture's last pixels undimmed.
    pub fn level(&self, rect: Rect, color: Color32) {
        let Some(k) = &self.keystone else {
            self.painter.rect_filled(rect, egui::CornerRadius::ZERO, color);
            return;
        };
        let r = rect.intersect(k.picture());
        if r.is_positive() {
            let mut mesh = Mesh::default();
            let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
            mesh.vertices.extend(corners.map(|p| Vertex { pos: k.inside(p), uv: egui::epaint::WHITE_UV, color }));
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            self.painter.add(Shape::mesh(mesh));
        }
    }

    /// A mesh of the picture (a surface), laid with its fusion
    /// (`blend_draw`).
    pub fn mesh(&mut self, mesh: Mesh, laying: &crate::blend_draw::Laying<'_>) {
        match &self.keystone {
            Some(k) => {
                let bent = bend_mesh(&mesh, k, &mut self.budget);
                laying.lay(&self.painter, bent);
            }
            None => laying.lay(&self.painter, mesh),
        }
    }

    /// A filled rectangle of the picture.
    pub fn rect_filled(&self, rect: Rect, color: Color32) {
        match &self.keystone {
            Some(k) => {
                let r = rect.intersect(k.picture());
                if r.is_positive() {
                    let quad = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| k.inside(p));
                    self.painter.add(Shape::convex_polygon(quad.to_vec(), color, Stroke::NONE));
                }
            }
            None => {
                self.painter.rect_filled(rect, egui::CornerRadius::ZERO, color);
            }
        }
    }

    /// A rectangle's outline drawn just inside it.
    pub fn rect_stroke_inside(&self, rect: Rect, stroke: Stroke) {
        if self.keystone.is_none() {
            self.painter.rect_stroke(rect, egui::CornerRadius::ZERO, stroke, egui::StrokeKind::Inside);
        } else {
            let r = rect.shrink(stroke.width / 2.0);
            self.closed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], stroke);
        }
    }

    /// The points of a line, bent; `None` if one lands behind the horizon.
    fn bent(&self, points: &[Pos2]) -> Option<Vec<Pos2>> {
        match &self.keystone {
            Some(k) => points.iter().map(|p| k.apply(*p)).collect(),
            None => Some(points.to_vec()),
        }
    }

    /// An open line through `points` (straight lines stay straight).
    pub fn line(&self, points: &[Pos2], stroke: Stroke) {
        if let Some(points) = self.bent(points) {
            self.painter.add(Shape::line(points, stroke));
        }
    }

    /// A closed outline through `points`.
    pub fn closed_line(&self, points: &[Pos2], stroke: Stroke) {
        if let Some(points) = self.bent(points) {
            self.painter.add(Shape::closed_line(points, stroke));
        }
    }

    /// A circle's outline (an ellipse once bent).
    pub fn circle_stroke(&self, center: Pos2, radius: f32, stroke: Stroke) {
        if self.keystone.is_none() {
            self.painter.circle_stroke(center, radius, stroke);
        } else {
            self.closed_line(&circle(center, radius), stroke);
        }
    }

    /// A filled circle (an ellipse once bent).
    pub fn circle_filled(&self, center: Pos2, radius: f32, color: Color32) {
        if self.keystone.is_none() {
            self.painter.circle_filled(center, radius, color);
        } else if let Some(points) = self.bent(&circle(center, radius)) {
            self.painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
        }
    }

    /// A label: its place follows the keystone, its letters stay upright.
    pub fn text(&self, pos: Pos2, anchor: Align2, text: impl ToString, font: FontId, color: Color32) {
        let at = match &self.keystone {
            Some(k) => k.apply(pos),
            None => Some(pos),
        };
        if let Some(at) = at {
            self.painter.text(at, anchor, text, font, color);
        }
    }
}

/// Points around a circle.
fn circle(center: Pos2, radius: f32) -> Vec<Pos2> {
    (0..CIRCLE_POINTS)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)] // 64 points
            let angle = std::f32::consts::TAU * i as f32 / CIRCLE_POINTS as f32;
            center + Vec2::angled(angle) * radius
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0))
    }

    /// A keystone that pulls the top corners in, as a projector tilted up.
    fn tilted() -> Keystoned {
        let p = picture();
        let quad = [p.left_top() + Vec2::new(200.0, 30.0), p.right_top() + Vec2::new(-200.0, 30.0), p.right_bottom(), p.left_bottom()];
        Keystoned::new(p, quad).unwrap()
    }

    fn square_mesh(rect: Rect) -> Mesh {
        let mut mesh = Mesh::default();
        mesh.add_rect_with_uv(rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        mesh
    }

    #[test]
    fn the_corners_of_the_picture_land_on_the_quad() {
        let k = tilted();
        let p = picture();
        assert!(k.apply(p.left_top()).unwrap().distance(Pos2::new(200.0, 30.0)) < 1e-2);
        assert!(k.apply(p.right_bottom()).unwrap().distance(p.right_bottom()) < 1e-2);
        assert!(Keystoned::new(p, [Pos2::ZERO, Pos2::new(10.0, 10.0), Pos2::new(10.0, 0.0), Pos2::new(0.0, 10.0)]).is_none(), "a crossed quad");
    }

    #[test]
    fn a_bent_picture_lies_in_true_perspective_everywhere() {
        let k = tilted();
        let mut budget = SURFACE_BUDGET;
        let bent = bend_mesh(&square_mesh(picture()), &k, &mut budget);
        assert!(budget < SURFACE_BUDGET, "the mesh was cut");
        // Each drawn point's texture place, sent through the perspective,
        // lands where the point is drawn: the picture is not sheared.
        for v in &bent.vertices {
            let expected = k.apply(Pos2::new(v.uv.x * 1600.0, v.uv.y * 900.0)).unwrap();
            assert!(v.pos.distance(expected) < 0.05, "{:?} vs {expected:?}", v.pos);
        }
        // And between drawn points, a flat triangle stays within the tolerance.
        for t in bent.indices.as_chunks::<3>().0 {
            let [a, b] = [t[0], t[1]].map(|i| bent.vertices[i as usize]);
            let uv = Pos2::new(f32::midpoint(a.uv.x, b.uv.x), f32::midpoint(a.uv.y, b.uv.y));
            let truth = k.apply(Pos2::new(uv.x * 1600.0, uv.y * 900.0)).unwrap();
            let drawn = Pos2::new(f32::midpoint(a.pos.x, b.pos.x), f32::midpoint(a.pos.y, b.pos.y));
            assert!(drawn.distance(truth) <= TOLERANCE + 1e-3);
        }
    }

    #[test]
    fn what_lies_outside_the_picture_is_cut_off() {
        let k = tilted();
        let mut budget = SURFACE_BUDGET;
        // A surface hanging past the picture's right side.
        let bent = bend_mesh(&square_mesh(Rect::from_min_max(Pos2::new(1200.0, 100.0), Pos2::new(2400.0, 500.0))), &k, &mut budget);
        assert!(!bent.vertices.is_empty());
        let quad_right = |y: f32| 1400.0 + 200.0 * (y - 30.0) / 870.0;
        for v in &bent.vertices {
            assert!(v.pos.x <= quad_right(v.pos.y) + 0.5, "{:?} is outside the bent picture", v.pos);
            // Its texture is cut where the picture ends: 1600 is 1/3 of the way.
            assert!(v.uv.x <= 1.0 / 3.0 + 1e-3);
        }
    }

    #[test]
    fn two_triangles_sharing_an_edge_get_the_same_points_on_it() {
        let a = Corner { pos: Pos2::new(-50.0, 10.0), uv: Pos2::ZERO, color: [255.0; 4] };
        let b = Corner { pos: Pos2::new(300.0, 700.0), uv: Pos2::new(1.0, 1.0), color: [0.0; 4] };
        let edge = Edge::MinX(0.0);
        assert_eq!(edge.crossing(a, b), edge.crossing(b, a));
        assert_eq!(a.middle(b), b.middle(a));
    }

    #[test]
    fn a_flat_picture_needs_no_cut_and_the_budget_bounds_the_work() {
        let p = picture();
        let flat = Keystoned::new(p, [p.left_top(), p.right_top(), p.right_bottom(), p.left_bottom()]).unwrap();
        let mut budget = SURFACE_BUDGET;
        let mesh = bend_mesh(&square_mesh(p), &flat, &mut budget);
        assert_eq!((mesh.indices.len(), mesh.vertices.len()), (6, 4), "two triangles, not cut");
        let mut tight = 10;
        let cut = bend_mesh(&square_mesh(p), &tilted(), &mut tight);
        assert!(cut.indices.len() / 3 <= 10, "at most the budget left");
        assert_eq!(tight, 2);
    }

    #[test]
    fn a_small_mesh_inside_the_picture_keeps_its_own_corners() {
        // Four corners shared by two triangles: none is written twice.
        let mesh = square_mesh(Rect::from_min_size(Pos2::new(300.0, 200.0), Vec2::splat(12.0)));
        let k = tilted();
        let mut budget = SURFACE_BUDGET;
        let bent = bend_mesh(&mesh, &k, &mut budget);
        assert_eq!((bent.vertices.len(), &bent.indices), (4, &mesh.indices));
        for (b, m) in bent.vertices.iter().zip(&mesh.vertices) {
            assert_eq!((b.uv, b.color), (m.uv, m.color));
            assert!(b.pos.distance(k.apply(m.pos).unwrap()) < 1e-3);
        }
    }

    #[test]
    fn a_colour_ramp_keeps_its_values_once_bent() {
        let mut mesh = Mesh::default();
        let (left, right) = (Color32::from_black_alpha(255), Color32::from_black_alpha(0));
        let r = picture();
        for (pos, color) in [(r.left_top(), left), (r.right_top(), right), (r.right_bottom(), right), (r.left_bottom(), left)] {
            mesh.vertices.push(Vertex { pos, uv: egui::epaint::WHITE_UV, color });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        let mut budget = SURFACE_BUDGET;
        let k = tilted();
        let bent = bend_mesh(&mesh, &k, &mut budget);
        for v in &bent.vertices {
            // Back to the unbent picture: alpha falls evenly from left to right.
            let inverse = Homography::square_to_quad(&[Pos2::new(200.0, 30.0), Pos2::new(1400.0, 30.0), Pos2::new(1600.0, 900.0), Pos2::new(0.0, 900.0)]).and_then(|h| h.inverse()).unwrap();
            let u = inverse.apply(v.pos).x;
            let expected = 255.0 * (1.0 - u);
            assert!((f32::from(v.color.a()) - expected).abs() <= 1.5, "{} vs {expected}", v.color.a());
        }
    }
}
