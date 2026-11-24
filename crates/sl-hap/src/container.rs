//! Finds the HAP track in a movie's index (`moov`): the first track whose
//! sample description is a HAP code, with its picture size, its time
//! scale and its sample tables (still as bytes; `index.rs` reads them).
//! Path followed: `moov` → `trak` → `mdia` → (`hdlr`, `mdhd`, `minf` →
//! `stbl` → `stsd`, `stts`, `stsc`, `stsz`, `stco` or `co64`): the depth
//! is fixed by this path, never by the file.
//!
//! Called once per video opened (`HapReader::new`), on the player's
//! thread, on the index already read into memory.

use crate::atoms::{self, Atom, Budget, be_u32};
use crate::codec::{Codec, unsupported_hap};
use crate::{HapError, check_size};

/// Sample descriptions read in one track (real files have one).
const MAX_DESCRIPTIONS: usize = 16;
/// Bytes of a full-atom prefix (version and flags) plus an entry count.
const COUNTED_TABLE: usize = 8;
/// Offset of the width in a video sample description's body (after the
/// 6 reserved bytes, the data reference, version, revision, vendor and
/// the two qualities).
const WIDTH_AT: usize = 24;
/// Bytes of a video sample description's body up to its height.
const DIMENSIONS_END: usize = 28;

/// Where a track's samples are: one table of chunk offsets, 32 or 64 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChunkOffsets<'a> {
    /// `stco` body: 32-bit offsets.
    Short(&'a [u8]),
    /// `co64` body: 64-bit offsets.
    Long(&'a [u8]),
}

/// The HAP track of a movie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Track<'a> {
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    /// Ticks per second of the frame times.
    pub timescale: u32,
    /// Code of each sample description, first one first.
    pub descriptions: Vec<[u8; 4]>,
    /// Bodies of `stts` (durations), `stsc` (samples per chunk) and `stsz`
    /// (sizes), and the chunk offsets.
    pub durations: &'a [u8],
    pub samples_per_chunk: &'a [u8],
    pub sizes: &'a [u8],
    pub chunk_offsets: ChunkOffsets<'a>,
}

/// What a track turned out to be.
enum Found<'a> {
    Hap(Track<'a>),
    /// A video track in another format, with its code.
    OtherVideo([u8; 4]),
    Other,
}

/// The first HAP track of the index.
pub(crate) fn find_track<'a>(moov: &'a [u8], budget: &mut Budget) -> Result<Track<'a>, HapError> {
    let mut first_video = None;
    for trak in atoms::children(moov, budget)?
        .into_iter()
        .filter(|a| &a.kind == b"trak")
    {
        match look_at_track(trak.body, budget)? {
            Found::Hap(track) => return Ok(track),
            Found::OtherVideo(code) => {
                first_video.get_or_insert(code);
            }
            Found::Other => {}
        }
    }
    Err(HapError::NotHap {
        codec: first_video.map(|code| printable(&code)),
    })
}

/// Handler and first sample description of a track; the whole track when
/// it is HAP. Tracks that are not HAP are only glanced at: their errors
/// do not matter.
fn look_at_track<'a>(trak: &'a [u8], budget: &mut Budget) -> Result<Found<'a>, HapError> {
    let Some(mdia) = atoms::child(trak, b"mdia", budget).ok().flatten() else {
        return Ok(Found::Other);
    };
    let Some(stbl) = sample_table(mdia.body, budget) else {
        return Ok(Found::Other);
    };
    let Some(descriptions) = atoms::child(stbl, b"stsd", budget).ok().flatten() else {
        return Ok(Found::Other);
    };
    let Ok(entries) = descriptions_of(descriptions.body, budget) else {
        return Ok(Found::Other);
    };
    let Some(first) = entries.first() else {
        return Ok(Found::Other);
    };
    if let Some(name) = unsupported_hap(first.kind) {
        return Err(HapError::Unsupported(name.to_owned()));
    }
    match Codec::from_fourcc(first.kind) {
        Some(codec) => Ok(Found::Hap(hap_track(
            codec, mdia.body, stbl, &entries, budget,
        )?)),
        None if handler(mdia.body, budget) == Some(*b"vide") => Ok(Found::OtherVideo(first.kind)),
        None => Ok(Found::Other),
    }
}

