//! Video pictures turned into RGBA by the real graphics card, off screen,
//! checked against the processor: HAP's blocks against `sl-hap`'s own
//! decode, YUV planes against the standard's arithmetic
//! (`YuvColors::to_rgb`) and, when `ffmpeg` is there, against `ffmpeg`'s
//! own conversion. The card is lent by `gpu_bench`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::wgpu;
use sl_video::{Matrix, Picture, Pixels, Pool, YuvColors};

use super::*;
use crate::assets::Stream;
use crate::gpu_bench::{self, Lent};
use crate::gpu_programs::{Clock, Programs};

const WHO: &str = "layers::video_tests";

/// What drawing one picture needs.
struct Bench {
    card: Lent,
    programs: Programs,
    shaders: Shaders,
    textures: Textures,
}

impl Bench {
    fn new() -> Option<Self> {
        let card = gpu_bench::card(WHO)?;
        let programs = Programs::new(&card.device);
        Some(Self { card, programs, shaders: Shaders::new(), textures: Textures::default() })
    }

    /// `picture` drawn into a target of `size`, read back.
    fn draw(&mut self, picture: Picture, size: (u32, u32)) -> Vec<[u8; 4]> {
        let target = Target::new(&self.card.device, "test", size);
        let clock = Clock { time: 0.0, delta: 0.0, frame: 1, beat: 0.0, bpm: 120.0 };
        let frame = Frame { device: &self.card.device, queue: &self.card.queue, clock, now: 0.0, serial: 1, lead: 0.0 };
        let mut encoder = self.card.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.programs.begin_frame();
        let path = Path::new("essai.mov");
        let shot = Shot::Picture { stream: Stream::Thumbnail(PathBuf::from("essai.mov")), path, picture: Arc::new(picture) };
        let scope = self.card.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let drawn = self.textures.draw(&mut self.programs, &self.shaders, &frame, &mut encoder, &shot, &target);
        self.programs.finish_frame(&self.card.queue);
        self.card.queue.submit([encoder.finish()]);
        let error = pollster::block_on(scope.pop());
        assert!(error.is_none(), "{error:?}");
        assert!(drawn.is_some(), "nothing drawn");
        self.card.read_back(&target.texture)
    }
}

/// The largest difference between two pictures, channel by channel.
fn worst(a: &[[u8; 4]], b: &[[u8; 4]]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().flatten().zip(b.iter().flatten()).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

/// RGBA bytes as pixels, the transparency multiplied in (what the shaders
/// give).
fn premultiplied(rgba: &[u8]) -> Vec<[u8; 4]> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|[r, g, b, a]| {
            let times = |c: u8| crate::render::byte(f32::from(c) / 255.0 * f32::from(*a) / 255.0);
            [times(*r), times(*g), times(*b), *a]
        })
        .collect()
}

fn hap_clip(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/sl-hap/tests/data").join(name)
}

/// The first picture of a HAP clip, and `sl-hap`'s own RGBA of it.
fn hap_picture(name: &str) -> (Picture, Vec<u8>) {
    let frame = sl_hap::HapReader::open(hap_clip(name)).unwrap().read_frame(1).unwrap();
    let rgba = frame.to_rgba();
    let size = (frame.width(), frame.height());
    (Picture::new(size, Pixels::Blocks(frame), &Arc::new(Pool::default())), rgba)
}

#[test]
fn hap_blocks_unpacked_by_the_card_are_the_processor_s_pictures() {
    let Some(mut bench) = Bench::new() else { return };
    if !bench.card.device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        gpu_bench::skip(WHO, "carte sans textures compressées BC");
        return;
    }
    // Cards unpack BC blocks with their own rounding (measured: 4 or 5
    // steps of 255 from `bcdec` on a GTX 1060, the same for HAP and HAP
    // Q): HAP Q's YCoCg, done by the shader, adds no more than that.
    let mut seen = Vec::new();
    for (clip, tolerance) in [("hap-snappy.mov", 6), ("hap-alpha.mov", 6), ("hap-q.mov", 6), ("hap-q-128x96.mov", 6)] {
        let (picture, rgba) = hap_picture(clip);
        let size = picture.size();
        let drawn = bench.draw(picture, size);
        seen.push((clip, worst(&drawn, &premultiplied(&rgba)), tolerance));
    }
    eprintln!("{WHO} : écarts HAP carte / processeur {seen:?}");
    assert!(seen.iter().all(|(_, worst, tolerance)| worst <= tolerance), "{seen:?}");
}

