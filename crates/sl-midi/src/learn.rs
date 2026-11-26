//! MIDI learn: which control the user moved, and what kind of control it
//! looks like. The first control that really moves wins:
//! - a pad, key or button (note on, program change) at once;
//! - a fader, knob or pitch bend once it has travelled `LEARN_SPAN` of
//!   its range: a noisy fader that wobbles between two values never
//!   counts;
//! - an endless encoder once it repeated values twice (encoders send "one
//!   step up" again and again, absolute controls never repeat), or
//!   wavered where only encoders' values are;
//! - a button on a control change once it was pressed and released
//!   (127 then 0).
//!
//! A 14-bit fader not known as one yet (`assemble.rs`) sends an MSB on
//! CC n, which may repeat itself, then an LSB on CC n + 32 in the same
//! instant: the LSB is never the control learned, and the MSB never an
//! encoder.
//!
//! Clock, transport and system-exclusive messages never reach the
//! learner, and the caller leaves out the controls its profile marks as
//! fader touch (a Mackie fader is touched before it moves).
//!
//! One `Learner` while a target waits for its control (`Show::midi_learn`
//! in the app), fed by the tick that applies MIDI input.

use std::time::{Duration, Instant};

use crate::behaviour::{Encoding, EncodingGuess};
use crate::control::{ControlKey, ControlKind, Raw};

/// The share of its range a fader or knob must travel to be learned.
pub const LEARN_SPAN: f32 = 3.0 / 127.0;
/// Values repeated that make an endless encoder at once.
const REPEATS_FOR_ENCODER: u32 = 2;
/// Values after which a control that could be either is told.
const VALUES_TO_TELL: u32 = 8;
/// Controls followed at once; more (a device sending everything at
/// once) are not followed.
const TRACKED_LIMIT: usize = 64;
/// An LSB comes this soon after its MSB.
const LSB_FOLLOWS: Duration = Duration::from_millis(2);

/// What kind of control was learned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// A pad, key or button: pressed and released.
    Button,
    /// A fader or knob that sends where it is.
    Absolute,
    /// An endless encoder that sends steps, with the encoding its first
    /// values suggest.
    Relative(Encoding),
}

/// The control learned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Learned {
    /// The device's name.
    pub device: String,
    /// The control on it.
    pub key: ControlKey,
    /// What it looks like.
    pub shape: Shape,
}

/// Where an encoder's values are, at any pace a hand turns it: near the
/// ends (two's complement, sign bit going up) or around the middle
/// (offset 64, sign bit going down; never 64 itself, which is no step).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zone {
    Ends,
    Middle,
    /// Where only a fader or a button goes.
    Outside,
}

impl Zone {
    const fn of(value: u16) -> Self {
        match value {
            1..=15 | 113..=127 => Self::Ends,
            49..=63 | 65..=79 => Self::Middle,
            _ => Self::Outside,
        }
    }
}

/// What the learner saw of one control.
#[derive(Debug, Clone)]
struct Track {
    device: String,
    key: ControlKey,
    first: u16,
    low: u16,
    high: u16,
    last: u16,
    max: u16,
    count: u32,
    /// Where all its values so far are.
    zone: Zone,
    /// Times it sent the value it had just sent.
    repeats: u32,
    /// Times it went the other way.
    turns: u32,
    /// Which way its last change went.
    rising: Option<bool>,
    guess: EncodingGuess,
    /// When its last value came.
    at: Instant,
    /// Its values are followed at once by an LSB.
    has_lsb: bool,
}

/// Watches controls until one is learned (see the module's header).
#[derive(Debug, Default)]
pub struct Learner {
    tracks: Vec<Track>,
}

impl Learner {
    /// A learner that has seen nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A control of `device` sent `raw` at `at`. Returns the control once
    /// it is learned.
    pub fn offer(&mut self, device: &str, key: ControlKey, raw: Raw, at: Instant) -> Option<Learned> {
        let learned = |shape| Some(Learned { device: device.to_owned(), key, shape });
        if self.is_lsb(device, key, at) {
            return None;
        }
        match key.kind {
            ControlKind::Note if raw.pressed() => return learned(Shape::Button),
            ControlKind::Note => return None,
            ControlKind::Program => return learned(Shape::Button),
            ControlKind::Cc | ControlKind::Cc14 | ControlKind::Nrpn | ControlKind::PitchBend => {}
        }
        let index = match self.tracks.iter().position(|t| t.device == device && t.key == key) {
            Some(index) => index,
            None if self.tracks.len() < TRACKED_LIMIT => {
                self.tracks.push(Track::new(device, key, raw, at));
                self.tracks.len() - 1
            }
            None => return None,
        };
        let track = self.tracks.get_mut(index)?;
        track.at = at;
        let shape = track.see(raw)?;
        learned(shape)
    }

