//! Draws projection surfaces with their picture warped into the shape, and
//! the editing handles of the selected one. A quad is drawn as a fine grid
//! so its picture bends smoothly when a corner is dragged.

use egui::{Color32, Mesh, Painter, Pos2, Rect, Shape as EguiShape, Stroke, TextureId};

use crate::canvas_draw::{Scene, Transform};
use crate::layers::surface_visible;
use crate::state::Setting;
use crate::surfaces::{Shape, Surface};
use crate::theme;

/// Colour of a surface with nothing to play: black, like a real output.
const EMPTY: Color32 = Color32::from_rgb(0x08, 0x08, 0x0A);
/// Colour of cut-out outlines and handles.
pub const CUTOUT: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x45);

/// Grid cells per side when warping a quad.
pub const QUAD_GRID: usize = 12;
/// Radius of an editing handle, in screen points.
pub const HANDLE_RADIUS: f32 = 5.0;

/// Draws every visible surface from the bottom layer to the top one.
pub fn draw_surfaces(painter: &Painter, scene: &Scene<'_>, selected: Option<usize>, edit: bool) {
    for (index, surface) in scene.show.surfaces.iter().enumerate() {
        if !surface_visible(scene.show, index) {
            if selected == Some(index) {
                draw_selection(painter, surface, scene.t, false);
            }
            continue;
        }
        draw_surface(painter, scene, index);
        if selected == Some(index) {
            draw_selection(painter, surface, scene.t, edit && !surface.locked);
        }
    }
}

fn draw_surface(painter: &Painter, scene: &Scene<'_>, index: usize) {
    let surface = &scene.show.surfaces[index];
    painter.add(EguiShape::mesh(surface_mesh(scene, index)));
    let outline: Vec<Pos2> = surface
        .shape
        .outline()
        .iter()
        .map(|p| scene.t.to_screen(*p))
        .collect();
    painter.add(EguiShape::closed_line(
        outline,
        Stroke::new(1.0, theme::BORDER),
    ));
}

/// The textured mesh of one surface on screen: its picture (or black for a
/// mask), with master, opacity and a picture spread over a group applied.
#[must_use]
pub fn surface_mesh(scene: &Scene<'_>, index: usize) -> Mesh {
    let surface = &scene.show.surfaces[index];
    let level = if scene.show.blackout {
        0.0
    } else {
        scene.show.master
    };
    let (texture, color) = if surface.mask {
        (TextureId::default(), Color32::BLACK)
    } else {
        match scene.layers.surface_texture(index) {
            Some(texture) => (texture, theme::dim(Color32::WHITE, level)),
            None => (TextureId::default(), EMPTY),
        }
    };
    let opacity = scene
        .show
        .output
        .number(Setting::SurfaceOpacity(index), 1.0);
    let tint = if surface.mask {
        color
    } else {
        color.gamma_multiply(opacity.clamp(0.0, 1.0))
    };
    let spread = scene.show.output.index(Setting::SurfaceSpan(index)).map(|_| scene.show.picture_bounds(index));
    let mut shape_mesh = if surface.cutouts.is_empty() {
        mesh(&surface.shape, scene.t, texture, tint)
    } else {
        crate::cutout_mesh::build(surface, scene.t, texture, tint)
    };
    if let Some(bounds) = spread {
        spread_uv(&mut shape_mesh, scene.t, bounds);
    }
    shape_mesh
}

/// Re-maps a mesh so the picture covers `bounds` (a whole group's area)
/// instead of the single surface: each surface shows its part of the image.
fn spread_uv(mesh: &mut Mesh, t: Transform, bounds: Rect) {
    let size = bounds.size().max(egui::Vec2::splat(1e-3));
    for vertex in &mut mesh.vertices {
        let p = t.to_stage(vertex.pos);
        vertex.uv = Pos2::new((p.x - bounds.left()) / size.x, (p.y - bounds.top()) / size.y);
    }
}

/// A textured mesh filling the shape, picture stretched over its bounds.
fn mesh(shape: &Shape, t: Transform, texture: TextureId, tint: Color32) -> Mesh {
    match shape {
        Shape::Quad(corners) => quad_mesh(corners, t, texture, tint),
        other => outline_mesh(&other.outline(), t, texture, tint),
    }
}

