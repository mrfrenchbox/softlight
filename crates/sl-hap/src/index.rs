//! The frame index of a HAP track: for every frame, where its bytes are
//! in the file and when it starts. Built once from the track's sample
//! tables (`stsz` sizes, `stts` durations, `stsc` samples per chunk,
//! `stco`/`co64` chunk offsets), every count checked against the bytes
//! that hold it and every frame checked to lie inside the file. Then a
//! frame is found by number or by time without reading the file again
//! (a binary search on the start times).
//!
//! Built by `HapReader::new` on the player's thread; read by the player
//! (any thread, it is plain data) every time it picks a frame.

use std::time::Duration;

use crate::atoms::{be_u32, be_u64};
use crate::container::{ChunkOffsets, Track};
use crate::{HapError, MAX_FRAME_BYTES, MAX_FRAMES};

const NANOS_PER_SECOND: u128 = 1_000_000_000;
/// Bytes of version, flags and entry count before a table's entries.
const TABLE_HEADER: usize = 8;
/// Bytes of version, flags, common size and count at the start of `stsz`.
const SIZES_HEADER: usize = 12;
/// Bytes of one entry: `stts` (count, duration), `stsc` (first chunk,
/// samples per chunk, description), `stsz` (size).
const DURATION_ENTRY: usize = 8;
const RUN_ENTRY: usize = 12;
const SIZE_ENTRY: usize = 4;

/// Where one frame is and when it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FrameEntry {
    offset: u64,
    size: u32,
    start: u64,
}

/// Every frame of a HAP track: location in the file and start time.
/// Cheap to search; clone it to share with another thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameIndex {
    frames: Vec<FrameEntry>,
    timescale: u32,
    end: u64,
}

impl FrameIndex {
    /// Reads the track's tables. `file_len` is the size of the whole file:
    /// a frame past it means the file is truncated.
    pub(crate) fn build(track: &Track<'_>, file_len: u64) -> Result<Self, HapError> {
        let sizes = frame_sizes(track.sizes)?;
        let (starts, end) = frame_starts(track.durations, sizes.len())?;
        let offsets = frame_offsets(track, &sizes)?;
        let mut frames = Vec::with_capacity(sizes.len());
        for ((offset, size), start) in offsets.into_iter().zip(sizes).zip(starts) {
            let frame_end = offset
                .checked_add(u64::from(size))
                .ok_or(HapError::Truncated)?;
            if frame_end > file_len {
                return Err(HapError::Truncated);
            }
            frames.push(FrameEntry {
                offset,
                size,
                start,
            });
        }
        Ok(Self {
            frames,
            timescale: track.timescale,
            end,
        })
    }

    /// Number of frames (at least one).
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Never true for an index built from a file; there for completeness.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Ticks per second of the times below.
    pub fn timescale(&self) -> u32 {
        self.timescale
    }

    /// Length of the video in ticks: the start of the last frame plus its
    /// duration.
    pub fn duration_ticks(&self) -> u64 {
        self.end
    }

    /// Length of the video.
    pub fn duration(&self) -> Duration {
        self.to_duration(self.end)
    }

    /// Start of a frame in ticks.
    pub fn frame_start_ticks(&self, frame: usize) -> Option<u64> {
        self.frames.get(frame).map(|f| f.start)
    }

    /// Start of a frame. `frame_at(frame_start(n))` is always `n`.
    pub fn frame_start(&self, frame: usize) -> Option<Duration> {
        self.frame_start_ticks(frame)
            .map(|ticks| self.to_duration(ticks))
    }

    /// How long a frame stays on screen.
    pub fn frame_duration(&self, frame: usize) -> Option<Duration> {
        let start = self.frame_start_ticks(frame)?;
        let next = self.frame_start_ticks(frame + 1).unwrap_or(self.end);
        Some(self.to_duration(next.saturating_sub(start)))
    }

    /// Bytes of a frame's HAP data in the file.
    pub fn frame_bytes(&self, frame: usize) -> Option<u32> {
        self.frames.get(frame).map(|f| f.size)
    }