    /// Whether `key` is the LSB (CC n + 32) of the CC n that just came;
    /// that control is then noted as having one.
    fn is_lsb(&mut self, device: &str, key: ControlKey, at: Instant) -> bool {
        if key.kind != ControlKind::Cc || !(32..64).contains(&key.number) {
            return false;
        }
        let msb = ControlKey { number: key.number - 32, ..key };
        let before = self.tracks.iter_mut().find(|t| t.device == device && t.key == msb && at.saturating_duration_since(t.at) <= LSB_FOLLOWS);
        if let Some(track) = before {
            track.has_lsb = true;
            return true;
        }
        false
    }
}

impl Track {
    /// A control about to send its first value.
    fn new(device: &str, key: ControlKey, raw: Raw, at: Instant) -> Self {
        Self {
            device: device.to_owned(),
            key,
            first: raw.value,
            low: raw.value,
            high: raw.value,
            last: raw.value,
            max: raw.max,
            count: 0,
            zone: Zone::of(raw.value),
            repeats: 0,
            turns: 0,
            rising: None,
            guess: EncodingGuess::default(),
            at,
            has_lsb: false,
        }
    }

    /// One more value; the shape once the control is clearly moved.
    fn see(&mut self, raw: Raw) -> Option<Shape> {
        self.note(raw);
        let span = f32::from(self.high - self.low) / f32::from(self.max.max(1));
        let moved = span >= LEARN_SPAN;
        if self.key.kind == ControlKind::Cc && !self.has_lsb && self.zone != Zone::Outside {
            return self.encoder_or_fader(moved);
        }
        if !moved {
            return None;
        }
        let pressed_and_released = self.count == 2 && self.first == self.max && raw.value == 0;
        Some(if pressed_and_released { Shape::Button } else { Shape::Absolute })
    }

    /// Keeps what a value says.
    fn note(&mut self, raw: Raw) {
        if self.count > 0 {
            match raw.value.cmp(&self.last) {
                std::cmp::Ordering::Equal => self.repeats = self.repeats.saturating_add(1),
                way => {
                    let rising = way == std::cmp::Ordering::Greater;
                    if self.rising.is_some_and(|before| before != rising) {
                        self.turns = self.turns.saturating_add(1);
                    }
                    self.rising = Some(rising);
                }
            }
            if Zone::of(raw.value) != self.zone {
                self.zone = Zone::Outside;
            }
        }
        self.count = self.count.saturating_add(1);
        self.last = raw.value;
        self.max = raw.max;
        self.low = self.low.min(raw.value);
        self.high = self.high.max(raw.value);
        if self.key.kind == ControlKind::Cc {
            self.guess.observe(raw.value);
        }
    }