/// `minf` → `stbl` of a `mdia` body.
fn sample_table<'a>(mdia: &'a [u8], budget: &mut Budget) -> Option<&'a [u8]> {
    let minf = atoms::child(mdia, b"minf", budget).ok()??;
    Some(atoms::child(minf.body, b"stbl", budget).ok()??.body)
}

/// The handler type of a `mdia` body (`vide` for video).
fn handler(mdia: &[u8], budget: &mut Budget) -> Option<[u8; 4]> {
    let hdlr = atoms::child(mdia, b"hdlr", budget).ok()??;
    let kind = hdlr.body.get(8..12)?;
    Some([kind[0], kind[1], kind[2], kind[3]])
}

/// The sample descriptions of an `stsd` body.
fn descriptions_of<'a>(stsd: &'a [u8], budget: &mut Budget) -> Result<Vec<Atom<'a>>, HapError> {
    let entries = stsd.get(COUNTED_TABLE..).ok_or_else(|| missing("stsd"))?;
    let mut found = atoms::children(entries, budget)?;
    found.truncate(MAX_DESCRIPTIONS);
    Ok(found)
}

fn hap_track<'a>(
    codec: Codec,
    mdia: &'a [u8],
    stbl: &'a [u8],
    descriptions: &[Atom<'a>],
    budget: &mut Budget,
) -> Result<Track<'a>, HapError> {
    let first = descriptions.first().ok_or_else(|| missing("stsd"))?;
    let (width, height) = dimensions(first)?;
    check_size(width, height)?;
    let mdhd = atoms::child(mdia, b"mdhd", budget)?.ok_or_else(|| missing("mdhd"))?;
    let tables = atoms::children(stbl, budget)?;
    let table = |kind: &[u8; 4]| tables.iter().find(|a| &a.kind == kind).map(|a| a.body);
    let sizes = match table(b"stsz") {
        Some(sizes) => sizes,
        None if table(b"stz2").is_some() => {
            return Err(HapError::Unsupported(
                "la table de tailles compacte (stz2)".to_owned(),
            ));
        }
        None => return Err(missing("stsz")),
    };
    let chunk_offsets = match (table(b"stco"), table(b"co64")) {
        (Some(short), _) => ChunkOffsets::Short(short),
        (None, Some(long)) => ChunkOffsets::Long(long),
        (None, None) => return Err(missing("stco")),
    };
    Ok(Track {
        codec,
        width,
        height,
        timescale: timescale(mdhd.body)?,
        descriptions: descriptions.iter().map(|d| d.kind).collect(),
        durations: table(b"stts").ok_or_else(|| missing("stts"))?,
        samples_per_chunk: table(b"stsc").ok_or_else(|| missing("stsc"))?,
        sizes,
        chunk_offsets,
    })
}

/// Width and height of a video sample description.
fn dimensions(description: &Atom<'_>) -> Result<(u32, u32), HapError> {
    let bytes = description
        .body
        .get(WIDTH_AT..DIMENSIONS_END)
        .ok_or_else(|| HapError::damaged("description de la vidéo coupée"))?;
    let width = u16::from_be_bytes([bytes[0], bytes[1]]);
    let height = u16::from_be_bytes([bytes[2], bytes[3]]);
    Ok((u32::from(width), u32::from(height)))
}

/// Ticks per second of an `mdhd` body (version 0: 32-bit dates, version
/// 1: 64-bit dates before it).
fn timescale(mdhd: &[u8]) -> Result<u32, HapError> {
    let at = if mdhd.first() == Some(&1) { 20 } else { 12 };
    let bytes = mdhd.get(at..at + 4).ok_or_else(|| missing("mdhd"))?;
    match be_u32(bytes) {
        0 => Err(HapError::damaged("échelle de temps nulle")),
        scale => Ok(scale),
    }
}

fn missing(table: &str) -> HapError {
    HapError::Damaged(format!(
        "la table « {table} » de la piste HAP manque ou est coupée"
    ))
}

