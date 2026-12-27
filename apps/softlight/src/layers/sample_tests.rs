//! Tests of pixel mapping on a real graphics card, off screen: a picture
//! computed by its shader, read back, and sent in DMX by a 32-pixel LED
//! bar; and what the read-back costs at several sizes, which is why
//! `pixel_map` chose its own. Test only, with the bench of `gpu_tests.rs`
//! (and its rules: skipped without a graphics card, a failure with
//! `SOFTLIGHT_REQUIRE_GPU=1`).

use std::time::{Duration, Instant};

use egui::{Pos2, Vec2};
use sl_show::{Address, Fixture, FixtureId, Position, builtin};

use super::gpu_tests::{Bench, PATIENCE, built_in, off_screen};
use super::*;
use crate::gpu_programs::Clock;
use crate::model::Kind;
use crate::patch_bridge::{self, GroupChoice};
use crate::pixel_map::{SAMPLE_H, SAMPLE_W};
use crate::state::ParamKey;
use crate::surfaces::{Shape, Surface};

/// « Dégradé »'s settings: its scrolling speed, and its angle. A setting is
/// a place within its range, 0..=1: the angle's is a whole turn.
const SPEED: usize = 2;
const ANGLE: usize = 3;

/// A bench whose surface (`size` metres, from the origin) plays `material`
/// with these settings (each input by its index, its place in its range).
fn playing(material: &'static str, size: Vec2, settings: &[(usize, f32)]) -> Option<Bench> {
    let mut bench = Bench::playing(built_in(material))?;
    let corner = |x: f32, y: f32| Pos2::new(x * size.x, y * size.y);
    bench.show.surfaces[0].shape = Shape::Quad([corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)]);
    for (input, place) in settings {
        bench.set(Setting::SurfaceParam(0, ParamKey::of(*input)), Value::Number(*place));
    }
    Some(bench)
}

/// A bench that plays « Dégradé » without scrolling, turned by `turns` of
/// a whole turn.
fn gradient(size: Vec2, turns: f32) -> Option<Bench> {
    playing("Dégradé", size, &[(SPEED, 0.0), (ANGLE, turns)])
}

/// A 32-pixel RGB bar, pixel mapped, over the middle of an 8 m wide
/// surface: the reds it sends, and where each pixel looks.
fn bar_over(bench: &mut Bench) -> Vec<(Pos2, u8)> {
    let mut patch = sl_show::Show::new();
    let address = Some(Address { universe: 1, channel: 1 });
    let bar = Fixture { id: FixtureId(1), name: "Barre".to_owned(), fixture_type: builtin::LED_BAR_RGB_32, mode: 0, address, position: Position::default() };
    patch_bridge::add(&mut bench.show, &mut patch, vec![bar], Kind::LedBar, &GroupChoice::Without).unwrap();
    bench.show.elements[0].pos = Pos2::new(WIDTH / 2.0, 2.0);
    bench.set(Setting::FixturePixelMap(0), Value::Flag(true));
    bench.set(Setting::FixtureIntensity(0), Value::Number(1.0));
    crate::real_types::sync(&mut bench.show, &patch);
    settle(bench);
    let frames = patch_bridge::frames(&bench.show, &patch, bench.layers.sampled(), &mut patch_bridge::Buffers::default());
    let universe = frames.universe(1).unwrap();
    let line = bench.show.elements[0].pixel_line();
    (1u16..=32).map(|pixel| (pixel_map::cell_point(line, 32, pixel), universe.levels.get(1 + (pixel - 1) * 3).unwrap())).collect()
}

/// Width, in metres, of the surface `bar_over` lays its bar on: the bar
/// covers about a seventh of it.
const WIDTH: f32 = 8.0;

/// Runs frames until a picture came back, then a few more.
fn settle(bench: &mut Bench) {
    for _ in 0..PATIENCE {
        bench.frame();
    }
    assert!(bench.middle().is_some(), "no picture came back");
}

/// The red « Dégradé » shows `across` its axis (0 to 1, at rest): a sine
/// from its colour A (red 0.1) to its colour B (red 1.0).
fn expected_red(across: f32) -> f32 {
    let t = 0.5 + 0.5 * ((across - 0.5) * std::f32::consts::TAU).sin();
    (0.1 + 0.9 * t) * 255.0
}

