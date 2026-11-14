//! The mesh of a surface with cut-outs: the surface's area minus its holes,
//! computed in the surface's own coordinates so the holes follow the warp.
//! A quad is cut cell by cell of its warp grid, so it still bends smoothly.

use egui::epaint::Vertex;
use egui::{Color32, Mesh, Pos2, Rect, TextureId};
use geo::{BooleanOps, Coord, LineString, MultiPolygon, Polygon};

use crate::canvas_draw::Transform;
use crate::surface_draw::QUAD_GRID;
use crate::surfaces::{Shape, Surface};

/// The surface's mesh with its cut-outs removed, picture coordinates set
/// from the surface's own coordinates.
#[must_use]
pub fn build(surface: &Surface, t: Transform, texture: TextureId, tint: Color32) -> Mesh {
    let holes = MultiPolygon::new(surface.cutouts.iter().map(|c| polygon(&c.points)).collect());
    let hole_bounds: Vec<Rect> = surface.cutouts.iter().map(|c| Rect::from_points(&c.points)).collect();
    let mut mesh = Mesh::with_texture(texture);
    let mut add = |piece: &Polygon<f64>| add_piece(&mut mesh, piece, &surface.shape, t, tint);
    match &surface.shape {
        Shape::Quad(_) => {
            for row in 0..QUAD_GRID {
                for col in 0..QUAD_GRID {
                    let cell = cell_rect(col, row);
                    let square = polygon(&[cell.left_top(), cell.right_top(), cell.right_bottom(), cell.left_bottom()]);
                    if hole_bounds.iter().any(|b| b.intersects(cell)) {
                        square.difference(&holes).iter().for_each(&mut add);
                    } else {
                        add(&square);
                    }
                }
            }
        }
        shape => {
            let outline: Vec<Pos2> = shape.outline().iter().map(|p| shape.stage_to_local(*p)).collect();
            polygon(&outline).difference(&holes).iter().for_each(add);
        }
    }
    mesh
}

fn cell_rect(col: usize, row: usize) -> Rect {
    #[allow(clippy::cast_precision_loss)] // grid indices are tiny
    let step = 1.0 / QUAD_GRID as f32;
    #[allow(clippy::cast_precision_loss)] // grid indices are tiny
    let min = Pos2::new(col as f32 * step, row as f32 * step);
    Rect::from_min_size(min, egui::Vec2::splat(step))
}

fn polygon(points: &[Pos2]) -> Polygon<f64> {
    let ring: Vec<Coord<f64>> = points.iter().map(|p| Coord { x: f64::from(p.x), y: f64::from(p.y) }).collect();
    Polygon::new(LineString::new(ring), Vec::new())
}

/// Triangulates one piece (with its own holes) and adds it to the mesh.
fn add_piece(mesh: &mut Mesh, piece: &Polygon<f64>, shape: &Shape, t: Transform, tint: Color32) {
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
    let Ok(base) = u32::try_from(mesh.vertices.len()) else { return };
    for xy in flat.as_chunks::<2>().0 {
        #[allow(clippy::cast_possible_truncation)] // coordinates in 0..1
        let uv = Pos2::new(xy[0] as f32, xy[1] as f32);
        mesh.vertices.push(Vertex { pos: t.to_screen(shape.local_to_stage(uv)), uv, color: tint });
    }
    for tri in triangles.as_chunks::<3>().0 {
        if let (Ok(a), Ok(b), Ok(c)) = (u32::try_from(tri[0]), u32::try_from(tri[1]), u32::try_from(tri[2])) {
            mesh.add_triangle(base + a, base + b, base + c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surfaces::Cutout;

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

    #[test]
    fn a_cutout_removes_its_area_from_a_quad() {
        let quad = Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0), Pos2::new(0.0, 10.0)]);
        let mut surface = Surface::new("Mur", quad);
        surface.cutouts.push(Cutout { points: vec![Pos2::new(0.2, 0.2), Pos2::new(0.6, 0.2), Pos2::new(0.6, 0.7), Pos2::new(0.2, 0.7)] });
        let t = Transform { origin: Pos2::ZERO, zoom: 1.0 };
        let mesh = build(&surface, t, TextureId::default(), Color32::WHITE);
        assert!((area(&mesh) - (100.0 - 20.0)).abs() < 0.01, "area {}", area(&mesh));
    }

    #[test]
    fn a_cutout_removes_its_area_from_a_triangle() {
        let triangle = Shape::Triangle([Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(0.0, 10.0)]);
        let mut surface = Surface::new("T", triangle);
        surface.cutouts.push(Cutout { points: vec![Pos2::new(0.1, 0.1), Pos2::new(0.3, 0.1), Pos2::new(0.3, 0.3), Pos2::new(0.1, 0.3)] });
        let t = Transform { origin: Pos2::ZERO, zoom: 1.0 };
        let mesh = build(&surface, t, TextureId::default(), Color32::WHITE);
        assert!((area(&mesh) - (50.0 - 4.0)).abs() < 0.01, "area {}", area(&mesh));
    }
}
