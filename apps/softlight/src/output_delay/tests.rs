//! The delay's rules, first on rings of numbers (no card needed): how many
//! pictures, how late the one shown, how long one stays; then on the
//! graphics card, through egui's renderer as eframe draws a window: the
//! delayed picture is the live one pixel for pixel, shown the delay later,
//! and the blackout is never delayed.
//!
//! The card is lent by `gpu_bench`, one test at a time; a test that cannot
//! run passes, or fails with `SOFTLIGHT_REQUIRE_GPU`.

use std::path::Path;

use egui::Vec2;

use super::*;
use crate::gpu_bench;
use crate::layers::Layers;
use crate::model::Show;
use crate::outputs::{OutputKind, Pattern};

fn projector() -> Output {
    Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (1600, 900))
}

#[test]
fn a_delay_counts_in_seconds_up_to_the_limit() {
    let mut output = projector();
    assert_eq!(latency_of(&output), None, "none set");
    output.settings.latency_ms = 40;
    assert_eq!(latency_of(&output), Some(0.04));
    output.settings.latency_ms = 900;
    assert_eq!(latency_of(&output), Some(0.5), "a hand-edited file: the limit");
}

#[test]
fn a_ring_keeps_what_the_budget_allows_two_pictures_at_least_and_sixty_four_at_most() {
    assert_eq!(pictures_for((1920, 1080)), 32);
    assert_eq!(pictures_for((3840, 2160)), 8);
    assert_eq!(pictures_for((320, 180)), MOST_PICTURES);
    assert_eq!(pictures_for((16384, 16384)), 2, "a giant output still keeps two");
    assert_eq!(pictures_for((0, 0)), MOST_PICTURES, "an empty window counts as one pixel");
}

#[test]
fn the_rate_says_how_often_a_long_delay_on_a_large_output_is_renewed() {
    assert_eq!(rate(0, (1920, 1080)), None, "no delay");
    let full_hd = rate(500, (1920, 1080)).unwrap_or_default();
    assert!((full_hd - 60.0).abs() < 1e-9, "{full_hd}");
    let four_k = rate(500, (3840, 2160)).unwrap_or_default();
    assert!((four_k - 12.0).abs() < 1e-9, "{four_k}");
    assert_eq!(rate(900, (3840, 2160)), rate(MAX_LATENCY_MS, (3840, 2160)), "past the limit: the limit");
    assert!(rate(50, (3840, 2160)).unwrap_or_default() > 100.0, "a short delay: every frame");
}

/// What a ring did over a run (`run`).
struct Run {
    /// For each frame once settled, how late the picture shown was.
    lates: Vec<f64>,
    /// Longest time a picture stayed shown once settled.
    longest: f64,
    /// Pictures made, spare ones drawn again not counted.
    made: u32,
}

/// A ring of pictures of `size` drawn `fps` times a second for `seconds`,
/// each frame up to `wobble` of a frame early or late (the same in every
/// run), with a delay of `latency`. Settled: past the delay and a bit.
fn run(size: (u32, u32), fps: f64, wobble: f64, latency: f64, seconds: f64) -> Run {
    let mut line = Line::<(u32, usize)> { size, ..Line::default() };
    let mut times = Vec::new();
    let mut run = Run { lates: Vec::new(), longest: 0.0, made: 0 };
    let (mut last, mut since) = (None, 0.0);
    let mut now = 0.0;
    while now < seconds {
        let frame = times.len();
        times.push(now);
        let made = &mut run.made;
        let new = || {
            *made += 1;
            *made
        };
        let shown = line.frame(now, latency, |spare| (spare.map_or_else(new, |(number, _)| number), frame)).map(|&(_, drawn)| drawn);
        let settled = now > latency + 0.2;
        if shown != last {
            if settled {
                run.longest = run.longest.max(now - since);
            }
            (last, since) = (shown, now);
        }
        if settled && let Some(drawn) = shown {
            run.lates.push(now - times[drawn]);
        }
        #[allow(clippy::cast_precision_loss)] // a few hundred frames
        let off = wobble * (frame as f64 * 1.7).sin();
        now += (1.0 + off) / fps;
    }
    run
}

/// The furthest from `latency` the pictures shown were.
fn worst(run: &Run, latency: f64) -> f64 {
    run.lates.iter().map(|late| (late - latency).abs()).fold(0.0, f64::max)
}

#[test]
fn a_full_hd_output_at_sixty_frames_shows_every_picture_exactly_the_delay_later() {
    let run = run((1920, 1080), 60.0, 0.0, 0.5, 4.0);
    assert!(worst(&run, 0.5) < 1e-9, "{}", worst(&run, 0.5));
    assert!(run.longest < 1.0 / 60.0 + 1e-9, "a new picture every frame: {}", run.longest);
    assert!(run.made <= 32, "{}", run.made);
}

