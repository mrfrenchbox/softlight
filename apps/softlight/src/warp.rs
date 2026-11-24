//! How a picture is laid on a surface. A quad uses a true perspective
//! (a homography), as a flat wall seen by a projector at an angle does, so
//! straight lines stay straight. On top of that, a fine warp grid lets each
//! point of a grid be nudged, for curved or uneven surfaces.
//!
//! Used by `surfaces` for every point it places or finds, on the window's
//! thread. `quad_point` runs once per mesh vertex of a quad, in every view
//! and every frame, and solves the perspective again each time (a few dozen
//! operations). `solve` costs more: up to 12 Newton steps of five
//! evaluations each.

use egui::{Pos2, Vec2};

/// A plane-to-plane perspective mapping, from the unit square to a quad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Homography {
    /// Rows of the 3 × 3 matrix: (x, y, 1) maps to rows 0 and 1, divided
    /// by row 2.
    m: [[f32; 3]; 3],
}

impl Homography {
    /// The perspective that sends (0,0), (1,0), (1,1), (0,1) to the quad's
    /// corners TL, TR, BR, BL. `None` for a twisted or flat quad, where no
    /// perspective exists.
    #[must_use]
    pub fn square_to_quad(c: &[Pos2; 4]) -> Option<Self> {
        let sx = c[0].x - c[1].x + c[2].x - c[3].x;
        let sy = c[0].y - c[1].y + c[2].y - c[3].y;
        let (g, h) = if sx.abs() < 1e-9 && sy.abs() < 1e-9 {
            (0.0, 0.0)
        } else {
            let (dx1, dx2) = (c[1].x - c[2].x, c[3].x - c[2].x);
            let (dy1, dy2) = (c[1].y - c[2].y, c[3].y - c[2].y);
            let den = dx1 * dy2 - dx2 * dy1;
            if den.abs() < 1e-12 {
                return None;
            }
            ((sx * dy2 - dx2 * sy) / den, (dx1 * sy - sx * dy1) / den)
        };
        let m = [
            [c[1].x - c[0].x + g * c[1].x, c[3].x - c[0].x + h * c[3].x, c[0].x],
            [c[1].y - c[0].y + g * c[1].y, c[3].y - c[0].y + h * c[3].y, c[0].y],
            [g, h, 1.0],
        ];
        let result = Self { m };
        // Every corner must stay in front of the "eye": otherwise the quad
        // is twisted (concave or crossed) and has no perspective.
        let corners = [Pos2::ZERO, Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)];
        corners.iter().all(|p| result.w(*p) > 1e-6).then_some(result)
    }

    fn w(&self, p: Pos2) -> f32 {
        self.m[2][0] * p.x + self.m[2][1] * p.y + self.m[2][2]
    }

    /// Whether `p` lies in front of the "eye" (on the drawable side of
    /// the horizon), where `apply` gives a meaningful point. Always true
    /// inside the unit square of a perspective from `square_to_quad`.
    #[must_use]
    pub fn in_front(&self, p: Pos2) -> bool {
        self.w(p) > 1e-4
    }

    /// Maps a point through the perspective.
    #[must_use]
    pub fn apply(&self, p: Pos2) -> Pos2 {
        let w = self.w(p);
        Pos2::new(
            (self.m[0][0] * p.x + self.m[0][1] * p.y + self.m[0][2]) / w,
            (self.m[1][0] * p.x + self.m[1][1] * p.y + self.m[1][2]) / w,
        )
    }

    /// The reverse mapping, from the quad back to the unit square.
    #[must_use]
    pub fn inverse(&self) -> Option<Self> {
        let m = &self.m;
        let cof = |r0: usize, r1: usize, c0: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
        let adj = [
            [cof(1, 2, 1, 2), -cof(0, 2, 1, 2), cof(0, 1, 1, 2)],
            [-cof(1, 2, 0, 2), cof(0, 2, 0, 2), -cof(0, 1, 0, 2)],
            [cof(1, 2, 0, 1), -cof(0, 2, 0, 1), cof(0, 1, 0, 1)],
        ];
        let det = m[0][0] * adj[0][0] + m[0][1] * adj[1][0] + m[0][2] * adj[2][0];
        (det.abs() > 1e-12).then(|| Self { m: adj.map(|row| row.map(|v| v / det)) })
    }
}

/// Point of a quad at (u, v) by simple interpolation, used when the quad
/// is twisted and has no perspective. Corners in order TL, TR, BR, BL.
#[must_use]
pub fn bilinear(c: &[Pos2; 4], uv: Pos2) -> Pos2 {
    let top = c[0] + (c[1] - c[0]) * uv.x;
    let bottom = c[3] + (c[2] - c[3]) * uv.x;
    top + (bottom - top) * uv.y
}

/// Point of a quad at (u, v): in perspective when possible.
#[must_use]
pub fn quad_point(c: &[Pos2; 4], uv: Pos2) -> Pos2 {
    Homography::square_to_quad(c).map_or_else(|| bilinear(c, uv), |h| h.apply(uv))
}

/// (u, v) of a stage point in a quad.
#[must_use]
pub fn quad_uv(c: &[Pos2; 4], p: Pos2) -> Pos2 {
    match Homography::square_to_quad(c).and_then(|h| h.inverse()) {
        Some(inverse) => inverse.apply(p),
        None => solve(|uv| bilinear(c, uv), p, Pos2::new(0.5, 0.5)),
    }
}

