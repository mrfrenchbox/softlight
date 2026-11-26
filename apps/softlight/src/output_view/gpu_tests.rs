//! Outputs drawn by a real graphics card, without any window: the same
//! renderer as eframe's (egui-wgpu, non-sRGB target), off screen, read back
//! pixel by pixel. They check on the card what the pure maths say
//! (`outputs::calibration`): blending is done on the sent values, the black
//! level never dims white, a soft edge has no visible step, a keystone puts
//! the picture's corners where they were moved.
//!
//! They share one device and run one at a time: several devices opened
//! together on one card, by several test programs, can make a driver stop
//! answering. For the same reason a read-back waits a bounded time, so a
//! card that does not answer fails the test instead of holding it for ever.
//!
//! A test that cannot run (no graphics card) says so on the error stream
//! and passes; with `SOFTLIGHT_REQUIRE_GPU` set it fails, as in
//! `layers::gpu_tests`.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use eframe::egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use egui::{Pos2, Rect, Vec2};

use super::*;
use crate::layers::Layers;
use crate::model::Show;
use crate::outputs::{Edge, LedWall, Output, OutputKind, Side};

/// Size of the drawn picture, in pixels: rows are already a whole number
/// of 256 bytes, as a read-back copy wants.
const SIZE: (u32, u32) = (512, 288);
const TARGET: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Longest wait for the card to finish one picture.
const PATIENCE: Duration = Duration::from_secs(20);

/// What an output drew, read back.
struct Picture {
    pixels: Vec<[u8; 4]>,
}

impl Picture {
    /// Red, green, blue of one pixel.
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let [r, g, b, _] = self.pixels[(y * SIZE.0 + x) as usize];
        [r, g, b]
    }

    fn row(&self, y: u32) -> Vec<i32> {
        (0..SIZE.0).map(|x| i32::from(self.at(x, y)[0])).collect()
    }
}

/// The card, reached off screen: a device and its queue, opened once for
/// every test here. `None` without a graphics card.
static CARD: OnceLock<Option<Mutex<(wgpu::Device, wgpu::Queue)>>> = OnceLock::new();

/// The card, for one test at a time; `None` without one (then said, or a
/// failure when these tests are required).
fn card() -> Option<MutexGuard<'static, (wgpu::Device, wgpu::Queue)>> {
    let card = CARD.get_or_init(|| {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok().map(Mutex::new)
    });
    let Some(card) = card else {
        let required = std::env::var_os("SOFTLIGHT_REQUIRE_GPU").is_some_and(|v| !v.is_empty() && v != "0");
        assert!(!required, "output_view::gpu_tests : pas de carte graphique, alors que SOFTLIGHT_REQUIRE_GPU demande ces tests");
        eprintln!("output_view::gpu_tests : pas de carte graphique, test sauté");
        return None;
    };
    // A test that failed while it held the card leaves it usable.
    Some(card.lock().unwrap_or_else(PoisonError::into_inner))
}
/// `output` drawn at `SIZE` in an empty show, read back; `None` without
/// a graphics card.
fn draw_output(output: &Output) -> Option<Picture> {
    draw_output_of(&Show::empty(Path::new("pas-de-materiaux")), output)
}

/// `output` of `show` drawn at `SIZE`, read back; `None` without a
/// graphics card.
fn draw_output_of(show: &Show, output: &Output) -> Option<Picture> {
    let card = card()?;
    let (device, queue) = &*card;
    let mut renderer = Renderer::new(device, TARGET, RendererOptions::default());
    let jobs = paint_jobs(show, output, |id, delta| renderer.update_texture(device, queue, id, delta));
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TARGET,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let descriptor = ScreenDescriptor { size_in_pixels: [SIZE.0, SIZE.1], pixels_per_point: 1.0 };
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.update_buffers(device, queue, &mut encoder, &jobs, &descriptor);
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    });
    renderer.render(&mut pass.forget_lifetime(), &jobs, &descriptor);
    Some(read_back(device, queue, encoder, &target))
}