    /// A control that has only sent what an encoder may: an encoder once
    /// it repeats itself (a fader never does) or goes from one end to the
    /// other, which no hand does with a fader; after a while, an encoder
    /// if it wavered, else a fader moved slowly from one end.
    fn encoder_or_fader(&self, moved: bool) -> Option<Shape> {
        let encoder = Shape::Relative(self.guess.encoding());
        let both_ways = self.low <= 15 && self.high >= 113;
        if self.repeats >= REPEATS_FOR_ENCODER || (both_ways && self.count >= 3) {
            return Some(encoder);
        }
        if !moved || self.count < VALUES_TO_TELL {
            return None;
        }
        Some(if self.repeats > 0 || self.turns >= 2 { encoder } else { Shape::Absolute })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::{MAX_14BIT, MAX_7BIT};

    fn key(kind: ControlKind, number: u16) -> ControlKey {
        ControlKey::new(1, kind, number).unwrap()
    }

    fn feed(learner: &mut Learner, key: ControlKey, values: &[u16], max: u16) -> Option<Learned> {
        values.iter().find_map(|v| learner.offer("APC", key, Raw { value: *v, max }, Instant::now()))
    }

    #[test]
    fn a_pad_is_learned_when_pressed_not_when_released() {
        let mut learner = Learner::new();
        assert_eq!(learner.offer("APC", key(ControlKind::Note, 36), Raw::seven(0), Instant::now()), None);
        let learned = learner.offer("APC", key(ControlKind::Note, 36), Raw::seven(100), Instant::now()).unwrap();
        assert_eq!((learned.device.as_str(), learned.key, learned.shape), ("APC", key(ControlKind::Note, 36), Shape::Button));
    }

    #[test]
    fn a_noisy_fader_is_never_learned_a_moved_one_is() {
        let mut learner = Learner::new();
        let noisy = key(ControlKind::Cc, 7);
        assert_eq!(feed(&mut learner, noisy, &[64, 65, 64, 65, 64, 65, 64], MAX_7BIT), None);
        let moved = key(ControlKind::Cc, 8);
        assert_eq!(feed(&mut learner, moved, &[30, 31, 32], MAX_7BIT), None);
        assert_eq!(feed(&mut learner, moved, &[33], MAX_7BIT).map(|l| l.shape), Some(Shape::Absolute));
        // Noise where an encoder's values are is noise all the same.
        let quiet = key(ControlKind::Cc, 9);
        assert_eq!(feed(&mut learner, quiet, &[5, 6, 5, 6, 5, 6, 5, 6, 5, 6], MAX_7BIT), None);
    }

    #[test]
    fn a_14_bit_fader_and_a_pitch_bend_need_the_same_travel() {
        let mut learner = Learner::new();
        let bend = key(ControlKind::PitchBend, 0);
        assert_eq!(feed(&mut learner, bend, &[8000, 8100, 8190], MAX_14BIT), None, "190 of 16383: a touch, not a move");
        assert_eq!(feed(&mut learner, bend, &[8400], MAX_14BIT).map(|l| l.shape), Some(Shape::Absolute));
    }

    #[test]
    fn an_encoder_is_known_by_its_repeated_steps() {
        let mut learner = Learner::new();
        let encoder = key(ControlKind::Cc, 16);
        assert_eq!(feed(&mut learner, encoder, &[1, 1], MAX_7BIT), None);
        assert_eq!(feed(&mut learner, encoder, &[1], MAX_7BIT).map(|l| l.shape), Some(Shape::Relative(Encoding::TwosComplement)));
        let mut learner = Learner::new();
        assert_eq!(feed(&mut learner, encoder, &[63, 63, 63], MAX_7BIT).map(|l| l.shape), Some(Shape::Relative(Encoding::Offset64)));
    }

    fn shape_of(values: &[u16]) -> Option<Shape> {
        feed(&mut Learner::new(), key(ControlKind::Cc, 20), values, MAX_7BIT).map(|l| l.shape)
    }

    #[test]
    fn an_encoder_turned_fast_or_back_and_forth_is_not_a_fader() {
        assert_eq!(shape_of(&[5, 7, 4]), None, "not sure yet");
        assert_eq!(shape_of(&[5, 7, 4, 6, 3, 3, 5, 4]), Some(Shape::Relative(Encoding::TwosComplement)));
        assert_eq!(shape_of(&[1, 127, 1]), Some(Shape::Relative(Encoding::TwosComplement)), "one step up, one down");
        assert_eq!(shape_of(&[66, 62, 67, 61, 66, 63, 65, 65]), Some(Shape::Relative(Encoding::Offset64)));
    }

    #[test]
    fn a_fader_raised_slowly_from_the_bottom_or_the_middle_is_a_fader() {
        assert_eq!(shape_of(&[1, 2, 3, 4, 5, 6, 7, 8]), Some(Shape::Absolute));
        assert_eq!(shape_of(&[2, 6, 11, 18]), Some(Shape::Absolute), "left the bottom: at once");
        assert_eq!(shape_of(&[60, 61, 62, 63, 64]), Some(Shape::Absolute), "passed 64, which a relative encoder never sends");
    }

    #[test]
    fn a_14_bit_fader_not_known_yet_is_learned_by_its_msb() {
        let mut learner = Learner::new();
        let (msb, lsb) = (key(ControlKind::Cc, 1), key(ControlKind::Cc, 33));
        // Raised slowly: the MSB repeats while the LSB sweeps.
        for (high, low) in [(64, 10), (64, 40), (64, 70), (64, 100)] {
            assert_eq!(learner.offer("Boîtier", msb, Raw::seven(high), Instant::now()), None, "not an encoder");
            assert_eq!(learner.offer("Boîtier", lsb, Raw::seven(low), Instant::now()), None, "never the LSB");
        }
        learner.offer("Boîtier", msb, Raw::seven(66), Instant::now());
        let learned = learner.offer("Boîtier", msb, Raw::seven(68), Instant::now()).unwrap();
        assert_eq!((learned.key, learned.shape), (msb, Shape::Absolute));
    }

    #[test]
    fn a_control_change_button_is_learned_on_release() {
        let mut learner = Learner::new();
        let button = key(ControlKind::Cc, 41);
        assert_eq!(feed(&mut learner, button, &[127], MAX_7BIT), None);
        assert_eq!(feed(&mut learner, button, &[0], MAX_7BIT).map(|l| l.shape), Some(Shape::Button));
        // A fader pulled fast from bottom to top is a fader.
        let mut learner = Learner::new();
        assert_eq!(feed(&mut learner, key(ControlKind::Cc, 1), &[0, 127], MAX_7BIT).map(|l| l.shape), Some(Shape::Absolute));
    }

    #[test]
    fn each_device_is_watched_apart() {
        let mut learner = Learner::new();
        let fader = key(ControlKind::Cc, 7);
        assert_eq!(learner.offer("A", fader, Raw::seven(10), Instant::now()), None);
        assert_eq!(learner.offer("B", fader, Raw::seven(20), Instant::now()), None, "two devices: no travel on either");
        let learned = learner.offer("B", fader, Raw::seven(24), Instant::now()).unwrap();
        assert_eq!(learned.device, "B");
    }
}
