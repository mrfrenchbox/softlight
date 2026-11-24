//! HAP sections: the building blocks of a HAP frame. A section is a
//! header (size on 3 bytes, little-endian, then a type byte; a size of 0
//! means the real size follows on 4 bytes) and a body of that size.
//!
//! Called by `frame.rs` for every frame decoded, on the player's thread.
//! Only slices of the frame's bytes: no allocation.

use crate::HapError;

/// Size of a short section header.
const SHORT_HEADER: usize = 4;
/// Size of a header whose size field is extended to 4 bytes.
const LONG_HEADER: usize = 8;

/// Section type of a container holding several textures (HAP Q Alpha).
pub(crate) const MULTIPLE_IMAGES: u8 = 0x0D;
/// Section type of the decode instructions of a chunked texture.
pub(crate) const DECODE_INSTRUCTIONS: u8 = 0x01;
/// Section type of the chunks' second-stage compressors (1 byte each).
pub(crate) const CHUNK_COMPRESSORS: u8 = 0x02;
/// Section type of the chunks' sizes (4 bytes each).
pub(crate) const CHUNK_SIZES: u8 = 0x03;
/// Section type of the chunks' offsets (4 bytes each, optional).
pub(crate) const CHUNK_OFFSETS: u8 = 0x04;

/// One section: its type byte and its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Section<'a> {
    pub kind: u8,
    pub body: &'a [u8],
}

/// Reads the section at the start of `data`; gives it and what follows.
pub(crate) fn split_section(data: &[u8]) -> Result<(Section<'_>, &[u8]), HapError> {
    let header = data.get(..SHORT_HEADER).ok_or_else(too_short)?;
    let kind = header[3];
    let short = u32::from_le_bytes([header[0], header[1], header[2], 0]);
    let (size, header_len) = if short == 0 {
        let long = data.get(SHORT_HEADER..LONG_HEADER).ok_or_else(too_short)?;
        (
            u32::from_le_bytes([long[0], long[1], long[2], long[3]]),
            LONG_HEADER,
        )
    } else {
        (short, SHORT_HEADER)
    };
    let size = usize::try_from(size).map_err(|_| too_short())?;
    let rest = &data[header_len..];
    if size > rest.len() {
        return Err(too_short());
    }
    let (body, after) = rest.split_at(size);
    Ok((Section { kind, body }, after))
}

/// Every section of `data`, one after the other, until its end. At most
/// `limit` sections, so a body full of tiny sections stays cheap.
pub(crate) fn sections(mut data: &[u8], limit: usize) -> Result<Vec<Section<'_>>, HapError> {
    let mut found = Vec::new();
    while !data.is_empty() {
        if found.len() == limit {
            return Err(HapError::bad_frame("trop de sections"));
        }
        let (section, rest) = split_section(data)?;
        found.push(section);
        data = rest;
    }
    Ok(found)
}

fn too_short() -> HapError {
    HapError::bad_frame("section coupée (données plus courtes que prévu)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_header_gives_a_three_byte_size_and_the_type() {
        let data = [3, 0, 0, 0xAB, 1, 2, 3, 9, 9];
        let (section, rest) = split_section(&data).unwrap();
        assert_eq!(
            section,
            Section {
                kind: 0xAB,
                body: &[1, 2, 3]
            }
        );
        assert_eq!(rest, &[9, 9]);
    }

    #[test]
    fn a_zero_size_means_the_size_follows_on_four_bytes() {
        let mut data = vec![0, 0, 0, 0xBE, 2, 0, 0, 0, 7, 8];
        let (section, rest) = split_section(&data).unwrap();
        assert_eq!(
            section,
            Section {
                kind: 0xBE,
                body: &[7, 8]
            }
        );
        assert!(rest.is_empty());
        // A size bigger than 2^24 - 1 needs the long form.
        data = vec![0, 0, 0, 0xAB, 0, 0, 0, 1];
        data.resize(8 + (1 << 24), 5);
        let (section, _) = split_section(&data).unwrap();
        assert_eq!(section.body.len(), 1 << 24);
    }

    #[test]
    fn a_section_longer_than_its_data_is_refused() {
        assert!(split_section(&[5, 0, 0, 0xAB, 1, 2]).is_err());
        assert!(split_section(&[0, 0, 0, 0xAB, 0xFF, 0xFF, 0xFF, 0xFF]).is_err());
        assert!(split_section(&[0, 0, 0]).is_err());
        assert!(split_section(&[0, 0, 0, 0xAB, 1]).is_err());
        assert!(split_section(&[]).is_err());
    }

    #[test]
    fn sections_follow_each_other_up_to_a_limit() {
        let data = [1, 0, 0, 0x02, 0x0B, 4, 0, 0, 0x03, 1, 0, 0, 0];
        let found = sections(&data, 8).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].kind, CHUNK_COMPRESSORS);
        assert_eq!(found[1].kind, CHUNK_SIZES);
        assert!(sections(&data, 1).is_err());
        assert!(sections(&[], 1).unwrap().is_empty());
    }
}
