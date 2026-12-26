//! The sound of a timecode (SMPTE LTC): a square wave that changes sides
//! at each bit, and once more in the middle of a 1. Eighty bits make a
//! frame, the last sixteen always the same, so that it is known where a
//! frame ends.
//!
//! `Decoder` takes samples as they come, on the caller's thread, and gives
//! each whole frame with the place of its end among the samples. It follows
//! the sender's speed, takes any loudness and either polarity, and simply
//! gives nothing when what it hears is no timecode. Played backwards, it
//! gives nothing either.

use crate::{Rate, Timecode};

/// Bits of a frame.
const BITS: f64 = 80.0;
/// The last sixteen bits of a frame, the first one highest.
const SYNC: u128 = 0b0011_1111_1111_1101;
/// Bits a second in the middle of what is sent (24 to 30 frames).
const USUAL_BITS: f64 = 2_160.0;
/// The bit's length may be this far from the usual one.
const SPEEDS: std::ops::RangeInclusive<f64> = 0.7..=1.45;
/// How much each bit counts in the length expected of the next.
const SMOOTHING: f64 = 0.05;
/// Below this, sound is silence.
const FAINT: f32 = 0.003;
/// The wave has changed sides past this part of its loudness.
const PAST: f32 = 0.2;
/// Seconds in which the loudness kept falls by two thirds.
const FORGETS: f32 = 0.05;

/// A frame heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub timecode: Timecode,
    /// The samples heard when it ended, since the decoder was made.
    pub ended_at: u64,
}

/// Reads LTC (see the module's header).
#[derive(Debug, Clone)]
pub struct Decoder {
    /// Samples a second.
    rate: f64,
    heard: u64,
    /// The loudness, and how much of it is left after a sample.
    loudness: f32,
    fades: f32,
    /// The side the wave is on, and since when.
    high: bool,
    changed_at: u64,
    /// Samples in a bit.
    bit: f64,
    /// Half of a 1 has gone by, this long.
    half: Option<u64>,
    /// The last bits, the newest lowest, and how many there are.
    bits: u128,
    count: u32,
    /// Where the last frame ended.
    last_end: Option<u64>,
}

impl Decoder {
    /// For `rate` samples a second.
    #[must_use]
    pub fn new(rate: u32) -> Self {
        let rate = f64::from(rate.max(1));
        #[allow(clippy::cast_possible_truncation)] // a factor just under 1
        let fades = (-1.0 / (f64::from(FORGETS) * rate)).exp() as f32;
        Self { rate, heard: 0, loudness: 0.0, fades, high: false, changed_at: 0, bit: rate / USUAL_BITS, half: None, bits: 0, count: 0, last_end: None }
    }

    /// Samples heard so far.
    #[must_use]
    pub const fn heard(&self) -> u64 {
        self.heard
    }

    /// Whether anything at all comes in.
    #[must_use]
    pub fn hears_sound(&self) -> bool {
        self.loudness >= FAINT
    }

    /// Hears `samples` (one channel); each frame that ends in them goes to
    /// `out`.
    pub fn hear(&mut self, samples: &[f32], out: &mut impl FnMut(Frame)) {
        for &sample in samples {
            self.heard += 1;
            let sample = if sample.is_finite() { sample } else { 0.0 };
            self.loudness = sample.abs().max(self.loudness * self.fades);
            let past = self.loudness * PAST;
            if self.loudness < FAINT || (if self.high { sample > -past } else { sample < past }) {
                continue;
            }
            self.high = !self.high;
            let length = self.heard - self.changed_at;
            self.changed_at = self.heard;
            if let Some(frame) = self.side(length) {
                out(frame);
            }
        }
    }

    /// The wave stayed on one side for `length` samples: a 0, or half of
    /// a 1.
    #[allow(clippy::cast_precision_loss)] // a few samples
    fn side(&mut self, length: u64) -> Option<Frame> {
        let bits = length as f64 / self.bit;
        if !(0.25..1.6).contains(&bits) {
            return self.lost();
        }
        if bits < 0.75 {
            let Some(first) = self.half.take() else {
                self.half = Some(length);
                return None;
            };
            return self.bit(true, first + length);
        }
        // A 0 in the middle of a 1: this is no timecode, or it began here.
        if self.half.take().is_some() {
            self.lost();
        }
        self.bit(false, length)
    }

    fn lost(&mut self) -> Option<Frame> {
        self.half = None;
        self.count = 0;
        self.last_end = None;
        self.bit = self.rate / USUAL_BITS;
        None
    }

    #[allow(clippy::cast_precision_loss)]
    fn bit(&mut self, one: bool, length: u64) -> Option<Frame> {
        let usual = self.rate / USUAL_BITS;
        self.bit = (self.bit + (length as f64 - self.bit) * SMOOTHING).clamp(usual * SPEEDS.start(), usual * SPEEDS.end());
        self.bits = (self.bits << 1) | u128::from(one);
        self.count = self.count.saturating_add(1);
        if self.bits & 0xFFFF != SYNC || self.count < 80 {
            return None;
        }
        self.count = 0;
        let before = self.last_end.replace(self.heard);
        let samples = before.map_or(self.bit * BITS, |before| (self.heard - before) as f64);
        let timecode = read(self.bits, self.rate / samples)?;
        Some(Frame { timecode, ended_at: self.heard })
    }
}