#[test]
fn a_32_pixel_bar_sends_the_gradient_of_the_picture_under_it() {
    let Some(mut bench) = gradient(Vec2::new(WIDTH, 4.5), 0.0) else { return };
    let pixels = bar_over(&mut bench);
    assert!(pixels.windows(2).all(|w| w[0].1 < w[1].1), "32 pixels, 32 different reds, left to right: {pixels:?}");
    for (point, red) in pixels {
        let wanted = expected_red(point.x / WIDTH);
        assert!((f32::from(red) - wanted).abs() <= 2.0, "at {point:?}: {red}, the shader gives {wanted}");
        // And the plan draws that very colour.
        assert_eq!(pixel_map::fixture_color(&bench.show, bench.layers.sampled(), 0, point).r(), red);
    }
}

#[test]
fn a_surface_moved_by_a_big_timeline_is_drawn_and_sent_where_it_is() {
    use crate::moved::Place;
    let Some(mut bench) = gradient(Vec2::new(WIDTH, 4.0), 0.0) else { return };
    let before = bar_over(&mut bench);
    let mesh = |bench: &Bench| {
        let t = crate::canvas_draw::Transform { origin: Pos2::new(100.0, 50.0), zoom: 10.0 };
        crate::surface_draw::surface_mesh(&crate::canvas_draw::Scene { show: &bench.show, layers: &bench.layers, t, time: 0.0 }, 0)
    };
    let at_rest = mesh(&bench).unwrap();
    bench.show.output.set(Setting::SurfacePlace(0, Place::Right), Value::Number(3.0));
    let moved = mesh(&bench).unwrap();
    assert!(at_rest.vertices.iter().zip(&moved.vertices).all(|(a, b)| (b.pos - a.pos - Vec2::new(30.0, 0.0)).length() < 1e-2 && a.uv == b.uv), "3 m to the right, the same picture");
    // The bar moved as far: it takes the same colours.
    bench.show.output.set(Setting::FixturePlace(0, Place::Right), Value::Number(3.0));
    let line = bench.show.element_out(0).unwrap().pixel_line();
    let map_at = |cell: u16| pixel_map::color_at(&bench.show, bench.layers.sampled(), pixel_map::cell_point(line, 32, cell)).map(|c| c.r());
    for (cell, (_, red)) in (1u16..).zip(&before) {
        assert!(map_at(cell).is_some_and(|r| r.abs_diff(*red) <= 2), "pixel {cell}");
    }
    bench.show.output.set(Setting::SurfacePlace(0, Place::Size), Value::Number(0.0));
    assert!(mesh(&bench).is_none(), "shrunk to nothing");
}

#[test]
fn a_32_pixel_bar_keeps_the_detail_of_the_picture_under_it() {
    // « Bandes » at its highest count, still: 40 bands over 8 m, so one
    // band, lit then dark, every 20 cm: some six pixels of the bar. A copy
    // too small for that blurs it, or shows bands that are not there.
    const BANDS: f32 = 40.0;
    let Some(mut bench) = playing("Bandes", Vec2::new(WIDTH, 4.5), &[(0, 0.5), (1, 1.0)]) else { return };
    let mut checked = 0;
    let pixels = bar_over(&mut bench);
    for (point, red) in &pixels {
        // Where the shader is in its band: lit in the first half.
        let place = ((point.x / WIDTH - 0.5) * BANDS).rem_euclid(1.0);
        // Pixels within a column of the copy of an edge (0.156 of a band)
        // may be in between: about 60 % of them.
        let from_edge = (place - (place * 2.0).round() / 2.0).abs();
        if from_edge > 0.15 {
            checked += 1;
            let lit = place < 0.5;
            assert!(if lit { *red > 200 } else { *red < 55 }, "at {point:?}, {place:.2} of its band: {red}, in {pixels:?}");
        }
    }
    assert!(checked >= 10, "{checked} pixels away from an edge");
}

#[test]
fn a_detail_finer_than_the_copy_gives_its_average() {
    // Stripes one pixel wide, white then black, over a whole Full HD
    // picture: a column of the copy covers 7.5 of them. Read at points, they
    // give white, black or in between depending on where the point falls (a
    // grain of video, a star, flickering on the pixels); averaged, a grey.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rayures.png");
    let stripes = image::RgbaImage::from_fn(1920, 1080, |x, _| if x % 2 == 0 { image::Rgba([255, 255, 255, 255]) } else { image::Rgba([0, 0, 0, 255]) });
    stripes.save(&path).unwrap();
    let pick = |show: &mut Show| {
        show.library.push(crate::media::from_file(&path).unwrap());
        show.library.len() - 1
    };
    let Some(mut bench) = Bench::playing(pick) else { return };
    bench.show.render_quality = crate::render::Quality::High;
    bench.read_image(&path);
    settle(&mut bench);
    let red = |i: u8| pixel_map::color_at(&bench.show, bench.layers.sampled(), Pos2::new(0.05 + f32::from(i) * 3.9 / 64.0, 1.5)).unwrap().r();
    let reds: Vec<u8> = (0..64).map(red).collect();
    assert!(reds.iter().all(|r| r.abs_diff(128) <= 8), "a grey everywhere: {reds:?}");
}

