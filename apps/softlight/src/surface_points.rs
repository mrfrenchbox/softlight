//! Points added to a surface already drawn, and taken out of it: on its
//! outline or on one of its cut-outs. A quad or a triangle becomes a free
//! shape; its cut-outs stay where they are on the wall, and its fine warp
//! keeps bending it the same way.
//!
//! A free shape lays its picture straight across its bounds: a quad in
//! perspective loses it (`Changed::perspective_lost`, said to the user).
//!
//! Called by the plan (`canvas/points.rs`) on the user's gestures, in
//! Edit mode, on the window's thread.

use egui::Pos2;

use crate::surfaces::{Shape, Surface, densify};

/// A shape needs at least this many points.
const LEAST: usize = 3;
/// `densify` cuts each edge in as many pieces, so that a warped edge is
/// found where it is seen.
const PIECES: usize = 8;

/// Which outline of a surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outline {
    Shape,
    /// A cut-out, by its index in `cutouts`.
    Cutout(usize),
}

/// A place on an edge, where a point can be added.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnEdge {
    pub outline: Outline,
    /// The new point's index in its outline.
    pub index: usize,
    /// In the surface's own coordinates.
    uv: Pos2,
    /// Where it is seen on the plan, warp included.
    pub at: Pos2,
}

/// What adding or taking out a point changed besides the outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Changed {
    /// The picture was in perspective in a quad, and is now laid straight.
    pub perspective_lost: bool,
}

/// The place on `surface`'s edges nearest to `p`, no further than
/// `within` metres. An ellipse has no point to add.
#[must_use]
pub fn nearest_edge(surface: &Surface, p: Pos2, within: f32) -> Option<OnEdge> {
    let shape = (!matches!(surface.shape, Shape::Ellipse { .. })).then(|| (Outline::Shape, surface.shape.local_outline()));
    let cutouts = surface.cutouts.iter().enumerate().map(|(i, c)| (Outline::Cutout(i), c.points.clone()));
    let places = shape.into_iter().chain(cutouts).filter_map(|(outline, points)| nearest_on(surface, outline, &points, p));
    places.filter(|(_, distance)| *distance <= within).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(place, _)| {
        // Between two pieces, a perspective is not regular: ask for the
        // exact place seen.
        OnEdge { uv: surface.stage_to_local(place.at), ..place }
    })
}

