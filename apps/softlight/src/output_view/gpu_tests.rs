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
use crate::outputs::{Edge, LedWall, Output, OutputKind};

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
/// `output` drawn at `SIZE`, read back; `None` without a graphics card.
fn draw_output(output: &Output) -> Option<Picture> {
    let card = card()?;
    let (device, queue) = &*card;
    let mut renderer = Renderer::new(device, TARGET, RendererOptions::default());
    let show = Show::empty(Path::new("pas-de-materiaux"));
    let layers = Layers::default();
    let ctx = egui::Context::default();
    #[allow(clippy::cast_precision_loss)] // a small picture
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIZE.0 as f32, SIZE.1 as f32));
    let mut jobs = Vec::new();
    // The first frame loads the fonts, which the second one then draws with.
    for _ in 0..2 {
        let input = egui::RawInput { screen_rect: Some(rect), ..Default::default() };
        let mut full = ctx.run_ui(input, |ui| {
            let scene = Scene { show: &show, layers: &layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: 0.0 };
            draw(&ui.painter().with_clip_rect(rect), &scene, output, rect);
        });
        for (id, deltas) in full.textures_delta.set.drain() {
            for delta in deltas {
                renderer.update_texture(device, queue, id, &delta);
            }
        }
        full.textures_delta.clear();
        jobs = ctx.tessellate(full.shapes, 1.0);
    }
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TARGET,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(SIZE.0 * 4 * SIZE.1),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let descriptor = ScreenDescriptor { size_in_pixels: [SIZE.0, SIZE.1], pixels_per_point: 1.0 };
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.update_buffers(device, queue, &mut encoder, &jobs, &descriptor);
    {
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
    }
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE.0 * 4), rows_per_image: Some(SIZE.1) } },
        wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
    );
    let submitted = queue.submit(std::iter::once(encoder.finish()));
    buffer.map_async(wgpu::MapMode::Read, .., |result| assert!(result.is_ok()));
    let answered = device.poll(wgpu::PollType::Wait { submission_index: Some(submitted), timeout: Some(PATIENCE) });
    assert!(answered.is_ok(), "the card did not answer in time: {answered:?}");
    let pixels = buffer.slice(..).get_mapped_range().unwrap().as_chunks::<4>().0.to_vec();
    Some(Picture { pixels })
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
