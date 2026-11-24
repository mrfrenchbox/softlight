//! Tests of `rgba.rs` on blocks built by hand, whose pixels are known.

use super::*;
use crate::codec::Codec;
use crate::frame::decode_frame;

/// A stored texture section (no second-stage compression).
fn stored(kind_low: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = u32::try_from(body.len()).unwrap().to_le_bytes()[..3].to_vec();
    bytes.push(0xA0 | kind_low);
    bytes.extend_from_slice(body);
    bytes
}

/// A BC1 block of one colour (RGB565), 4-colour mode, every index 0.
fn bc1_solid(rgb565: u16) -> [u8; 8] {
    let [lo, hi] = rgb565.to_le_bytes();
    [lo, hi, 0, 0, 0, 0, 0, 0]
}

/// A BC4 (or BC3 alpha) block: both ends, then the 16 three-bit indices.
fn bc4_block(a0: u8, a1: u8, indices: [u8; 16]) -> [u8; 8] {
    let mut bits = 0u64;
    for (i, index) in indices.iter().enumerate() {
        bits |= u64::from(*index) << (3 * i);
    }
    let packed = bits.to_le_bytes();
    [
        a0, a1, packed[0], packed[1], packed[2], packed[3], packed[4], packed[5],
    ]
}

fn every_pixel_is(rgba: &[u8], wanted: [u8; 4]) -> bool {
    rgba.as_chunks::<4>().0.iter().all(|p| *p == wanted)
}

fn pixel(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    let at = (y * width + x) * 4;
    rgba[at..at + 4].try_into().unwrap()
}

#[test]
fn a_bc1_block_gives_its_colour() {
    let packet = stored(0x0B, &bc1_solid(0xF800));
    let rgba = decode_frame(&packet, Codec::Hap, 4, 4).unwrap().to_rgba();
    assert_eq!(rgba.len(), 4 * 4 * 4);
    assert!(every_pixel_is(&rgba, [255, 0, 0, 255]), "{rgba:?}");
}

#[test]
fn the_transparent_black_of_bc1_is_opaque_black_in_hap() {
    // color0 <= color1: 3-colour mode, where index 3 is transparent black.
    let block = [0x00, 0x00, 0x00, 0xF8, 0xFF, 0xFF, 0xFF, 0xFF];
    let rgba = decode_frame(&stored(0x0B, &block), Codec::Hap, 4, 4)
        .unwrap()
        .to_rgba();
    assert!(every_pixel_is(&rgba, [0, 0, 0, 255]), "{rgba:?}");
}

