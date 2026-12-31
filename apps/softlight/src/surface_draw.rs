//! Draws projection surfaces with their picture warped into the shape, and
//! the editing handles of the selected one. A quad is drawn as a fine grid
//! so its picture bends smoothly when a corner is dragged.
//!
//! The plan (`canvas`) calls `draw_surfaces` every frame on the window's
//! thread, and its pointer uses the hit tests at the end of this file
//! (`handle_at`, `surface_at`…). `surface_mesh` is shared with the output
//! views (`output_view`). A plain quad is laid again once per view per
//! frame; any other surface is cut into triangles once and kept until its
//! geometry changes (`mesh_cache`). A surface in « Produit » or « Écran »
//! is laid by its own program (`blend_draw`), the others as egui's shapes.

use egui::{Color32, Mesh, Painter, Pos2, Rect, Shape as EguiShape, Stroke, TextureId};

use crate::blend_draw::{Blend, Laying};
use crate::canvas_draw::{Scene, Transform};
use crate::layers::surface_visible;
use crate::mesh_cache::{StageMesh, StagePoint};
use crate::state::Setting;
use crate::surfaces::{Shape, Surface};
use crate::theme;

/// Colour of cut-out outlines and handles.
pub const CUTOUT: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x45);
/// Colour of the fine warp grid.
pub const WARP: Color32 = Color32::from_rgb(0xC0, 0x8B, 0xFF);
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
        let playing = scene.show.tried_on(index).unwrap_or_else(|| scene.show.output.media(Setting::SurfaceMedia(index)));
        crate::laser_draw::draw_on_plan(painter, scene, index, playing);
        if selected == Some(index) {
            draw_selection(painter, surface, scene.t, edit && !surface.locked);
        }
    }
}

fn draw_surface(painter: &Painter, scene: &Scene<'_>, index: usize) {
    let surface = &scene.show.surfaces[index];
    let tried = scene.show.tried_on(index);
    let (mesh, level) = match tried {
        // Until its first picture comes, what plays stays. Shown whatever
        // the master and the blackout: a trial is prepared, not played.
        Some(media) => {
            let picture = media.and_then(|_| scene.layers.trial_texture(surface.id).or_else(|| scene.layers.surface_texture(index)));
            (picture_mesh(scene, index, picture, 1.0), 1.0)
        }
        None => (surface_mesh(scene, index), surface_level(scene.show)),
    };
    if let Some(mesh) = mesh {
        laying(scene, index, level).lay(painter, mesh);
    }
    let moved = scene.show.surface_move(index);
    let outline: Vec<Pos2> = surface.stage_outline().iter().map(|p| scene.t.to_screen(moved.map_or(*p, |m| m.there(*p)))).collect();
    if tried.is_some() {
        let mut closed = outline.clone();
        closed.extend(outline.first());
        painter.extend(EguiShape::dashed_line(&closed, Stroke::new(2.0, theme::ACCENT), 8.0, 5.0));
        return;
    }
    painter.add(EguiShape::closed_line(outline, Stroke::new(1.0, theme::BORDER)));
}

/// The textured mesh of one surface on screen: its picture (or black for a
/// mask), with master, opacity, blend and a picture spread over a group
/// applied. The picture frame is already in the texture (the correction
/// pass of `layers` lays it). `None` for a surface with nothing to play: it
/// hides nothing of what is below it, on the plan and on the outputs (only
/// a mask is black for want of a picture).
#[must_use]
pub fn surface_mesh(scene: &Scene<'_>, index: usize) -> Option<Mesh> {
    picture_mesh(scene, index, scene.layers.surface_texture(index), surface_level(scene.show))
}

/// The master's level of what plays on the surfaces: 0 in a blackout.
#[must_use]
pub fn surface_level(show: &crate::model::Show) -> f32 {
    if show.blackout { 0.0 } else { show.master }
}

/// How the mesh of surface `index` is laid at `level` (`blend_draw`): with
/// its fusion; a mask hides what is below, as « Normal ».
#[must_use]
pub fn laying<'a>(scene: &Scene<'a>, index: usize, level: f32) -> Laying<'a> {
    let mask = scene.show.surfaces.get(index).is_some_and(|s| s.mask);
    Laying { blend: if mask { Blend::Normal } else { blend_of(scene.show, index) }, level, layers: scene.layers }
}

/// The fusion chosen for surface `index`.
fn blend_of(show: &crate::model::Show, index: usize) -> Blend {
    Blend::from_index(show.output.index(Setting::SurfaceBlend(index)))
}

