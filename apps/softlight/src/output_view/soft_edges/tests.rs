//! Tests of `soft_edges.rs`: the shape of a ramp, what is kept from one
//! frame to the next, and the triangles set aside for the ramps; and one
//! measurement, run on request only.

use std::path::Path;

use egui::{Shape, Vec2};

use super::*;
use crate::canvas_draw::{Scene, Transform};
use crate::layers::Layers;
use crate::model::Show;
use crate::outputs::{Edge, Output, OutputKind};
use crate::surfaces::{Shape as Outline, Surface};

fn picture() -> Rect {
    Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0))
}

/// A keystone that pulls the top corners in by `pull`.
fn keystone(pull: f32) -> Option<Keystoned> {
    let p = picture();
    Keystoned::new(p, [p.left_top() + Vec2::new(pull, pull * 0.2), p.right_top() + Vec2::new(-pull, pull * 0.2), p.right_bottom(), p.left_bottom()])
}

fn key(pull: f32) -> RampKey {
    let mut edges = Edges::default();
    for side in Side::ALL {
        *edges.get_mut(side) = Edge { width: 0.2, curve: 2.0 };
    }
    RampKey { edges, gamma: 2.2, picture: picture(), keystone: keystone(pull) }
}

#[test]
fn a_ramp_mesh_runs_from_black_at_the_edge_to_clear_inside() {
    let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 500.0));
    let stops = ramp_stops(200.0, Edge { width: 0.2, curve: 2.0 }, 2.2);
    let mesh = ramp_mesh(r, Side::Right, 200.0, &stops, 3);
    assert_eq!(mesh.vertices.len(), stops.len() * 4);
    let first = mesh.vertices[0];
    assert_eq!((first.pos, first.color.a()), (Pos2::new(1000.0, 0.0), 255), "black on the picture's edge");
    let last = mesh.vertices[mesh.vertices.len() - 1];
    assert_eq!((last.pos, last.color.a()), (Pos2::new(800.0, 500.0), 0), "clear where the edge ends");
    assert_eq!(mesh.indices.len(), (stops.len() - 1) * 3 * 6);
}

#[test]
fn ramps_are_built_once_and_again_only_when_something_they_show_changes() {
    let mut cache = RampCache::default();
    let built = std::cell::Cell::new(0);
    let mut get = |key: RampKey| {
        cache.get(key, |_| {
            built.set(built.get() + 1);
            vec![Arc::new(Mesh::default())]
        })
    };
    let first = get(key(100.0));
    assert!(Arc::ptr_eq(&first, &get(key(100.0))) && built.get() == 1, "the same ones, as they are");
    // Everything they depend on, one at a time.
    let mut edges = key(100.0);
    edges.edges.top.curve = 3.0;
    let gamma = RampKey { gamma: 2.4, ..key(100.0) };
    let moved = RampKey { picture: picture().translate(Vec2::X), ..key(100.0) };
    for (n, changed) in [edges, gamma, moved, key(101.0), RampKey { keystone: None, ..key(100.0) }].into_iter().enumerate() {
        assert!(!Arc::ptr_eq(&first, &get(changed)));
        assert_eq!(built.get(), n + 2);
    }
    assert!(Arc::ptr_eq(&first, &get(key(100.0))), "still kept");
}

#[test]
fn a_view_drawn_each_frame_stays_kept_while_another_one_is_being_dragged() {
    let mut cache = RampCache::default();
    let steady = cache.get(key(5.0), |_| Vec::new());
    for step in 0..200u16 {
        cache.get(key(10.0 + f32::from(step)), |_| Vec::new());
        let again = cache.get(key(5.0), |_| panic!("the steady view was forgotten"));
        assert!(Arc::ptr_eq(&steady, &again));
        assert!(cache.kept.len() <= KEPT_VIEWS, "never more than a few views");
    }
}

/// An output with four soft edges and a strong keystone, over `surfaces`
/// surfaces as large as its zone.
fn blended(surfaces: usize) -> (Show, Output) {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    for _ in 0..surfaces {
        show.add_surface(Surface::new("Mur", Outline::Quad([Pos2::ZERO, Pos2::new(16.0, 0.0), Pos2::new(16.0, 9.0), Pos2::new(0.0, 9.0)])));
    }
    let mut output = Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (1600, 900));
    output.settings.edges = key(0.0).edges;
    output.settings.keystone.corners = [Vec2::new(420.0, 90.0), Vec2::new(-420.0, 90.0), Vec2::ZERO, Vec2::ZERO];
    (show, output)
}