/// The nearest place on one outline, and how far it is.
fn nearest_on(surface: &Surface, outline: Outline, points: &[Pos2], p: Pos2) -> Option<(OnEdge, f32)> {
    let uvs = densify(points);
    let seen: Vec<Pos2> = uvs.iter().map(|uv| surface.local_to_stage(*uv)).collect();
    (0..uvs.len())
        .map(|k| {
            let next = (k + 1) % uvs.len();
            let along = along(seen[k], seen[next], p);
            let at = seen[k] + (seen[next] - seen[k]) * along;
            (OnEdge { outline, index: k / PIECES + 1, uv: uvs[k] + (uvs[next] - uvs[k]) * along, at }, at.distance(p))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// How far along the segment (0..1) its nearest place to `p` is.
fn along(a: Pos2, b: Pos2, p: Pos2) -> f32 {
    let edge = b - a;
    let length = edge.length_sq();
    if length <= f32::EPSILON { 0.0 } else { ((p - a).dot(edge) / length).clamp(0.0, 1.0) }
}

/// Adds the point found by `nearest_edge`.
pub fn add(surface: &mut Surface, place: OnEdge) -> Changed {
    match place.outline {
        Outline::Cutout(c) => {
            if let Some(cutout) = surface.cutouts.get_mut(c).filter(|c| place.index <= c.points.len()) {
                cutout.points.insert(place.index, place.uv);
            }
            Changed::default()
        }
        Outline::Shape => {
            let mut points = surface.shape.handles();
            if matches!(surface.shape, Shape::Ellipse { .. }) || place.index > points.len() {
                return Changed::default();
            }
            points.insert(place.index, surface.shape.local_to_stage(place.uv));
            reshape(surface, points)
        }
    }
}

/// Whether point `index` can be taken out: not from an ellipse, and at
/// least three points stay.
#[must_use]
pub fn removable(surface: &Surface, outline: Outline, index: usize) -> bool {
    let count = match outline {
        Outline::Shape if matches!(surface.shape, Shape::Ellipse { .. }) => 0,
        Outline::Shape => surface.shape.handles().len(),
        Outline::Cutout(c) => surface.cutouts.get(c).map_or(0, |c| c.points.len()),
    };
    count > LEAST && index < count
}

/// Takes point `index` out, if it is `removable`.
pub fn remove(surface: &mut Surface, outline: Outline, index: usize) -> Changed {
    if !removable(surface, outline, index) {
        return Changed::default();
    }
    match outline {
        Outline::Cutout(c) => {
            surface.cutouts[c].points.remove(index);
            Changed::default()
        }
        Outline::Shape => {
            let mut points = surface.shape.handles();
            points.remove(index);
            reshape(surface, points)
        }
    }
}

/// Gives the surface the free outline `points`; the cut-outs and the warp,
/// kept across the shape's own coordinates, are written again so that they
/// stay where they are.
fn reshape(surface: &mut Surface, points: Vec<Pos2>) -> Changed {
    let before = surface.clone();
    surface.shape = Shape::Polygon(points);
    if let Some(grid) = &mut surface.warp {
        for index in 0..grid.offsets.len() {
            let flat = surface.shape.local_to_stage(grid.point_uv(index));
            let uv = before.shape.stage_to_local(flat);
            grid.offsets[index] = before.warp.as_ref().map_or(egui::Vec2::ZERO, |g| g.offset_at(uv));
        }
    }
    let cutouts = before.cutouts.iter().map(|c| c.points.iter().map(|uv| surface.stage_to_local(before.local_to_stage(*uv))).collect::<Vec<_>>()).collect::<Vec<_>>();
    for (cutout, points) in surface.cutouts.iter_mut().zip(cutouts) {
        cutout.points = points;
    }
    Changed { perspective_lost: in_perspective(&before.shape) }
}

/// Whether a quad is not an upright rectangle in the usual order: its
/// picture is then not laid straight across its bounds.
fn in_perspective(shape: &Shape) -> bool {
    let Shape::Quad(corners) = shape else { return false };
    let b = shape.bounds();
    let straight = [b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom()];
    let tolerance = 1e-3 * b.size().max_elem();
    corners.iter().zip(straight).any(|(c, s)| c.distance(s) > tolerance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surfaces::Cutout;
    use crate::warp::WarpGrid;
    use egui::Vec2;

    fn square() -> Surface {
        Surface::new("Carré", Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(4.0, 0.0), Pos2::new(4.0, 2.0), Pos2::new(0.0, 2.0)]))
    }

    fn leaning() -> Surface {
        Surface::new("Penché", Shape::Quad([Pos2::new(1.0, 0.0), Pos2::new(3.0, 0.0), Pos2::new(4.0, 2.0), Pos2::new(0.0, 2.0)]))
    }

    #[test]
    fn a_point_is_added_on_the_edge_where_the_pointer_is() {
        let mut surface = square();
        let place = nearest_edge(&surface, Pos2::new(3.0, 0.05), 0.1).unwrap();
        assert!(place.at.distance(Pos2::new(3.0, 0.0)) < 1e-4);
        let changed = add(&mut surface, place);
        assert!(!changed.perspective_lost, "a straight rectangle looks the same");
        let points = surface.shape.handles();
        assert_eq!(points.len(), 5);
        assert!(points[1].distance(Pos2::new(3.0, 0.0)) < 1e-4, "between the two top corners");
    }

    #[test]
    fn the_last_edge_too_and_nothing_far_from_an_edge() {
        let mut surface = square();
        assert_eq!(nearest_edge(&surface, Pos2::new(2.0, 1.0), 0.1), None);
        let place = nearest_edge(&surface, Pos2::new(0.0, 1.0), 0.1).unwrap();
        add(&mut surface, place);
        assert!(surface.shape.handles()[4].distance(Pos2::new(0.0, 1.0)) < 1e-4);
    }

    #[test]
    fn a_leaning_quad_keeps_its_outline_and_its_cutouts_and_says_the_perspective_goes() {
        let mut surface = leaning();
        surface.cutouts.push(Cutout::centered());
        let holes = |s: &Surface| s.cutouts[0].points.iter().map(|uv| s.local_to_stage(*uv)).collect::<Vec<_>>();
        let before = holes(&surface);
        let place = nearest_edge(&surface, Pos2::new(3.5, 1.0), 0.1).unwrap();
        assert!(add(&mut surface, place).perspective_lost);
        for (a, b) in before.iter().zip(holes(&surface)) {
            assert!(a.distance(b) < 1e-3, "{a:?} {b:?}");
        }
        // The new point is on the old edge.
        assert!(surface.shape.handles()[2].distance(Pos2::new(3.5, 1.0)) < 1e-3);
    }

    #[test]
    fn on_a_warped_edge_the_point_is_found_where_it_is_seen() {
        let mut surface = square();
        let mut grid = WarpGrid::new(2, 2);
        grid.offsets[1] = Vec2::new(0.0, -0.5); // the middle of the top edge
        surface.warp = Some(grid);
        let top = Pos2::new(2.0, -0.5);
        let place = nearest_edge(&surface, top, 0.05).unwrap();
        add(&mut surface, place);
        assert!(surface.warp_points()[1].distance(top) < 1e-3, "the warp still bends it");
        assert_eq!(surface.shape.handles().len(), 5);
    }

    #[test]
    fn a_point_goes_and_the_cutouts_stay() {
        let mut surface = square();
        surface.cutouts.push(Cutout::centered());
        let place = nearest_edge(&surface, Pos2::new(4.0, 1.0), 0.1).unwrap();
        add(&mut surface, place);
        surface.shape.set_handle(2, Pos2::new(6.0, 1.0));
        let hole = surface.local_to_stage(surface.cutouts[0].points[0]);
        remove(&mut surface, Outline::Shape, 2);
        assert!(surface.shape.bounds().max.distance(Pos2::new(4.0, 2.0)) < 1e-4);
        assert!(surface.local_to_stage(surface.cutouts[0].points[0]).distance(hole) < 1e-3);
    }

    #[test]
    fn three_points_always_stay_and_a_circle_has_none() {
        let mut surface = square();
        remove(&mut surface, Outline::Shape, 0);
        assert_eq!(surface.shape.handles().len(), 3);
        assert!(!removable(&surface, Outline::Shape, 0));
        remove(&mut surface, Outline::Shape, 0);
        assert_eq!(surface.shape.handles().len(), 3);
        let circle = Surface::new("Rond", crate::surfaces::new_shape("cercle", Pos2::ZERO));
        assert_eq!(nearest_edge(&circle, Pos2::new(1.5, 0.0), 0.1), None);
        assert!(!removable(&circle, Outline::Shape, 0));
    }

    #[test]
    fn a_cutout_takes_points_too() {
        let mut surface = square();
        surface.cutouts.push(Cutout::centered());
        let edge = surface.local_to_stage(Pos2::new(0.5, 0.35));
        let place = nearest_edge(&surface, edge, 0.05).unwrap();
        assert_eq!((place.outline, place.index), (Outline::Cutout(0), 1));
        add(&mut surface, place);
        assert_eq!(surface.cutouts[0].points.len(), 5);
        assert!(matches!(surface.shape, Shape::Quad(_)), "the surface stays a quad");
        remove(&mut surface, Outline::Cutout(0), 1);
        assert_eq!(surface.cutouts[0].points.len(), 4);
    }
}