/// What egui draws for `output` of `show`, with each texture it needs
/// given to `upload` (the fonts: the first frame loads them).
fn paint_jobs(show: &Show, output: &Output, mut upload: impl FnMut(egui::TextureId, &egui::epaint::ImageDelta)) -> Vec<egui::ClippedPrimitive> {
    let layers = Layers::default();
    let ctx = egui::Context::default();
    #[allow(clippy::cast_precision_loss)] // a small picture
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIZE.0 as f32, SIZE.1 as f32));
    let mut jobs = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput { screen_rect: Some(rect), ..Default::default() };
        let mut full = ctx.run_ui(input, |ui| {
            let scene = Scene { show, layers: &layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: 0.0 };
            draw(&ui.painter().with_clip_rect(rect), &scene, output, rect);
        });
        for (id, deltas) in full.textures_delta.set.drain() {
            for delta in deltas {
                upload(id, &delta);
            }
        }
        full.textures_delta.clear();
        jobs = ctx.tessellate(full.shapes, 1.0);
    }
    jobs
}

fn extent() -> wgpu::Extent3d {
    wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 }
}

/// Finishes `encoder` with a copy of `target`, and waits for its pixels.
fn read_back(device: &wgpu::Device, queue: &wgpu::Queue, mut encoder: wgpu::CommandEncoder, target: &wgpu::Texture) -> Picture {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(SIZE.0 * 4 * SIZE.1),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE.0 * 4), rows_per_image: Some(SIZE.1) };
    encoder.copy_texture_to_buffer(target.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, extent());
    let submitted = queue.submit(std::iter::once(encoder.finish()));
    buffer.map_async(wgpu::MapMode::Read, .., |result| assert!(result.is_ok()));
    let answered = device.poll(wgpu::PollType::Wait { submission_index: Some(submitted), timeout: Some(PATIENCE) });
    assert!(answered.is_ok(), "the card did not answer in time: {answered:?}");
    let pixels = buffer.slice(..).get_mapped_range().unwrap().as_chunks::<4>().0.to_vec();
    Picture { pixels }
}
fn projector() -> Output {
    Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (1600, 900))
}

#[test]
fn the_black_level_raises_black_and_never_dims_white() {
    let mut o = projector();
    o.settings.black_level = 0.1;
    o.settings.edges.left = Edge { width: 0.25, curve: 2.0 };
    let Some(black) = draw_output(&o) else { return };
    assert!((25 - i32::from(black.at(400, 100)[0])).abs() <= 1, "{:?}", black.at(400, 100));
    assert_eq!(black.at(20, 100), [0, 0, 0], "none in the soft edge: it stays black");
    o.settings.pattern = Pattern::White;
    let Some(white) = draw_output(&o) else { return };
    // White stays white (1 % would be 2.5): the lift adds, never dims.
    assert!(white.at(400, 100).iter().all(|v| *v >= 254), "{:?}", white.at(400, 100));
}

#[test]
fn a_soft_edge_is_the_ramp_of_its_maths_without_a_step() {
    let mut o = projector();
    o.settings.pattern = Pattern::White;
    o.settings.blend_gamma = 2.2;
    o.settings.edges.right = Edge { width: 0.4, curve: 2.0 };
    let Some(picture) = draw_output(&o) else { return };
    let row = picture.row(150);
    let depth = 0.4 * 512.0;
    for (x, &value) in row.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)] // 512 pixels
        let from_edge = 512.0 - (x as f32 + 0.5);
        if from_edge < depth && x < 510 {
            let t = from_edge / depth;
            let expected = 255.0 * crate::outputs::multiplier(t, o.settings.edges.right, 2.2);
            #[allow(clippy::cast_precision_loss)] // a byte
            let error = (value as f32 - expected).abs();
            assert!(error <= 2.0, "x {x}: {value} drawn, {expected} expected");
        }
    }
    // No step: neighbours never differ by more than the ramp's slope plus
    // one or two levels (dithering included).
    for pair in row[20..500].windows(2) {
        assert!((pair[1] - pair[0]).abs() <= 4, "a step of {} in {pair:?}", pair[1] - pair[0]);
    }
}

