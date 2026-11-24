//! QuickTime atoms (called boxes in ISO MP4): a 4-byte big-endian size,
//! a 4-letter type, then the body. A size of 1 means a 64-bit size
//! follows the type; a size of 0 means "up to the end of the parent".
//!
//! Two walks. In the file: the top-level atoms are stepped over (the
//! picture data, `mdat`, is never read) until the index, `moov`, which is
//! read whole into memory, within [`crate::MAX_INDEX_BYTES`]. In memory:
//! the children of an atom, each checked against its parent's size, with
//! a shared budget of atoms so a hostile index stays cheap.
//!
//! Called once per video opened (`HapReader::new`), on the thread that
//! opens it (the player's).

use std::io::{Read, Seek, SeekFrom};

use crate::{HapError, MAX_INDEX_BYTES};

/// Bytes of an ordinary atom header (size and type).
const HEADER: usize = 8;
/// Bytes of a header with a 64-bit size.
const LONG_HEADER: usize = 16;
/// Top-level atoms looked at before giving up (real files have about 5).
const MAX_TOP_ATOMS: usize = 4096;
/// Types a QuickTime or MP4 file can start with: anything else is not one.
const FIRST_ATOMS: [&[u8; 4]; 10] = [
    b"ftyp", b"moov", b"mdat", b"free", b"skip", b"wide", b"pnot", b"uuid", b"junk", b"PICT",
];

/// One atom: its type and its body (header left out).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Atom<'a> {
    pub kind: [u8; 4],
    pub body: &'a [u8],
}

/// How many more atoms may be read from the index.
#[derive(Debug)]
pub(crate) struct Budget(usize);

impl Budget {
    pub(crate) fn new(atoms: usize) -> Self {
        Self(atoms)
    }

    fn spend(&mut self) -> Result<(), HapError> {
        self.0 = self.0.checked_sub(1).ok_or_else(|| {
            HapError::TooLarge("index des images trop détaillé (trop d'éléments)".to_owned())
        })?;
        Ok(())
    }
}

/// The atoms directly inside `data`, in order. A tail shorter than a
/// header is ignored (QuickTime ends some lists with 4 zero bytes).
pub(crate) fn children<'a>(
    mut data: &'a [u8],
    budget: &mut Budget,
) -> Result<Vec<Atom<'a>>, HapError> {
    let mut found = Vec::new();
    while data.len() >= HEADER {
        budget.spend()?;
        let (atom, rest) = split_atom(data)?;
        found.push(atom);
        data = rest;
    }
    Ok(found)
}

/// The first atom of type `kind` directly inside `data`.
pub(crate) fn child<'a>(
    data: &'a [u8],
    kind: &[u8; 4],
    budget: &mut Budget,
) -> Result<Option<Atom<'a>>, HapError> {
    Ok(children(data, budget)?
        .into_iter()
        .find(|atom| &atom.kind == kind))
}

/// Reads the atom at the start of `data`; gives it and what follows.
fn split_atom(data: &[u8]) -> Result<(Atom<'_>, &[u8]), HapError> {
    let (size, kind, header) = header_of(data)?;
    let size = match size {
        Some(size) => usize::try_from(size).map_err(|_| overflowing())?,
        None => data.len(),
    };
    if size < header {
        return Err(HapError::damaged("élément de l'index de taille impossible"));
    }
    let atom = data.get(header..size).ok_or_else(overflowing)?;
    Ok((Atom { kind, body: atom }, &data[size..]))
}

/// Size (`None`: up to the end of the parent), type and header length of
/// the atom whose header starts `data`.
fn header_of(data: &[u8]) -> Result<(Option<u64>, [u8; 4], usize), HapError> {
    let short = |range: std::ops::Range<usize>| data.get(range).ok_or_else(overflowing);
    let size = be_u32(short(0..4)?);
    let kind = to_kind(short(4..8)?);
    match size {
        0 => Ok((None, kind, HEADER)),
        1 => Ok((Some(be_u64(short(8..16)?)), kind, LONG_HEADER)),
        size => Ok((Some(u64::from(size)), kind, HEADER)),
    }
}

