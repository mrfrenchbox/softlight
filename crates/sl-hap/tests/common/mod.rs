//! Shared by the integration tests of sl-hap: the committed clips
//! (`tests/data`, made by `make-clips.ps1`), and small movies and HAP
//! frames built in memory for what ffmpeg cannot encode (HAP Q Alpha,
//! HAP Alpha seule, HAP R) or for layouts it does not write.

// Test code: clippy then allows unwrap and panic, as in unit tests.
#![cfg(test)]
// Each test file uses only some of these helpers.
#![allow(dead_code)]

use std::path::PathBuf;

/// A committed test file.
pub fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

pub fn read_data(name: &str) -> Vec<u8> {
    std::fs::read(data(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// A HAP section with the short header.
pub fn section(kind: u8, body: &[u8]) -> Vec<u8> {
    let size = u32::try_from(body.len()).unwrap();
    assert!(size < 1 << 24);
    let mut bytes = size.to_le_bytes()[..3].to_vec();
    bytes.push(kind);
    bytes.extend_from_slice(body);
    bytes
}

fn atom(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut bytes = u32::try_from(body.len() + 8)
        .unwrap()
        .to_be_bytes()
        .to_vec();
    bytes.extend_from_slice(kind);
    bytes.extend_from_slice(body);
    bytes
}

/// A counted table: version and flags, entry count, values.
fn table(count: usize, values: &[u32]) -> Vec<u8> {
    let mut bytes = vec![0, 0, 0, 0];
    bytes.extend(u32::try_from(count).unwrap().to_be_bytes());
    values.iter().for_each(|v| bytes.extend(v.to_be_bytes()));
    bytes
}

/// How a built movie lays out its frames.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    /// `ftyp` brand: `qt  ` for QuickTime, `isom` for ISO MP4.
    pub brand: [u8; 4],
    /// 64-bit chunk offsets (`co64`) instead of 32-bit ones.
    pub long_offsets: bool,
    /// Frames per chunk (the last chunk may hold fewer).
    pub per_chunk: usize,
    /// Ticks per second, and ticks per frame.
    pub timescale: u32,
    pub frame_ticks: u32,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            brand: *b"qt  ",
            long_offsets: false,
            per_chunk: 1,
            timescale: 600,
            frame_ticks: 20,
        }
    }
}

/// A movie with one video track of sample description `code`, holding
/// `frames` (each frame's HAP bytes) in its `mdat`, index at the end.
pub fn movie(
    code: &[u8; 4],
    width: u16,
    height: u16,
    frames: &[Vec<u8>],
    layout: Layout,
) -> Vec<u8> {
    let ftyp = atom(
        b"ftyp",
        &[&layout.brand[..], &[0, 0, 2, 0], &layout.brand[..]].concat(),
    );
    let mdat = atom(b"mdat", &frames.concat());
    let first = u64::try_from(ftyp.len() + 8).unwrap();
    let moov = atom(
        b"moov",
        &atom(b"trak", &media(code, width, height, frames, first, layout)),
    );
    [ftyp, mdat, moov].concat()
}

fn media(
    code: &[u8; 4],
    width: u16,
    height: u16,
    frames: &[Vec<u8>],
    first: u64,
    layout: Layout,
) -> Vec<u8> {
    let mut mdhd = vec![0u8; 24];
    mdhd[12..16].copy_from_slice(&layout.timescale.to_be_bytes());
    let hdlr = atom(b"hdlr", &[&[0u8; 8][..], b"vide", &[0u8; 12]].concat());
    let stbl = sample_table(code, width, height, frames, first, layout);
    atom(
        b"mdia",
        &[
            atom(b"mdhd", &mdhd),
            hdlr,
            atom(b"minf", &atom(b"stbl", &stbl)),
        ]
        .concat(),
    )
}

fn sample_table(
    code: &[u8; 4],
    width: u16,
    height: u16,
    frames: &[Vec<u8>],
    first: u64,
    layout: Layout,
) -> Vec<u8> {
    let mut entry = vec![0u8; 70];
    entry[7] = 1;
    entry[24..26].copy_from_slice(&width.to_be_bytes());
    entry[26..28].copy_from_slice(&height.to_be_bytes());
    let stsd = atom(b"stsd", &[table(1, &[]), atom(code, &entry)].concat());
    let count = frames.len();
    let stts = atom(
        b"stts",
        &table(1, &[u32::try_from(count).unwrap(), layout.frame_ticks]),
    );
    let per_chunk = u32::try_from(layout.per_chunk).unwrap();
    let stsc = atom(b"stsc", &table(1, &[1, per_chunk, 1]));
    let sizes: Vec<u32> = frames
        .iter()
        .map(|f| u32::try_from(f.len()).unwrap())
        .collect();
    let stsz = atom(b"stsz", &[vec![0u8; 4], table(count, &sizes)].concat());
    [stsd, stts, stsc, stsz, chunk_offsets(frames, first, layout)].concat()
}

fn chunk_offsets(frames: &[Vec<u8>], first: u64, layout: Layout) -> Vec<u8> {
    let mut offsets = Vec::new();
    let mut position = first;
    for chunk in frames.chunks(layout.per_chunk) {
        offsets.push(position);
        position += chunk
            .iter()
            .map(|f| u64::try_from(f.len()).unwrap())
            .sum::<u64>();
    }
    if layout.long_offsets {
        let mut body = table(offsets.len(), &[]);
        offsets.iter().for_each(|o| body.extend(o.to_be_bytes()));
        atom(b"co64", &body)
    } else {
        let short: Vec<u32> = offsets.iter().map(|o| u32::try_from(*o).unwrap()).collect();
        atom(b"stco", &table(short.len(), &short))
    }
}

/// How far two RGBA pictures are apart: the largest difference on one
/// channel, and the mean difference over all channels.
#[derive(Debug, Clone, Copy)]
pub struct Distance {
    pub max: u8,
    pub mean: f64,
}

pub fn distance(a: &[u8], b: &[u8]) -> Distance {
    assert_eq!(a.len(), b.len(), "same picture size");
    let diffs = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y));
    let (max, sum) = diffs.fold((0u8, 0u64), |(max, sum), d| {
        (max.max(d), sum + u64::from(d))
    });
    Distance {
        max,
        mean: sum as f64 / a.len() as f64,
    }
}