/// A YUV picture of `size` whose three planes are each one value.
fn flat_yuv(size: (u32, u32), [y, u, v]: [u8; 3], colors: YuvColors) -> Picture {
    let (luma, chroma) = sl_video::yuv420_bytes(size).unwrap();
    let mut data = vec![y; luma];
    data.extend(std::iter::repeat_n(u, chroma));
    data.extend(std::iter::repeat_n(v, chroma));
    Picture::new(size, Pixels::Yuv420 { data, colors }, &Arc::new(Pool::default()))
}

#[test]
fn yuv_planes_become_the_colours_their_standard_says() {
    let Some(mut bench) = Bench::new() else { return };
    let standards = [Matrix::Bt601, Matrix::Bt709, Matrix::Bt2020];
    let values = [[16, 128, 128], [235, 128, 128], [63, 102, 240], [173, 42, 26], [32, 240, 118], [81, 90, 240], [126, 60, 200], [0, 0, 255]];
    for matrix in standards {
        for full_range in [false, true] {
            let colors = YuvColors { matrix, full_range, left_sited: true };
            for yuv in values {
                // Odd sides: colour planes rounded up.
                let drawn = bench.draw(flat_yuv((6, 5), yuv, colors), (6, 5));
                let unit = |c: u8| f32::from(c) / 255.0;
                let [r, g, b] = colors.to_rgb().map(|[a, bu, c, d]| crate::render::byte(a * unit(yuv[0]) + bu * unit(yuv[1]) + c * unit(yuv[2]) + d));
                let expected = vec![[r, g, b, 255]; drawn.len()];
                assert!(worst(&drawn, &expected) <= 1, "{matrix:?} {full_range} {yuv:?}: {:?} instead of {:?}", drawn[0], expected[0]);
            }
        }
    }
}

#[test]
fn rgba_videos_have_their_transparency_multiplied_in() {
    let Some(mut bench) = Bench::new() else { return };
    let rgba = [200, 100, 50, 128, 10, 20, 30, 255, 255, 255, 255, 0, 0, 0, 0, 255];
    let picture = Picture::new((2, 2), Pixels::Rgba { data: rgba.to_vec(), opaque: false }, &Arc::new(Pool::default()));
    let drawn = bench.draw(picture, (2, 2));
    assert!(worst(&drawn, &premultiplied(&rgba)) <= 1, "{drawn:?}");
}

#[test]
fn a_picture_is_sent_to_the_card_once_whoever_shows_it() {
    let Some(mut bench) = Bench::new() else { return };
    let picture = Arc::new(flat_yuv((4, 4), [100, 128, 128], YuvColors::default()));
    let serial = picture.serial();
    let path = Path::new("essai.mov");
    let shot = Shot::Picture { stream: Stream::Thumbnail(PathBuf::from("essai.mov")), path, picture };
    let clock = Clock { time: 0.0, delta: 0.0, frame: 1, beat: 0.0, bpm: 120.0 };
    let frame = Frame { device: &bench.card.device, queue: &bench.card.queue, clock, now: 0.0, serial: 1, lead: 0.0 };
    let target = Target::new(&bench.card.device, "test", (4, 4));
    for _ in 0..3 {
        let mut encoder = bench.card.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        bench.programs.begin_frame();
        assert!(bench.textures.draw(&mut bench.programs, &bench.shaders, &frame, &mut encoder, &shot, &target).is_some());
        bench.programs.finish_frame(&bench.card.queue);
        bench.card.queue.submit([encoder.finish()]);
    }
    let uploaded = bench.textures.uploaded.values().map(|u| u.serial).collect::<Vec<_>>();
    assert_eq!(uploaded, [serial]);
    assert!((bench.textures.aspect(path).unwrap() - 1.0).abs() < 1e-6);
    bench.textures.forget_unused(1 + UNUSED_FRAMES);
    assert!(bench.textures.uploaded.is_empty(), "a player nobody shows lets go of its textures");
}

#[test]
fn a_picture_the_card_cannot_take_leaves_the_last_one_s_textures() {
    let Some(mut bench) = Bench::new() else { return };
    let pool = Arc::new(Pool::default());
    bench.draw(flat_yuv((4, 4), [100, 128, 128], YuvColors::default()), (4, 4));
    let stream = Stream::Thumbnail(PathBuf::from("essai.mov"));
    let before = bench.textures.uploaded.get(&stream).map(|u| u.serial);
    assert!(before.is_some());
    // Fewer bytes than its size says.
    let broken = Picture::new((4, 4), Pixels::Yuv420 { data: vec![0; 20], colors: YuvColors::default() }, &pool);
    let clock = Clock { time: 0.0, delta: 0.0, frame: 2, beat: 0.0, bpm: 120.0 };
    let frame = Frame { device: &bench.card.device, queue: &bench.card.queue, clock, now: 0.0, serial: 2, lead: 0.0 };
    assert!(bench.textures.upload(&frame, &stream, &broken).is_none());
    assert_eq!(bench.textures.uploaded.get(&stream).map(|u| u.serial), before, "the last picture's textures stay");
}

