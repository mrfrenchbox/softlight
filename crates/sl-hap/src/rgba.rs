//! The CPU fallback: a decoded frame's compressed textures turned into
//! plain RGBA pixels (8 bits per channel, straight alpha, top row first),
//! for a GPU without block-compressed textures or for a still picture.
//! Blocks are decoded by the `bcdec_rs` crate; HAP Q's YCoCg is converted
//! to RGB here, with the same integer formula as ffmpeg.
//!
//! Called by the player only when the GPU path is not available, on its
//! decoding thread, once per frame shown. Costs a few milliseconds for a
//! 1080p frame in a release build (see `tests/bench.rs`).

use crate::codec::{BLOCK_SIDE, TextureFormat};
use crate::frame::{Frame, Texture};

/// Bytes of one RGBA pixel.
const PIXEL: usize = 4;
/// Pixels on one side of a block, as an index.
const SIDE: usize = BLOCK_SIDE as usize;
/// Bytes of one decoded 4 × 4 RGBA block.
const TILE: usize = SIDE * SIDE * PIXEL;
/// Middle of a Co or Cg channel: the value for no chroma.
const CHROMA_ZERO: i16 = 128;
/// Values of an 8-bit channel, and scales its 5 high bits can hold.
const CHANNEL_VALUES: usize = 256;
const SCALES: usize = 32;
/// Opaque alpha.
const OPAQUE: u8 = u8::MAX;

impl Frame {
    /// The picture as RGBA pixels: `width × height × 4` bytes, top row
    /// first. Alpha is opaque for HAP and HAP Q; HAP Alpha seule gives
    /// white pixels carrying the alpha.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut pixels = Vec::new();
        self.to_rgba_into(&mut pixels);
        pixels
    }

    /// As [`Frame::to_rgba`], into `pixels`, whose buffer is reused.
    pub fn to_rgba_into(&self, pixels: &mut Vec<u8>) {
        let picture = Picture::of(self);
        pixels.resize(picture.width * picture.height * PIXEL, 0);
        let mut textures = self.textures().iter();
        if let Some(colour) = textures.next() {
            picture.paint(colour, pixels, PaintTile::Rgba);
        }
        if let Some(alpha) = textures.next() {
            picture.paint(alpha, pixels, PaintTile::AlphaOnly);
        }
    }
}

/// Size of the picture being painted, in pixels.
#[derive(Debug, Clone, Copy)]
struct Picture {
    width: usize,
    height: usize,
}

/// How a block's decoded tile goes into the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PaintTile {
    /// Every channel of the tile.
    Rgba,
    /// Only the alpha channel; colour untouched (HAP Q Alpha's alpha).
    AlphaOnly,
}

/// Decodes one block into an RGBA tile.
fn decode_block(format: TextureFormat, block: &[u8], tile: &mut [u8; TILE]) {
    let pitch = SIDE * PIXEL;
    match format {
        TextureFormat::Bc1 => {
            bcdec_rs::bc1(block, tile, pitch);
            // HAP's BC1 is colour only: the transparent black of 3-colour
            // blocks is black.
            pixels_of(tile).for_each(|p| p[3] = OPAQUE);
        }
        TextureFormat::Bc3 => bcdec_rs::bc3(block, tile, pitch),
        TextureFormat::Bc3YCoCg => {
            bcdec_rs::bc3(block, tile, pitch);
            pixels_of(tile).for_each(ycocg_to_rgb);
        }
        TextureFormat::Bc4 => {
            let mut alpha = [0u8; SIDE * SIDE];
            bcdec_rs::bc4(block, &mut alpha, SIDE, false);
            for (pixel, a) in pixels_of(tile).zip(alpha) {
                *pixel = [OPAQUE, OPAQUE, OPAQUE, a];
            }
        }
        TextureFormat::Bc7 => bcdec_rs::bc7(block, tile, pitch),
    }
}

/// The pixels of RGBA bytes, four bytes each.
fn pixels_of(bytes: &mut [u8]) -> std::slice::IterMut<'_, [u8; PIXEL]> {
    bytes.as_chunks_mut::<PIXEL>().0.iter_mut()
}