#[test]
fn the_picture_is_read_the_right_way_up() {
    // Turned a quarter: in shaders, up is up, so the gradient's far end
    // (red) is at the top of the surface, which is the plan's small y.
    let Some(mut bench) = gradient(Vec2::new(4.0, 3.0), 0.25) else { return };
    settle(&mut bench);
    let red = |y: f32| pixel_map::color_at(&bench.show, bench.layers.sampled(), Pos2::new(2.0, y)).unwrap().r();
    assert!(red(1.0) > red(1.5) && red(1.5) > red(2.0), "{} {} {}", red(1.0), red(1.5), red(2.0));
    assert!((f32::from(red(1.0)) - expected_red(2.0 / 3.0)).abs() <= 3.0);
}

#[test]
fn colours_stay_while_the_window_is_not_drawn() {
    // No `Layers::update` any more, as when softlight is minimised: the
    // last picture's colours are still there, and the DMX goes on.
    let Some(mut bench) = gradient(Vec2::new(4.0, 3.0), 0.0) else { return };
    settle(&mut bench);
    let before = bench.middle();
    bench.show.update(1000.0);
    assert_eq!(bench.middle(), before);
    // Another show: nothing of the old one is left.
    bench.layers.forget_show();
    assert_eq!(bench.middle(), None);
}

#[test]
fn colours_stay_their_surface_s_when_the_layers_move() {
    // Two surfaces side by side, of two colours.
    let Some(mut bench) = Bench::playing(built_in("Couleur unie")) else { return };
    let quad = |x: f32| Shape::Quad([Pos2::new(x, 0.0), Pos2::new(x + 4.0, 0.0), Pos2::new(x + 4.0, 3.0), Pos2::new(x, 3.0)]);
    bench.show.add_surface(Surface::new("Autre", quad(5.0)));
    let solid = bench.show.find_media("Couleur unie").unwrap();
    bench.show.set_surface_media(1, solid);
    bench.set(Setting::SurfaceParam(1, ParamKey::of(1)), Value::Number(0.5));
    settle(&mut bench);
    let at = |bench: &Bench, x: f32| pixel_map::color_at(&bench.show, bench.layers.sampled(), Pos2::new(x, 1.5)).map(|c| c.r());
    let (first, second) = (at(&bench, 2.0), at(&bench, 7.0));
    assert!(first.is_some() && second.is_some() && first != second, "{first:?} {second:?}");
    // Swapped: each keeps its colour at once, and in the frames after.
    bench.show.swap_surfaces(0, 1);
    for frame in 0..4 {
        assert_eq!((at(&bench, 2.0), at(&bench, 7.0)), (first, second), "frame {frame}");
        bench.frame();
    }
    // The first one deleted (now layer 1): the other keeps its colour, the
    // place it covered shows nothing, whatever comes back from its place.
    bench.show.delete_surface(1);
    for frame in 0..4 {
        assert_eq!((at(&bench, 2.0), at(&bench, 7.0)), (None, second), "frame {frame}");
        bench.frame();
    }
    // Another surface made over the freed place, on the same place of the
    // graphics card: nothing until its own colours came back, then those.
    bench.show.add_surface(Surface::new("Neuve", quad(0.0)));
    bench.show.set_surface_media(1, solid);
    bench.set(Setting::SurfaceParam(1, ParamKey::of(1)), Value::Number(0.25));
    let mut seen = Vec::new();
    for _ in 0..PATIENCE {
        bench.frame();
        seen.extend(at(&bench, 2.0));
    }
    assert!(!seen.is_empty() && seen.iter().all(|r| *r < first.unwrap().min(second.unwrap())), "only its own: {seen:?}");
}

/// The shortest of a few dozen runs of `work`: the machine's other work
/// aside.
fn shortest(mut work: impl FnMut() -> Duration) -> Duration {
    (0..60).map(|_| work()).min().unwrap_or_default()
}