/// Steps over the file's top-level atoms and reads the index (`moov`).
pub(crate) fn read_index<R: Read + Seek>(
    source: &mut R,
    file_len: u64,
) -> Result<Vec<u8>, HapError> {
    let mut position = 0u64;
    for count in 0..MAX_TOP_ATOMS {
        if file_len.saturating_sub(position) < HEADER as u64 {
            break;
        }
        let (size, kind, header) = read_header(source, position)?;
        if count == 0 && !FIRST_ATOMS.contains(&&kind) {
            return Err(HapError::NotAMovie);
        }
        let size = size.unwrap_or(file_len - position);
        let end = position.checked_add(size).ok_or_else(overflowing)?;
        if size < header as u64 {
            return Err(HapError::damaged("élément du fichier de taille impossible"));
        }
        if end > file_len {
            return Err(HapError::Truncated);
        }
        if &kind == b"moov" {
            return read_body(source, size - header as u64);
        }
        position = end;
    }
    if position == 0 {
        return Err(HapError::NotAMovie);
    }
    Err(HapError::damaged(
        "l'index des images (« moov ») manque : enregistrement interrompu ?",
    ))
}

/// Reads the header of the top-level atom at `position`; leaves the file
/// at the start of its body.
fn read_header<R: Read + Seek>(
    source: &mut R,
    position: u64,
) -> Result<(Option<u64>, [u8; 4], usize), HapError> {
    source
        .seek(SeekFrom::Start(position))
        .map_err(|e| HapError::io(&e))?;
    let mut header = [0u8; LONG_HEADER];
    source
        .read_exact(&mut header[..HEADER])
        .map_err(|e| HapError::io(&e))?;
    if be_u32(&header[..4]) == 1 {
        source
            .read_exact(&mut header[HEADER..])
            .map_err(|e| HapError::io(&e))?;
    }
    header_of(&header)
}

fn read_body<R: Read>(source: &mut R, len: u64) -> Result<Vec<u8>, HapError> {
    if len > MAX_INDEX_BYTES {
        return Err(HapError::TooLarge(format!(
            "index des images de plus de {} Mo",
            MAX_INDEX_BYTES >> 20
        )));
    }
    let len = usize::try_from(len).map_err(|_| overflowing())?;
    let mut body = vec![0u8; len];
    source.read_exact(&mut body).map_err(|e| HapError::io(&e))?;
    Ok(body)
}

fn overflowing() -> HapError {
    HapError::damaged("un élément de l'index dépasse de son parent")
}

fn to_kind(bytes: &[u8]) -> [u8; 4] {
    let mut kind = [0u8; 4];
    kind.copy_from_slice(&bytes[..4]);
    kind
}

/// Big-endian u32 of the first 4 bytes (callers pass at least 4).
pub(crate) fn be_u32(bytes: &[u8]) -> u32 {
    let mut value = [0u8; 4];
    value.copy_from_slice(&bytes[..4]);
    u32::from_be_bytes(value)
}

