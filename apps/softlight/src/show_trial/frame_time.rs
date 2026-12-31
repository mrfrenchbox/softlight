//! What a frame costs with heavy masks: walls cut by outlines of 2 600
//! points, the case that fell to 22 frames per second on 20 December 2026.
//! A whole frame is timed, as the window makes it: the show played and its
//! DMX, the pictures, the plan and two outputs drawn in full HD, until the
//! graphics card is done.
//!
//! ```text
//! cargo test --release -p softlight -- --ignored --nocapture a_frame_with_heavy_masks
//! ```

use std::time::{Duration, Instant};

use egui::{Pos2, Rect, Vec2};

use super::Bench;
use super::eyes::Eyes;
use crate::canvas::{self, CanvasState};
use crate::canvas_draw::{Scene, Transform};
use crate::gpu_bench;
use crate::model::{Focus, Show, Tab};
use crate::outputs::{Output, OutputKind};
use crate::state::{Setting, Value};
use crate::surfaces::{Cutout, Shape, Surface};
use crate::{off_screen, output_view};

/// Points of each mask's outline.
const POINTS: u16 = 2600;
/// Walls with a mask.
const WALLS: u8 = 6;
/// Frames measured in each case.
const FRAMES: u32 = 200;
/// Frames before them: programs built, meshes cut.
const WARM_UP: u32 = 20;
/// The slowest a frame may be on average: 50 frames per second.
const LIMIT: Duration = Duration::from_millis(20);
/// The size of each window.
const FULL_HD: Vec2 = Vec2::new(1920.0, 1080.0);

/// A closed wavy line around the middle of a wall.
fn ring(radius: f32) -> Vec<Pos2> {
    let turn = |i: u16| f32::from(i) / f32::from(POINTS) * std::f32::consts::TAU;
    (0..POINTS).map(turn).map(|a| Pos2::new(0.5, 0.5) + Vec2::angled(a) * (radius + 0.04 * (a * 40.0).sin())).collect()
}

/// Walls side by side, each with a hole of `POINTS` points and a moving
/// material, seen by two outputs.
fn walls() -> Show {
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let materials: Vec<usize> = (0..show.library.len()).filter(|m| show.library[*m].category == crate::media::Category::Material).collect();
    assert!(!materials.is_empty(), "softlight has materials of its own");
    for wall in 0..WALLS {
        let corner = Pos2::new(f32::from(wall % 3) * 3.0, f32::from(wall / 3) * 3.0);
        let corners = [(0.0, 0.0), (2.8, 0.0), (2.8, 2.8), (0.0, 2.8)].map(|(x, y)| corner + Vec2::new(x, y));
        let mut surface = Surface::new(&format!("Mur {}", wall + 1), Shape::Quad(corners));
        surface.cutouts.push(Cutout { points: ring(0.3) });
        show.add_surface(surface);
        let index = usize::from(wall);
        show.live.set(Setting::SurfaceMedia(index), Value::Media(Some(materials[index % materials.len()])));
    }
    let zone = Rect::from_min_size(Pos2::ZERO, Vec2::new(10.6, 6.0));
    show.outputs = crate::outputs::with_own_ids(vec![Output::new("Gauche", OutputKind::Projector, zone, (1920, 1080)), Output::new("Droite", OutputKind::Projector, zone, (1920, 1080))]);
    show.tab = Tab::Surfaces;
    show
}

/// A window drawn frame after frame, never shown.
struct Window {
    ctx: egui::Context,
}

impl Window {
    fn new(eyes: &Eyes) -> Self {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        crate::blend_draw::install(&ctx, &eyes.rs);
        Self { ctx }
    }

    fn frame(&self, eyes: &Eyes, now: f64, draw: impl FnMut(&mut egui::Ui)) {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, FULL_HD)), time: Some(now), ..Default::default() };
        let mut output = self.ctx.run_ui(input, draw);
        for (id, deltas) in &output.textures_delta.set {
            deltas.iter().for_each(|delta| eyes.rs.renderer.write().update_texture(&eyes.rs.device, &eyes.rs.queue, *id, delta));
        }
        output.textures_delta.clear();
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        off_screen::render(&eyes.rs, &jobs, FULL_HD, output.pixels_per_point);
    }
}

/// The mean and the longest time of a frame, `change` made to the show
/// before each.
fn measured(eyes: &mut Eyes, show: Show, mut change: impl FnMut(&mut Show, u32)) -> (Duration, Duration) {
    let mut bench = Bench::new(show, sl_show::Show::new());
    let (plan, outputs) = (Window::new(eyes), [Window::new(eyes), Window::new(eyes)]);
    let mut state = CanvasState::default();
    let mut times = Vec::new();
    for frame in 0..WARM_UP + FRAMES {
        let start = Instant::now();
        change(&mut bench.show, frame);
        eyes.frame(&mut bench);
        plan.frame(eyes, bench.now, |ui| canvas::canvas(ui, &mut bench.show, &mut state, &eyes.layers));
        for (window, output) in outputs.iter().zip(&bench.show.outputs) {
            let scene = Scene { show: &bench.show, layers: &eyes.layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: bench.now };
            window.frame(eyes, bench.now, |ui| output_view::draw_on_black(ui.painter(), &scene, output, ui.max_rect()));
        }
        gpu_bench::finished(&eyes.rs.device);
        if frame >= WARM_UP {
            times.push(start.elapsed());
        }
    }
    (times.iter().sum::<Duration>() / FRAMES, times.into_iter().max().unwrap_or_default())
}

#[test]
#[ignore = "une mesure, à lancer en release"]
fn a_frame_with_heavy_masks_stays_quick() {
    let Some(mut eyes) = Eyes::open("frame_time") else { return };
    let select = |show: &mut Show, _: u32| show.focus = Focus::Surface(0);
    let drag = |show: &mut Show, frame: u32| {
        show.focus = Focus::Surface(0);
        let step = if frame.is_multiple_of(2) { 0.01 } else { -0.01 };
        show.surfaces[0].shape.translate(Vec2::new(step, 0.0));
    };
    let still = measured(&mut eyes, walls(), |_, _| {});
    let selected = measured(&mut eyes, walls(), select);
    let dragged = measured(&mut eyes, walls(), drag);
    let cases = [("au repos", still), ("un mur sélectionné", selected), ("un mur déplacé à la main", dragged)];
    for (name, (mean, longest)) in cases {
        println!("{WALLS} masques de {POINTS} points, {name} : {mean:.1?} par image ({:.0} par seconde), au pire {longest:.1?}", 1.0 / mean.as_secs_f64());
    }
    for (name, (mean, _)) in cases {
        assert!(mean < LIMIT, "{name} : {mean:.1?} par image");
    }
}