impl Picture {
    fn of(frame: &Frame) -> Self {
        let side = |v: u32| usize::try_from(v).unwrap_or(0);
        Self {
            width: side(frame.width()),
            height: side(frame.height()),
        }
    }

    /// Decodes every block of `texture` and puts the part of each that
    /// lies inside the picture into `pixels`.
    fn paint(self, texture: &Texture, pixels: &mut [u8], how: PaintTile) {
        let block_bytes = texture.format().block_bytes();
        let row_bytes = texture.bytes_per_row();
        if row_bytes == 0 {
            return;
        }
        let mut tile = [0u8; TILE];
        for (by, row) in texture.data().chunks_exact(row_bytes).enumerate() {
            for (bx, block) in row.chunks_exact(block_bytes).enumerate() {
                decode_block(texture.format(), block, &mut tile);
                self.put_tile(&tile, bx * SIDE, by * SIDE, pixels, how);
            }
        }
    }

    /// Copies the visible part of a tile whose top-left pixel is (x, y).
    fn put_tile(self, tile: &[u8; TILE], x: usize, y: usize, pixels: &mut [u8], how: PaintTile) {
        let columns = SIDE.min(self.width.saturating_sub(x));
        let rows = SIDE.min(self.height.saturating_sub(y));
        for row in 0..rows {
            let start = ((y + row) * self.width + x) * PIXEL;
            let Some(target) = pixels.get_mut(start..start + columns * PIXEL) else {
                return;
            };
            let source = &tile[row * SIDE * PIXEL..][..columns * PIXEL];
            match how {
                PaintTile::Rgba => target.copy_from_slice(source),
                PaintTile::AlphaOnly => {
                    for (to, from) in pixels_of(target).zip(source.as_chunks::<PIXEL>().0) {
                        to[3] = from[3];
                    }
                }
            }
        }
    }
}

/// Scaled YCoCg (red = Co, green = Cg, blue = scale, alpha = Y) to opaque
/// RGB, in place. Same integer formula as ffmpeg's HAP decoder. The GPU
/// formula in the crate documentation stays within two steps of it
/// (checked by `tests/real_files.rs`): it does not round the chroma, nor
/// the scale, which a 5-6-5 colour cannot always hold exactly (Vidvox's
/// encoder stores 1, 2 and 4, read back as blue 0, 8 and 25; ffmpeg's
/// encoder only 1).
fn ycocg_to_rgb(pixel: &mut [u8; PIXEL]) {
    let chroma = &CHROMA[usize::from(pixel[2] >> 3)];
    let co = chroma[usize::from(pixel[0])];
    let cg = chroma[usize::from(pixel[1])];
    let y = i16::from(pixel[3]);
    pixel[0] = clamp_channel(y + co - cg);
    pixel[1] = clamp_channel(y + cg);
    pixel[2] = clamp_channel(y - co - cg);
    pixel[3] = OPAQUE;
}

/// Chroma of a stored Co or Cg value, for each scale (the blue channel
/// divided by 8): `(value - 128) / (scale + 1)`, worked out once at
/// compile time, since a division per channel and pixel is slow.
static CHROMA: [[i16; CHANNEL_VALUES]; SCALES] = chroma_table();

const fn chroma_table() -> [[i16; CHANNEL_VALUES]; SCALES] {
    let mut table = [[0i16; CHANNEL_VALUES]; SCALES];
    let mut scale = 0;
    let mut divisor = 1i16;
    while scale < SCALES {
        let mut value = 0;
        let mut chroma = -CHROMA_ZERO;
        while value < CHANNEL_VALUES {
            table[scale][value] = chroma / divisor;
            chroma += 1;
            value += 1;
        }
        scale += 1;
        divisor += 1;
    }
    table
}

fn clamp_channel(value: i16) -> u8 {
    u8::try_from(value.clamp(0, i16::from(u8::MAX))).unwrap_or(u8::MAX)
}

#[cfg(test)]
#[path = "rgba/tests.rs"]
mod tests;