#[test]
fn a_keystone_puts_the_corners_where_they_were_moved() {
    let mut o = projector();
    o.settings.pattern = Pattern::White;
    // 100 right and 50 down of 1600 × 900: 32 and 16 here.
    o.settings.keystone.corners[0] = Vec2::new(100.0, 50.0);
    let Some(picture) = draw_output(&o) else { return };
    assert_eq!(picture.at(8, 8), [0, 0, 0], "outside the bent picture");
    assert!(picture.at(250, 150).iter().all(|v| *v > 250), "inside");
    // The left edge runs from (32, 16) to (0, 288): at y = 100 it is at 22.
    assert!(picture.at(8, 100)[0] < 8 && picture.at(30, 100)[0] > 250, "{:?}", picture.row(100).get(0..40));
}

/// An LED wall of 2 × 1 cabinets of 64 × 48 pixels, at (101, 61) of its
/// processor's picture, which is exactly the picture drawn here.
fn small_wall() -> Output {
    let mut o = Output::new_led_wall("Mur", Pos2::new(3.0, 2.0));
    o.set_wall(LedWall { columns: 2, rows: 1, cabinet: (64, 48), pitch_mm: 4.0, input: SIZE, position: (101, 61), pixel_exact: true });
    o
}

#[test]
fn a_wall_sent_pixel_for_pixel_has_sharp_borders_and_black_around() {
    let mut o = small_wall();
    o.settings.pattern = Pattern::White;
    let Some(picture) = draw_output(&o) else { return };
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            let inside = (101..101 + 128).contains(&x) && (61..61 + 48).contains(&y);
            let [r, g, b] = picture.at(x, y);
            if inside {
                assert!(r.min(g).min(b) >= 254, "({x}, {y}) is a pixel of the wall: {:?}", picture.at(x, y));
            } else {
                assert!(r.max(g).max(b) <= 1, "({x}, {y}) is outside the wall: {:?}", picture.at(x, y));
            }
        }
    }
}

#[test]
fn the_cabinets_pattern_puts_each_cabinet_on_its_own_pixels() {
    let mut o = small_wall();
    o.settings.pattern = Pattern::Cabinets;
    let Some(picture) = draw_output(&o) else { return };
    // Away from the number in the middle: each cabinet's own colour.
    let (first, second) = (picture.at(101 + 6, 61 + 6), picture.at(101 + 64 + 6, 61 + 6));
    assert_ne!(first, second, "two cabinets side by side");
    // The last pixel column of the first one, and the first of the second,
    // are their white outlines: the border is at pixel 64 exactly.
    for x in [101 + 63, 101 + 64] {
        assert!(picture.at(x, 61 + 6).iter().all(|v| *v > 200), "outline at {x}: {:?}", picture.at(x, 61 + 6));
    }
    assert_eq!(picture.at(101 + 62, 61 + 6), first);
    assert_eq!(picture.at(101 + 65, 61 + 6), second);
    // A number is written in the middle of each.
    let written = |left: u32| (left + 20..left + 44).any(|x| (61 + 14..61 + 34).any(|y| picture.at(x, y).iter().all(|v| *v > 230)));
    assert!(written(101) && written(101 + 64));
}

#[test]
fn the_keystone_handles_show_on_the_projection_with_the_cursor_and_never_in_live() {
    let mut o = projector();
    o.settings.keystone.corners[0] = Vec2::new(200.0, 100.0);
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    // Red, the top-left corner's colour, where that corner was moved.
    let red = |p: &Picture| p.at(64, 32)[0] > 200 && p.at(64, 32)[1] < 60;
    let Some(without) = draw_output_of(&show, &o) else { return };
    assert!(!red(&without), "the cursor is not on the outputs");
    show.aids.on_outputs = true;
    let Some(with) = draw_output_of(&show, &o) else { return };
    assert!(red(&with), "{:?}", with.at(64, 32));
    show.mode = crate::model::Mode::Live;
    let Some(live) = draw_output_of(&show, &o) else { return };
    assert!(!red(&live), "never during a show");
}

