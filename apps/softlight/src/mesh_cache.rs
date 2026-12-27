//! Surface meshes kept from one frame to the next. Cutting a surface into
//! triangles is slow when its outline or its holes have many points
//! (`fine_mesh`, `outline_mesh`), and the plan and every output window
//! show the same surfaces 60 times a second: the triangles are worked out
//! once, in stage metres, and again only when the surface's geometry
//! changes. Each view then only places them on its own screen.
//!
//! Owned by `Layers`, which every view already receives. Read and filled
//! by `surface_draw::surface_mesh`, emptied of deleted surfaces by
//! `Layers::update`, all on the window's thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use egui::epaint::Vertex;
use egui::{Color32, Mesh, Pos2, TextureId};

use crate::canvas_draw::Transform;
use crate::surface_id::SurfaceId;
use crate::surfaces::{Cutout, Shape, Surface};
use crate::warp::WarpGrid;

/// One corner of a triangle, whatever the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StagePoint {
    /// On stage, in metres.
    pub pos: Pos2,
    /// In the surface's own coordinates (0..1): where in the picture.
    pub uv: Pos2,
    /// 1 inside, down to 0 on a soft edge.
    pub fade: f32,
}

/// A surface cut into triangles, in stage metres.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StageMesh {
    /// The corners the triangles share.
    pub points: Vec<StagePoint>,
    /// Three indices into `points` per triangle.
    pub indices: Vec<u32>,
}

impl StageMesh {
    /// Placed in a view, `tint` colouring every corner, faded near soft
    /// edges.
    #[must_use]
    pub fn on_screen(&self, t: Transform, texture: TextureId, tint: Color32) -> Mesh {
        let vertex = |p: &StagePoint| Vertex { pos: t.to_screen(p.pos), uv: p.uv, color: tint.gamma_multiply(p.fade) };
        let mut mesh = Mesh::with_texture(texture);
        mesh.vertices = self.points.iter().map(vertex).collect();
        mesh.indices.clone_from(&self.indices);
        mesh
    }
}

/// A mesh, and the geometry it was made from: everything `Surface` has
/// that moves a triangle.
#[derive(Debug)]
struct Kept {
    shape: Shape,
    cutouts: Vec<Cutout>,
    warp: Option<WarpGrid>,
    feather: f32,
    turn: f32,
    mesh: Arc<StageMesh>,
}

impl Kept {
    fn new(surface: &Surface, mesh: Arc<StageMesh>) -> Self {
        Self { shape: surface.shape.clone(), cutouts: surface.cutouts.clone(), warp: surface.warp.clone(), feather: surface.feather, turn: surface.turn, mesh }
    }

    #[allow(clippy::float_cmp)] // any change at all asks for a new mesh
    fn suits(&self, surface: &Surface) -> bool {
        self.shape == surface.shape && self.cutouts == surface.cutouts && self.warp == surface.warp && self.feather == surface.feather && self.turn == surface.turn
    }
}

/// The meshes of the show's surfaces.
#[derive(Debug, Default)]
pub struct MeshCache {
    kept: RefCell<HashMap<SurfaceId, Kept>>,
}

impl MeshCache {
    /// The surface's mesh: the one kept, or `build`'s if its geometry
    /// changed (or was never seen).
    pub fn mesh(&self, surface: &Surface, build: impl FnOnce(&Surface) -> StageMesh) -> Arc<StageMesh> {
        if let Some(kept) = self.kept.borrow().get(&surface.id).filter(|k| k.suits(surface)) {
            return Arc::clone(&kept.mesh);
        }
        let mesh = Arc::new(build(surface));
        self.kept.borrow_mut().insert(surface.id, Kept::new(surface, Arc::clone(&mesh)));
        mesh
    }

