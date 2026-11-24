//! One HAP frame: from the bytes stored in the movie to the compressed
//! textures a GPU takes as they are. Finds the section of each texture
//! (HAP Q Alpha has two) and has `second_stage.rs` unpack it.
//!
//! Called by `HapReader::read_frame` (or directly through
//! [`decode_frame`]) on the player's decoding thread, once per frame
//! shown. The texture buffers, megabytes each, are reused from one frame
//! to the next by [`decode_frame_into`]; only small lists are allocated.

use crate::codec::{Codec, TextureFormat, blocks};
use crate::second_stage::unpack;
use crate::section::{self, Section};
use crate::{HapError, check_size};

/// One compressed texture of a frame, ready for a GPU upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    format: TextureFormat,
    columns: usize,
    data: Vec<u8>,
}

impl Texture {
    /// The block-compression format.
    pub fn format(&self) -> TextureFormat {
        self.format
    }

    /// The blocks, row by row from the top of the picture, each row left
    /// to right: what `wgpu::Queue::write_texture` takes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Bytes of one row of blocks (4 rows of pixels).
    pub fn bytes_per_row(&self) -> usize {
        self.columns * self.format.block_bytes()
    }

    /// Rows of blocks.
    pub fn block_rows(&self) -> usize {
        self.data
            .len()
            .checked_div(self.bytes_per_row())
            .unwrap_or(0)
    }
}

/// One decoded frame: its picture size and its textures (one, or two for
/// HAP Q Alpha: colour then alpha). The textures cover the picture
/// rounded up to whole 4 × 4 blocks ([`Frame::padded_width`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    codec: Codec,
    width: u32,
    height: u32,
    textures: Vec<Texture>,
}

impl Default for Frame {
    /// An empty frame (no texture, size 0), to give to
    /// [`decode_frame_into`] and reuse.
    fn default() -> Self {
        Self {
            codec: Codec::Hap,
            width: 0,
            height: 0,
            textures: Vec::new(),
        }
    }
}

impl Frame {
    /// The HAP flavour the frame was decoded as.
    pub fn codec(&self) -> Codec {
        self.codec
    }

    /// Picture width in pixels, as the movie gives it.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Picture height in pixels, as the movie gives it.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Texture width: the picture width rounded up to a multiple of 4.
    pub fn padded_width(&self) -> u32 {
        self.width.next_multiple_of(crate::codec::BLOCK_SIDE)
    }

    /// Texture height: the picture height rounded up to a multiple of 4.
    pub fn padded_height(&self) -> u32 {
        self.height.next_multiple_of(crate::codec::BLOCK_SIDE)
    }

    /// True for a frame that holds no picture: never decoded, or emptied
    /// by an error. Show the previous picture instead.
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// The textures, in the order [`Codec::textures`] lists them. None for
    /// an empty frame: whoever ignores a decoding error uploads nothing.
    pub fn textures(&self) -> &[Texture] {
        if self.is_empty() { &[] } else { &self.textures }
    }

    /// Empties the frame but keeps its buffers for the next frame.
    pub(crate) fn clear(&mut self) {
        self.width = 0;
        self.height = 0;
        for texture in &mut self.textures {
            texture.data.clear();
            texture.columns = 0;
        }
    }
}

/// Decodes one frame's bytes (as stored in the movie) for a picture of
/// `width` × `height` pixels.
pub fn decode_frame(
    packet: &[u8],
    codec: Codec,
    width: u32,
    height: u32,
) -> Result<Frame, HapError> {
    let mut frame = Frame::default();
    decode_frame_into(packet, codec, width, height, &mut frame)?;
    Ok(frame)
}

/// As [`decode_frame`], into `frame`, whose buffers are reused. On error
/// the frame is left empty ([`Frame::is_empty`]).
pub fn decode_frame_into(
    packet: &[u8],
    codec: Codec,
    width: u32,
    height: u32,
    frame: &mut Frame,
) -> Result<(), HapError> {
    let result = fill_frame(packet, codec, width, height, frame);
    if result.is_err() {
        frame.clear();
    }
    result
}

fn fill_frame(
    packet: &[u8],
    codec: Codec,
    width: u32,
    height: u32,
    frame: &mut Frame,
) -> Result<(), HapError> {
    check_size(width, height)?;
    let formats = codec.textures();
    let sections = texture_sections(packet, formats)?;
    frame.textures.truncate(formats.len());
    while frame.textures.len() < formats.len() {
        frame.textures.push(Texture {
            format: TextureFormat::Bc1,
            columns: 0,
            data: Vec::new(),
        });
    }
    for ((section, &format), texture) in sections.iter().zip(formats).zip(&mut frame.textures) {
        texture.format = format;
        texture.columns = blocks(width);
        unpack(
            section,
            format.texture_bytes(width, height),
            &mut texture.data,
        )?;
    }
    frame.codec = codec;
    frame.width = width;
    frame.height = height;
    Ok(())
}

/// The section of each texture, in the order of `formats`.
fn texture_sections<'a>(
    packet: &'a [u8],
    formats: &[TextureFormat],
) -> Result<Vec<Section<'a>>, HapError> {
    let (outer, _) = section::split_section(packet)?;
    let inner = if formats.len() == 1 {
        vec![outer]
    } else if outer.kind & 0x0F == section::MULTIPLE_IMAGES {
        section::sections(outer.body, formats.len())?
    } else {
        return Err(HapError::bad_frame(
            "les textures de couleur et d'alpha manquent",
        ));
    };
    formats
        .iter()
        .map(|format| {
            let mut matching = inner
                .iter()
                .filter(|s| s.kind & 0x0F == format.section_code());
            match (matching.next(), matching.next()) {
                (Some(section), None) => Ok(*section),
                _ => Err(HapError::bad_frame(
                    "format de texture différent de celui de la piste",
                )),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "frame/tests.rs"]
mod tests;
