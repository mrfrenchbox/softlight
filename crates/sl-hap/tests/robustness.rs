//! sl-hap on damaged and hostile files: random bytes, clips cut at every
//! length, clips with flipped bytes, sizes and counts that lie. Every one
//! must give a frame or an error worded in French, never a panic. A panic
//! fails the test by itself; the random sequences are fixed, so a failure
//! can be run again.

#![cfg(test)]

mod common;

use std::io::Cursor;

use common::{Layout, movie, read_data, section};
use sl_hap::{Codec, HapError, HapReader, decode_frame};

/// Committed clips covering the flavours and layouts, small enough to be
/// cut everywhere.
const CLIPS: [&str; 6] = [
    "hap-none.mov",
    "hap-chunks.mov",
    "hap-faststart.mov",
    "hap-isom.mp4",
    "hap-alpha-chunks.mov",
    "hap-q.mov",
];

/// A small generator of pseudo-random numbers (xorshift), always the same
/// sequence for the same seed.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number from 0 to `limit` - 1.
    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(limit).unwrap()).unwrap()
    }

    fn byte(&mut self) -> u8 {
        self.next().to_le_bytes()[3]
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.byte()).collect()
    }
}

/// Opens `bytes` and reads every frame, as GPU textures and as pixels.
/// Gives the error of the opening, or how many frames could be read.
fn read_all(bytes: &[u8]) -> Result<usize, HapError> {
    let mut video = HapReader::new(Cursor::new(bytes))?;
    let mut readable = 0;
    for i in 0..video.info().frame_count.min(16) {
        match video.read_frame(i) {
            Ok(frame) => {
                let pixels = usize::try_from(frame.width() * frame.height()).unwrap();
                assert_eq!(frame.to_rgba().len(), pixels * 4);
                readable += 1;
            }
            Err(error) => check_wording(&error),
        }
    }
    Ok(readable)
}

/// The text starts as one of the crate's French messages.
fn check_wording(error: &HapError) {
    let text = error.to_string();
    let starts = [
        "lecture de la vidéo impossible",
        "ce fichier",
        "cette vidéo n'est pas en HAP",
        "taille d'image non prise en charge",
        "vidéo trop grande",
        "fichier vidéo abîmé",
        "fichier vidéo incomplet",
        "image n°",
        "image HAP illisible",
    ];
    let known = starts.iter().any(|s| text.starts_with(s)) || text.ends_with("pas pris en charge");
    assert!(known, "{text}");
}

#[test]
fn random_bytes_are_never_a_movie_and_never_panic() {
    let mut random = Random(0x5EED_0001);
    for round in 0..3000 {
        let len = random.below(600);
        let mut bytes = random.bytes(len);
        // Half of them start like a movie, to get past the first check.
        if round % 2 == 0 {
            bytes.splice(0..0, [0, 0, 0, 8, b'f', b't', b'y', b'p']);
        }
        let error = read_all(&bytes).unwrap_err();
        check_wording(&error);
    }
}

#[test]
fn random_frames_never_panic() {
    let mut random = Random(0x5EED_0002);
    for round in 0..20_000 {
        let len = random.below(200);
        let mut packet = random.bytes(len);
        // Most of them start with a believable section, to go deeper.
        if round % 4 != 0 && len > 8 {
            let size = u32::try_from(len - 4).unwrap().to_le_bytes();
            let kinds = [
                0xAB, 0xBB, 0xCB, 0xAE, 0xBE, 0xCE, 0xBF, 0xCF, 0xA1, 0xB1, 0xC1, 0xAC, 0xCC, 0x0D,
            ];
            packet[..3].copy_from_slice(&size[..3]);
            packet[3] = kinds[random.below(kinds.len())];
        }
        for codec in Codec::ALL {
            let width = u32::from(random.byte() % 32);
            let height = u32::from(random.byte() % 32);
            match decode_frame(&packet, codec, width, height) {
                Ok(frame) => assert!(!frame.to_rgba().is_empty()),
                Err(error) => check_wording(&error),
            }
        }
    }
}

