//! Tests of `frame.rs` on frames built by hand, section by section.

use super::*;
use crate::MAX_CHUNKS;
use crate::second_stage::{SNAPPY, STORED};

/// A section with a short (3-byte) size.
fn section(kind: u8, body: &[u8]) -> Vec<u8> {
    let size = u32::try_from(body.len()).unwrap();
    assert!(size < 1 << 24);
    let mut bytes = size.to_le_bytes()[..3].to_vec();
    bytes.push(kind);
    bytes.extend_from_slice(body);
    bytes
}

/// A section with the extended (4-byte) size.
fn long_section(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0, 0, 0, kind];
    bytes.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
    bytes.extend_from_slice(body);
    bytes
}

fn snappy(data: &[u8]) -> Vec<u8> {
    snap::raw::Encoder::new().compress_vec(data).unwrap()
}

/// Recognisable texture bytes (with runs, so Snappy has work).
fn texture_bytes(len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| u8::try_from((i / 3) % 251).unwrap())
        .collect()
}

/// A chunked texture section: decode instructions then the chunks.
/// `parts` are (compressor, uncompressed bytes); `offsets` replaces the
/// chunks' natural positions (and the data then holds `data`).
fn chunked(format: u8, parts: &[(u8, Vec<u8>)], layout: Option<(Vec<u32>, Vec<u8>)>) -> Vec<u8> {
    let stored: Vec<Vec<u8>> = parts
        .iter()
        .map(|(compressor, raw)| {
            if *compressor == SNAPPY {
                snappy(raw)
            } else {
                raw.clone()
            }
        })
        .collect();
    let compressors: Vec<u8> = parts.iter().map(|(c, _)| *c).collect();
    let sizes: Vec<u8> = stored
        .iter()
        .flat_map(|s| u32::try_from(s.len()).unwrap().to_le_bytes())
        .collect();
    let mut tables = section(section::CHUNK_COMPRESSORS, &compressors);
    tables.extend(section(section::CHUNK_SIZES, &sizes));
    let data = match layout {
        Some((offsets, data)) => {
            let offsets: Vec<u8> = offsets.iter().flat_map(|o| o.to_le_bytes()).collect();
            tables.extend(section(section::CHUNK_OFFSETS, &offsets));
            data
        }
        None => stored.concat(),
    };
    let mut body = section(section::DECODE_INSTRUCTIONS, &tables);
    body.extend(data);
    section(0xC0 | format, &body)
}

#[test]
fn a_stored_texture_is_given_as_it_is() {
    let raw = texture_bytes(TextureFormat::Bc1.texture_bytes(64, 48));
    let frame = decode_frame(&section(0xAB, &raw), Codec::Hap, 64, 48).unwrap();
    assert_eq!((frame.width(), frame.height()), (64, 48));
    assert_eq!(frame.codec(), Codec::Hap);
    let [texture] = frame.textures() else {
        panic!("one texture")
    };
    assert_eq!(texture.format(), TextureFormat::Bc1);
    assert_eq!(texture.data(), &raw[..]);
    assert_eq!(texture.bytes_per_row(), 16 * 8);
    assert_eq!(texture.block_rows(), 12);
}

#[test]
fn a_snappy_texture_is_decompressed() {
    let raw = texture_bytes(TextureFormat::Bc3.texture_bytes(32, 16));
    let frame = decode_frame(&section(0xBE, &snappy(&raw)), Codec::HapAlpha, 32, 16).unwrap();
    assert_eq!(frame.textures()[0].data(), &raw[..]);
    assert_eq!(frame.textures()[0].format(), TextureFormat::Bc3);
}

#[test]
fn an_extended_size_header_is_read() {
    let raw = texture_bytes(TextureFormat::Bc3.texture_bytes(16, 16));
    let frame = decode_frame(&long_section(0xBF, &snappy(&raw)), Codec::HapQ, 16, 16).unwrap();
    assert_eq!(frame.textures()[0].data(), &raw[..]);
    assert_eq!(frame.textures()[0].format(), TextureFormat::Bc3YCoCg);
}

