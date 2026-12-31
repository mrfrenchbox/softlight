//! The detailed mesh of a surface, used when it has cut-outs, a fine warp
//! or soft edges. The surface's area (minus its holes) is cut along a grid
//! in the surface's own coordinates; each vertex is then placed through the
//! perspective and the fine warp, so holes and edges follow every bend.
//! Soft edges fade the picture near the outline and around holes.
//!
//! `surface_draw::stage_mesh` builds it for such a surface when its
//! geometry changes, on the window's thread; `mesh_cache` keeps it for
//! every view and frame in between. It is slow: each
//! grid cell is clipped against the shape and the holes (`geo` boolean
//! operations, up to 32 × 32 cells with a soft edge), and with a soft edge
//! each vertex measures its distance to every edge. A quad skips the
//! clipping against its shape, and cells away from every hole skip the
//! holes. The shape and the holes are first cut into one strip per column,
//! so a cell never meets the whole of an outline of thousands of points.

use egui::{Pos2, Rect};
use geo::{BooleanOps, Coord, LineString, MultiPolygon, Polygon};

use crate::mesh_cache::{StageMesh, StagePoint};
use crate::surface_draw::QUAD_GRID;
use crate::surfaces::{Shape, Surface};

/// Grid cells per side with a fine warp, so the mesh bends smoothly.
const WARP_GRID: usize = 24;
/// Grid cells per side with soft edges, so the fade is smooth.
const FEATHER_GRID: usize = 32;

/// The surface's mesh on stage, picture coordinates set from the surface's
/// own coordinates, faded near soft edges.
#[must_use]
pub fn build(surface: &Surface) -> StageMesh {
    let cells = if surface.feather > 0.0 {
        FEATHER_GRID
    } else if surface.warp.is_some() {
        WARP_GRID
    } else {
        QUAD_GRID
    };
    let outline = surface.local_outline();
    let whole_square = matches!(surface.shape, Shape::Quad(_));
    let region = MultiPolygon::new(vec![polygon(&outline)]);
    let holes = MultiPolygon::new(surface.cutouts.iter().map(|c| polygon(&c.points)).collect());
    let hole_bounds: Vec<Rect> = surface.cutouts.iter().map(|c| Rect::from_points(&c.points)).collect();
    let edges = Edges::of(surface, &outline);
    let mut mesh = StageMesh::default();
    for col in 0..cells {
        let column = strip(cell_rect(col, 0, cells).union(cell_rect(col, cells - 1, cells)));
        let region = if whole_square { None } else { Some(region.intersection(&column)) };
        let holes = holes.intersection(&column);
        for row in 0..cells {
            let cell = cell_rect(col, row, cells);
            let square = rectangle(cell);
            let inside = region.as_ref().map_or_else(|| square.clone(), |region| square.intersection(region));
            let pieces = if hole_bounds.iter().any(|b| b.intersects(cell)) { inside.difference(&holes) } else { inside };
            for piece in &pieces {
                add_piece(&mut mesh, piece, &|uv| StagePoint {
                    pos: surface.local_to_stage(uv),
                    uv,
                    fade: edges.fade(uv, surface.feather),
                });
            }
        }
    }
    mesh
}

/// Every edge a soft edge fades along: the outline and the holes.
struct Edges {
    /// In surface coordinates (0..1), like the soft edge's width.
    segments: Vec<(Pos2, Pos2)>,
}

impl Edges {
    fn of(surface: &Surface, outline: &[Pos2]) -> Self {
        let mut segments = ring_segments(outline);
        for cutout in &surface.cutouts {
            segments.extend(ring_segments(&cutout.points));
        }
        Self { segments }
    }

    /// 1 inside, falling smoothly to 0 on an edge.
    fn fade(&self, uv: Pos2, width: f32) -> f32 {
        if width <= 0.0 {
            return 1.0;
        }
        let d = self.segments.iter().map(|(a, b)| distance_to_segment(uv, *a, *b)).fold(f32::INFINITY, f32::min);
        let x = (d / width).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    }
}

fn ring_segments(points: &[Pos2]) -> Vec<(Pos2, Pos2)> {
    (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()])).collect()
}

fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

fn cell_rect(col: usize, row: usize, cells: usize) -> Rect {
    #[allow(clippy::cast_precision_loss)] // grid indices are tiny
    let step = 1.0 / cells as f32;
    #[allow(clippy::cast_precision_loss)] // grid indices are tiny
    let min = Pos2::new(col as f32 * step, row as f32 * step);
    Rect::from_min_size(min, egui::Vec2::splat(step))
}

/// The column `area` of the grid, half as wide again: where an outline is
/// cut to it falls outside the column's cells, which see it as it was.
fn strip(area: Rect) -> MultiPolygon<f64> {
    rectangle(area.expand(area.width() / 4.0))
}

fn rectangle(r: Rect) -> MultiPolygon<f64> {
    MultiPolygon::new(vec![polygon(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()])])
}

fn polygon(points: &[Pos2]) -> Polygon<f64> {
    let ring: Vec<Coord<f64>> = points.iter().map(|p| Coord { x: f64::from(p.x), y: f64::from(p.y) }).collect();
    Polygon::new(LineString::new(ring), Vec::new())
}

