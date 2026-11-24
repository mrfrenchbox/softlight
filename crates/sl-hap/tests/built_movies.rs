//! sl-hap on movies built in memory: the HAP flavours ffmpeg cannot
//! encode (HAP Q Alpha, HAP Alpha seule, HAP R), container layouts it
//! does not write (ISO brand, 64-bit offsets, several frames per chunk),
//! pictures not made of whole blocks, and files that are not HAP.

#![cfg(test)]

mod common;

use std::io::Cursor;

use common::{Layout, movie, section};
use sl_hap::{Codec, HapError, HapReader, TextureFormat};

/// A BC4 block whose 16 pixels take `a0` (index 0) or `a1` (index 1).
fn bc4_block(a0: u8, a1: u8, ones: &[usize]) -> [u8; 8] {
    let mut bits = 0u64;
    for pixel in ones {
        bits |= 1 << (3 * pixel);
    }
    let packed = bits.to_le_bytes();
    [
        a0, a1, packed[0], packed[1], packed[2], packed[3], packed[4], packed[5],
    ]
}

fn reader(bytes: Vec<u8>) -> HapReader<Cursor<Vec<u8>>> {
    HapReader::new(Cursor::new(bytes)).unwrap()
}

/// The HAP bytes of every frame of a committed clip.
fn packets(name: &str) -> Vec<Vec<u8>> {
    let mut video = HapReader::open(common::data(name)).unwrap();
    (0..video.info().frame_count)
        .map(|i| video.read_packet(i).unwrap().to_vec())
        .collect()
}

#[test]
fn hap_q_alpha_shows_hap_q_colours_with_their_own_alpha() {
    // Colour: the frames of the HAP Q clip. Alpha: a BC4 texture of
    // 16 x 12 blocks, transparent at the top-left pixel of each block.
    let alpha: Vec<u8> = (0..16 * 12).flat_map(|_| bc4_block(255, 0, &[0])).collect();
    let frames: Vec<Vec<u8>> = packets("hap-q.mov")
        .into_iter()
        .map(|colour| section(0x0D, &[colour, section(0xA1, &alpha)].concat()))
        .collect();
    let mut video = reader(movie(b"HapM", 64, 48, &frames, Layout::default()));
    assert_eq!(video.info().codec, Codec::HapQAlpha);
    let mut hap_q = HapReader::open(common::data("hap-q.mov")).unwrap();
    for i in 0..4 {
        let frame = video.read_frame(i).unwrap();
        let formats: Vec<TextureFormat> = frame.textures().iter().map(|t| t.format()).collect();
        assert_eq!(formats, vec![TextureFormat::Bc3YCoCg, TextureFormat::Bc4]);
        let rgba = frame.to_rgba();
        let colour_only = hap_q.read_frame(i).unwrap().to_rgba();
        let pairs = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(colour_only.as_chunks::<4>().0);
        for (n, (with_alpha, opaque)) in pairs.enumerate() {
            let (x, y) = (n % 64, n / 64);
            assert_eq!(with_alpha[..3], opaque[..3]);
            let corner = x % 4 == 0 && y % 4 == 0;
            assert_eq!(
                with_alpha[3],
                if corner { 0 } else { 255 },
                "pixel {x}, {y}"
            );
        }
    }
}

#[test]
fn alpha_only_is_a_white_matte() {
    let blocks: Vec<u8> = (0..4).flat_map(|b| bc4_block(60 * b, 0, &[])).collect();
    let frame = section(
        0xB1,
        &snap::raw::Encoder::new().compress_vec(&blocks).unwrap(),
    );
    let mut video = reader(movie(b"HapA", 8, 8, &[frame], Layout::default()));
    assert_eq!(video.info().codec, Codec::HapAlphaOnly);
    let rgba = video.read_frame(0).unwrap().to_rgba();
    let at = |x: usize, y: usize| rgba[(y * 8 + x) * 4..][..4].to_vec();
    assert_eq!(at(0, 0), vec![255, 255, 255, 0]);
    assert_eq!(at(7, 0), vec![255, 255, 255, 60]);
    assert_eq!(at(0, 7), vec![255, 255, 255, 120]);
    assert_eq!(at(7, 7), vec![255, 255, 255, 180]);
}