/// The ramps egui was given in one frame of `output`'s view.
fn frame(ctx: &egui::Context, show: &Show, output: &Output) -> Vec<Arc<Mesh>> {
    let layers = Layers::default();
    let input = egui::RawInput { screen_rect: Some(picture()), ..Default::default() };
    let mut full = ctx.run_ui(input, |ui| {
        let scene = Scene { show, layers: &layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: 0.0 };
        crate::output_view::draw(&ui.painter().with_clip_rect(picture()), &scene, output, picture());
    });
    full.textures_delta.clear();
    let ramp = |m: &Mesh| m.vertices.iter().any(|v| (1..255).contains(&v.color.a()));
    full.shapes.into_iter().filter_map(|s| if let Shape::Mesh(m) = s.shape { ramp(&m).then_some(m) } else { None }).collect()
}

#[test]
fn a_still_calibration_draws_the_same_meshes_frame_after_frame() {
    let (show, output) = blended(0);
    let ctx = egui::Context::default();
    let first = frame(&ctx, &show, &output);
    assert_eq!(first.len(), 4, "one per side");
    let second = frame(&ctx, &show, &output);
    assert!(first.iter().zip(&second).all(|(a, b)| Arc::ptr_eq(a, b)), "nothing is built again");
    let mut moved = output.clone();
    moved.settings.keystone.corners[0].x += 1.0;
    assert!(frame(&ctx, &show, &moved).iter().zip(&first).all(|(a, b)| !Arc::ptr_eq(a, b)), "a corner dragged by a pixel");
}

#[test]
fn the_ramps_stay_as_fine_however_much_the_surfaces_take() {
    let triangles = |surfaces: usize| -> Vec<usize> {
        let (show, output) = blended(surfaces);
        frame(&egui::Context::default(), &show, &output).iter().map(|m| m.indices.len() / 3).collect()
    };
    let alone = triangles(0);
    assert!(alone.iter().all(|n| *n > 0));
    assert_eq!(triangles(80), alone, "eighty surfaces as large as the picture");
}

/// Milliseconds a frame of `output`'s view takes to draw, on average over
/// `FRAMES` frames: only what runs under the application's lock. `change`
/// alters the output before each frame, as a drag does.
fn milliseconds(show: &Show, output: &Output, change: impl Fn(&mut Output, u16)) -> f64 {
    const FRAMES: u16 = 200;
    let (ctx, layers) = (egui::Context::default(), Layers::default());
    let mut spent = std::time::Duration::ZERO;
    for n in 0..FRAMES + 2 {
        let mut output = output.clone();
        change(&mut output, n);
        let input = egui::RawInput { screen_rect: Some(picture()), ..Default::default() };
        let mut full = ctx.run_ui(input, |ui| {
            let scene = Scene { show, layers: &layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: 0.0 };
            let since = std::time::Instant::now();
            crate::output_view::draw(&ui.painter().with_clip_rect(picture()), &scene, &output, picture());
            // The first two frames load the fonts and build what is kept.
            spent += if n < 2 { std::time::Duration::ZERO } else { since.elapsed() };
        });
        full.textures_delta.clear();
    }
    spent.as_secs_f64() * 1000.0 / f64::from(FRAMES)
}

/// One measurement, on request (an optimised build, off screen):
/// `cargo test -p softlight --release -- --ignored --nocapture cost_of`.
#[test]
#[ignore = "une mesure, à la demande"]
fn cost_of_a_keystone_with_four_soft_edges() {
    // A full-frame surface and eight smaller ones over it.
    let (mut show, output) = blended(1);
    for n in 0..8u8 {
        let x = f32::from(n) * 2.0;
        show.add_surface(Surface::new("Mur", Outline::Quad([Pos2::new(x, 1.0), Pos2::new(x + 2.0, 1.0), Pos2::new(x + 2.0, 7.0), Pos2::new(x, 7.0)])));
    }
    let (mut flat, mut sharp) = (output.clone(), output.clone());
    flat.settings.keystone = crate::outputs::Keystone::default();
    sharp.settings.edges = Edges::default();
    let still = |_: &mut Output, _: u16| {};
    let drag = |o: &mut Output, n: u16| o.settings.keystone.corners[0].x += f32::from(n) * 0.5;
    println!("sans trapèze, quatre fondus : {:.3} ms", milliseconds(&show, &flat, still));
    println!("trapèze, sans fondu : {:.3} ms", milliseconds(&show, &sharp, still));
    println!("trapèze et quatre fondus, gardés : {:.3} ms", milliseconds(&show, &output, still));
    println!("trapèze et quatre fondus, coin glissé à chaque image : {:.3} ms", milliseconds(&show, &output, drag));
    let ramps = ready_ramps(&RampKey { keystone: keystone(420.0), ..key(0.0) });
    println!("triangles des quatre fondus : {}", ramps.iter().map(|m| m.indices.len() / 3).sum::<usize>());
}