#[test]
fn chunks_stored_and_snappy_are_put_back_in_order() {
    let raw = texture_bytes(TextureFormat::Bc1.texture_bytes(64, 64));
    let quarter = raw.len() / 4;
    let parts: Vec<(u8, Vec<u8>)> = raw
        .chunks(quarter)
        .enumerate()
        .map(|(i, part)| (if i % 2 == 0 { SNAPPY } else { STORED }, part.to_vec()))
        .collect();
    let frame = decode_frame(&chunked(0x0B, &parts, None), Codec::Hap, 64, 64).unwrap();
    assert_eq!(frame.textures()[0].data(), &raw[..]);
}

#[test]
fn an_offset_table_places_chunks_anywhere_in_the_data() {
    let raw = texture_bytes(TextureFormat::Bc4.texture_bytes(16, 8));
    let (first, second) = raw.split_at(raw.len() / 2);
    // The second chunk is stored first, after two bytes of padding.
    let mut data = vec![0xEE, 0xEE];
    data.extend_from_slice(second);
    data.extend_from_slice(first);
    let offsets = vec![2 + u32::try_from(second.len()).unwrap(), 2];
    let parts = [(STORED, first.to_vec()), (STORED, second.to_vec())];
    let packet = chunked(0x01, &parts, Some((offsets, data)));
    let frame = decode_frame(&packet, Codec::HapAlphaOnly, 16, 8).unwrap();
    assert_eq!(frame.textures()[0].data(), &raw[..]);
}

#[test]
fn hap_q_alpha_gives_colour_then_alpha_whatever_their_order() {
    let colour = texture_bytes(TextureFormat::Bc3YCoCg.texture_bytes(8, 8));
    let alpha: Vec<u8> = texture_bytes(TextureFormat::Bc4.texture_bytes(8, 8))
        .iter()
        .map(|b| b ^ 0x55)
        .collect();
    for alpha_first in [false, true] {
        let mut sections = [section(0xBF, &snappy(&colour)), section(0xA1, &alpha)];
        if alpha_first {
            sections.reverse();
        }
        let packet = section(section::MULTIPLE_IMAGES, &sections.concat());
        let frame = decode_frame(&packet, Codec::HapQAlpha, 8, 8).unwrap();
        let [c, a] = frame.textures() else {
            panic!("two textures")
        };
        assert_eq!(
            (c.format(), c.data()),
            (TextureFormat::Bc3YCoCg, &colour[..])
        );
        assert_eq!((a.format(), a.data()), (TextureFormat::Bc4, &alpha[..]));
    }
}

#[test]
fn a_picture_not_made_of_whole_blocks_gets_padded_textures() {
    let raw = texture_bytes(TextureFormat::Bc7.texture_bytes(6, 5));
    assert_eq!(raw.len(), 2 * 2 * 16);
    let frame = decode_frame(&section(0xAC, &raw), Codec::HapR, 6, 5).unwrap();
    assert_eq!((frame.padded_width(), frame.padded_height()), (8, 8));
    assert_eq!(frame.textures()[0].block_rows(), 2);
}

#[test]
fn sizes_outside_the_limits_are_refused_before_any_work() {
    for (w, h) in [(0, 10), (10, 0), (8193, 4), (4, 8193)] {
        let error = decode_frame(&[], Codec::Hap, w, h).unwrap_err();
        assert_eq!(
            error,
            HapError::BadSize {
                width: w,
                height: h
            }
        );
    }
}

#[test]
fn a_frame_of_another_flavour_is_refused() {
    let raw = texture_bytes(TextureFormat::Bc1.texture_bytes(8, 8));
    let error = decode_frame(&section(0xAB, &raw), Codec::HapAlpha, 8, 8).unwrap_err();
    assert!(matches!(error, HapError::BadFrame(_)), "{error}");
    // HAP Q Alpha needs its two textures.
    let raw = texture_bytes(TextureFormat::Bc3.texture_bytes(8, 8));
    assert!(decode_frame(&section(0xAF, &raw), Codec::HapQAlpha, 8, 8).is_err());
    // Two colour textures are not a colour and an alpha.
    let twice = [section(0xAF, &raw), section(0xAF, &raw)].concat();
    let packet = section(section::MULTIPLE_IMAGES, &twice);
    assert!(decode_frame(&packet, Codec::HapQAlpha, 8, 8).is_err());
}