#[test]
fn hap_r_is_read_as_bc7() {
    // BC7 mode 6 block: every endpoint 7 bits at 127 and both p-bits set:
    // opaque white.
    let mut bits = 1u128 << 6;
    for k in 0..8 {
        bits |= 127u128 << (7 + 7 * k);
    }
    bits |= 0b11 << 63;
    let frame = section(0xAC, &bits.to_le_bytes());
    let mut video = reader(movie(b"Hap7", 3, 2, &[frame], Layout::default()));
    let decoded = video.read_frame(0).unwrap();
    assert_eq!(decoded.textures()[0].format(), TextureFormat::Bc7);
    assert_eq!((decoded.padded_width(), decoded.padded_height()), (4, 4));
    let rgba = decoded.to_rgba();
    assert_eq!(rgba, vec![255; 3 * 2 * 4]);
}

#[test]
fn iso_layout_with_64_bit_offsets_and_shared_chunks_reads_the_same_frames() {
    let frames = packets("hap-chunks.mov");
    let layout = Layout {
        brand: *b"isom",
        long_offsets: true,
        per_chunk: 3,
        timescale: 1000,
        frame_ticks: 40,
    };
    let mut built = reader(movie(b"Hap1", 64, 48, &frames, layout));
    let mut original = HapReader::open(common::data("hap-chunks.mov")).unwrap();
    for i in [3, 0, 2, 1] {
        assert_eq!(
            built.read_frame(i).unwrap(),
            original.read_frame(i).unwrap(),
            "frame {i}"
        );
    }
    assert_eq!(built.info().duration, std::time::Duration::from_millis(160));
    assert_eq!(
        built.index().frame_at(std::time::Duration::from_millis(85)),
        2
    );
}

#[test]
fn a_movie_in_another_format_goes_to_ffmpeg() {
    let bytes = movie(b"avc1", 64, 48, &[vec![0; 10]], Layout::default());
    let error = HapReader::new(Cursor::new(bytes)).unwrap_err();
    assert_eq!(
        error,
        HapError::NotHap {
            codec: Some("avc1".to_owned())
        }
    );
    assert!(error.wants_ffmpeg());
    assert_eq!(
        error.to_string(),
        "cette vidéo n'est pas en HAP (format « avc1 »)"
    );
}

#[test]
fn hap_hdr_is_refused_with_its_name() {
    let bytes = movie(b"HapH", 64, 48, &[vec![0; 10]], Layout::default());
    let error = HapReader::new(Cursor::new(bytes)).unwrap_err();
    assert!(!error.wants_ffmpeg());
    assert_eq!(error.to_string(), "le HAP HDR : pas pris en charge");
}

#[test]
fn pictures_beyond_8k_are_refused_at_opening() {
    let bytes = movie(b"Hap1", 8200, 100, &[vec![0; 10]], Layout::default());
    let error = HapReader::new(Cursor::new(bytes)).unwrap_err();
    assert_eq!(
        error,
        HapError::BadSize {
            width: 8200,
            height: 100
        }
    );
}

#[test]
fn a_damaged_frame_is_an_error_for_that_frame_only() {
    let mut frames = packets("hap-snappy.mov");
    let half = frames[1].len() / 2;
    frames[1].truncate(half);
    let mut video = reader(movie(b"Hap1", 64, 48, &frames, Layout::default()));
    let error = video.read_frame(1).unwrap_err();
    assert!(matches!(error, HapError::BadFrame(_)), "{error}");
    assert!(
        error.to_string().starts_with("image HAP illisible"),
        "{error}"
    );
    assert!(video.read_frame(2).is_ok());
}

#[test]
fn a_dropped_frame_of_size_0_fails_alone_and_leaves_nothing_to_upload() {
    let mut frames = packets("hap-snappy.mov");
    frames[1].clear();
    let mut video = reader(movie(b"Hap1", 64, 48, &frames, Layout::default()));
    assert_eq!(video.info().frame_count, 4);
    let mut shown = video.read_frame(0).unwrap();
    let error = video.read_frame_into(1, &mut shown).unwrap_err();
    assert!(matches!(error, HapError::BadFrame(_)), "{error}");
    assert!(shown.is_empty() && shown.textures().is_empty());
    video.read_frame_into(2, &mut shown).unwrap();
    assert!(!shown.is_empty());
}

#[test]
fn a_movie_whose_frames_have_no_duration_shows_each_in_its_turn() {
    let frames = packets("hap-snappy.mov");
    let layout = Layout {
        frame_ticks: 0,
        ..Layout::default()
    };
    let video = reader(movie(b"Hap1", 64, 48, &frames, layout));
    for i in 0..4 {
        let start = video.index().frame_start(i).unwrap();
        assert_eq!(video.index().frame_at(start), i);
    }
    assert!(!video.info().duration.is_zero());
}
