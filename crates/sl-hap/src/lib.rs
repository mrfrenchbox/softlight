//! softlight's HAP reader. HAP (Vidvox) is the video codec of live
//! software (MadMapper, Resolume): each frame is a GPU texture in a
//! block-compressed format (BC1, BC3, BC4, BC7), wrapped in a light
//! second-stage compression (Snappy). Reading one is a disk read and a
//! Snappy decompression; the GPU then takes the texture as it is. This
//! crate does that in pure Rust, without ffmpeg.
//!
//! Who calls it: the video player of `apps/softlight` (lot D), on its own
//! decoding thread, once per video opened and once per frame shown. Never
//! under the application's lock: opening and reading wait for the disk.
//!
//! # What it reads
//!
//! QuickTime `.mov` files (and ISO `.mp4` carrying HAP) from any
//! `Read + Seek`. The first track whose sample description is a HAP code
//! is used: `Hap1` (HAP), `Hap5` (HAP Alpha), `HapY` (HAP Q), `HapM`
//! (HAP Q Alpha), `HapA` (HAP Alpha seule), `Hap7` (HAP R). Any other
//! file gives an error whose [`HapError::wants_ffmpeg`] is true: the
//! player hands such files to ffmpeg. So does a HAP file whose layout is
//! not followed here: compressed index (`cmov`), fragmented MP4 (`mvex`),
//! compact size table (`stz2`). HAP HDR (`HapH`) is refused by its name;
//! ffmpeg 9 does not read it, nor HAP R.
//!
//! What a file may do besides, and what comes of it:
//!
//! - **Cut short** (interrupted copy or recording, index at the start):
//!   the frames before the cut play, [`VideoInfo::missing_frames`] counts
//!   the others. Refused when not one whole frame is left.
//! - **Edit list** (`elst`) that moves the start, delays it, changes the
//!   speed or cuts the video in parts: not applied, the whole track plays
//!   from its first frame; [`VideoInfo::edit_list_ignored`] says so. A
//!   list that only shortens the end is neither applied nor noticed.
//! - **Frames without a duration**: given the average of the others (1
//!   tick when none has one), so every frame is shown in its turn.
//! - **A frame that cannot be decoded**, or of size 0 (dropped by the
//!   recorder): an error for that frame only; the player holds the
//!   previous picture.
//! - Track rotation, pixel aspect and data kept in another file are
//!   ignored; sound is not read.
//!
//! # Use
//!
//! ```
//! use std::time::Duration;
//! use sl_hap::{HapReader, TextureFormat};
//!
//! let mut video = HapReader::open("tests/data/hap-q.mov")?;
//! let info = video.info().clone();
//! assert_eq!((info.codec.name(), info.width, info.height), ("HAP Q", 64, 48));
//!
//! // The frame on screen 0.25 s in (looping is the player's business).
//! let number = video.index().frame_at(Duration::from_millis(250));
//! let frame = video.read_frame(number)?;
//!
//! // GPU path: one upload per texture.
//! for texture in frame.textures() {
//!     assert_eq!(texture.format(), TextureFormat::Bc3YCoCg);
//!     let _rows = (texture.bytes_per_row(), texture.block_rows(), texture.data());
//! }
//! // CPU fallback: plain RGBA pixels.
//! let rgba = frame.to_rgba();
//! assert_eq!(rgba.len(), 64 * 48 * 4);
//! # Ok::<(), sl_hap::HapError>(())
//! ```
//!
//! To read frame after frame without allocating, keep one [`Frame`] and
//! use [`HapReader::read_frame_into`] (and [`Frame::to_rgba_into`]). To
//! read on one thread and decode on another, use
//! [`HapReader::read_packet`] and [`decode_frame`]. The [`FrameIndex`]
//! (frame times) can be cloned and kept elsewhere.
//!
//! # GPU path (wgpu)
//!
//! Needs `wgpu::Features::TEXTURE_COMPRESSION_BC`. Create each texture at
//! [`Frame::padded_width`] × [`Frame::padded_height`] (multiples of 4) and
//! upload [`Texture::data`] with `Queue::write_texture`, `bytes_per_row`
//! = [`Texture::bytes_per_row`], `rows_per_image` =
//! [`Texture::block_rows`]. Sample with the coordinates scaled by
//! `width / padded_width` and `height / padded_height` to leave out the
//! padding. Always use the **Unorm** formats, never the sRGB ones: the
//! values must reach the shader untouched.
//!
//! | [`TextureFormat`] | wgpu format | In the shader |
//! |---|---|---|
//! | `Bc1` (HAP) | `Bc1RgbaUnorm` | `vec4(c.rgb, 1.0)`: HAP's BC1 is colour only |
//! | `Bc3` (HAP Alpha) | `Bc3RgbaUnorm` | as it is, straight alpha |
//! | `Bc3YCoCg` (HAP Q) | `Bc3RgbaUnorm` | YCoCg to RGB, below |
//! | `Bc4` (HAP Q Alpha's 2nd texture, HAP Alpha seule) | `Bc4RUnorm` | alpha in `.r` |
//! | `Bc7` (HAP R) | `Bc7RgbaUnorm` | as it is |
//!
//! HAP Q stores scaled YCoCg: red = Co, green = Cg, blue = scale,
//! alpha = Y. In WGSL:
//!
//! ```text
//! let c = textureSample(colour, picture_sampler, uv);
//! let scale = c.b * (255.0 / 8.0) + 1.0;
//! let co = (c.r - 128.0 / 255.0) / scale;
//! let cg = (c.g - 128.0 / 255.0) / scale;
//! let y = c.a;
//! let rgb = vec3(y + co - cg, y + cg, y - co - cg);
//! // HAP Q: alpha 1.0. HAP Q Alpha: textureSample(alpha, picture_sampler, uv).r
//! ```
//!
//! HAP Alpha seule is a matte: the CPU fallback gives white pixels
//! carrying the alpha; on the GPU, `vec4(1.0, 1.0, 1.0, a.r)` does the
//! same.
//!
//! # CPU fallback
//!
//! [`Frame::to_rgba`] decodes the blocks (crate `bcdec_rs`) to RGBA 8
//! bits, straight alpha, top row first, cropped to the picture size, with
//! HAP Q's YCoCg converted (ffmpeg's integer formula; the shader above
//! stays within two steps of 255 of it). Its cost is measured by
//! `tests/bench.rs` (`cargo test --release -p sl-hap --test bench --
//! --ignored --nocapture`).
//!
//! # Limits
//!
//! Every size and count read from a file is checked before use: the
//! constants below bound what a file can make this crate allocate or
//! loop over. Bad input gives a [`HapError`], never a panic.