/// Triangulates one piece (with its own holes) and adds it to the mesh.
fn add_piece(mesh: &mut StageMesh, piece: &Polygon<f64>, point: &dyn Fn(Pos2) -> StagePoint) {
    let mut flat: Vec<f64> = Vec::new();
    let mut hole_starts: Vec<usize> = Vec::new();
    for (ring_index, ring) in std::iter::once(piece.exterior()).chain(piece.interiors()).enumerate() {
        if ring_index > 0 {
            hole_starts.push(flat.len() / 2);
        }
        let coords = &ring.0;
        // geo closes rings by repeating the first point; earcut does not want it.
        let open = coords.len().saturating_sub(usize::from(coords.first() == coords.last()));
        flat.extend(coords[..open].iter().flat_map(|c| [c.x, c.y]));
    }
    let Ok(triangles) = earcutr::earcut(&flat, &hole_starts, 2) else { return };
    let Ok(base) = u32::try_from(mesh.points.len()) else { return };
    for xy in flat.as_chunks::<2>().0 {
        #[allow(clippy::cast_possible_truncation)] // coordinates in 0..1
        let uv = Pos2::new(xy[0] as f32, xy[1] as f32);
        mesh.points.push(point(uv));
    }
    for tri in triangles.as_chunks::<3>().0 {
        if let (Ok(a), Ok(b), Ok(c)) = (u32::try_from(tri[0]), u32::try_from(tri[1]), u32::try_from(tri[2])) {
            mesh.indices.extend([base + a, base + b, base + c]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas_draw::Transform;
    use crate::surfaces::Cutout;
    use crate::warp::WarpGrid;
    use egui::{Color32, Mesh, TextureId};

    fn area(mesh: &Mesh) -> f32 {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| mesh.vertices[i as usize].pos);
                ((b - a).x * (c - a).y - (b - a).y * (c - a).x).abs() / 2.0
            })
            .sum()
    }

    fn square_surface() -> Surface {
        Surface::new("Mur", Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0), Pos2::new(0.0, 10.0)]))
    }

    /// The surface's mesh, one screen point per metre.
    fn drawn(surface: &Surface) -> Mesh {
        build(surface).on_screen(Transform { origin: Pos2::ZERO, zoom: 1.0 }, TextureId::default(), Color32::WHITE)
    }

    #[test]
    fn a_cutout_removes_its_area_from_a_quad() {
        let mut surface = square_surface();
        surface.cutouts.push(Cutout { points: vec![Pos2::new(0.2, 0.2), Pos2::new(0.6, 0.2), Pos2::new(0.6, 0.7), Pos2::new(0.2, 0.7)] });
        let mesh = drawn(&surface);
        assert!((area(&mesh) - (100.0 - 20.0)).abs() < 0.01, "area {}", area(&mesh));
    }

    #[test]
    fn a_cutout_removes_its_area_from_a_triangle() {
        let triangle = Shape::Triangle([Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(0.0, 10.0)]);
        let mut surface = Surface::new("T", triangle);
        surface.cutouts.push(Cutout { points: vec![Pos2::new(0.1, 0.1), Pos2::new(0.3, 0.1), Pos2::new(0.3, 0.3), Pos2::new(0.1, 0.3)] });
        let mesh = drawn(&surface);
        assert!((area(&mesh) - (50.0 - 4.0)).abs() < 0.01, "area {}", area(&mesh));
    }

    /// A closed wavy line of 900 points around the middle, crossing many
    /// cells of the grid.
    fn wavy(radius: f32) -> Vec<Pos2> {
        let turn = |i: u16| f32::from(i) / 900.0 * std::f32::consts::TAU;
        (0..900).map(turn).map(|a| Pos2::new(0.5, 0.5) + egui::Vec2::angled(a) * (radius + 0.04 * (a * 40.0).sin())).collect()
    }

    /// What a closed line surrounds.
    fn surrounded(points: &[Pos2]) -> f32 {
        points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f32>().abs() / 2.0
    }

    #[test]
    fn a_detailed_cutout_removes_exactly_its_area() {
        let hole = wavy(0.3);
        let mut quad = square_surface();
        quad.cutouts.push(Cutout { points: hole.clone() });
        let expected = 100.0 * (1.0 - surrounded(&hole));
        assert!((area(&drawn(&quad)) - expected).abs() < 0.02, "{} for {expected}", area(&drawn(&quad)));
        // A detailed outline too, larger than its hole.
        let outline: Vec<Pos2> = wavy(0.45).into_iter().map(|p| p * 10.0).collect();
        let mut free = Surface::new("Libre", Shape::Polygon(outline.clone()));
        let bounds = free.shape.bounds();
        free.cutouts.push(Cutout { points: hole.clone() });
        let expected = surrounded(&outline) - surrounded(&hole) * bounds.area();
        assert!((area(&drawn(&free)) - expected).abs() < 0.02, "{} for {expected}", area(&drawn(&free)));
    }

    #[test]
    fn a_moved_warp_point_moves_the_mesh() {
        let mut surface = square_surface();
        surface.warp = Some(WarpGrid::new(2, 2));
        surface.set_warp_point(4, Pos2::new(7.0, 5.0));
        let mesh = drawn(&surface);
        let centre = mesh.vertices.iter().find(|v| v.uv.distance(Pos2::new(0.5, 0.5)) < 1e-4).map(|v| v.pos);
        assert_eq!(centre, Some(Pos2::new(7.0, 5.0)));
    }

    #[test]
    fn soft_edges_fade_to_nothing_on_the_outline() {
        let mut surface = square_surface();
        surface.feather = 0.1;
        let mesh = drawn(&surface);
        let corner = mesh.vertices.iter().find(|v| v.uv == Pos2::ZERO).map(|v| v.color.a());
        let centre = mesh.vertices.iter().find(|v| v.uv.distance(Pos2::new(0.5, 0.5)) < 1e-4).map(|v| v.color.a());
        assert_eq!(corner, Some(0));
        assert_eq!(centre, Some(255));
    }
}
