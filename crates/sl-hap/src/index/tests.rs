//! Tests of `index.rs` on sample tables written by hand.

use super::*;
use crate::codec::Codec;

/// A counted table: version and flags, entry count, then the values.
fn table(entries: &[&[u32]]) -> Vec<u8> {
    let mut bytes = vec![0, 0, 0, 0];
    bytes.extend(u32::try_from(entries.len()).unwrap().to_be_bytes());
    for value in entries.iter().flat_map(|e| e.iter()) {
        bytes.extend(value.to_be_bytes());
    }
    bytes
}

/// An `stsz` body with one size per frame.
fn sizes(each: &[u32]) -> Vec<u8> {
    let mut bytes = vec![0; 8];
    bytes.extend(u32::try_from(each.len()).unwrap().to_be_bytes());
    each.iter().for_each(|s| bytes.extend(s.to_be_bytes()));
    bytes
}

/// An `stsz` body with one common size.
fn common_size(size: u32, count: u32) -> Vec<u8> {
    let mut bytes = vec![0; 4];
    bytes.extend(size.to_be_bytes());
    bytes.extend(count.to_be_bytes());
    bytes
}

struct Tables {
    stts: Vec<u8>,
    stsc: Vec<u8>,
    stsz: Vec<u8>,
    stco: Vec<u8>,
    long: bool,
    timescale: u32,
}

impl Tables {
    /// Four frames, one per chunk, as ffmpeg writes them.
    fn ffmpeg_like() -> Self {
        Self {
            stts: table(&[&[2, 60], &[1, 120], &[1, 60]]),
            stsc: table(&[&[1, 1, 1]]),
            stsz: sizes(&[609, 637, 622, 599]),
            stco: table(&[&[36], &[645], &[1282], &[1904]]),
            long: false,
            timescale: 600,
        }
    }