#[test]
fn frames_early_or_late_shift_the_picture_by_less_than_a_frame_and_never_hold_it() {
    for fps in [60.0, 144.0] {
        let run = run((1920, 1080), fps, 0.2, 0.5, 4.0);
        assert!(worst(&run, 0.5) < 0.02, "{fps} frames: {}", worst(&run, 0.5));
        assert!(run.longest < 0.04, "{fps} frames: held {}", run.longest);
        assert!(run.made <= 32, "{fps} frames: {}", run.made);
    }
}

#[test]
fn a_short_delay_makes_only_the_pictures_it_needs() {
    let run = run((1920, 1080), 60.0, 0.2, 0.05, 4.0);
    assert!(worst(&run, 0.05) < 0.0125, "{}", worst(&run, 0.05));
    assert!(run.longest < 0.04, "held {}", run.longest);
    assert!(run.made <= 6, "{}", run.made);
}

#[test]
fn a_large_output_with_a_long_delay_is_renewed_less_often_but_never_stops() {
    let run = run((3840, 2160), 60.0, 0.0, 0.5, 6.0);
    assert!(worst(&run, 0.5) < 0.06, "{}", worst(&run, 0.5));
    assert!(run.longest < 0.125, "held {}", run.longest);
    assert!(run.made <= 8, "{}", run.made);
    let lates = run.lates.len();
    #[allow(clippy::cast_precision_loss)] // a few hundred frames
    let mean = run.lates.iter().sum::<f64>() / lates as f64;
    assert!((mean - 0.5).abs() < 0.02, "late on average by the delay: {mean}");
}

#[test]
fn until_the_delay_is_reached_the_first_picture_stays() {
    let mut line = Line::<u32> { size: (1920, 1080), ..Line::default() };
    for frame in 0..=31 {
        let now = f64::from(frame) / 60.0;
        let shown = line.frame(now, 0.5, |_| frame).copied();
        assert_eq!(shown, Some(if frame < 31 { 0 } else { 1 }), "frame {frame}");
    }
}

#[test]
fn the_picture_shown_never_goes_back_even_when_the_delay_grows() {
    let mut line = Line::<u32> { size: (3840, 2160), ..Line::default() };
    let mut last = 0;
    for frame in 0..600 {
        let now = f64::from(frame) / 60.0;
        let latency = if frame < 200 { 0.1 } else { 0.5 };
        let shown = line.frame(now, latency, |_| frame).copied().unwrap_or_default();
        assert!(shown >= last, "frame {frame}: {shown} after {last}");
        last = shown;
    }
    // A ring of 8 pictures in 3840 × 2160: within its 0.06 s.
    let late = f64::from(599 - last) / 60.0;
    assert!((late - 0.5).abs() < 0.06, "the delay reached: {late}");
}

#[test]
fn a_shorter_delay_jumps_to_its_picture_at_once() {
    let mut line = Line::<u32> { size: (1920, 1080), ..Line::default() };
    for frame in 0..120 {
        line.frame(f64::from(frame) / 60.0, 0.5, |_| frame);
    }
    let shown = line.frame(2.0, 0.1, |_| 120).copied();
    assert_eq!(shown, Some(114), "the picture of 0.1 s ago");
    assert!(line.kept.len() <= 7, "the older ones put aside: {}", line.kept.len());
}

#[test]
fn a_ring_is_let_go_once_its_output_is_no_longer_shown_or_the_show_changes() {
    let mut delays = Delays::default();
    delays.lines.insert(1, Line { used: true, ..Line::default() });
    delays.lines.insert(2, Line::default());
    delays.sweep();
    assert!(delays.lines.contains_key(&1) && !delays.lines.contains_key(&2));
    delays.sweep();
    assert!(delays.lines.is_empty(), "not shown since the last frame");
    delays.lines.insert(3, Line { used: true, ..Line::default() });
    delays.forget();
    assert!(delays.lines.is_empty());
}

#[test]
fn without_a_graphics_card_the_window_is_drawn_without_its_delay() {
    let mut delays = Delays::default();
    let (show, layers) = (Show::empty(Path::new("pas-de-materiaux")), Layers::default());
    let mut output = projector();
    output.settings.latency_ms = 100;
    let ctx = egui::Context::default();
    let mut delayed = true;
    let mut full = ctx.run_ui(egui::RawInput::default(), |ui| {
        let scene = Scene { show: &show, layers: &layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: 0.0 };
        delayed = delays.show(ui, &scene, &output, ui.max_rect());
    });
    full.textures_delta.clear();
    assert!(!delayed);
    assert!(delays.lines.is_empty());
}

/// Size of the test window, in pixels.
const SIZE: (u32, u32) = (64, 36);

/// One frame of a test window.
#[derive(Clone, Copy)]
struct Step {
    time: f64,
    latency_ms: u32,
    pattern: Pattern,
    blackout: bool,
}

const fn step(time: f64, latency_ms: u32, pattern: Pattern) -> Step {
    Step { time, latency_ms, pattern, blackout: false }
}

/// What a frame of the test window showed.
struct Seen {
    /// Drawn with its delay (`Delays::show`).
    delayed: bool,
    /// Its pixels, top row first.
    pixels: Vec<[u8; 4]>,
}