#[test]
fn a_texture_of_the_wrong_size_is_refused() {
    let raw = texture_bytes(TextureFormat::Bc1.texture_bytes(8, 8));
    assert!(decode_frame(&section(0xAB, &raw[1..]), Codec::Hap, 8, 8).is_err());
    assert!(decode_frame(&section(0xBB, &snappy(&raw[1..])), Codec::Hap, 8, 8).is_err());
    let mut longer = raw.clone();
    longer.push(0);
    assert!(decode_frame(&section(0xBB, &snappy(&longer)), Codec::Hap, 8, 8).is_err());
    let parts = [(STORED, raw.clone()), (STORED, vec![1])];
    assert!(decode_frame(&chunked(0x0B, &parts, None), Codec::Hap, 8, 8).is_err());
    let parts = [(STORED, raw[..8].to_vec())];
    assert!(decode_frame(&chunked(0x0B, &parts, None), Codec::Hap, 8, 8).is_err());
}

#[test]
fn damaged_compression_is_refused() {
    let raw = texture_bytes(TextureFormat::Bc1.texture_bytes(8, 8));
    let mut packed = snappy(&raw);
    packed.truncate(packed.len() - 2);
    assert!(decode_frame(&section(0xBB, &packed), Codec::Hap, 8, 8).is_err());
    // Unknown second-stage compressor.
    assert!(decode_frame(&section(0xDB, &raw), Codec::Hap, 8, 8).is_err());
    // Unknown chunk compressor.
    let parts = [(0x0C, raw)];
    assert!(decode_frame(&chunked(0x0B, &parts, None), Codec::Hap, 8, 8).is_err());
}

#[test]
fn broken_decode_instructions_are_refused() {
    let raw = texture_bytes(TextureFormat::Bc1.texture_bytes(8, 8));
    // No instructions section first.
    let packet = section(0xCB, &section(0x05, &raw));
    assert!(decode_frame(&packet, Codec::Hap, 8, 8).is_err());
    // Sizes table missing.
    let tables = section(section::CHUNK_COMPRESSORS, &[STORED]);
    let mut body = section(section::DECODE_INSTRUCTIONS, &tables);
    body.extend(&raw);
    assert!(decode_frame(&section(0xCB, &body), Codec::Hap, 8, 8).is_err());
    // Tables of different lengths.
    let mut tables = section(section::CHUNK_COMPRESSORS, &[STORED, STORED]);
    tables.extend(section(section::CHUNK_SIZES, &32u32.to_le_bytes()));
    let mut body = section(section::DECODE_INSTRUCTIONS, &tables);
    body.extend(&raw);
    assert!(decode_frame(&section(0xCB, &body), Codec::Hap, 8, 8).is_err());
    // Zero chunks.
    let mut tables = section(section::CHUNK_COMPRESSORS, &[]);
    tables.extend(section(section::CHUNK_SIZES, &[]));
    let body = section(section::DECODE_INSTRUCTIONS, &tables);
    assert!(decode_frame(&section(0xCB, &body), Codec::Hap, 8, 8).is_err());
}

#[test]
fn chunks_outside_the_data_are_refused() {
    let raw = texture_bytes(TextureFormat::Bc1.texture_bytes(8, 8));
    let parts = [(STORED, raw.clone())];
    let offsets = vec![u32::MAX - 4];
    assert!(
        decode_frame(
            &chunked(0x0B, &parts, Some((offsets, raw.clone()))),
            Codec::Hap,
            8,
            8
        )
        .is_err()
    );
    let offsets = vec![1];
    assert!(
        decode_frame(
            &chunked(0x0B, &parts, Some((offsets, raw))),
            Codec::Hap,
            8,
            8
        )
        .is_err()
    );
}

