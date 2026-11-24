//! Finds the HAP track in a movie's index (`moov`): the first track whose
//! sample description is a HAP code, with its picture size, its time
//! scale and its sample tables (still as bytes; `index.rs` reads them).
//! Path followed: `moov` → `trak` → `mdia` → (`hdlr`, `mdhd`, `minf` →
//! `stbl` → `stsd`, `stts`, `stsc`, `stsz`, `stco` or `co64`), and `trak`
//! → `edts` → `elst`: the depth is fixed by this path, never by the file.
//!
//! Called once per video opened (`HapReader::new`), on the player's
//! thread, on the index already read into memory.

use crate::atoms::{self, Atom, Budget, be_u32};
use crate::codec::{Codec, unsupported_hap};
use crate::{HapError, check_size, edit_list};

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
/// Finest time scale read: frame times are whole nanoseconds, a finer
/// scale could not tell two frames apart.
const MAX_TIMESCALE: u32 = 1_000_000_000;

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
    /// The track has an edit list that changes what is seen; not applied.
    pub edit_list_ignored: bool,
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
    let atoms = atoms::children(moov, budget)?;
    let has = |kind: &[u8; 4]| atoms.iter().any(|a| &a.kind == kind);
    if has(b"cmov") {
        return Err(HapError::unsupported(
            "un index d'images compressé (cmov)",
            true,
        ));
    }
    let fragmented = has(b"mvex");
    let mut first_video = None;
    for trak in atoms.iter().filter(|a| &a.kind == b"trak") {
        match look_at_track(trak.body, fragmented, budget)? {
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
/// do not matter. The frames of a fragmented movie are not in its index.
fn look_at_track<'a>(
    trak: &'a [u8],
    fragmented: bool,
    budget: &mut Budget,
) -> Result<Found<'a>, HapError> {
    let Some(mdia) = glance(trak, b"mdia", budget)? else {
        return Ok(Found::Other);
    };
    let Some(stbl) = sample_table(mdia, budget)? else {
        return Ok(Found::Other);
    };
    let Some(stsd) = glance(stbl, b"stsd", budget)? else {
        return Ok(Found::Other);
    };
    let Some(entries) = forgive(descriptions_of(stsd, budget))? else {
        return Ok(Found::Other);
    };
    let Some(first) = entries.first() else {
        return Ok(Found::Other);
    };
    if let Some(name) = unsupported_hap(first.kind) {
        return Err(HapError::unsupported(name, false));
    }
    match Codec::from_fourcc(first.kind) {
        Some(_) if fragmented => Err(HapError::unsupported(
            "une vidéo enregistrée en fragments (MP4 fragmenté)",
            true,
        )),
        Some(codec) => Ok(Found::Hap(Track {
            edit_list_ignored: has_edit_list(trak, budget)?,
            ..hap_track(codec, mdia, stbl, &entries, budget)?
        })),
        None if handler(mdia, budget)? == Some(*b"vide") => Ok(Found::OtherVideo(first.kind)),
        None => Ok(Found::Other),
    }
}

/// The body of a child looked for in a track that may be anything: what
/// is damaged there is taken as absent.
fn glance<'a>(
    parent: &'a [u8],
    kind: &[u8; 4],
    budget: &mut Budget,
) -> Result<Option<&'a [u8]>, HapError> {
    let found = forgive(atoms::child(parent, kind, budget))?;
    Ok(found.flatten().map(|atom| atom.body))
}

/// An error in a track that may not be HAP is no reason to refuse the
/// movie, except running out of the budget: the rest is then unknown.
fn forgive<T>(result: Result<T, HapError>) -> Result<Option<T>, HapError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error @ HapError::TooLarge(_)) => Err(error),
        Err(_) => Ok(None),
    }
}

/// `minf` → `stbl` of a `mdia` body.
fn sample_table<'a>(mdia: &'a [u8], budget: &mut Budget) -> Result<Option<&'a [u8]>, HapError> {
    match glance(mdia, b"minf", budget)? {
        Some(minf) => glance(minf, b"stbl", budget),
        None => Ok(None),
    }
}

/// The handler type of a `mdia` body (`vide` for video).
fn handler(mdia: &[u8], budget: &mut Budget) -> Result<Option<[u8; 4]>, HapError> {
    let hdlr = glance(mdia, b"hdlr", budget)?;
    Ok(hdlr
        .and_then(|body| body.get(8..12))
        .map(|kind| [kind[0], kind[1], kind[2], kind[3]]))
}