/// What one copy of `size` costs: taking its colours out of the mapped
/// buffer (what the window's thread does), and the whole trip with a wait
/// for the graphics card (which the program never does).
fn read_back_cost(rs: &RenderState, size: (u32, u32)) -> (Duration, Duration) {
    let small = Target::new(&rs.device, "cost", size);
    let buffer = rs.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cost"),
        size: u64::from(size.0 * size.1 * 4),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut colors: Vec<[u8; 4]> = Vec::new();
    let mut take = Duration::MAX;
    let trip = shortest(|| {
        let start = Instant::now();
        let mut encoder = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * 4), rows_per_image: Some(size.1) };
        let extent = wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 };
        encoder.copy_texture_to_buffer(small.texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, extent);
        rs.queue.submit([encoder.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        crate::gpu_bench::finished(&rs.device);
        let taking = Instant::now();
        colors.clear();
        colors.extend_from_slice(buffer.slice(..).get_mapped_range().unwrap().as_chunks::<4>().0);
        take = take.min(taking.elapsed());
        buffer.unmap();
        start.elapsed()
    });
    (take, trip)
}

#[test]
fn the_read_back_stays_cheap_at_the_size_chosen() {
    let Some((_card, rs)) = off_screen() else { return };
    // Widths whose rows are multiples of 256 bytes, as copies need.
    for size in [(64, 36), (128, 72), (SAMPLE_W, SAMPLE_H), (512, 288)] {
        let (take, trip) = read_back_cost(&rs, size);
        eprintln!("relecture {} × {} : couleurs prises en {take:?}, aller-retour {trip:?}, {} octets", size.0, size.1, size.0 * size.1 * 4);
        if size == (SAMPLE_W, SAMPLE_H) {
            // Generous: the point is to notice a size that would weigh on
            // a 16 ms frame, not to time this machine.
            assert!(take < Duration::from_millis(2), "{take:?} for one surface");
        }
    }
    // Publishing a new picture: one more copy, into `Sampled`.
    let colors = vec![[7u8; 4]; (SAMPLE_W * SAMPLE_H) as usize];
    let (mut sampled, surface) = (Sampled::default(), SurfaceId::fresh());
    let mut serial = 0;
    let published = shortest(|| {
        serial += 1;
        let start = Instant::now();
        sampled.publish(std::iter::once(pixel_map::ReadBack::shown(surface, serial, (SAMPLE_W, SAMPLE_H), &colors)));
        start.elapsed()
    });
    eprintln!("publication {SAMPLE_W} × {SAMPLE_H} : {published:?}");
    assert!(published < Duration::from_millis(2), "{published:?}");
}

/// What one shrink of a Full HD picture to the copy costs the graphics card
/// with `source`: 20 of them in a row, the card waited for, the shortest of
/// 10 such runs divided by 20 (a light measure: 200 small passes).
fn shrink_cost(rs: &RenderState, source: &crate::media::ShaderSource) -> Duration {
    const PASSES: u32 = 20;
    let picture = Target::new(&rs.device, "image", (1920, 1080));
    let small = Target::new(&rs.device, "copie", (SAMPLE_W, SAMPLE_H));
    let mut programs = Programs::new(&rs.device);
    let clock = Clock { time: 0.0, delta: 0.0, frame: 1, beat: 0.0, bpm: 120.0 };
    let params = Params::default();
    let mut run = || {
        let start = Instant::now();
        programs.begin_frame();
        let mut encoder = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for _ in 0..PASSES {
            let pass = Pass { source, params: &params, images: &[&picture.view], target: &small, mix: 1.0 };
            programs.record(&rs.device, &mut encoder, &pass, &clock);
        }
        programs.finish_frame(&rs.queue);
        rs.queue.submit([encoder.finish()]);
        crate::gpu_bench::finished(&rs.device);
        start.elapsed()
    };
    // The first run builds the shader.
    run();
    (0..10).map(|_| run()).min().unwrap_or_default() / PASSES
}

#[test]
fn averaging_the_shrink_stays_cheap() {
    let Some((_card, rs)) = off_screen() else { return };
    let internal = Internal::new();
    let (copy, reduce) = (shrink_cost(&rs, &internal.video.rgba), shrink_cost(&rs, &internal.reduce));
    eprintln!("réduction 1920 × 1080 → {SAMPLE_W} × {SAMPLE_H} : copie {copy:?}, moyenne {reduce:?} par surface");
    // Generous, as above: per surface that moves and per frame.
    assert!(reduce < Duration::from_millis(1), "{reduce:?}");
}
