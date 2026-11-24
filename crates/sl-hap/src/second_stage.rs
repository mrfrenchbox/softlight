//! HAP's second-stage compression: how one texture section holds its
//! texture. Stored as it is, compressed with Snappy, or cut in chunks,
//! each stored or Snappy-compressed, described by "decode instructions".
//!
//! Called by `frame.rs` for each texture of each frame decoded, on the
//! player's thread. The whole layout is checked against the size the
//! texture must have before anything is allocated or written.

use crate::section::{self, Section};
use crate::{HapError, MAX_CHUNKS};

/// Compressors: the high half of a texture section's type, or one byte
/// of the chunk compressor table.
pub(crate) const STORED: u8 = 0x0A;
pub(crate) const SNAPPY: u8 = 0x0B;
/// The section is cut in chunks (only as a texture section's type).
pub(crate) const CHUNKED: u8 = 0x0C;

/// Sections allowed inside decode instructions (three tables are known).
const MAX_INSTRUCTION_SECTIONS: usize = 16;
/// Bytes of one entry in the chunk size and offset tables.
const TABLE_ENTRY: usize = 4;
/// Snappy cannot grow data more than this: its densest element turns 3
/// bytes into 64. A header announcing more is a lie, refused before
/// allocating what it announces.
const MAX_SNAPPY_GAIN: usize = 22;

/// One piece of a texture: its compressed bytes and its size once
/// decompressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Part<'a> {
    snappy: bool,
    input: &'a [u8],
    len: usize,
}

impl<'a> Part<'a> {
    fn new(compressor: u8, input: &'a [u8]) -> Result<Self, HapError> {
        match compressor {
            STORED => Ok(Self {
                snappy: false,
                input,
                len: input.len(),
            }),
            SNAPPY => {
                let len = snap::raw::decompress_len(input).map_err(|_| snappy_damaged())?;
                if len / MAX_SNAPPY_GAIN > input.len() {
                    return Err(snappy_damaged());
                }
                Ok(Self {
                    snappy: true,
                    input,
                    len,
                })
            }
            _ => Err(HapError::bad_frame("compression inconnue")),
        }
    }

    /// Writes the piece into `out`, whose length is `self.len`.
    fn unpack_into(&self, out: &mut [u8]) -> Result<(), HapError> {
        if !self.snappy {
            out.copy_from_slice(self.input);
            return Ok(());
        }
        let written = snap::raw::Decoder::new()
            .decompress(self.input, out)
            .map_err(|_| snappy_damaged())?;
        if written == out.len() {
            Ok(())
        } else {
            Err(snappy_damaged())
        }
    }
}

/// Unpacks a texture section into `out`, when the texture has exactly
/// `expected` bytes. `out` keeps its old bytes until they are written
/// over (clearing megabytes for each frame would cost as much as reading
/// them), so on error its content means nothing: the caller empties it.
pub(crate) fn unpack(
    section: &Section<'_>,
    expected: usize,
    out: &mut Vec<u8>,
) -> Result<(), HapError> {
    let parts = match section.kind >> 4 {
        CHUNKED => chunks(section.body)?,
        compressor => vec![Part::new(compressor, section.body)?],
    };
    let total = parts
        .iter()
        .try_fold(0usize, |sum, part| sum.checked_add(part.len));
    if total != Some(expected) {
        return Err(HapError::bad_frame(
            "taille de texture différente de celle de l'image",
        ));
    }
    out.resize(expected, 0);
    let mut rest = out.as_mut_slice();
    for part in parts {
        let Some((target, after)) = rest.split_at_mut_checked(part.len) else {
            return Err(cut_chunk());
        };
        part.unpack_into(target)?;
        rest = after;
    }
    Ok(())
}

/// The chunks of a chunked section body: decode instructions, then the
/// chunks' data.
fn chunks(body: &[u8]) -> Result<Vec<Part<'_>>, HapError> {
    let (instructions, data) = section::split_section(body)?;
    if instructions.kind != section::DECODE_INSTRUCTIONS {
        return Err(HapError::bad_frame("instructions de décodage absentes"));
    }
    let (mut compressors, mut sizes, mut offsets) = (None, None, None);
    for table in section::sections(instructions.body, MAX_INSTRUCTION_SECTIONS)? {
        match table.kind {
            section::CHUNK_COMPRESSORS => compressors = Some(table.body),
            section::CHUNK_SIZES => sizes = Some(table.body),
            section::CHUNK_OFFSETS => offsets = Some(table.body),
            _ => {}
        }
    }
    let (Some(compressors), Some(sizes)) = (compressors, sizes) else {
        return Err(HapError::bad_frame("table des morceaux absente"));
    };
    let count = compressors.len();
    if count == 0 || count > MAX_CHUNKS {
        return Err(HapError::bad_frame("nombre de morceaux impossible"));
    }
    let sizes = table_values(sizes, count)?;
    let offsets = match offsets {
        Some(table) => table_values(table, count)?,
        None => following_offsets(&sizes)?,
    };
    compressors
        .iter()
        .zip(offsets)
        .zip(sizes)
        .map(|((&compressor, offset), size)| {
            let end = offset.checked_add(size).ok_or_else(cut_chunk)?;
            Part::new(compressor, data.get(offset..end).ok_or_else(cut_chunk)?)
        })
        .collect()
}

/// Exactly `count` little-endian 4-byte values.
fn table_values(table: &[u8], count: usize) -> Result<Vec<usize>, HapError> {
    if table.len() != count * TABLE_ENTRY {
        return Err(HapError::bad_frame(
            "tables des morceaux de longueurs différentes",
        ));
    }
    let (entries, _) = table.as_chunks::<TABLE_ENTRY>();
    Ok(entries
        .iter()
        .map(|v| usize::try_from(u32::from_le_bytes(*v)).unwrap_or(usize::MAX))
        .collect())
}

/// Offsets of chunks stored one after the other.
fn following_offsets(sizes: &[usize]) -> Result<Vec<usize>, HapError> {
    let mut next = 0usize;
    let mut offsets = Vec::with_capacity(sizes.len());
    for size in sizes {
        offsets.push(next);
        next = next.checked_add(*size).ok_or_else(cut_chunk)?;
    }
    Ok(offsets)
}

fn cut_chunk() -> HapError {
    HapError::bad_frame("morceau de texture coupé")
}

fn snappy_damaged() -> HapError {
    HapError::bad_frame("compression Snappy abîmée")
}
