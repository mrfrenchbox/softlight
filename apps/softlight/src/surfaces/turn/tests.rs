//! A turned surface is the same surface seen from its own place: every
//! kind of shape, with its picture, its hole, its fine warp and its mesh.

use super::*;
use crate::mesh_cache::StageMesh;
use crate::surface_draw::stage_mesh;
use crate::surfaces::Cutout;

const ANGLES: [f32; 5] = [15.0, 30.0, 90.0, -135.0, 180.0];

fn points<const N: usize>(all: [(f32, f32); N]) -> [Pos2; N] {
    all.map(|(x, y)| Pos2::new(x, y))
}

/// One surface of each kind, at its place on a stage, nothing else set.
fn plain() -> Vec<Surface> {
    vec![
        Surface::new("rectangle", Shape::Quad(points([(5.6, 0.8), (14.4, 0.8), (14.4, 3.6), (5.6, 3.6)]))),
        Surface::new("mur vu de côté", Shape::Quad(points([(0.6, 0.7), (4.9, 1.1), (4.7, 3.7), (0.8, 4.1)]))),
        Surface::new("triangle", Shape::Triangle(points([(16.8, 0.5), (19.6, 4.0), (15.0, 3.4)]))),
        Surface::new("forme libre", Shape::Polygon(points([(2.0, 6.0), (7.0, 6.5), (6.5, 8.0), (4.0, 7.5), (3.0, 10.0)]).to_vec())),
        Surface::new("cercle", Shape::Ellipse { center: Pos2::new(5.0, 5.0), radius: Vec2::splat(1.5), turn: 0.0 }),
        Surface::new("ovale", Shape::Ellipse { center: Pos2::new(12.0, 8.0), radius: Vec2::new(3.0, 1.0), turn: 0.0 }),
    ]
}

/// The same with a hole near a corner and a fine warp.
fn detailed() -> Vec<Surface> {
    let mut grid = WarpGrid::new(2, 2);
    grid.offsets[1] = Vec2::new(-0.1, -0.3);
    grid.offsets[4] = Vec2::new(0.25, 0.1);
    let hole = Cutout { points: points([(0.3, 0.4), (0.5, 0.4), (0.45, 0.7), (0.3, 0.6)]).to_vec() };
    plain().into_iter().map(|surface| Surface { cutouts: vec![hole.clone()], warp: Some(grid.clone()), ..surface }).collect()
}

/// Where `p` goes, turned by `degrees` clockwise around `middle`.
fn gone(p: Pos2, middle: Pos2, degrees: f32) -> Pos2 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let d = p - middle;
    middle + Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
}

/// Every surface, turned to every angle: it before, it after, and where a
/// point of the stage goes with it.
fn each_turned(surfaces: Vec<Surface>, check: impl Fn(&Surface, &Surface, &dyn Fn(Pos2) -> Pos2, &str)) {
    for before in surfaces {
        let middle = before.around().middle();
        for degrees in ANGLES {
            let what = format!("« {} » à {degrees}°", before.name);
            check(&before, &before.turned_to(degrees), &|p| gone(p, middle, degrees), &what);
        }
    }
}

fn near(a: Pos2, b: Pos2, what: &str) {
    assert!(a.distance(b) < 1e-3, "{what}: {a:?} instead of {b:?}");
}

fn all_near(a: &[Pos2], b: impl IntoIterator<Item = Pos2>, what: &str) {
    let b: Vec<Pos2> = b.into_iter().collect();
    assert_eq!(a.len(), b.len(), "{what}");
    for (a, b) in a.iter().zip(b) {
        near(*a, b, what);
    }
}

#[test]
fn the_picture_the_holes_and_the_fine_warp_turn_with_every_shape() {
    each_turned([plain(), detailed()].concat(), |before, after, gone, what| {
        near(after.around().middle(), before.around().middle(), &format!("{what}, its middle stays"));
        all_near(&after.shape.handles(), before.shape.handles().into_iter().map(gone), &format!("{what}, handles"));
        all_near(&after.stage_outline(), before.stage_outline().into_iter().map(gone), &format!("{what}, outline"));
        all_near(&after.cutout_outlines().concat(), before.cutout_outlines().concat().into_iter().map(gone), &format!("{what}, holes"));
        all_near(&after.warp_points(), before.warp_points().into_iter().map(gone), &format!("{what}, fine warp"));
        for uv in points([(0.5, 0.5), (0.1, 0.2), (0.9, 0.3), (0.35, 0.95)]) {
            let there = gone(before.local_to_stage(uv));
            near(after.local_to_stage(uv), there, &format!("{what}, picture at {uv:?}"));
            near(after.stage_to_local(there), uv, &format!("{what}, back from the stage"));
        }
        assert!((after.physical_aspect() / before.physical_aspect() - 1.0).abs() < 1e-3, "{what}: the picture keeps its proportions");
    });
}