#[test]
fn a_clip_cut_anywhere_plays_up_to_the_cut_or_says_why_not() {
    for name in CLIPS {
        let whole = read_data(name);
        assert_eq!(read_all(&whole), Ok(4), "{name}");
        let mut partial = 0;
        for len in 0..whole.len() {
            match HapReader::new(Cursor::new(&whole[..len])) {
                Ok(video) => {
                    let info = video.info();
                    assert!(info.missing_frames > 0, "{name} cut at {len}");
                    assert_eq!(info.frame_count + info.missing_frames, 4);
                    assert_eq!(read_all(&whole[..len]), Ok(info.frame_count));
                    partial += 1;
                }
                Err(error) => {
                    check_wording(&error);
                    // Past the first atom, a cut movie is named as such
                    // (or, with the index not reached, as missing it).
                    let named = len < 64 || !error.wants_ffmpeg();
                    assert!(named, "{name} cut at {len}: {error}");
                }
            }
        }
        // Only a clip whose index comes first can be played in part.
        assert_eq!(partial > 0, name == "hap-faststart.mov", "{name}");
    }
}
#[test]
fn clips_with_flipped_bytes_never_panic() {
    let mut random = Random(0x5EED_0003);
    for name in CLIPS {
        let whole = read_data(name);
        for _ in 0..1500 {
            let mut bytes = whole.clone();
            for _ in 0..=random.below(8) {
                let at = random.below(bytes.len());
                bytes[at] = random.byte();
            }
            if let Err(error) = read_all(&bytes) {
                check_wording(&error);
            }
        }
    }
}

#[test]
fn an_index_with_flipped_bytes_never_panics() {
    // Everything after the data (`moov` is last) is the index: all the
    // flips land in the sizes, counts and tables.
    let mut random = Random(0x5EED_0004);
    let whole = read_data("hap-chunks.mov");
    let moov = whole.windows(4).rposition(|w| w == b"moov").unwrap() - 4;
    for _ in 0..20_000 {
        let mut bytes = whole.clone();
        for _ in 0..=random.below(4) {
            let at = moov + random.below(bytes.len() - moov);
            // Bytes that make extreme sizes, half of the time.
            bytes[at] = if random.below(2) == 0 {
                [0, 1, 0x7F, 0x80, 0xFF][random.below(5)]
            } else {
                random.byte()
            };
        }
        if let Err(error) = read_all(&bytes) {
            check_wording(&error);
        }
    }
}

#[test]
fn frames_with_flipped_bytes_never_panic() {
    let mut random = Random(0x5EED_0005);
    for name in [
        "hap-snappy.mov",
        "hap-chunks.mov",
        "hap-alpha-chunks.mov",
        "hap-q.mov",
    ] {
        let mut video = HapReader::open(common::data(name)).unwrap();
        let codec = video.info().codec;
        let whole = video.read_packet(1).unwrap().to_vec();
        for _ in 0..4000 {
            let mut packet = whole.clone();
            for _ in 0..=random.below(4) {
                let at = random.below(packet.len());
                packet[at] = random.byte();
            }
            packet.truncate(packet.len() - random.below(3));
            match decode_frame(&packet, codec, 64, 48) {
                Ok(frame) => assert_eq!(frame.to_rgba().len(), 64 * 48 * 4),
                Err(error) => check_wording(&error),
            }
        }
    }
}

#[test]
fn a_tiny_movie_claiming_a_huge_picture_is_refused_frame_by_frame() {
    // 8192 x 8192 is within the limits: the movie opens, but its frame is
    // a few bytes.
    let frame = section(0xBE, &[0x80, 0x80, 0x80, 0x20, 0, 0]);
    let bytes = movie(b"Hap5", 8192, 8192, &[frame], Layout::default());
    assert_eq!(read_all(&bytes), Ok(0));
}

#[test]
fn a_movie_with_no_size_at_all_is_refused() {
    let bytes = movie(b"Hap1", 0, 0, &[vec![0; 8]], Layout::default());
    let error = read_all(&bytes).unwrap_err();
    assert_eq!(
        error,
        HapError::BadSize {
            width: 0,
            height: 0
        }
    );
}