fn quad_mesh(c: &[Pos2; 4], t: Transform, texture: TextureId, tint: Color32) -> Mesh {
    let mut mesh = Mesh::with_texture(texture);
    for row in 0..=QUAD_GRID {
        for col in 0..=QUAD_GRID {
            let (u, v) = (fraction(col), fraction(row));
            let top = c[0] + (c[1] - c[0]) * u;
            let bottom = c[3] + (c[2] - c[3]) * u;
            let p = top + (bottom - top) * v;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: t.to_screen(p),
                uv: Pos2::new(u, v),
                color: tint,
            });
        }
    }
    let stride = u32::try_from(QUAD_GRID + 1).unwrap_or(1);
    let cells = u32::try_from(QUAD_GRID).unwrap_or(0);
    for row in 0..cells {
        for col in 0..cells {
            let i = row * stride + col;
            mesh.add_triangle(i, i + 1, i + stride);
            mesh.add_triangle(i + 1, i + stride + 1, i + stride);
        }
    }
    mesh
}

/// Triangulates any outline (also concave ones from SVG files).
fn outline_mesh(points: &[Pos2], t: Transform, texture: TextureId, tint: Color32) -> Mesh {
    let mut mesh = Mesh::with_texture(texture);
    let bounds = Rect::from_points(points);
    let size = bounds.size().max(egui::Vec2::splat(1e-3));
    for p in points {
        let uv = Pos2::new(
            (p.x - bounds.left()) / size.x,
            (p.y - bounds.top()) / size.y,
        );
        mesh.vertices.push(egui::epaint::Vertex {
            pos: t.to_screen(*p),
            uv,
            color: tint,
        });
    }
    let flat: Vec<f32> = points.iter().flat_map(|p| [p.x, p.y]).collect();
    let triangles = earcutr::earcut(&flat, &[], 2).unwrap_or_default();
    for tri in triangles.as_chunks::<3>().0 {
        if let (Ok(a), Ok(b), Ok(c)) = (
            u32::try_from(tri[0]),
            u32::try_from(tri[1]),
            u32::try_from(tri[2]),
        ) {
            mesh.add_triangle(a, b, c);
        }
    }
    mesh
}

fn draw_selection(painter: &Painter, surface: &Surface, t: Transform, editable: bool) {
    let outline: Vec<Pos2> = surface
        .shape
        .outline()
        .iter()
        .map(|p| t.to_screen(*p))
        .collect();
    painter.add(EguiShape::closed_line(
        outline,
        Stroke::new(2.0, theme::ACCENT),
    ));
    let cut = Stroke::new(1.5, CUTOUT);
    for outline in surface.cutout_outlines() {
        let mut closed: Vec<Pos2> = outline.iter().map(|p| t.to_screen(*p)).collect();
        if let Some(first) = closed.first().copied() {
            closed.push(first);
        }
        painter.extend(EguiShape::dashed_line(&closed, cut, 5.0, 3.0));
    }
    if !editable {
        return;
    }
    for handle in surface.shape.handles() {
        let center = t.to_screen(handle);
        painter.circle_filled(center, HANDLE_RADIUS, theme::BG_PANEL);
        painter.circle_stroke(center, HANDLE_RADIUS, Stroke::new(2.0, theme::ACCENT));
    }
    for cutout in &surface.cutouts {
        for uv in &cutout.points {
            let square = Rect::from_center_size(t.to_screen(surface.shape.local_to_stage(*uv)), egui::Vec2::splat(HANDLE_RADIUS * 1.8));
            painter.rect_filled(square, egui::CornerRadius::same(1), theme::BG_PANEL);
            painter.rect_stroke(square, egui::CornerRadius::same(1), Stroke::new(2.0, CUTOUT), egui::StrokeKind::Inside);
        }
    }
}

/// Point of a cut-out under a screen point: (cut-out, point).
#[must_use]
pub fn cutout_handle_at(surface: &Surface, t: Transform, pointer: Pos2) -> Option<(usize, usize)> {
    surface.cutouts.iter().enumerate().find_map(|(c, cutout)| {
        cutout
            .points
            .iter()
            .position(|uv| t.to_screen(surface.shape.local_to_stage(*uv)).distance(pointer) <= HANDLE_RADIUS + 3.0)
            .map(|p| (c, p))
    })
}

/// Topmost visible surface under a stage point.
#[must_use]
pub fn surface_at(show: &crate::model::Show, p: Pos2) -> Option<usize> {
    (0..show.surfaces.len())
        .rev()
        .find(|i| surface_visible(show, *i) && show.surfaces[*i].covers(p))
}

/// Handle of a surface under a screen point, if any.
#[must_use]
pub fn handle_at(surface: &Surface, t: Transform, pointer: Pos2) -> Option<usize> {
    surface
        .shape
        .handles()
        .iter()
        .position(|h| t.to_screen(*h).distance(pointer) <= HANDLE_RADIUS + 3.0)
}

fn fraction(i: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)] // grid indices are tiny
    let v = i as f32 / QUAD_GRID as f32;
    v
}