#[test]
fn a_turned_surface_covers_the_same_part_of_itself() {
    each_turned([plain(), detailed()].concat(), |before, after, gone, what| {
        let area = before.reach_bounds();
        let mut covered = 0;
        for (x, y) in (0..20u8).flat_map(|x| (0..20u8).map(move |y| (x, y))) {
            // Off the round numbers: no point falls on an edge.
            let p = area.min + Vec2::new(f32::from(x) + 0.37, f32::from(y) + 0.61) / 20.0 * area.size();
            assert_eq!(after.covers(gone(p)), before.covers(p), "{what}: {p:?}");
            assert!(!after.covers(gone(p)) || after.reach_bounds().contains(gone(p)), "{what}: {p:?} out of reach");
            covered += u32::from(before.covers(p));
        }
        assert!(covered > 50, "{what}: {covered} points only");
    });
}

fn area_of(mesh: &StageMesh) -> f32 {
    let corner = |i: u32| mesh.points[i as usize].pos;
    mesh.indices.as_chunks::<3>().0.iter().map(|[a, b, c]| { let (b, c) = (corner(*b) - corner(*a), corner(*c) - corner(*a)); (b.x * c.y - b.y * c.x).abs() / 2.0 }).sum()
}

#[test]
fn what_is_drawn_turns_with_the_shape() {
    each_turned(plain(), |before, after, gone, what| {
        let (before, after) = (stage_mesh(before), stage_mesh(after));
        all_near(&after.points.iter().map(|p| p.pos).collect::<Vec<_>>(), before.points.iter().map(|p| gone(p.pos)), what);
        all_near(&after.points.iter().map(|p| p.uv).collect::<Vec<_>>(), before.points.iter().map(|p| p.uv), &format!("{what}, picture"));
    });
    // Cut in a grid: not the same triangles, but the same drawing.
    each_turned(detailed(), |before, after, _, what| {
        let mesh = stage_mesh(after);
        assert!((area_of(&mesh) / area_of(&stage_mesh(before)) - 1.0).abs() < 1e-2, "{what}");
        for p in &mesh.points {
            near(after.local_to_stage(p.uv), p.pos, what);
        }
    });
}

#[test]
fn turned_over_and_over_it_comes_back_to_what_it_was() {
    for before in [plain(), detailed()].concat() {
        // As many turns as a hand hesitating for minutes, Alt held.
        let turned = (0..5000u16).fold(before.clone(), |s, step| s.turned_to(f32::from(step) * 7.3));
        let back = turned.turned_to(0.0);
        all_near(&back.shape.handles(), before.shape.handles(), &before.name);
        all_near(&back.warp_points(), before.warp_points(), &before.name);
        assert!(!serde_json::to_string(&back).unwrap().contains("turn"), "« {} »: straight again, nothing about it in the file", before.name);
    }
}

#[test]
fn no_angle_or_the_same_one_changes_nothing() {
    for surface in detailed() {
        let turned = surface.turned_to(30.0);
        assert_ne!(turned, surface);
        for same in [30.0, 390.0, f32::NAN, f32::INFINITY] {
            assert_eq!(turned.turned_to(same), turned, "{same}");
        }
    }
    let empty = Surface::new("rien", Shape::Polygon(Vec::new()));
    assert_eq!(empty.turned_to(30.0), empty, "no point, no middle");
}

#[test]
fn an_old_show_opens_as_it_was_and_a_turned_surface_comes_back_turned() {
    let read = |text: &str| serde_json::from_str::<Surface>(text).unwrap();
    for surface in detailed() {
        let text = serde_json::to_string(&surface).unwrap();
        assert!(!text.contains("turn"), "never turned: the file does not change: {text}");
        let turned = surface.turned_to(-60.0);
        for kept in [surface, turned] {
            let back = read(&serde_json::to_string(&kept).unwrap());
            assert_eq!(Surface { id: kept.id, ..back }, kept);
        }
    }
}

#[test]
fn an_impossible_angle_is_put_right_and_said() {
    let mut surfaces = plain();
    for surface in &mut surfaces {
        assert_eq!(surface.repair_turn(), None);
        surface.turn = f32::INFINITY;
        assert_eq!(surface.repair_turn(), Some(format!("« {} » avait un angle impossible : remis à 0°", surface.name)));
        assert!(is_straight(&surface.turn));
    }
    let oval = surfaces.last_mut().unwrap();
    oval.shape = Shape::Ellipse { center: Pos2::ZERO, radius: Vec2::splat(1.0), turn: f32::NAN };
    assert!(oval.repair_turn().is_some());
    assert_eq!(oval.shape, Shape::Ellipse { center: Pos2::ZERO, radius: Vec2::splat(1.0), turn: 0.0 });
    oval.turn = 750.0;
    assert_eq!(oval.repair_turn(), None, "two turns and 30°: the same as 30°");
    assert!((oval.turn - 30.0).abs() < 1e-3);
}