#[test]
fn too_many_chunks_are_refused() {
    let raw = vec![0u8; MAX_CHUNKS + 1];
    let parts: Vec<(u8, Vec<u8>)> = raw.iter().map(|b| (STORED, vec![*b])).collect();
    let packet = chunked(0x0B, &parts, None);
    let error = decode_frame(&packet, Codec::Hap, 4, 4).unwrap_err();
    assert!(error.to_string().contains("morceaux"), "{error}");
}

#[test]
fn a_reused_frame_is_emptied_by_an_error_and_refilled_by_success() {
    let raw = texture_bytes(TextureFormat::Bc1.texture_bytes(8, 8));
    let mut frame = Frame::default();
    assert!(frame.is_empty() && frame.textures().is_empty());
    decode_frame_into(&section(0xAB, &raw), Codec::Hap, 8, 8, &mut frame).unwrap();
    assert!(!frame.is_empty());
    assert_eq!(frame.textures()[0].data().len(), raw.len());
    // Refused before, during and after the first texture: whoever ignores
    // the error finds nothing to upload.
    let good = section(0xAF, &texture_bytes(TextureFormat::Bc3.texture_bytes(8, 8)));
    let half = [good.clone(), section(0xA1, &[1, 2, 3])].concat();
    let refused = [
        (vec![1, 2, 3], Codec::Hap),
        (section(0xAB, &raw[1..]), Codec::Hap),
        (section(section::MULTIPLE_IMAGES, &half), Codec::HapQAlpha),
    ];
    for (packet, codec) in refused {
        decode_frame_into(&section(0xAB, &raw), Codec::Hap, 8, 8, &mut frame).unwrap();
        assert!(decode_frame_into(&packet, codec, 8, 8, &mut frame).is_err());
        assert!(frame.is_empty() && frame.textures().is_empty());
        assert_eq!((frame.width(), frame.height()), (0, 0));
        assert!(frame.to_rgba().is_empty());
    }
    let alpha = texture_bytes(TextureFormat::Bc4.texture_bytes(8, 4));
    decode_frame_into(
        &section(0xA1, &alpha),
        Codec::HapAlphaOnly,
        8,
        4,
        &mut frame,
    )
    .unwrap();
    assert_eq!(frame.textures().len(), 1);
    assert_eq!(frame.textures()[0].data(), &alpha[..]);
    assert_eq!(frame.codec(), Codec::HapAlphaOnly);
}
#[test]
fn a_texture_bigger_than_its_bytes_can_hold_is_refused_without_allocating_it() {
    // A Snappy header announcing the 64 MB of an 8192 x 8192 BC3 texture,
    // followed by nothing to make them from.
    let expected = TextureFormat::Bc3.texture_bytes(8192, 8192);
    let mut frame = Frame::default();
    let liar = [0x80, 0x80, 0x80, 0x20, 0, 0, 0];
    assert_eq!(snap::raw::decompress_len(&liar).unwrap(), expected);
    let packets = [
        section(0xBE, &liar),
        section(0xAE, &[1, 2, 3]),
        chunked(0x0E, &[(STORED, liar.to_vec())], None),
    ];
    for packet in packets {
        assert!(decode_frame_into(&packet, Codec::HapAlpha, 8192, 8192, &mut frame).is_err());
        assert_eq!(frame.textures[0].data.capacity(), 0);
    }
}

#[test]
fn the_densest_snappy_data_is_still_accepted() {
    // Zeros compress about 21 times: the most Snappy can do.
    let raw = vec![0u8; TextureFormat::Bc3.texture_bytes(1024, 1024)];
    let packed = snappy(&raw);
    assert!(
        raw.len() / packed.len() >= 20,
        "{} / {}",
        raw.len(),
        packed.len()
    );
    let frame = decode_frame(&section(0xBE, &packed), Codec::HapAlpha, 1024, 1024).unwrap();
    assert_eq!(frame.textures()[0].data(), &raw[..]);
}
