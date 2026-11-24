//! sl-hap on real clips written by ffmpeg's HAP encoder (`tests/data`,
//! made by `make-clips.ps1`): container, frame index, times, second-stage
//! compressors, and decoded pixels checked against ffmpeg's own decode of
//! the same frames. ffmpeg is not needed to run these tests.

#![cfg(test)]

mod common;

use std::collections::BTreeSet;
use std::time::Duration;

use common::{data, distance, read_data};
use sl_hap::{Codec, Frame, HapReader, TextureFormat};

/// Largest difference allowed on one channel against ffmpeg's decode.
/// Both decoders read the same blocks: only their rounding differs (565
/// to 888 expansion, interpolation), by one step, which YCoCg's inverse
/// can add up (measured: 1 for HAP and HAP Alpha, 2 for HAP Q).
const MAX_CHANNEL_GAP: u8 = 3;
/// Largest mean difference allowed over a whole picture (measured: 0.15
/// at most).
const MAX_MEAN_GAP: f64 = 0.25;

fn open(name: &str) -> HapReader<std::io::BufReader<std::fs::File>> {
    HapReader::open(data(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn all_frames(name: &str) -> Vec<Frame> {
    let mut video = open(name);
    (0..video.info().frame_count)
        .map(|i| video.read_frame(i).unwrap())
        .collect()
}

#[test]
fn every_clip_opens_with_its_flavour_size_and_frame_count() {
    let clips = [
        ("hap-none.mov", Codec::Hap, 64, 48, 4),
        ("hap-snappy.mov", Codec::Hap, 64, 48, 4),
        ("hap-chunks.mov", Codec::Hap, 64, 48, 4),
        ("hap-faststart.mov", Codec::Hap, 64, 48, 4),
        ("hap-isom.mp4", Codec::Hap, 64, 48, 4),
        ("hap-uneven.mov", Codec::Hap, 64, 48, 4),
        ("hap-alpha.mov", Codec::HapAlpha, 64, 48, 4),
        ("hap-alpha-none.mov", Codec::HapAlpha, 64, 48, 4),
        ("hap-alpha-chunks.mov", Codec::HapAlpha, 64, 48, 4),
        ("hap-q.mov", Codec::HapQ, 64, 48, 4),
        ("hap-q-scaled.mov", Codec::HapQ, 64, 48, 1),
        ("hap-q-128x96.mov", Codec::HapQ, 128, 96, 6),
        ("hap-q-chunks-128x96.mov", Codec::HapQ, 128, 96, 6),
    ];
    for (name, codec, width, height, frames) in clips {
        let info = open(name).info().clone();
        assert_eq!(
            (info.codec, info.width, info.height, info.frame_count),
            (codec, width, height, frames),
            "{name}"
        );
    }
}

/// Decodes every frame of `clip` and compares it with `reference`.
fn check_against_ffmpeg(clip: &str, reference: &str) {
    let expected = read_data(reference);
    let frames = all_frames(clip);
    let picture = expected.len() / frames.len();
    for (i, (frame, wanted)) in frames
        .iter()
        .zip(expected.chunks_exact(picture))
        .enumerate()
    {
        let gap = distance(&frame.to_rgba(), wanted);
        eprintln!("{clip} frame {i}: max {} mean {:.3}", gap.max, gap.mean);
        assert!(
            gap.max <= MAX_CHANNEL_GAP && gap.mean <= MAX_MEAN_GAP,
            "{clip} frame {i}: {gap:?}"
        );
    }
}

#[test]
fn hap_frames_match_ffmpeg() {
    check_against_ffmpeg("hap-none.mov", "hap.rgba");
}

#[test]
fn hap_alpha_frames_match_ffmpeg() {
    check_against_ffmpeg("hap-alpha.mov", "hap-alpha.rgba");
}

#[test]
fn hap_q_frames_match_ffmpeg() {
    check_against_ffmpeg("hap-q.mov", "hap-q.rgba");
}

/// The conversion the crate documentation gives for the GPU (WGSL), on
/// one texel of a HAP Q texture as the GPU samples it (0 to 1).
fn documented_shader(texel: [u8; 4]) -> [f32; 3] {
    let [r, g, b, a] = texel.map(|v| f32::from(v) / 255.0);
    let scale = b * (255.0 / 8.0) + 1.0;
    let co = (r - 128.0 / 255.0) / scale;
    let cg = (g - 128.0 / 255.0) / scale;
    [a + co - cg, a + cg, a - co - cg]
}

/// Largest gap, over the frames of a 64 x 48 HAP Q clip, between the
/// documented shader and ffmpeg's pixels; and the scales the clip stores
/// (the blue channel of its texels).
fn shader_gap(clip: &str, reference: &str) -> (f32, BTreeSet<u8>) {
    let expected = read_data(reference);
    let frames = all_frames(clip);
    let picture = expected.len() / frames.len();
    let mut scales = BTreeSet::new();
    let mut worst = 0.0f32;
    for (frame, wanted) in frames.iter().zip(expected.chunks_exact(picture)) {
        let (blocks, _) = frame.textures()[0].data().as_chunks::<16>();
        for (n, block) in blocks.iter().enumerate() {
            let mut tile = [0u8; 64];
            bcdec_rs::bc3(block, &mut tile, 16);
            for (i, texel) in tile.as_chunks::<4>().0.iter().enumerate() {
                scales.insert(texel[2]);
                let (x, y) = (n % 16 * 4 + i % 4, n / 16 * 4 + i / 4);
                let at = (y * 64 + x) * 4;
                for (got, want) in documented_shader(*texel).iter().zip(&wanted[at..at + 3]) {
                    let gap = (got.clamp(0.0, 1.0) * 255.0 - f32::from(*want)).abs();
                    worst = worst.max(gap);
                }
            }
        }
    }
    eprintln!("{clip}: stored scales {scales:?}, largest gap {worst}");
    (worst, scales)
}

#[test]
fn the_documented_shader_gives_the_colours_ffmpeg_gives() {
    let (worst, scales) = shader_gap("hap-q.mov", "hap-q.rgba");
    assert_eq!(
        scales,
        BTreeSet::from([0]),
        "ffmpeg's encoder writes scale 1"
    );
    assert!(worst <= f32::from(MAX_CHANNEL_GAP), "{worst}");
    let (worst, scales) = shader_gap("hap-q-scaled.mov", "hap-q-scaled.rgba");
    assert_eq!(scales.len(), 3, "scales 1, 2 and 4: {scales:?}");
    assert!(worst <= f32::from(MAX_CHANNEL_GAP), "{worst}");
}

#[test]
fn scaled_hap_q_chroma_matches_ffmpeg() {
    check_against_ffmpeg("hap-q-scaled.mov", "hap-q-scaled.rgba");
}
#[test]
fn the_second_stage_compressor_does_not_change_the_texture() {
    let families = [
        &[
            "hap-none.mov",
            "hap-snappy.mov",
            "hap-chunks.mov",
            "hap-faststart.mov",
            "hap-isom.mp4",
        ][..],
        &[
            "hap-alpha.mov",
            "hap-alpha-none.mov",
            "hap-alpha-chunks.mov",
        ],
        &["hap-q-128x96.mov", "hap-q-chunks-128x96.mov"],
    ];
    for family in families {
        let first = all_frames(family[0]);
        for other in &family[1..] {
            assert_eq!(all_frames(other), first, "{other} and {}", family[0]);
        }
    }
}

#[test]
fn each_clip_uses_the_compressor_it_was_written_with() {
    // High half of the first section's type: A none, B Snappy, C chunks;
    // low half: B for BC1, E for BC3, F for BC3 holding YCoCg.
    let clips = [
        ("hap-none.mov", 0xAB),
        ("hap-snappy.mov", 0xBB),
        ("hap-chunks.mov", 0xCB),
        ("hap-alpha-none.mov", 0xAE),
        ("hap-alpha-chunks.mov", 0xCE),
        ("hap-q-128x96.mov", 0xBF),
        ("hap-q-chunks-128x96.mov", 0xCF),
    ];
    for (name, kind) in clips {
        let mut video = open(name);
        assert_eq!(video.read_packet(0).unwrap()[3], kind, "{name}");
    }
}

#[test]
fn textures_are_ready_for_the_gpu() {
    let frame = open("hap-q-chunks-128x96.mov").read_frame(5).unwrap();
    let [texture] = frame.textures() else {
        panic!("one texture")
    };
    assert_eq!(texture.format(), TextureFormat::Bc3YCoCg);
    assert_eq!(
        (texture.bytes_per_row(), texture.block_rows()),
        (32 * 16, 24)
    );
    assert_eq!(texture.data().len(), 32 * 16 * 24);
    assert_eq!((frame.padded_width(), frame.padded_height()), (128, 96));
}

#[test]
fn frame_times_follow_the_file() {
    let video = open("hap-uneven.mov");
    let index = video.index();
    assert_eq!(index.timescale(), 600);
    let starts: Vec<Duration> = (0..4).map(|i| index.frame_start(i).unwrap()).collect();
    let ms = Duration::from_millis;
    assert_eq!(starts, vec![ms(0), ms(100), ms(200), ms(400)]);
    assert_eq!(index.frame_duration(2), Some(ms(200)));
    assert_eq!(video.info().duration, ms(500));
    let found: Vec<usize> = [0, 150, 250, 399, 400, 499, 5000]
        .into_iter()
        .map(|t| index.frame_at(ms(t)))
        .collect();
    assert_eq!(found, vec![0, 1, 2, 2, 3, 3, 3]);

    let video = open("hap-q-chunks-128x96.mov");
    assert_eq!(video.index().timescale(), 10_240);
    assert_eq!(video.info().duration, ms(600));
    assert!((video.info().frame_rate() - 10.0).abs() < 1e-9);
    assert_eq!(video.index().frame_at(ms(350)), 3);
}

#[test]
fn a_clip_cut_in_its_data_plays_up_to_the_cut() {
    let whole = read_data("hap-faststart.mov");
    let expected = all_frames("hap-faststart.mov");
    let bytes_of = |frame: usize| {
        let bytes = open("hap-faststart.mov").index().frame_bytes(frame);
        usize::try_from(bytes.unwrap()).unwrap()
    };
    // The frames end the file: where the second one ends.
    let second_end = whole.len() - bytes_of(2) - bytes_of(3);
    for (len, readable) in [(second_end, 2), (second_end - 1, 1)] {
        let mut video = HapReader::new(std::io::Cursor::new(&whole[..len])).unwrap();
        let info = video.info().clone();
        assert_eq!(
            (info.frame_count, info.missing_frames),
            (readable, 4 - readable)
        );
        let shown = Duration::from_millis(100 * u64::try_from(readable).unwrap());
        assert_eq!(info.duration, shown);
        assert_eq!(video.index().frame_at(Duration::from_secs(9)), readable - 1);
        for (i, wanted) in expected.iter().take(readable).enumerate() {
            assert_eq!(video.read_frame(i).as_ref(), Ok(wanted));
        }
        assert!(video.read_frame(readable).is_err());
    }
    let first_end = second_end - bytes_of(1);
    let none_left = HapReader::new(std::io::Cursor::new(&whole[..first_end - 1]));
    assert_eq!(none_left.unwrap_err(), sl_hap::HapError::Truncated);
}

#[test]
fn a_fragmented_clip_is_left_to_ffmpeg() {
    let error = HapReader::open(data("hap-fragmented.mov")).unwrap_err();
    assert!(error.wants_ffmpeg());
    assert_eq!(
        error.to_string(),
        "une vidéo enregistrée en fragments (MP4 fragmenté) : pas pris en charge"
    );
}

#[test]
fn an_edit_list_is_noticed_and_the_whole_clip_plays() {
    assert!(open("hap-delayed.mov").info().edit_list_ignored);
    assert_eq!(all_frames("hap-delayed.mov"), all_frames("hap-snappy.mov"));
    // ffmpeg writes a list that changes nothing in its other clips.
    for name in ["hap-snappy.mov", "hap-uneven.mov", "hap-isom.mp4"] {
        let info = open(name).info().clone();
        assert!(!info.edit_list_ignored, "{name}");
        assert_eq!(info.missing_frames, 0, "{name}");
    }
}

#[test]
fn frames_are_read_in_any_order() {
    let in_order = all_frames("hap-q-chunks-128x96.mov");
    let mut video = open("hap-q-chunks-128x96.mov");
    let mut frame = Frame::default();
    for i in [5, 0, 3, 3, 1, 4, 2] {
        video.read_frame_into(i, &mut frame).unwrap();
        assert_eq!(frame, in_order[i], "frame {i}");
    }
    // The test pattern moves: frames differ.
    assert_ne!(in_order[0], in_order[1]);
}

#[test]
fn a_frame_past_the_end_is_refused_and_empties_the_reused_frame() {
    let mut video = open("hap-snappy.mov");
    let mut frame = video.read_frame(0).unwrap();
    let error = video.read_frame_into(4, &mut frame).unwrap_err();
    assert_eq!(error, sl_hap::HapError::NoSuchFrame { index: 4, count: 4 });
    assert_eq!(
        error.to_string(),
        "image n° 4 demandée, mais la vidéo n'a que 4 image(s)"
    );
    assert!(frame.to_rgba().is_empty());
}

#[test]
fn buffers_reused_from_another_video_leave_nothing_behind() {
    let mut frame = Frame::default();
    let mut pixels = vec![0xEE; 1_000_000];
    // Bigger, smaller, with and without alpha: each must come out as it
    // would from new buffers.
    for name in [
        "hap-q-128x96.mov",
        "hap-alpha.mov",
        "hap-none.mov",
        "hap-q.mov",
        "hap-q-128x96.mov",
    ] {
        let mut video = open(name);
        video.read_frame_into(1, &mut frame).unwrap();
        frame.to_rgba_into(&mut pixels);
        let fresh = video.read_frame(1).unwrap();
        assert_eq!(frame, fresh, "{name}");
        assert_eq!(pixels, fresh.to_rgba(), "{name}");
    }
}

#[test]
fn a_reader_can_move_to_the_decoding_thread() {
    fn movable<T: Send + 'static>(value: T) -> T {
        value
    }
    let mut video = movable(open("hap-snappy.mov"));
    let first = std::thread::spawn(move || video.read_frame(0))
        .join()
        .unwrap();
    assert!(first.is_ok());
}

#[test]
fn a_packet_decodes_the_same_on_another_thread() {
    let mut video = open("hap-alpha.mov");
    let info = video.info().clone();
    let packet = video.read_packet(2).unwrap().to_vec();
    let decoded = std::thread::spawn(move || {
        sl_hap::decode_frame(&packet, info.codec, info.width, info.height)
    })
    .join()
    .unwrap()
    .unwrap();
    assert_eq!(decoded, video.read_frame(2).unwrap());
}
