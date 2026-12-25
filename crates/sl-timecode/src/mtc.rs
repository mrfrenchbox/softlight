//! MIDI timecode. While the sender plays, each frame number comes in eight
//! small messages (« quarter frames », four a frame): it is known every two
//! frames. When it is stopped or sent elsewhere, one long message gives the
//! whole number at once.
//!
//! One `QuarterFrames` per input port, on its callback's thread. It never
//! allocates.

use crate::{Rate, Reading, Timecode};

/// Frames gone by when the last of the eight pieces comes: the number is
/// that of the frame begun with the first.
const OLD_BY_THE_LAST: f64 = 1.75;

/// The pieces of a number received so far.
#[derive(Debug, Clone, Default)]
pub struct QuarterFrames {
    pieces: [u8; 8],
    /// How many came in order, from the first.
    count: u8,
}

impl QuarterFrames {
    /// The data byte of a quarter frame; the timecode once whole. Pieces
    /// out of order (a message lost, a tape wound back) begin again.
    pub fn take(&mut self, data: u8) -> Option<Reading> {
        let piece = (data >> 4) & 0x07;
        if piece != self.count {
            self.count = 0;
            if piece != 0 {
                return None;
            }
        }
        *self.pieces.get_mut(usize::from(piece))? = data & 0x0F;
        self.count += 1;
        if self.count < 8 {
            return None;
        }
        self.count = 0;
        let [f0, f1, s0, s1, m0, m1, h0, h1] = self.pieces;
        let two = |low: u8, high: u8| low | (high << 4);
        let time = (two(h0, h1 & 1), two(m0, m1 & 3), two(s0, s1 & 3), two(f0, f1 & 1));
        let timecode = Timecode::new(time, Rate::from_code((h1 >> 1) & 3)?)?;
        Some(Reading::begun(timecode, OLD_BY_THE_LAST))
    }
}

/// The timecode of a system-exclusive message (`F0` to `F7`), if it is a
/// « full frame ».
#[must_use]
pub fn full_frame(message: &[u8]) -> Option<Reading> {
    let [0xF0, 0x7F, _device, 0x01, 0x01, hours, minutes, seconds, frames, 0xF7] = message else { return None };
    let timecode = Timecode::new((hours & 0x1F, *minutes, *seconds, *frames), Rate::from_code((hours >> 5) & 3)?)?;
    Some(Reading::begun(timecode, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The eight data bytes of a number.
    fn pieces((h, m, s, f): (u8, u8, u8, u8), code: u8) -> [u8; 8] {
        let halves = [f & 15, f >> 4, s & 15, s >> 4, m & 15, m >> 4, h & 15, (h >> 4) | (code << 1)];
        std::array::from_fn(|i| halves[i] | (u8::try_from(i).unwrap() << 4))
    }

    #[test]
    fn eight_pieces_make_a_timecode_two_frames_old() {
        let mut frames = QuarterFrames::default();
        let read: Vec<_> = pieces((21, 47, 39, 23), 1).into_iter().map(|p| frames.take(p)).collect();
        assert!(read[..7].iter().all(Option::is_none));
        let reading = read[7].unwrap();
        assert_eq!(reading.timecode.to_string(), "21:47:39:23");
        assert!((reading.seconds - reading.timecode.in_seconds() - 1.75 / 25.0).abs() < 1e-9);
    }

    #[test]
    fn a_piece_lost_waits_for_the_next_number() {
        let mut frames = QuarterFrames::default();
        let first = pieces((1, 0, 0, 0), 3);
        assert!(first.into_iter().enumerate().filter(|(i, _)| *i != 3).all(|(_, p)| frames.take(p).is_none()));
        assert!(pieces((1, 0, 0, 2), 3).into_iter().any(|p| frames.take(p).is_some()));
        // Wound back: the pieces come the other way round.
        assert!(pieces((1, 0, 0, 0), 3).into_iter().rev().all(|p| frames.take(p).is_none()));
    }

    #[test]
    fn a_long_message_gives_the_place_at_once() {
        let reading = full_frame(&[0xF0, 0x7F, 0x7F, 0x01, 0x01, 0b0010_0001, 2, 3, 4, 0xF7]).unwrap();
        assert_eq!((reading.timecode.to_string().as_str(), reading.timecode.rate()), ("01:02:03:04", Rate::F25));
        assert_eq!(full_frame(&[0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7]), None);
        assert_eq!(full_frame(&[0xF0, 0x7F, 0x7F, 0x01, 0x01, 0x21, 99, 3, 4, 0xF7]), None);
    }
}