/// Big-endian u64 of the first 8 bytes (callers pass at least 8).
pub(crate) fn be_u64(bytes: &[u8]) -> u64 {
    let mut value = [0u8; 8];
    value.copy_from_slice(&bytes[..8]);
    u64::from_be_bytes(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn atom(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = u32::try_from(body.len() + HEADER)
            .unwrap()
            .to_be_bytes()
            .to_vec();
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(body);
        bytes
    }

    #[test]
    fn children_follow_each_other_and_a_short_tail_is_ignored() {
        let mut data = [atom(b"abcd", &[1, 2]), atom(b"efgh", &[])].concat();
        data.extend([0, 0, 0, 0]);
        let found = children(&data, &mut Budget::new(10)).unwrap();
        assert_eq!(
            found,
            vec![
                Atom {
                    kind: *b"abcd",
                    body: &[1, 2]
                },
                Atom {
                    kind: *b"efgh",
                    body: &[]
                }
            ]
        );
        let second = child(&data, b"efgh", &mut Budget::new(10)).unwrap();
        assert_eq!(second.map(|a| a.kind), Some(*b"efgh"));
        assert_eq!(child(&data, b"none", &mut Budget::new(10)).unwrap(), None);
    }

    #[test]
    fn sizes_of_zero_and_one_are_understood() {
        // Size 0: up to the end of the parent.
        let data = [0, 0, 0, 0, b't', b'o', b'e', b'n', 7, 7, 7];
        let found = children(&data, &mut Budget::new(10)).unwrap();
        assert_eq!(found[0].body, &[7, 7, 7]);
        // Size 1: 64-bit size after the type.
        let mut data = vec![0, 0, 0, 1, b'l', b'o', b'n', b'g'];
        data.extend(19u64.to_be_bytes());
        data.extend([1, 2, 3]);
        let found = children(&data, &mut Budget::new(10)).unwrap();
        assert_eq!(found[0].body, &[1, 2, 3]);
    }

    #[test]
    fn an_atom_bigger_than_its_parent_or_smaller_than_its_header_is_refused() {
        let mut data = atom(b"abcd", &[1, 2, 3]);
        data.truncate(data.len() - 1);
        assert!(children(&data, &mut Budget::new(10)).is_err());
        assert!(children(&[0, 0, 0, 4, b'a', b'b', b'c', b'd'], &mut Budget::new(10)).is_err());
        let mut huge = vec![0, 0, 0, 1, b'b', b'i', b'g', b'!'];
        huge.extend(u64::MAX.to_be_bytes());
        assert!(children(&huge, &mut Budget::new(10)).is_err());
    }

    #[test]
    fn the_atom_budget_is_shared_and_bounded() {
        let data = [atom(b"aaaa", &[]), atom(b"bbbb", &[]), atom(b"cccc", &[])].concat();
        let mut budget = Budget::new(4);
        assert!(children(&data, &mut budget).is_ok());
        assert!(matches!(
            children(&data, &mut budget),
            Err(HapError::TooLarge(_))
        ));
    }

    #[test]
    fn the_index_is_found_after_the_data_without_reading_the_data() {
        let file = [
            atom(b"ftyp", b"qt  "),
            atom(b"mdat", &[9; 100]),
            atom(b"moov", &[4, 5]),
        ]
        .concat();
        let len = u64::try_from(file.len()).unwrap();
        assert_eq!(
            read_index(&mut Cursor::new(&file), len).unwrap(),
            vec![4, 5]
        );
    }

    #[test]
    fn a_file_that_does_not_start_like_a_movie_is_not_one() {
        let png = b"\x89PNG\r\n\x1a\n0000000000000000";
        let len = u64::try_from(png.len()).unwrap();
        assert_eq!(
            read_index(&mut Cursor::new(png), len),
            Err(HapError::NotAMovie)
        );
        assert_eq!(
            read_index(&mut Cursor::new(b"abc"), 3),
            Err(HapError::NotAMovie)
        );
        let riff = [b"RIFF".as_slice(), &[0; 12]].concat();
        assert_eq!(
            read_index(&mut Cursor::new(&riff), 16),
            Err(HapError::NotAMovie)
        );
    }

    #[test]
    fn a_movie_cut_short_or_without_index_says_so() {
        let mut file = [atom(b"ftyp", b"qt  "), atom(b"moov", &[1; 20])].concat();
        file.truncate(file.len() - 5);
        let len = u64::try_from(file.len()).unwrap();
        assert_eq!(
            read_index(&mut Cursor::new(&file), len),
            Err(HapError::Truncated)
        );
        let file = [atom(b"ftyp", b"qt  "), atom(b"mdat", &[1; 20])].concat();
        let len = u64::try_from(file.len()).unwrap();
        assert!(matches!(
            read_index(&mut Cursor::new(&file), len),
            Err(HapError::Damaged(_))
        ));
    }

    #[test]
    fn an_index_above_the_limit_is_refused_before_reading_it() {
        let mut file = atom(b"ftyp", b"qt  ");
        file.extend([0, 0, 0, 1]);
        file.extend(b"moov");
        file.extend((MAX_INDEX_BYTES + 17).to_be_bytes());
        // The file claims to be long enough; only the size check stops it.
        let claimed = u64::try_from(file.len()).unwrap() + MAX_INDEX_BYTES + 1;
        let result = read_index(&mut Cursor::new(&file), claimed);
        assert!(matches!(result, Err(HapError::TooLarge(_))), "{result:?}");
    }
}