/// The light of one sent value on a projector of gamma 2.2.
fn light(value: i32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // a byte
    let v = value as f32 / 255.0;
    v.powf(2.2)
}

#[test]
fn two_overlapping_projectors_add_up_to_even_light() {
    for curve in [1.0, 2.0, 3.0] {
        // They overlap on half their width: the right half of one and the
        // left half of the other show the same 256 pixels of the wall.
        let (mut left, mut right) = (projector(), projector());
        for (o, side) in [(&mut left, Side::Right), (&mut right, Side::Left)] {
            o.settings.pattern = Pattern::White;
            *o.settings.edges.get_mut(side) = Edge { width: 0.5, curve };
        }
        let (Some(a), Some(b)) = (draw_output(&left), draw_output(&right)) else { return };
        let (a, b) = (a.row(150), b.row(150));
        for k in 0..256 {
            let sum = light(a[256 + k]) + light(b[k]);
            // 8-bit values: near black a step is a small part of the light.
            assert!((sum - 1.0).abs() < 0.02, "curve {curve}, pixel {k}: {sum}");
        }
    }
}

#[test]
fn a_bent_soft_edge_has_no_crack() {
    let mut o = projector();
    o.settings.pattern = Pattern::White;
    o.settings.edges.left = Edge { width: 0.5, curve: 2.0 };
    // A strong keystone: the ramp is cut finely to follow it.
    o.settings.keystone.corners = [Vec2::new(300.0, 120.0), Vec2::new(-80.0, 0.0), Vec2::ZERO, Vec2::new(60.0, -40.0)];
    let Some(picture) = draw_output(&o) else { return };
    for y in 60..230 {
        let row = picture.row(y);
        // Inside the bent picture the light only grows from left to right:
        // a gap between two triangles would leave a bright pixel behind.
        let Some(first) = (0..480).find(|x| row[*x] > 0) else { panic!("row {y} is empty") };
        for x in first + 2..250 {
            assert!(row[x] <= row[x + 1] + 4, "a bright pixel at ({x}, {y}): {:?}", &row[x - 2..x + 4]);
        }
    }
}

#[test]
fn a_bent_black_level_lights_nothing_outside_the_picture() {
    let mut o = projector();
    o.settings.black_level = 0.25;
    o.settings.keystone.corners = [Vec2::new(200.0, 120.0), Vec2::new(-90.0, 40.0), Vec2::new(-30.0, -60.0), Vec2::new(70.0, -20.0)];
    let Some(picture) = draw_output(&o) else { return };
    #[allow(clippy::cast_precision_loss)] // a small picture
    let target = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIZE.0 as f32, SIZE.1 as f32));
    let quad = keystone_corners(&o, target);
    // How far a point is inside the bent picture, in pixels (below 0: outside).
    let depth = |p: Pos2| {
        (0..4).map(|i| {
            let (a, b) = (quad[i], quad[(i + 1) % 4]);
            let along = (b - a).normalized();
            along.x * (p.y - a.y) - along.y * (p.x - a.x)
        }).fold(f32::INFINITY, f32::min)
    };
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            #[allow(clippy::cast_precision_loss)] // a small picture
            let inside = depth(Pos2::new(x as f32 + 0.5, y as f32 + 0.5));
            let value = i32::from(picture.at(x, y)[0]);
            if inside < -0.05 {
                assert_eq!(value, 0, "({x}, {y}) is {inside:.2} px outside the picture");
            } else if inside > 0.05 {
                assert!((value - 64).abs() <= 1, "({x}, {y}) is {inside:.2} px inside: {value}");
            }
        }
    }
}