#[test]
#[ignore = "a measure, not a check: run it with --ignored --nocapture"]
fn cost_of_a_4k_picture_sent_to_the_card() {
    let Some(mut bench) = Bench::new() else { return };
    let size = (3840, 2160);
    let target = Target::new(&bench.card.device, "test", size);
    let clock = Clock { time: 0.0, delta: 0.0, frame: 1, beat: 0.0, bpm: 120.0 };
    let path = Path::new("essai.mov");
    let mut times = Vec::new();
    for round in 0..60u8 {
        let picture = Arc::new(flat_yuv(size, [round, 128, 128], YuvColors::default()));
        let shot = Shot::Picture { stream: Stream::Thumbnail(PathBuf::from("essai.mov")), path, picture };
        let frame = Frame { device: &bench.card.device, queue: &bench.card.queue, clock, now: 0.0, serial: 1, lead: 0.0 };
        let started = std::time::Instant::now();
        let mut encoder = bench.card.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        bench.programs.begin_frame();
        bench.textures.draw(&mut bench.programs, &bench.shaders, &frame, &mut encoder, &shot, &target);
        bench.programs.finish_frame(&bench.card.queue);
        bench.card.queue.submit([encoder.finish()]);
        let sent = started.elapsed();
        gpu_bench::finished(&bench.card.device);
        times.push((sent, started.elapsed()));
    }
    times.sort();
    let (sent, done) = times[times.len() / 2];
    eprintln!("{WHO} : image 4K YUV envoyée en {sent:?} (fil de la fenêtre), convertie par la carte en {done:?} au total (médiane de 60)");
}

#[test]
fn ffmpeg_s_planes_turned_by_the_card_match_ffmpeg_s_own_colours() {
    use std::process::Command;
    use sl_video::{Decoder, Mode, Options, Player, Playhead, Span, Want};
    let Some(ffmpeg) = crate::assets::ffmpeg() else {
        eprintln!("{WHO} : pas de ffmpeg, test sauté");
        return;
    };
    let Some(mut bench) = Bench::new() else { return };
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("degrade.mp4");
    // Smooth colours (a sharp edge is drawn differently by any two
    // programs), always the same ones (`seed`: the source draws them at
    // random otherwise), BT.709, kept without loss.
    let source = "gradients=size=64x48:rate=25:c0=red:c1=blue:c2=lime:nb_colors=3:seed=1:duration=1";
    let made = Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", source, "-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p"])
        .args(["-colorspace", "bt709", "-color_range", "tv", "-c:v", "libx264", "-qp", "0", "-frames:v", "1"])
        .arg(&clip)
        .status()
        .unwrap();
    assert!(made.success());
    // The file says nothing of where its colour samples sit, which for
    // H.264 means on the left of each pair of pixels; ffmpeg's own scaler
    // takes them as between the two unless told (`in_h_chr_pos=0`: on the
    // left, `in_v_chr_pos=128`: halfway down).
    let reference = Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(&clip)
        .args(["-vf", "scale=in_color_matrix=bt709:in_range=tv:in_h_chr_pos=0:in_v_chr_pos=128:flags=bilinear+accurate_rnd+full_chroma_int"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .output()
        .unwrap();
    assert!(reference.status.success() && reference.stdout.len() == 64 * 48 * 4);
    let mut player = Player::open(clip, Options { ffmpeg: Some(ffmpeg.to_path_buf()), blocks: false, ..Options::default() });
    let want = Want { head: Playhead::default(), span: Span::OPEN, mode: Mode::Once, rate: 0.0, limit: (64, 48) };
    let give_up = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let picture = loop {
        if let Some(picture) = player.request(&want) {
            break picture;
        }
        assert!(std::time::Instant::now() < give_up, "{:?}", player.status());
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    let Pixels::Yuv420 { data, colors } = picture.pixels() else { panic!("not planes") };
    assert_eq!(colors.matrix, Matrix::Bt709);
    let drawn = bench.draw(Picture::new((64, 48), Pixels::Yuv420 { data: data.clone(), colors: *colors }, &Arc::new(Pool::default())), (64, 48));
    let expected: Vec<[u8; 4]> = reference.stdout.as_chunks::<4>().0.to_vec();
    // Away from the borders, where each program fills in differently.
    let inner = |pixels: &[[u8; 4]]| (2..46).flat_map(|y| (2..62).map(move |x| y * 64 + x)).map(|i| pixels[i]).collect::<Vec<_>>();
    let difference = worst(&inner(&drawn), &inner(&expected));
    assert!(difference <= 4, "{difference} steps of 255 from ffmpeg");
}