/// A four-letter code as text, unprintable bytes shown as `?`.
fn printable(code: &[u8; 4]) -> String {
    code.iter()
        .map(|&b| {
            if b.is_ascii_graphic() || b == b' ' {
                char::from(b)
            } else {
                '?'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atom(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = u32::try_from(body.len() + 8)
            .unwrap()
            .to_be_bytes()
            .to_vec();
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(body);
        bytes
    }

    fn description(code: &[u8; 4], width: u16, height: u16) -> Vec<u8> {
        let mut body = vec![0u8; 70];
        body[WIDTH_AT..WIDTH_AT + 2].copy_from_slice(&width.to_be_bytes());
        body[WIDTH_AT + 2..DIMENSIONS_END].copy_from_slice(&height.to_be_bytes());
        atom(code, &body)
    }

    fn track(handler_type: &[u8; 4], code: &[u8; 4], tables: &[Vec<u8>]) -> Vec<u8> {
        let stsd = atom(
            b"stsd",
            &[vec![0, 0, 0, 0, 0, 0, 0, 1], description(code, 64, 48)].concat(),
        );
        let stbl = atom(b"stbl", &[vec![stsd], tables.to_vec()].concat().concat());
        let minf = atom(b"minf", &stbl);
        let mut mdhd = vec![0u8; 24];
        mdhd[12..16].copy_from_slice(&600u32.to_be_bytes());
        let hdlr = atom(b"hdlr", &[&[0u8; 8][..], handler_type, &[0u8; 12]].concat());
        atom(
            b"trak",
            &atom(b"mdia", &[atom(b"mdhd", &mdhd), hdlr, minf].concat()),
        )
    }

    fn all_tables() -> Vec<Vec<u8>> {
        ["stts", "stsc", "stsz", "stco"]
            .iter()
            .map(|k| atom(k.as_bytes().try_into().unwrap(), &[0; 8]))
            .collect()
    }

    #[test]
    fn the_first_hap_track_is_found_after_other_tracks() {
        let sound = track(b"soun", b"sowt", &[]);
        let h264 = track(b"vide", b"avc1", &all_tables());
        let hap = track(b"vide", b"HapY", &all_tables());
        let moov = [sound, h264, hap].concat();
        let found = find_track(&moov, &mut Budget::new(1000)).unwrap();
        assert_eq!(
            (found.codec, found.width, found.height, found.timescale),
            (Codec::HapQ, 64, 48, 600)
        );
        assert_eq!(found.descriptions, vec![*b"HapY"]);
        assert!(matches!(found.chunk_offsets, ChunkOffsets::Short(_)));
    }

    #[test]
    fn a_movie_without_hap_names_its_video_format() {
        let moov = [track(b"soun", b"sowt", &[]), track(b"vide", b"avc1", &[])].concat();
        let error = find_track(&moov, &mut Budget::new(1000)).unwrap_err();
        assert_eq!(
            error,
            HapError::NotHap {
                codec: Some("avc1".to_owned())
            }
        );
        let error = find_track(&track(b"soun", b"sowt", &[]), &mut Budget::new(1000)).unwrap_err();
        assert_eq!(error, HapError::NotHap { codec: None });
        assert_eq!(printable(&[b'a', 0, 0xFF, b' ']), "a?? ");
    }

    #[test]
    fn hap_hdr_is_named_as_unsupported() {
        let error = find_track(
            &track(b"vide", b"HapH", &all_tables()),
            &mut Budget::new(1000),
        )
        .unwrap_err();
        assert!(
            matches!(&error, HapError::Unsupported(what) if what.contains("HDR")),
            "{error}"
        );
    }

    #[test]
    fn a_hap_track_missing_a_table_is_damaged() {
        let mut tables = all_tables();
        tables.remove(1);
        let error =
            find_track(&track(b"vide", b"Hap1", &tables), &mut Budget::new(1000)).unwrap_err();
        assert!(error.to_string().contains("stsc"), "{error}");
        let mut tables = all_tables();
        tables[2] = atom(b"stz2", &[0; 12]);
        let error =
            find_track(&track(b"vide", b"Hap1", &tables), &mut Budget::new(1000)).unwrap_err();
        assert!(matches!(error, HapError::Unsupported(_)), "{error}");
        let mut tables = all_tables();
        tables[3] = atom(b"co64", &[0; 8]);
        let moov = track(b"vide", b"Hap1", &tables);
        let found = find_track(&moov, &mut Budget::new(1000)).unwrap();
        assert!(matches!(found.chunk_offsets, ChunkOffsets::Long(_)));
    }

    #[test]
    fn a_version_one_media_header_gives_its_time_scale() {
        let mut mdhd = vec![0u8; 36];
        mdhd[0] = 1;
        mdhd[20..24].copy_from_slice(&30000u32.to_be_bytes());
        assert_eq!(timescale(&mdhd), Ok(30000));
        assert!(timescale(&[0u8; 24]).is_err());
        assert!(timescale(&[0u8; 10]).is_err());
    }
}
