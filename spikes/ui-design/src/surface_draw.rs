//! Draws projection surfaces with their picture warped into the shape, and
//! the editing handles of the selected one. A quad is drawn as a fine grid
//! so its picture bends smoothly when a corner is dragged.

use egui::{Color32, Mesh, Painter, Pos2, Rect, Shape as EguiShape, Stroke, TextureId};

use crate::canvas_draw::{Scene, Transform};
use crate::layers::Layers;
use crate::surfaces::{Content, Shape, Surface};
use crate::theme;

/// Grid cells per side when warping a quad.
const QUAD_GRID: usize = 12;
/// Radius of an editing handle, in screen points.
pub const HANDLE_RADIUS: f32 = 5.0;

/// Draws every visible surface from the bottom layer to the top one.
pub fn draw_surfaces(painter: &Painter, scene: &Scene<'_>, selected: Option<usize>, edit: bool) {
    for (index, surface) in scene.show.surfaces.iter().enumerate() {
        if !surface.visible {
            continue;
        }
        draw_surface(painter, scene, surface);
        if selected == Some(index) {
            draw_selection(painter, surface, scene.t, edit && !surface.locked);
        }
    }
}

fn draw_surface(painter: &Painter, scene: &Scene<'_>, surface: &Surface) {
    let level = if scene.show.blackout {
        0.0
    } else {
        scene.show.master
    };
    let (texture, color) = if surface.mask {
        (TextureId::default(), Color32::BLACK)
    } else {
        match content_texture(surface.content, scene.layers) {
            Some(texture) => (texture, theme::dim(Color32::WHITE, level)),
            None => (
                TextureId::default(),
                theme::dim(fallback_color(surface.content), level),
            ),
        }
    };
    let tint = color.gamma_multiply(surface.opacity.clamp(0.0, 1.0));
    painter.add(EguiShape::mesh(mesh(
        &surface.shape,
        scene.t,
        texture,
        tint,
    )));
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

fn content_texture(content: Content, layers: &Layers) -> Option<TextureId> {
    match content {
        Content::Track(track) => layers.texture(track),
        Content::Media(media) => layers.media_texture(media),
        Content::Color(_) => None,
    }
}

const fn fallback_color(content: Content) -> Color32 {
    match content {
        Content::Color(c) => c,
        // A track with nothing playing shows black, like a real output.
        Content::Track(_) | Content::Media(_) => Color32::from_rgb(0x08, 0x08, 0x0A),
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
    if !editable {
        return;
    }
    for handle in surface.shape.handles() {
        let center = t.to_screen(handle);
        painter.circle_filled(center, HANDLE_RADIUS, theme::BG_PANEL);
        painter.circle_stroke(center, HANDLE_RADIUS, Stroke::new(2.0, theme::ACCENT));
    }
}

/// Topmost visible surface under a stage point.
#[must_use]
pub fn surface_at(surfaces: &[Surface], p: Pos2) -> Option<usize> {
    (0..surfaces.len())
        .rev()
        .find(|i| surfaces[*i].visible && surfaces[*i].shape.contains(p))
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