    fn build(&self, file_len: u64) -> Result<FrameIndex, HapError> {
        let track = Track {
            codec: Codec::Hap,
            width: 64,
            height: 48,
            timescale: self.timescale,
            descriptions: vec![*b"Hap1", *b"avc1"],
            durations: &self.stts,
            samples_per_chunk: &self.stsc,
            sizes: &self.stsz,
            edit_list_ignored: false,
            chunk_offsets: if self.long {
                ChunkOffsets::Long(&self.stco)
            } else {
                ChunkOffsets::Short(&self.stco)
            },
        };
        FrameIndex::build(&track, file_len)
    }
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

#[test]
fn one_frame_per_chunk_gives_offsets_sizes_and_times() {
    let index = Tables::ffmpeg_like().build(2503).unwrap();
    assert_eq!(index.len(), 4);
    assert!(!index.is_empty());
    assert_eq!(index.location(0), Some((36, 609)));
    assert_eq!(index.location(3), Some((1904, 599)));
    assert_eq!(index.location(4), None);
    assert_eq!(index.frame_bytes(1), Some(637));
    let starts: Vec<u64> = (0..4)
        .map(|i| index.frame_start_ticks(i).unwrap())
        .collect();
    assert_eq!(starts, vec![0, 60, 120, 240]);
    assert_eq!(index.frame_start(3), Some(ms(400)));
    assert_eq!(index.frame_duration(2), Some(ms(200)));
    assert_eq!(index.frame_duration(3), Some(ms(100)));
    assert_eq!((index.duration_ticks(), index.duration()), (300, ms(500)));
    assert_eq!(index.timescale(), 600);
}

#[test]
fn a_time_gives_the_frame_on_screen_then() {
    let index = Tables::ffmpeg_like().build(2503).unwrap();
    let found: Vec<usize> = [0, 99, 100, 150, 239, 399, 400, 499, 500, 60_000]
        .into_iter()
        .map(|t| index.frame_at(ms(t)))
        .collect();
    assert_eq!(found, vec![0, 0, 1, 1, 2, 2, 3, 3, 3, 3]);
    assert_eq!(index.frame_at_ticks(119), 1);
}

#[test]
fn frame_starts_find_their_frame_back_at_awkward_rates() {
    // Ticks per second and per frame: 29.97 images/s, a prime scale, the
    // finest scale allowed, and frames of years on the coarsest scale.
    let rates = [
        (30_000, 1001),
        (999_999_937, 7),
        (1_000_000_000, 1),
        (1, u32::MAX),
        (3, 1),
    ];
    for (timescale, duration) in rates {
        let mut tables = Tables::ffmpeg_like();
        tables.timescale = timescale;
        tables.stts = table(&[&[4, duration]]);
        let index = tables.build(2503).unwrap();
        for frame in 0..4 {
            let start = index.frame_start(frame).unwrap();
            assert_eq!(index.frame_at(start), frame, "{timescale} {duration}");
        }
    }
}

#[test]
fn a_video_whose_frames_have_no_duration_still_plays() {
    let mut tables = Tables::ffmpeg_like();
    tables.stts = table(&[&[4, 0]]);
    let index = tables.build(2503).unwrap();
    let starts: Vec<u64> = (0..4)
        .map(|i| index.frame_start_ticks(i).unwrap())
        .collect();
    assert_eq!(starts, vec![0, 1, 2, 3]);
    assert_eq!(index.duration_ticks(), 4);
    for frame in 0..4 {
        assert_eq!(index.frame_at(index.frame_start(frame).unwrap()), frame);
    }
}

#[test]
fn a_frame_without_duration_takes_the_average_of_the_others() {
    let mut tables = Tables::ffmpeg_like();
    tables.stts = table(&[&[2, 60], &[1, 0], &[1, 121]]);
    let index = tables.build(2503).unwrap();
    let starts: Vec<u64> = (0..4)
        .map(|i| index.frame_start_ticks(i).unwrap())
        .collect();
    // (60 + 60 + 121) / 3, to the nearest tick: 80.
    assert_eq!(starts, vec![0, 60, 120, 200]);
    assert_eq!(index.duration_ticks(), 321);
    // Some encoders write the last frame without a duration.
    tables.stts = table(&[&[3, 60], &[1, 0]]);
    let index = tables.build(2503).unwrap();
    assert_eq!(index.duration_ticks(), 240);
    assert_eq!(index.frame_at(ms(350)), 3);
    // The frames beyond the table continue it, so they count as without
    // duration too; the durations of frames that do not exist are not used.
    tables.stts = table(&[&[1, 50], &[1, 0]]);
    assert_eq!(tables.build(2503).unwrap().duration_ticks(), 200);
    tables.stts = table(&[&[3, 10], &[1, 0], &[9, 9000]]);
    assert_eq!(tables.build(2503).unwrap().duration_ticks(), 40);
}
#[test]
fn chunks_holding_several_frames_place_them_one_after_the_other() {
    let tables = Tables {
        // Chunks 1 and 2 hold 3 frames, chunks 3 and 4 one frame.
        stsc: table(&[&[1, 3, 1], &[3, 1, 1]]),
        stsz: sizes(&[10, 20, 30, 40, 50, 60, 70, 80]),
        stco: table(&[&[100], &[1000], &[2000], &[3000]]),
        stts: table(&[&[8, 1]]),
        long: false,
        timescale: 25,
    };
    let index = tables.build(4000).unwrap();
    let offsets: Vec<u64> = (0..8).map(|i| index.location(i).unwrap().0).collect();
    assert_eq!(offsets, vec![100, 110, 130, 1000, 1040, 1090, 2000, 3000]);
}

#[test]
fn a_common_size_and_64_bit_offsets_are_read() {
    let mut stco = vec![0, 0, 0, 0, 0, 0, 0, 2];
    stco.extend((5u64 << 32).to_be_bytes());
    stco.extend(((5u64 << 32) + 500).to_be_bytes());
    let tables = Tables {
        stsz: common_size(500, 2),
        stco,
        long: true,
        stts: table(&[&[2, 1]]),
        stsc: table(&[&[1, 1, 1]]),
        timescale: 30,
    };
    let index = tables.build(6u64 << 32).unwrap();
    assert_eq!(index.location(1), Some(((5u64 << 32) + 500, 500)));
}

#[test]
fn frames_past_the_end_of_the_file_are_left_out_and_counted() {
    let whole = Tables::ffmpeg_like().build(2503).unwrap();
    assert_eq!((whole.len(), whole.missing_frames()), (4, 0));
    // One byte short: the last frame is lost, and the video ends where it
    // would have started.
    let index = Tables::ffmpeg_like().build(2502).unwrap();
    assert_eq!((index.len(), index.missing_frames()), (3, 1));
    assert_eq!((index.duration_ticks(), index.duration()), (240, ms(400)));
    assert_eq!(index.frame_duration(2), Some(ms(200)));
    assert_eq!(index.frame_at(ms(450)), 2);
    assert_eq!(index.location(3), None);
    let index = Tables::ffmpeg_like().build(645).unwrap();
    assert_eq!((index.len(), index.missing_frames()), (1, 3));
}

#[test]
fn a_file_with_no_whole_frame_left_is_refused() {
    assert_eq!(Tables::ffmpeg_like().build(644), Err(HapError::Truncated));
}

#[test]
fn everything_after_the_first_frame_past_the_end_is_left_out() {
    // The second frame points far past the end; the others are inside.
    let mut tables = Tables::ffmpeg_like();
    tables.stco = table(&[&[36], &[u32::MAX], &[1282], &[1904]]);
    let index = tables.build(2503).unwrap();
    assert_eq!((index.len(), index.missing_frames()), (1, 3));
    // Places that overflow are past the end too: in the first frame (609
    // bytes), or only in the next one.
    for before_overflow in [100, 700] {
        let mut stco = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stco.extend((u64::MAX - before_overflow).to_be_bytes());
        tables.stco = stco;
        tables.long = true;
        tables.stsc = table(&[&[1, 4, 1]]);
        assert_eq!(tables.build(2503), Err(HapError::Truncated));
    }
}
#[test]
fn frame_counts_and_sizes_are_bounded() {
    let mut tables = Tables::ffmpeg_like();
    tables.stsz = common_size(10, u32::MAX);
    assert!(matches!(tables.build(u64::MAX), Err(HapError::TooLarge(_))));
    tables.stsz = common_size(10, 0);
    assert!(matches!(tables.build(u64::MAX), Err(HapError::Damaged(_))));
    tables.stsz = common_size(MAX_FRAME_BYTES + 1, 4);
    assert!(matches!(tables.build(u64::MAX), Err(HapError::TooLarge(_))));
    // A count of frames whose sizes are not all there.
    let mut cut_sizes = sizes(&[1, 2, 3, 4]);
    cut_sizes.truncate(cut_sizes.len() - 1);
    tables.stsz = cut_sizes;
    assert!(matches!(tables.build(u64::MAX), Err(HapError::Damaged(_))));
}

#[test]
fn durations_covering_too_few_frames_are_continued() {
    let mut tables = Tables::ffmpeg_like();
    tables.stts = table(&[&[1, 50], &[u32::MAX, 10]]);
    let index = tables.build(2503).unwrap();
    assert_eq!(index.frame_start_ticks(3), Some(70));
    tables.stts = table(&[&[2, 50]]);
    let index = tables.build(2503).unwrap();
    assert_eq!(
        (index.frame_start_ticks(3), index.duration_ticks()),
        (Some(150), 200)
    );
    tables.stts = table(&[]);
    assert!(tables.build(2503).is_err());
}

#[test]
fn broken_chunk_tables_are_damaged() {
    let mut tables = Tables::ffmpeg_like();
    // Runs that do not place every frame.
    tables.stsc = table(&[&[1, 1, 1]]);
    tables.stco = table(&[&[36], &[645]]);
    assert!(matches!(tables.build(2503), Err(HapError::Damaged(_))));
    // Runs out of order, or starting at chunk 0.
    tables.stco = table(&[&[36], &[645], &[1282], &[1904]]);
    tables.stsc = table(&[&[1, 1, 1], &[3, 1, 1], &[2, 1, 1]]);
    assert!(matches!(tables.build(2503), Err(HapError::Damaged(_))));
    tables.stsc = table(&[&[0, 1, 1]]);
    assert!(matches!(tables.build(2503), Err(HapError::Damaged(_))));
    // A count of chunks far above the bytes of the table.
    tables.stsc = table(&[&[1, 1, 1]]);
    tables.stco = vec![0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
    assert!(matches!(tables.build(2503), Err(HapError::Damaged(_))));
}

#[test]
fn the_chunk_runs_must_start_at_the_first_chunk() {
    let mut tables = Tables::ffmpeg_like();
    tables.stsc = table(&[&[2, 2, 1]]);
    let error = tables.build(2503).unwrap_err();
    assert!(matches!(error, HapError::Damaged(_)), "{error}");
    assert!(error.to_string().contains("premier morceau"), "{error}");
}

#[test]
fn a_chunk_run_past_the_chunk_table_says_so() {
    let mut tables = Tables::ffmpeg_like();
    tables.stco = table(&[&[36], &[645]]);
    tables.stsc = table(&[&[1, 1, 1], &[3, 1, 1]]);
    let error = tables.build(2503).unwrap_err();
    assert!(matches!(error, HapError::Damaged(_)), "{error}");
    assert!(error.to_string().contains("n'existe pas"), "{error}");
    // Harmless when every frame is already placed.
    tables = Tables::ffmpeg_like();
    tables.stsc = table(&[&[1, 1, 1], &[9, 1, 1]]);
    assert_eq!(tables.build(2503).unwrap().len(), 4);
}
#[test]
fn frames_must_use_a_hap_description_of_the_track() {
    let mut tables = Tables::ffmpeg_like();
    tables.stsc = table(&[&[1, 1, 2]]);
    assert!(matches!(
        tables.build(2503),
        Err(HapError::Unsupported { .. })
    ));
    tables.stsc = table(&[&[1, 1, 3]]);
    assert!(matches!(tables.build(2503), Err(HapError::Damaged(_))));
    tables.stsc = table(&[&[1, 1, 0]]);
    assert!(matches!(tables.build(2503), Err(HapError::Damaged(_))));
}