    /// The frame on screen at `ticks`: the last one starting at or before
    /// it. Before the start: the first frame; after the end: the last
    /// (looping is the player's business).
    pub fn frame_at_ticks(&self, ticks: u64) -> usize {
        self.frames
            .partition_point(|f| f.start <= ticks)
            .saturating_sub(1)
    }

    /// The frame on screen at `time`, as [`FrameIndex::frame_at_ticks`].
    pub fn frame_at(&self, time: Duration) -> usize {
        let ticks = time.as_nanos() * u128::from(self.timescale) / NANOS_PER_SECOND;
        self.frame_at_ticks(u64::try_from(ticks).unwrap_or(u64::MAX))
    }

    /// Offset and size of a frame's bytes in the file.
    pub(crate) fn location(&self, frame: usize) -> Option<(u64, u32)> {
        self.frames.get(frame).map(|f| (f.offset, f.size))
    }

    /// Ticks to time, rounded up so that the frame found back at that
    /// time is the frame starting at those ticks.
    fn to_duration(&self, ticks: u64) -> Duration {
        let nanos =
            (u128::from(ticks) * NANOS_PER_SECOND).div_ceil(u128::from(self.timescale.max(1)));
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }
}

/// Size of every frame (`stsz`): a common size, or one per frame.
fn frame_sizes(stsz: &[u8]) -> Result<Vec<u32>, HapError> {
    let header = stsz.get(..SIZES_HEADER).ok_or_else(|| cut("stsz"))?;
    let common = be_u32(&header[4..8]);
    let count = usize::try_from(be_u32(&header[8..12])).unwrap_or(usize::MAX);
    if count == 0 {
        return Err(HapError::damaged("la piste HAP n'a aucune image"));
    }
    if count > MAX_FRAMES {
        return Err(HapError::TooLarge(format!("plus de {MAX_FRAMES} images")));
    }
    let sizes: Vec<u32> = if common != 0 {
        vec![common; count]
    } else {
        let table = stsz
            .get(SIZES_HEADER..SIZES_HEADER + count * SIZE_ENTRY)
            .ok_or_else(|| cut("stsz"))?;
        table
            .as_chunks::<SIZE_ENTRY>()
            .0
            .iter()
            .map(|size| u32::from_be_bytes(*size))
            .collect()
    };
    if sizes.iter().any(|&size| size > MAX_FRAME_BYTES) {
        return Err(HapError::TooLarge(format!(
            "une image de plus de {} Mo",
            MAX_FRAME_BYTES >> 20
        )));
    }
    Ok(sizes)
}

/// Start of each of `count` frames, and the end of the last (`stts`:
/// runs of frames of the same duration). A table covering too few frames
/// is continued with its last duration.
fn frame_starts(stts: &[u8], count: usize) -> Result<(Vec<u64>, u64), HapError> {
    let entries = counted_entries(stts, DURATION_ENTRY, "stts")?;
    if entries.is_empty() {
        return Err(cut("stts"));
    }
    let mut starts = Vec::with_capacity(count);
    let (mut time, mut duration) = (0u64, 0u64);
    for entry in entries.as_chunks::<DURATION_ENTRY>().0 {
        let run = usize::try_from(be_u32(&entry[..4])).unwrap_or(usize::MAX);
        duration = u64::from(be_u32(&entry[4..]));
        for _ in 0..run.min(count - starts.len()) {
            starts.push(time);
            time = time.saturating_add(duration);
        }
    }
    while starts.len() < count {
        starts.push(time);
        time = time.saturating_add(duration);
    }
    Ok((starts, time))
}