mod atoms;
mod codec;
mod container;
mod edit_list;
mod error;
mod frame;
mod index;
mod reader;
mod rgba;
mod second_stage;
mod section;

pub use codec::{BLOCK_SIDE, Codec, TextureFormat};
pub use error::HapError;
pub use frame::{Frame, Texture, decode_frame, decode_frame_into};
pub use index::FrameIndex;
pub use reader::{HapReader, VideoInfo};

/// Largest picture width or height read (8K).
pub const MAX_DIMENSION: u32 = 8192;
/// Most frames in one video: 4 h 51 at 60 frames per second (a HAP file
/// of that length would be terabytes).
pub const MAX_FRAMES: usize = 1 << 20;
/// Largest frame in the file: an 8192 × 8192 HAP Q Alpha frame stored
/// without Snappy is 96 MB.
pub const MAX_FRAME_BYTES: u32 = 128 << 20;
/// Largest movie index (`moov`) read into memory; a one-hour 60 frames
/// per second video needs about 3 MB.
pub const MAX_INDEX_BYTES: u64 = 64 << 20;
/// Most atoms looked at in a movie index (real files have a few hundred).
pub const MAX_ATOMS: usize = 100_000;
/// Most chunks in one HAP texture (encoders use one per core, ffmpeg 64
/// at most).
pub const MAX_CHUNKS: usize = 4096;

/// A picture size this crate reads: each side from 1 to
/// [`MAX_DIMENSION`].
pub(crate) fn check_size(width: u32, height: u32) -> Result<(), HapError> {
    let fits = |side: u32| (1..=MAX_DIMENSION).contains(&side);
    if fits(width) && fits(height) {
        Ok(())
    } else {
        Err(HapError::BadSize { width, height })
    }
}