#[test]
fn a_picture_not_made_of_whole_blocks_is_cropped() {
    // 6 x 5 pixels: 2 x 2 blocks, red, green, blue, white.
    let blocks = [
        bc1_solid(0xF800),
        bc1_solid(0x07E0),
        bc1_solid(0x001F),
        bc1_solid(0xFFFF),
    ];
    let rgba = decode_frame(&stored(0x0B, &blocks.concat()), Codec::Hap, 6, 5)
        .unwrap()
        .to_rgba();
    assert_eq!(rgba.len(), 6 * 5 * 4);
    assert_eq!(pixel(&rgba, 6, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(&rgba, 6, 5, 0), [0, 255, 0, 255]);
    assert_eq!(pixel(&rgba, 6, 3, 4), [0, 0, 255, 255]);
    assert_eq!(pixel(&rgba, 6, 5, 4), [255, 255, 255, 255]);
}

#[test]
fn a_bc3_block_keeps_its_alpha() {
    let mut indices = [0u8; 16];
    indices[5] = 1;
    let block = [bc4_block(200, 10, indices), bc1_solid(0x07E0)].concat();
    let rgba = decode_frame(&stored(0x0E, &block), Codec::HapAlpha, 4, 4)
        .unwrap()
        .to_rgba();
    assert_eq!(pixel(&rgba, 4, 0, 0), [0, 255, 0, 200]);
    assert_eq!(pixel(&rgba, 4, 1, 1), [0, 255, 0, 10]);
}

#[test]
fn ycocg_turns_into_rgb_with_the_scale() {
    // R 200, G 100, B 50: Y 112.5, Co 75, Cg -12.5, scale 1.
    let mut p = [203, 116, 0, 112];
    ycocg_to_rgb(&mut p);
    assert_eq!(p, [199, 100, 49, 255]);
    // Co 20 and Cg -10 stored four times larger (blue 24 = scale 4).
    let mut p = [128 + 80, 128 - 40, 24, 100];
    ycocg_to_rgb(&mut p);
    assert_eq!(p, [130, 90, 90, 255]);
    // Grey, and values beyond the range are clamped.
    let mut p = [128, 128, 0, 77];
    ycocg_to_rgb(&mut p);
    assert_eq!(p, [77, 77, 77, 255]);
    let mut p = [255, 0, 0, 250];
    ycocg_to_rgb(&mut p);
    assert_eq!(p, [255, 122, 251, 255]);
}

#[test]
fn hap_q_alpha_takes_colour_from_ycocg_and_alpha_from_the_second_texture() {
    // Colour block: Y from its alpha half (all 90), Co and Cg near zero,
    // scale 1 (blue 0).
    let grey = [bc4_block(90, 90, [0; 16]), bc1_solid(0x8400)].concat();
    let mut indices = [0u8; 16];
    indices[15] = 1;
    let alpha = bc4_block(255, 0, indices);
    let both = [stored(0x0F, &grey), stored(0x01, &alpha)].concat();
    let mut packet = u32::try_from(both.len()).unwrap().to_le_bytes()[..3].to_vec();
    packet.push(0x0D);
    packet.extend(both);
    let rgba = decode_frame(&packet, Codec::HapQAlpha, 4, 4)
        .unwrap()
        .to_rgba();
    let first = pixel(&rgba, 4, 0, 0);
    assert_eq!(first[3], 255);
    assert_eq!(pixel(&rgba, 4, 3, 3)[3], 0);
    // 565 colour 0x8400 is (132, 130, 0): Co 4, Cg 2, scale 1.
    assert_eq!(first[..3], [92, 92, 84]);
}

#[test]
fn alpha_only_gives_white_pixels_carrying_the_alpha() {
    let mut indices = [0u8; 16];
    indices[0] = 1;
    let rgba = decode_frame(
        &stored(0x01, &bc4_block(180, 20, indices)),
        Codec::HapAlphaOnly,
        4,
        4,
    )
    .unwrap()
    .to_rgba();
    assert_eq!(pixel(&rgba, 4, 0, 0), [255, 255, 255, 20]);
    assert_eq!(pixel(&rgba, 4, 1, 0), [255, 255, 255, 180]);
}

/// Writes values into a 128-bit block, least significant bit first.
fn bc7_mode6_solid(r7: u8, g7: u8, b7: u8, a7: u8, p: u8) -> [u8; 16] {
    let mut bits = 0u128;
    let mut at = 0;
    let mut put = |value: u8, width: u32| {
        bits |= u128::from(value) << at;
        at += width;
    };
    put(1 << 6, 7);
    for channel in [r7, g7, b7, a7] {
        put(channel, 7);
        put(channel, 7);
    }
    put(p, 1);
    put(p, 1);
    bits.to_le_bytes()
}

#[test]
fn a_bc7_block_gives_its_colour() {
    let block = bc7_mode6_solid(127, 64, 0, 127, 1);
    let rgba = decode_frame(&stored(0x0C, &block), Codec::HapR, 4, 4)
        .unwrap()
        .to_rgba();
    assert!(every_pixel_is(&rgba, [255, 129, 1, 255]), "{rgba:?}");
}

#[test]
fn an_empty_frame_gives_no_pixels_and_a_buffer_is_reused() {
    assert!(Frame::default().to_rgba().is_empty());
    let frame = decode_frame(&stored(0x0B, &bc1_solid(0xFFFF)), Codec::Hap, 4, 4).unwrap();
    let mut pixels = vec![9; 1000];
    frame.to_rgba_into(&mut pixels);
    assert_eq!(pixels.len(), 64);
    assert!(pixels.iter().all(|v| *v == 255));
}