    /// Forgets the surfaces that are no longer in the show.
    pub fn keep_only(&self, surfaces: &[Surface]) {
        self.kept.borrow_mut().retain(|id, _| surfaces.iter().any(|s| s.id == *id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Vec2;

    fn wall() -> Surface {
        let corners = [Pos2::ZERO, Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0), Pos2::new(0.0, 10.0)];
        let mut surface = Surface::new("Mur", Shape::Quad(corners));
        surface.cutouts.push(Cutout::centered());
        surface
    }

    #[test]
    fn a_surface_that_does_not_change_is_built_once() {
        let cache = MeshCache::default();
        let mut surface = wall();
        let first = cache.mesh(&surface, crate::fine_mesh::build);
        // What does not move a triangle asks for nothing.
        surface.name = "Autre nom".into();
        surface.locked = true;
        let again = cache.mesh(&surface, |_| panic!("built twice"));
        assert!(Arc::ptr_eq(&first, &again));
    }

    #[test]
    fn every_change_of_geometry_gives_the_new_mesh() {
        let moved = |s: &mut Surface| s.shape = Shape::Ellipse { center: Pos2::ZERO, radius: Vec2::splat(2.0), turn: 0.0 };
        type Change<'a> = (&'a str, &'a dyn Fn(&mut Surface));
        let changes: [Change<'_>; 6] = [
            ("shape", &moved),
            ("turned", &|s| *s = s.turned_to(30.0)),
            ("hole moved", &|s| s.cutouts[0].points[0].x -= 0.01),
            ("hole removed", &|s| s.cutouts.clear()),
            ("fine warp", &|s| {
                s.warp = Some(WarpGrid::new(2, 2));
                s.set_warp_point(4, Pos2::new(7.0, 5.0));
            }),
            ("soft edge", &|s| s.feather = 0.1),
        ];
        for (what, change) in changes {
            let cache = MeshCache::default();
            let mut surface = wall();
            let before = cache.mesh(&surface, crate::fine_mesh::build);
            change(&mut surface);
            let after = cache.mesh(&surface, crate::fine_mesh::build);
            assert_ne!(before, after, "{what}");
            assert_eq!(*after, crate::fine_mesh::build(&surface), "{what}");
        }
        // How it lies alone, its points as they were.
        let cache = MeshCache::default();
        let mut pyramid = Surface::new("Pyramide", Shape::Triangle([Pos2::new(5.0, 0.0), Pos2::new(10.0, 8.0), Pos2::new(0.0, 8.0)]));
        let upright = cache.mesh(&pyramid, crate::fine_mesh::build);
        pyramid.turn = 30.0;
        assert_ne!(upright, cache.mesh(&pyramid, crate::fine_mesh::build), "its directions");
    }

    #[test]
    fn a_deleted_surface_is_forgotten_and_the_others_kept() {
        let cache = MeshCache::default();
        let (kept, deleted) = (wall(), wall());
        cache.mesh(&kept, crate::fine_mesh::build);
        cache.mesh(&deleted, crate::fine_mesh::build);
        cache.keep_only(std::slice::from_ref(&kept));
        let ids: Vec<SurfaceId> = cache.kept.borrow().keys().copied().collect();
        assert_eq!(ids, [kept.id]);
    }

    /// What a frame costs with a mask as detailed as those of 20 December
    /// 2026 (2 600 points). `cargo test --release -p softlight -- --ignored
    /// --nocapture a_detailed_mask`
    #[test]
    #[ignore = "a measure, to run in release"]
    #[allow(clippy::print_stdout)]
    fn a_detailed_mask_measured() {
        const POINTS: u16 = 2600;
        const FRAMES: u32 = 50;
        let ring = |radius: f32| -> Vec<Pos2> {
            (0..POINTS)
                .map(|i| {
                    let a = f32::from(i) / f32::from(POINTS) * std::f32::consts::TAU;
                    Pos2::new(0.5, 0.5) + Vec2::angled(a) * (radius + 0.04 * (a * 40.0).sin())
                })
                .collect()
        };
        let mut holed = wall();
        holed.cutouts = vec![Cutout { points: ring(0.35) }];
        let free = Surface::new("Libre", Shape::Polygon(ring(0.45)));
        let t = Transform { origin: Pos2::ZERO, zoom: 100.0 };
        for (name, surface) in [("hole", holed), ("free outline", free)] {
            let start = std::time::Instant::now();
            for _ in 0..FRAMES {
                std::hint::black_box(crate::surface_draw::stage_mesh(&surface).on_screen(t, TextureId::default(), Color32::WHITE));
            }
            let rebuilt = start.elapsed() / FRAMES;
            let cache = MeshCache::default();
            cache.mesh(&surface, crate::surface_draw::stage_mesh);
            let start = std::time::Instant::now();
            for _ in 0..FRAMES {
                std::hint::black_box(cache.mesh(&surface, crate::surface_draw::stage_mesh).on_screen(t, TextureId::default(), Color32::WHITE));
            }
            println!("{name}: rebuilt {rebuilt:?}, kept {:?}", start.elapsed() / FRAMES);
        }
    }
}