/// Finds (u, v) with `f(uv) == p` by Newton steps from `start`. Returns
/// the best value found; may be non-finite if `f` is degenerate.
#[must_use]
pub fn solve(f: impl Fn(Pos2) -> Pos2, p: Pos2, start: Pos2) -> Pos2 {
    const STEP: f32 = 1e-3;
    let mut uv = start;
    for _ in 0..12 {
        let error = f(uv) - p;
        if error.length() < 1e-5 {
            break;
        }
        let du = (f(uv + Vec2::X * STEP) - f(uv)) / STEP;
        let dv = (f(uv + Vec2::Y * STEP) - f(uv)) / STEP;
        let det = du.x * dv.y - du.y * dv.x;
        if det.abs() < 1e-9 {
            break;
        }
        uv.x -= (error.x * dv.y - error.y * dv.x) / det;
        uv.y -= (du.x * error.y - du.y * error.x) / det;
    }
    uv
}

/// A grid of points over a surface, each of which can be moved to follow a
/// curved or uneven support. Points are stored as offsets in stage metres
/// from where the plain surface would put them, so moving the surface's
/// corners keeps the fine adjustments.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WarpGrid {
    /// Cells across (points are one more).
    pub cols: usize,
    /// Cells down (points are one more).
    pub rows: usize,
    /// One offset per point, row by row.
    pub offsets: Vec<Vec2>,
}

impl WarpGrid {
    /// A flat grid with `cols` × `rows` cells.
    #[must_use]
    pub fn new(cols: usize, rows: usize) -> Self {
        let (cols, rows) = (cols.max(1), rows.max(1));
        Self { cols, rows, offsets: vec![Vec2::ZERO; (cols + 1) * (rows + 1)] }
    }

    /// Position of point `index` in surface coordinates (0..1).
    #[must_use]
    pub fn point_uv(&self, index: usize) -> Pos2 {
        let (col, row) = (index % (self.cols + 1), index / (self.cols + 1));
        #[allow(clippy::cast_precision_loss)] // small grids
        let uv = Pos2::new(col as f32 / self.cols.max(1) as f32, row as f32 / self.rows.max(1) as f32);
        uv
    }

    /// Offset at any point, interpolated in its cell.
    #[must_use]
    pub fn offset_at(&self, uv: Pos2) -> Vec2 {
        #[allow(clippy::cast_precision_loss)] // small grids
        let (fx, fy) = (uv.x.clamp(0.0, 1.0) * self.cols as f32, uv.y.clamp(0.0, 1.0) * self.rows as f32);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to the grid
        let (col, row) = ((fx.floor() as usize).min(self.cols.saturating_sub(1)), (fy.floor() as usize).min(self.rows.saturating_sub(1)));
        #[allow(clippy::cast_precision_loss)] // small grids
        let (tx, ty) = (fx - col as f32, fy - row as f32);
        let at = |c: usize, r: usize| self.offsets.get(r * (self.cols + 1) + c).copied().unwrap_or(Vec2::ZERO);
        let top = at(col, row) + (at(col + 1, row) - at(col, row)) * tx;
        let bottom = at(col, row + 1) + (at(col + 1, row + 1) - at(col, row + 1)) * tx;
        top + (bottom - top) * ty
    }

    /// Whether no point was moved (every offset is zero).
    #[must_use]
    pub fn is_flat(&self) -> bool {
        self.offsets.iter().all(|o| o.length_sq() < 1e-12)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trapezoid() -> [Pos2; 4] {
        [Pos2::new(1.0, 0.0), Pos2::new(3.0, 0.0), Pos2::new(4.0, 2.0), Pos2::new(0.0, 2.0)]
    }

    #[test]
    fn the_perspective_hits_every_corner() {
        let c = trapezoid();
        let h = Homography::square_to_quad(&c);
        assert!(h.is_some());
        let h = h.unwrap_or(Homography { m: [[0.0; 3]; 3] });
        for (uv, corner) in [Pos2::ZERO, Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)].iter().zip(c) {
            assert!(h.apply(*uv).distance(corner) < 1e-4);
        }
    }

    #[test]
    fn the_perspective_keeps_lines_straight_and_compresses_the_far_side() {
        let c = trapezoid();
        // The middle of the top edge is the middle of that edge…
        assert!(quad_point(&c, Pos2::new(0.5, 0.0)).distance(Pos2::new(2.0, 0.0)) < 1e-4);
        // …but halfway down is closer to the short (far) edge than the plain average.
        assert!(quad_point(&c, Pos2::new(0.5, 0.5)).y < 1.0);
    }

    #[test]
    fn going_there_and_back_returns_the_same_point() {
        let c = trapezoid();
        for uv in [Pos2::new(0.2, 0.7), Pos2::new(0.9, 0.1), Pos2::new(0.5, 0.5)] {
            assert!(quad_uv(&c, quad_point(&c, uv)).distance(uv) < 1e-4);
        }
    }

    #[test]
    fn a_crossed_quad_has_no_perspective() {
        let crossed = [Pos2::new(0.0, 0.0), Pos2::new(2.0, 2.0), Pos2::new(2.0, 0.0), Pos2::new(0.0, 2.0)];
        assert!(Homography::square_to_quad(&crossed).is_none());
        assert!(quad_point(&crossed, Pos2::new(0.5, 0.5)).x.is_finite());
    }

    #[test]
    fn a_moved_grid_point_pulls_its_neighbourhood() {
        let mut grid = WarpGrid::new(2, 2);
        grid.offsets[4] = Vec2::new(1.0, 0.0); // the centre point
        assert_eq!(grid.point_uv(4), Pos2::new(0.5, 0.5));
        assert!((grid.offset_at(Pos2::new(0.5, 0.5)).x - 1.0).abs() < 1e-5);
        assert!((grid.offset_at(Pos2::new(0.25, 0.5)).x - 0.5).abs() < 1e-5);
        assert!(grid.offset_at(Pos2::new(0.0, 0.0)).length() < 1e-5);
    }
}
