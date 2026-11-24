//! MIDI learn: which control the user moved, and what kind of control it
//! looks like. The first control that really moves wins:
//! - a pad, key or button (note on, program change) at once;
//! - a fader, knob or pitch bend once it has travelled `LEARN_SPAN` of
//!   its range: a noisy fader that wobbles between two values never
//!   counts;
//! - an endless encoder once it has sent the same value three times in a
//!   row (encoders repeat "one step up", absolute controls never repeat);
//! - a button on a control change once it was pressed and released
//!   (127 then 0).
//!
//! Clock, transport and system-exclusive messages never reach the
//! learner, and the caller leaves out the controls its profile marks as
//! fader touch (a Mackie fader is touched before it moves).
//!
//! One `Learner` while a target waits for its control (`Show::midi_learn`
//! in the app), fed by the tick that applies MIDI input.

use crate::behaviour::{Encoding, EncodingGuess};
use crate::control::{ControlKey, ControlKind, Raw};

/// The share of its range a fader or knob must travel to be learned.
pub const LEARN_SPAN: f32 = 3.0 / 127.0;
/// Identical values in a row that make an endless encoder.
const REPEATS_FOR_ENCODER: u8 = 3;
/// Controls followed at once; more (a device sending everything at
/// once) are not followed.
const TRACKED_LIMIT: usize = 64;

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
    repeats: u8,
    count: u32,
    guess: EncodingGuess,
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

    /// A control of `device` sent `raw`. Returns the control once it is
    /// learned.
    pub fn offer(&mut self, device: &str, key: ControlKey, raw: Raw) -> Option<Learned> {
        let learned = |shape| Some(Learned { device: device.to_owned(), key, shape });
        match key.kind {
            ControlKind::Note if raw.pressed() => return learned(Shape::Button),
            ControlKind::Note => return None,
            ControlKind::Program => return learned(Shape::Button),
            ControlKind::Cc | ControlKind::Cc14 | ControlKind::Nrpn | ControlKind::PitchBend => {}
        }
        let index = match self.tracks.iter().position(|t| t.device == device && t.key == key) {
            Some(index) => index,
            None if self.tracks.len() < TRACKED_LIMIT => {
                self.tracks.push(Track { device: device.to_owned(), key, first: raw.value, low: raw.value, high: raw.value, last: raw.value, max: raw.max, repeats: 1, count: 0, guess: EncodingGuess::default() });
                self.tracks.len() - 1
            }
            None => return None,
        };
        let track = self.tracks.get_mut(index)?;
        let shape = track.see(raw)?;
        learned(shape)
    }
}

impl Track {
    /// One more value; the shape once the control is clearly moved.
    fn see(&mut self, raw: Raw) -> Option<Shape> {
        if self.count > 0 {
            self.repeats = if raw.value == self.last { self.repeats.saturating_add(1) } else { 1 };
        }
        self.count = self.count.saturating_add(1);
        self.last = raw.value;
        self.max = raw.max;
        self.low = self.low.min(raw.value);
        self.high = self.high.max(raw.value);
        if self.key.kind == ControlKind::Cc {
            self.guess.observe(raw.value);
        }
        if self.repeats >= REPEATS_FOR_ENCODER && self.key.kind == ControlKind::Cc {
            return Some(Shape::Relative(self.guess.encoding()));
        }
        let span = f32::from(self.high - self.low) / f32::from(self.max.max(1));
        if span < LEARN_SPAN {
            return None;
        }
        let pressed_and_released = self.count == 2 && self.first == self.max && raw.value == 0;
        Some(if pressed_and_released { Shape::Button } else { Shape::Absolute })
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
        values.iter().find_map(|v| learner.offer("APC", key, Raw { value: *v, max }))
    }

    #[test]
    fn a_pad_is_learned_when_pressed_not_when_released() {
        let mut learner = Learner::new();
        assert_eq!(learner.offer("APC", key(ControlKind::Note, 36), Raw::seven(0)), None);
        let learned = learner.offer("APC", key(ControlKind::Note, 36), Raw::seven(100)).unwrap();
        assert_eq!((learned.device.as_str(), learned.key, learned.shape), ("APC", key(ControlKind::Note, 36), Shape::Button));
    }

    #[test]
    fn a_noisy_fader_is_never_learned_a_moved_one_is() {
        let mut learner = Learner::new();
        let noisy = key(ControlKind::Cc, 7);
        assert_eq!(feed(&mut learner, noisy, &[64, 65, 64, 65, 64, 65, 64], MAX_7BIT), None);
        let moved = key(ControlKind::Cc, 8);
        assert_eq!(feed(&mut learner, moved, &[10, 11, 12], MAX_7BIT), None);
        assert_eq!(feed(&mut learner, moved, &[13], MAX_7BIT).map(|l| l.shape), Some(Shape::Absolute));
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
        assert_eq!(learner.offer("A", fader, Raw::seven(10)), None);
        assert_eq!(learner.offer("B", fader, Raw::seven(20)), None, "two devices: no travel on either");
        let learned = learner.offer("B", fader, Raw::seven(24)).unwrap();
        assert_eq!(learned.device, "B");
    }
}