/// `surface_mesh` with this picture, at this level.
fn picture_mesh(scene: &Scene<'_>, index: usize, picture: Option<TextureId>, level: f32) -> Option<Mesh> {
    let surface = &scene.show.surfaces[index];
    let blend = blend_of(scene.show, index);
    let (texture, color) = if surface.mask {
        (TextureId::default(), Color32::BLACK)
    } else {
        // « Produit » and « Écran » take the master in their program.
        (picture?, theme::dim(Color32::WHITE, blend.tint_level(level)))
    };
    let opacity = scene.show.output.number(Setting::SurfaceOpacity(index), 1.0);
    let mut tint = if surface.mask { color } else { color.gamma_multiply(opacity.clamp(0.0, 1.0)) };
    if !surface.mask && blend == Blend::Add {
        // In egui's premultiplied colours, a zero alpha adds light.
        tint = Color32::from_rgba_premultiplied(tint.r(), tint.g(), tint.b(), 0);
    }
    let mut shape_mesh = if !detailed(surface) && matches!(surface.shape, Shape::Quad(_)) {
        quad_mesh(surface, scene.t, texture, tint)
    } else {
        scene.layers.meshes().mesh(surface, stage_mesh).on_screen(scene.t, texture, tint)
    };
    if scene.show.output.index(Setting::SurfaceSpan(index)).is_some() {
        spread_uv(&mut shape_mesh, scene.t, scene.show.picture_bounds(index));
    }
    if surface.mask {
        // No picture: a flat colour, so the mask really hides what is
        // below it.
        for vertex in &mut shape_mesh.vertices {
            vertex.uv = egui::epaint::WHITE_UV;
        }
    }
    // Moved by a big timeline, with its picture as it is laid at its place.
    if let Some(moved) = scene.show.surface_move(index) {
        if !moved.seen() {
            return None;
        }
        for vertex in &mut shape_mesh.vertices {
            vertex.pos = scene.t.to_screen(moved.there(scene.t.to_stage(vertex.pos)));
        }
    }
    Some(shape_mesh)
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

/// Whether the surface needs the detailed mesh of `fine_mesh`.
fn detailed(surface: &Surface) -> bool {
    !surface.cutouts.is_empty() || surface.warp.is_some() || surface.feather > 0.0
}

/// The surface cut into triangles on stage: slow with many points, so
/// asked through `mesh_cache`.
pub fn stage_mesh(surface: &Surface) -> StageMesh {
    if detailed(surface) { crate::fine_mesh::build(surface) } else { outline_mesh(surface) }
}

/// A quad as a fine grid laid in perspective, so the picture follows the
/// angle of the wall.
fn quad_mesh(surface: &Surface, t: Transform, texture: TextureId, tint: Color32) -> Mesh {
    let mut mesh = Mesh::with_texture(texture);
    for row in 0..=QUAD_GRID {
        for col in 0..=QUAD_GRID {
            let uv = Pos2::new(fraction(col), fraction(row));
            mesh.vertices.push(egui::epaint::Vertex { pos: t.to_screen(surface.flat_to_stage(uv)), uv, color: tint });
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

/// Triangulates any outline (also concave ones from SVG files), picture
/// stretched over the rectangle around it, turned with it.
fn outline_mesh(surface: &Surface) -> StageMesh {
    let points = surface.shape.outline();
    let flat: Vec<f32> = points.iter().flat_map(|p| [p.x, p.y]).collect();
    let points = points.into_iter().zip(surface.local_outline()).map(|(pos, uv)| StagePoint { pos, uv, fade: 1.0 }).collect();
    let mut mesh = StageMesh { points, indices: Vec::new() };
    let triangles = earcutr::earcut(&flat, &[], 2).unwrap_or_default();
    for tri in triangles.as_chunks::<3>().0 {
        if let (Ok(a), Ok(b), Ok(c)) = (u32::try_from(tri[0]), u32::try_from(tri[1]), u32::try_from(tri[2])) {
            mesh.indices.extend([a, b, c]);
        }
    }
    mesh
}

fn draw_selection(painter: &Painter, surface: &Surface, t: Transform, editable: bool) {
    let outline: Vec<Pos2> = surface.stage_outline().iter().map(|p| t.to_screen(*p)).collect();
    painter.add(EguiShape::closed_line(outline, Stroke::new(2.0, theme::ACCENT)));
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
    draw_warp_grid(painter, surface, t);
    for handle in surface.shape.handles() {
        let center = t.to_screen(handle);
        painter.circle_filled(center, HANDLE_RADIUS, theme::BG_PANEL);
        painter.circle_stroke(center, HANDLE_RADIUS, Stroke::new(2.0, theme::ACCENT));
    }
    for cutout in &surface.cutouts {
        for uv in &cutout.points {
            let square = Rect::from_center_size(t.to_screen(surface.local_to_stage(*uv)), egui::Vec2::splat(HANDLE_RADIUS * 1.8));
            painter.rect_filled(square, egui::CornerRadius::same(1), theme::BG_PANEL);
            painter.rect_stroke(square, egui::CornerRadius::same(1), Stroke::new(2.0, CUTOUT), egui::StrokeKind::Inside);
        }
    }
}

/// Lines and diamond handles of the fine warp grid.
fn draw_warp_grid(painter: &Painter, surface: &Surface, t: Transform) {
    let Some(grid) = &surface.warp else { return };
    let stroke = Stroke::new(1.0, theme::dim(WARP, 0.6));
    let line = |from: Pos2, to: Pos2| -> Vec<Pos2> {
        (0..=16).map(|s| {
            #[allow(clippy::cast_precision_loss)] // 16 steps
            let f = s as f32 / 16.0;
            t.to_screen(surface.local_to_stage(from + (to - from) * f))
        }).collect()
    };
    for col in 0..=grid.cols {
        #[allow(clippy::cast_precision_loss)] // small grids
        let u = col as f32 / grid.cols as f32;
        painter.add(EguiShape::line(line(Pos2::new(u, 0.0), Pos2::new(u, 1.0)), stroke));
    }
    for row in 0..=grid.rows {
        #[allow(clippy::cast_precision_loss)] // small grids
        let v = row as f32 / grid.rows as f32;
        painter.add(EguiShape::line(line(Pos2::new(0.0, v), Pos2::new(1.0, v)), stroke));
    }
    for p in surface.warp_points() {
        let c = t.to_screen(p);
        let r = HANDLE_RADIUS;
        let diamond = vec![c + egui::vec2(0.0, -r), c + egui::vec2(r, 0.0), c + egui::vec2(0.0, r), c + egui::vec2(-r, 0.0)];
        painter.add(EguiShape::convex_polygon(diamond, theme::BG_PANEL, Stroke::new(2.0, WARP)));
    }
}

/// Point of the fine warp grid under a screen point.
#[must_use]
pub fn warp_handle_at(surface: &Surface, t: Transform, pointer: Pos2) -> Option<usize> {
    surface.warp_points().iter().position(|p| t.to_screen(*p).distance(pointer) <= crate::canvas_grab::GRAB_RADIUS)
}

/// Point of a cut-out under a screen point: (cut-out, point).
#[must_use]
pub fn cutout_handle_at(surface: &Surface, t: Transform, pointer: Pos2) -> Option<(usize, usize)> {
    surface.cutouts.iter().enumerate().find_map(|(c, cutout)| {
        cutout
            .points
            .iter()
            .position(|uv| t.to_screen(surface.local_to_stage(*uv)).distance(pointer) <= crate::canvas_grab::GRAB_RADIUS)
            .map(|p| (c, p))
    })
}
/// Whether surface `index` covers a stage point, where it is now.
#[must_use]
pub fn covers(show: &crate::model::Show, index: usize, p: Pos2) -> bool {
    let at_its_place = show.surface_move(index).map_or(Some(p), |moved| moved.back(p));
    at_its_place.is_some_and(|p| show.surfaces.get(index).is_some_and(|s| s.covers(p)))
}

/// Topmost visible surface under a stage point, where it is now.
#[must_use]
pub fn surface_at(show: &crate::model::Show, p: Pos2) -> Option<usize> {
    (0..show.surfaces.len())
        .rev()
        .find(|i| surface_visible(show, *i) && covers(show, *i, p))
}

/// Handle of a surface under a screen point, if any.
#[must_use]
pub fn handle_at(surface: &Surface, t: Transform, pointer: Pos2) -> Option<usize> {
    surface
        .shape
        .handles()
        .iter()
        .position(|h| t.to_screen(*h).distance(pointer) <= crate::canvas_grab::GRAB_RADIUS)
}

fn fraction(i: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)] // grid indices are tiny
    let v = i as f32 / QUAD_GRID as f32;
    v
}