/// Offset of each frame: chunks (`stco`/`co64`) hold runs of frames one
/// after the other (`stsc`: from which chunk on, how many per chunk).
fn frame_offsets(track: &Track<'_>, sizes: &[u32]) -> Result<Vec<u64>, HapError> {
    let runs = counted_entries(track.samples_per_chunk, RUN_ENTRY, "stsc")?;
    let runs = runs.as_chunks::<RUN_ENTRY>().0;
    let chunks = ChunkTable::new(track.chunk_offsets)?;
    let mut offsets = Vec::with_capacity(sizes.len());
    for (k, run) in runs.iter().enumerate() {
        check_description(track, be_u32(&run[8..12]))?;
        let first = chunk_number(be_u32(&run[..4]))?;
        let next = match runs.get(k + 1) {
            Some(next_run) => chunk_number(be_u32(&next_run[..4]))?,
            None => chunks.len(),
        };
        if next <= first {
            return Err(HapError::damaged("table des morceaux (stsc) en désordre"));
        }
        let per_chunk = usize::try_from(be_u32(&run[4..8])).unwrap_or(usize::MAX);
        for chunk in first..next.min(chunks.len()) {
            let start = chunks.offset(chunk).ok_or_else(|| cut("stco"))?;
            fill_chunk(start, per_chunk, sizes, &mut offsets)?;
            if offsets.len() == sizes.len() {
                return Ok(offsets);
            }
        }
    }
    Err(HapError::damaged(
        "la table des morceaux ne place pas toutes les images",
    ))
}

/// Places up to `per_chunk` frames one after the other from `start`.
fn fill_chunk(
    start: u64,
    per_chunk: usize,
    sizes: &[u32],
    offsets: &mut Vec<u64>,
) -> Result<(), HapError> {
    let mut position = start;
    for &size in sizes.iter().skip(offsets.len()).take(per_chunk) {
        offsets.push(position);
        position = position
            .checked_add(u64::from(size))
            .ok_or(HapError::Truncated)?;
    }
    Ok(())
}

/// A 1-based chunk number of `stsc`, as an index from 0.
fn chunk_number(first_chunk: u32) -> Result<usize, HapError> {
    let number = usize::try_from(first_chunk).unwrap_or(usize::MAX);
    number
        .checked_sub(1)
        .ok_or_else(|| HapError::damaged("numéro de morceau nul"))
}

/// Frames must use a sample description of the track's HAP flavour.
fn check_description(track: &Track<'_>, number: u32) -> Result<(), HapError> {
    let index = usize::try_from(number).ok().and_then(|n| n.checked_sub(1));
    match index.and_then(|i| track.descriptions.get(i)) {
        Some(code) if *code == track.codec.fourcc() => Ok(()),
        Some(_) => Err(HapError::Unsupported(
            "une piste qui mélange plusieurs formats".to_owned(),
        )),
        None => Err(HapError::damaged("description d'images introuvable")),
    }
}

/// The chunk offsets of `stco` (32 bits) or `co64` (64 bits), read on
/// demand: a table of millions of chunks costs no memory.
struct ChunkTable<'a> {
    entries: &'a [u8],
    width: usize,
}

impl<'a> ChunkTable<'a> {
    fn new(offsets: ChunkOffsets<'a>) -> Result<Self, HapError> {
        let (entries, width) = match offsets {
            ChunkOffsets::Short(table) => (counted_entries(table, 4, "stco")?, 4),
            ChunkOffsets::Long(table) => (counted_entries(table, 8, "co64")?, 8),
        };
        Ok(Self { entries, width })
    }

    fn len(&self) -> usize {
        self.entries.len() / self.width
    }

    fn offset(&self, chunk: usize) -> Option<u64> {
        let bytes = self
            .entries
            .get(chunk * self.width..(chunk + 1) * self.width)?;
        Some(if self.width == 4 {
            u64::from(be_u32(bytes))
        } else {
            be_u64(bytes)
        })
    }
}

/// The entries of a table that starts with version, flags and a count,
/// checked to be all there.
fn counted_entries<'a>(table: &'a [u8], entry: usize, name: &str) -> Result<&'a [u8], HapError> {
    let count = table
        .get(4..TABLE_HEADER)
        .map(be_u32)
        .ok_or_else(|| cut(name))?;
    let len = usize::try_from(count)
        .ok()
        .and_then(|n| n.checked_mul(entry))
        .ok_or_else(|| cut(name))?;
    let end = TABLE_HEADER.checked_add(len).ok_or_else(|| cut(name))?;
    table.get(TABLE_HEADER..end).ok_or_else(|| cut(name))
}

fn cut(table: &str) -> HapError {
    HapError::Damaged(format!("la table « {table} » de la piste HAP est coupée"))
}

#[cfg(test)]
#[path = "index/tests.rs"]
mod tests;