/// Whether the track has an edit list that changes what is seen.
fn has_edit_list(trak: &[u8], budget: &mut Budget) -> Result<bool, HapError> {
    let Some(edts) = glance(trak, b"edts", budget)? else {
        return Ok(false);
    };
    let elst = glance(edts, b"elst", budget)?;
    Ok(elst.is_some_and(edit_list::changes_the_video))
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
            return Err(HapError::unsupported(
                "la table de tailles compacte (stz2)",
                true,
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
        edit_list_ignored: false,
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
        scale @ 1..=MAX_TIMESCALE => Ok(scale),
        scale => Err(HapError::Damaged(format!(
            "échelle de temps impossible ({scale} par seconde)"
        ))),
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
        assert!(error.to_string().contains("HDR"), "{error}");
        // ffmpeg does not read it either.
        assert!(!error.wants_ffmpeg());
    }

    #[test]
    fn a_compressed_or_fragmented_index_is_left_to_ffmpeg_and_says_why() {
        let error = find_track(&atom(b"cmov", &[0; 8]), &mut Budget::new(1000)).unwrap_err();
        assert!(error.to_string().contains("compressé"), "{error}");
        assert!(error.wants_ffmpeg());
        // Fragmented: the frames are not in the index, whatever its tables
        // say (here they are not even there).
        let hap = [
            track(b"vide", b"Hap1", &[]),
            atom(b"mvex", &atom(b"trex", &[0; 24])),
        ]
        .concat();
        let error = find_track(&hap, &mut Budget::new(1000)).unwrap_err();
        assert!(error.to_string().contains("fragments"), "{error}");
        assert!(error.wants_ffmpeg());
        // A fragmented movie that is not HAP is first of all not HAP.
        let h264 = [track(b"vide", b"avc1", &[]), atom(b"mvex", &[])].concat();
        let error = find_track(&h264, &mut Budget::new(1000)).unwrap_err();
        assert!(matches!(error, HapError::NotHap { .. }), "{error}");
    }

    #[test]
    fn running_out_of_atoms_is_not_taken_for_another_format() {
        let moov = track(b"vide", b"Hap1", &all_tables());
        let needed = (1..1000)
            .find(|atoms| find_track(&moov, &mut Budget::new(*atoms)).is_ok())
            .unwrap();
        for atoms in 0..needed {
            let error = find_track(&moov, &mut Budget::new(atoms)).unwrap_err();
            assert!(matches!(error, HapError::TooLarge(_)), "{atoms}: {error}");
        }
    }

    #[test]
    fn a_damaged_track_that_is_not_hap_does_not_hide_the_hap_track() {
        let mut broken = atom(b"trak", &atom(b"mdia", &[0xFF; 20]));
        broken.extend(track(b"vide", b"Hap1", &all_tables()));
        let found = find_track(&broken, &mut Budget::new(1000)).unwrap();
        assert_eq!(found.codec, Codec::Hap);
    }

    /// A HAP track with an edit list of this body.
    fn edited(elst: &[u8]) -> Vec<u8> {
        let plain = track(b"vide", b"Hap1", &all_tables());
        let mdia = &plain[8..];
        let edts = atom(b"edts", &atom(b"elst", elst));
        atom(b"trak", &[&edts[..], mdia].concat())
    }

    #[test]
    fn an_edit_list_that_changes_the_video_is_noticed() {
        let notice = |moov: &[u8]| {
            let found = find_track(moov, &mut Budget::new(1000)).unwrap();
            found.edit_list_ignored
        };
        assert!(!notice(&track(b"vide", b"Hap1", &all_tables())));
        // One edit, whole video at normal speed: nothing to notice.
        let mut elst = vec![
            0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0x90, 0, 0, 0, 0, 0, 1, 0, 0,
        ];
        assert!(!notice(&edited(&elst)));
        // The same, starting 5 ticks into the video.
        elst[15] = 5;
        assert!(notice(&edited(&elst)));
        // Damaged: what it says is unknown.
        assert!(notice(&edited(&elst[..14])));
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
        assert!(error.to_string().contains("stz2"), "{error}");
        assert!(error.wants_ffmpeg());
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

    #[test]
    fn a_time_scale_finer_than_a_nanosecond_is_refused() {
        let mut mdhd = vec![0u8; 24];
        mdhd[12..16].copy_from_slice(&1_000_000_000u32.to_be_bytes());
        assert_eq!(timescale(&mdhd), Ok(1_000_000_000));
        mdhd[12..16].copy_from_slice(&1_000_000_001u32.to_be_bytes());
        let error = timescale(&mdhd).unwrap_err();
        assert!(matches!(error, HapError::Damaged(_)), "{error}");
        assert!(error.to_string().contains("échelle de temps"), "{error}");
    }
}
