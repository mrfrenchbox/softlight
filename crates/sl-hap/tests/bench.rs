//! What one HAP frame costs on this computer, for whoever plans the
//! player: the second stage (Snappy to GPU textures, the GPU path's whole
//! CPU cost besides the upload) and the CPU fallback (textures to RGBA
//! pixels). Ignored by default; meaningful in a release build only:
//!
//! `cargo test --release -p sl-hap --test bench -- --ignored --nocapture`

#![cfg(test)]

mod common;

use std::time::{Duration, Instant};

use common::section;
use sl_hap::{Codec, Frame, TextureFormat, decode_frame_into};

/// Measures of each cost; the middle one is kept.
const ROUNDS: usize = 15;

/// Texture bytes about as compressible as filmed or rendered content:
/// half of the blocks repeat the block before them.
fn texture(format: TextureFormat, width: u32, height: u32) -> Vec<u8> {
    let block = format.block_bytes();
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut bytes = Vec::with_capacity(format.texture_bytes(width, height));
    while bytes.len() < format.texture_bytes(width, height) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        if state & 1 == 0 && bytes.len() >= block {
            bytes.extend_from_within(bytes.len() - block..);
        } else {
            let mixed = state.wrapping_mul(0x2545_F491_4F6C_DD1D).to_le_bytes();
            bytes.extend(mixed.iter().chain(state.to_le_bytes().iter()).take(block));
        }
    }
    bytes
}

fn middle(mut measures: Vec<Duration>) -> Duration {
    measures.sort();
    measures[measures.len() / 2]
}

fn measure(mut work: impl FnMut()) -> Duration {
    middle(
        (0..ROUNDS)
            .map(|_| {
                let start = Instant::now();
                work();
                start.elapsed()
            })
            .collect(),
    )
}

#[test]
#[ignore = "a measure, not a check: run it in release with --ignored --nocapture"]
fn cost_of_one_frame() {
    let flavours = [
        (Codec::Hap, TextureFormat::Bc1, 0xBB),
        (Codec::HapAlpha, TextureFormat::Bc3, 0xBE),
        (Codec::HapQ, TextureFormat::Bc3YCoCg, 0xBF),
    ];
    for (width, height) in [(1920, 1080), (3840, 2160)] {
        for (codec, format, kind) in flavours {
            let raw = texture(format, width, height);
            let packet = section(kind, &snap::raw::Encoder::new().compress_vec(&raw).unwrap());
            let mut frame = Frame::default();
            let textures =
                measure(|| decode_frame_into(&packet, codec, width, height, &mut frame).unwrap());
            let mut pixels = Vec::new();
            let rgba = measure(|| frame.to_rgba_into(&mut pixels));
            eprintln!(
                "{:>9} {width} x {height}: {:>6.1} MB in the file, {:>6.1} MB texture; textures {:>5.1} ms, RGBA on the CPU {:>6.1} ms",
                codec.name(),
                packet.len() as f64 / 1e6,
                raw.len() as f64 / 1e6,
                textures.as_secs_f64() * 1e3,
                rgba.as_secs_f64() * 1e3,
            );
        }
    }
}