impl Seen {
    /// The colour in the middle.
    fn middle(&self) -> [u8; 3] {
        let [r, g, b, _] = self.pixels[(SIZE.1 / 2 * SIZE.0 + SIZE.0 / 2) as usize];
        [r, g, b]
    }
}

/// A projector's window drawn at each of `steps`, as eframe draws it: the
/// frame (`Delays::show`, else the output live), the frame's new textures
/// given to the card, then the window painted. The first step should have
/// no delay: egui's fonts reach the card after it, as at launch. `None`
/// without a graphics card.
fn windows(steps: &[Step]) -> Option<Vec<Seen>> {
    let card = gpu_bench::card("output_delay::tests")?;
    let rs = card.render_state();
    let mut delays = Delays::new(Some(rs.clone()));
    let (mut show, layers) = (Show::empty(Path::new("pas-de-materiaux")), Layers::default());
    let mut output = projector();
    let ctx = egui::Context::default();
    #[allow(clippy::cast_precision_loss)] // a small window
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIZE.0 as f32, SIZE.1 as f32));
    let target = rs.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: rs.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mut seen = Vec::new();
    for step in steps {
        output.settings.latency_ms = step.latency_ms;
        output.settings.pattern = step.pattern;
        show.blackout = step.blackout;
        let input = egui::RawInput { screen_rect: Some(rect), time: Some(step.time), ..Default::default() };
        let mut delayed = false;
        let mut full = ctx.run_ui(input, |ui| {
            let scene = Scene { show: &show, layers: &layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: step.time };
            delayed = delays.show(ui, &scene, &output, rect);
            if !delayed {
                crate::output_view::draw(ui.painter(), &scene, &output, rect);
            }
        });
        let mut renderer = rs.renderer.write();
        for (id, deltas) in full.textures_delta.set.drain() {
            for delta in deltas {
                renderer.update_texture(&rs.device, &rs.queue, id, &delta);
            }
        }
        full.textures_delta.clear();
        let jobs = ctx.tessellate(full.shapes, 1.0);
        let screen = ScreenDescriptor { size_in_pixels: [SIZE.0, SIZE.1], pixels_per_point: 1.0 };
        let mut encoder = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let prepared = renderer.update_buffers(&rs.device, &rs.queue, &mut encoder, &jobs, &screen);
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        // Grey: a window the copy left alone would show it.
        let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.5, g: 0.5, b: 0.5, a: 1.0 }), store: wgpu::StoreOp::Store };
        let attachment = wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops };
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, color_attachments: &[Some(attachment)], ..Default::default() });
        renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
        drop(renderer);
        rs.queue.submit(prepared.into_iter().chain([encoder.finish()]));
        seen.push(Seen { delayed, pixels: card.read_back(&target) });
    }
    Some(seen)
}

/// Whether `colour` is `wanted`, give or take egui's dithering.
fn near(colour: [u8; 3], wanted: [u8; 3]) -> bool {
    colour.iter().zip(wanted).all(|(c, w)| c.abs_diff(w) <= 2)
}

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];

#[test]
fn the_delayed_picture_is_the_live_one_pixel_for_pixel() {
    let steps = [step(0.0, 0, Pattern::Bars), step(1.0, 100, Pattern::Bars), step(1.18, 100, Pattern::Off)];
    let Some(seen) = windows(&steps) else { return };
    assert!(!seen[0].delayed && seen[1].delayed && seen[2].delayed);
    let colours: std::collections::HashSet<[u8; 4]> = seen[0].pixels.iter().copied().collect();
    assert!(colours.len() >= 4, "the colour bars, live: {colours:?}");
    assert!(seen[1].pixels == seen[0].pixels, "the bars just kept, shown at once: no picture older yet");
    assert!(seen[2].pixels == seen[0].pixels, "the bars of 0.18 s ago, as they were drawn live");
}

#[test]
fn each_picture_shows_the_delay_later_and_the_blackout_at_once() {
    use Pattern::{Off, White};
    let mut steps = vec![step(0.0, 0, Off)];
    steps.extend([(1.0, White), (1.05, Off), (1.1, White), (1.15, Off), (1.2, White), (1.25, Off), (1.3, White), (1.35, White)].map(|(time, pattern)| step(time, 100, pattern)));
    steps[6].blackout = true;
    let Some(seen) = windows(&steps) else { return };
    let wanted = [
        (true, WHITE), // 1.00: nothing older yet, the first picture
        (true, WHITE), // 1.05: still the first
        (true, WHITE), // 1.10: the one of 1.00
        (true, BLACK), // 1.15: the one of 1.05
        (true, WHITE), // 1.20: the one of 1.10
        (false, BLACK), // 1.25: the blackout, at once
        (true, WHITE), // 1.30: the one of 1.20
        (true, BLACK), // 1.35: the one of 1.25, kept during the blackout
    ];
    for (i, (seen, (delayed, colour))) in seen[1..].iter().zip(wanted).enumerate() {
        assert_eq!(seen.delayed, delayed, "step {}", i + 1);
        assert!(near(seen.middle(), colour), "step {}: {:?}, wanted {colour:?}", i + 1, seen.middle());
    }
}