/// The timecode in the last eighty `bits`, sent `per_second` times.
fn read(bits: u128, per_second: f64) -> Option<Timecode> {
    // Each number's lowest bit is sent first: bit 0 of the frame is the
    // 80th from the end.
    let number = |first: u32, count: u32| (0..count).fold(0_u8, |n, i| n | (u8::from((bits >> (79 - first - i)) & 1 == 1) << i));
    let two = |units: u32, tens: (u32, u32)| number(tens.0, tens.1) * 10 + number(units, 4);
    let frames = two(0, (8, 2));
    let drop = number(10, 1) == 1;
    let rate = if drop {
        Rate::F30Drop
    } else if per_second < 24.5 {
        Rate::F24
    } else if per_second < 27.0 {
        Rate::F25
    } else {
        Rate::F30
    };
    Timecode::new((two(48, (56, 2)), two(32, (40, 3)), two(16, (24, 3)), frames), rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// The eighty bits of a frame, in the order they are sent.
    fn bits((h, m, s, f): (u8, u8, u8, u8), drop: bool) -> Vec<bool> {
        let mut bits = [false; 80];
        let mut put = |first: usize, count: usize, n: u8| (0..count).for_each(|i| bits[first + i] = (n >> i) & 1 == 1);
        for (units, tens, count, n) in [(0, 8, 2, f), (16, 24, 3, s), (32, 40, 3, m), (48, 56, 2, h)] {
            put(units, 4, n % 10);
            put(tens, count, n / 10);
        }
        put(10, 1, u8::from(drop));
        (0..16).for_each(|i| bits[64 + i] = (SYNC >> (15 - i)) & 1 == 1);
        // What the user may write between the numbers.
        bits[4] = true;
        bits.to_vec()
    }

    /// The sound of `count` frames from `second`, at `fps`, `level` loud.
    fn sound(second: u8, count: u8, fps: f64, level: f32) -> Vec<f32> {
        let per_bit = f64::from(RATE) / (fps * BITS);
        let (mut samples, mut side, mut place) = (Vec::new(), level, 0.0_f64);
        let go = |until: f64, side: f32, samples: &mut Vec<f32>| {
            while (samples.len() as f64) < until {
                samples.push(side);
            }
        };
        for n in 0..count {
            for one in bits((10, 20, second + n / 24, n % 24), false) {
                side = -side;
                if one {
                    go(place + per_bit / 2.0, side, &mut samples);
                    side = -side;
                }
                place += per_bit;
                go(place, side, &mut samples);
            }
        }
        samples
    }

    fn heard(samples: &[f32]) -> Vec<Frame> {
        let mut decoder = Decoder::new(RATE);
        let mut frames = Vec::new();
        // In the pieces a sound card gives.
        samples.chunks(441).for_each(|piece| decoder.hear(piece, &mut |f| frames.push(f)));
        frames
    }

    #[test]
    fn frames_are_read_at_every_speed_and_loudness() {
        for (fps, rate) in [(24.0, Rate::F24), (23.976, Rate::F24), (25.0, Rate::F25), (30.0, Rate::F30)] {
            for level in [0.9, 0.02, -0.4] {
                let frames = heard(&sound(5, 30, fps, level));
                assert!(frames.len() >= 28, "{fps} {level}: {}", frames.len());
                let (last, before) = (frames[frames.len() - 1], frames[frames.len() - 2]);
                assert_eq!(last.timecode.rate(), rate);
                let step = last.timecode.in_seconds() - before.timecode.in_seconds();
                assert!((step - 1.0 / rate.per_second()).abs() < 0.1, "one after the other");
                let samples = last.ended_at - before.ended_at;
                assert!((samples as f64 - f64::from(RATE) / fps).abs() < 3.0, "{samples}");
            }
        }
    }

    #[test]
    fn the_numbers_are_the_ones_sent() {
        let frames = heard(&sound(37, 26, 24.0, 0.5));
        let last = frames.last().unwrap().timecode.to_string();
        // The last frame ends with a change of side that is not there.
        assert!(["10:20:38:00", "10:20:38:01"].contains(&last.as_str()), "{last}");
        assert_eq!(read(bits((23, 59, 58, 29), true).iter().fold(0, |b, one| (b << 1) | u128::from(*one)), 29.97).map(|t| t.to_string()).as_deref(), Some("23:59:58;29"));
    }

    #[test]
    fn a_filtered_and_noisy_sound_is_still_read() {
        // A cheap input: rounded corners, a hum and hiss.
        let mut smooth = 0.0;
        let mut seed = 12_345_u32;
        let rough: Vec<f32> = sound(5, 50, 25.0, 0.3)
            .into_iter()
            .enumerate()
            .map(|(i, s)| {
                smooth += (s - smooth) * 0.45;
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let hiss = (seed >> 16) as f32 / 65_535.0 - 0.5;
                smooth + hiss * 0.03 + (i as f32 * 50.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.02
            })
            .collect();
        assert!(heard(&rough).len() >= 45);
    }

    #[test]
    fn music_silence_and_nonsense_give_nothing() {
        let tone: Vec<f32> = (0..RATE).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin()).collect();
        assert!(heard(&tone).is_empty());
        assert!(heard(&vec![0.0; 48_000]).is_empty());
        assert!(heard(&vec![f32::NAN; 4_800]).is_empty());
        // And it still hears what comes after them.
        assert!(heard(&[tone, vec![0.0; 9_000], sound(5, 20, 25.0, 0.5)].concat()).len() >= 17);
    }
}
