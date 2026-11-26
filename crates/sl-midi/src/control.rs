//! What a control is (its identity on a device: channel, kind, number),
//! what it sends (a raw value and the resolution it comes in), and the
//! bytes that send a value back to it on the same message.
//!
//! Pure data and functions, used on every thread that touches MIDI: the
//! input callbacks (`assemble.rs` builds the identities), the tick that
//! applies inputs and computes feedback (`apps/softlight/src/midi`), and
//! the panels that print them.

use serde::{Deserialize, Serialize};

/// The largest 7-bit value.
pub const MAX_7BIT: u16 = 127;
/// The largest 14-bit value.
pub const MAX_14BIT: u16 = 16383;

/// The kind of message a control sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlKind {
    /// Note on and off: pads, keys, most buttons.
    Note,
    /// A 7-bit control change: faders, knobs, encoders, some buttons.
    Cc,
    /// A 14-bit control change: an MSB on CC n (0 to 31) and an LSB on
    /// CC n + 32. Found by watching the pairs arrive (`assemble.rs`).
    Cc14,
    /// A non-registered parameter number (CC 99 and 98 choose it, CC 6
    /// and 38 carry its value).
    Nrpn,
    /// Pitch bend, one per channel (number 0).
    PitchBend,
    /// A program change: a trigger (the program is the number).
    Program,
}

impl ControlKind {
    /// The highest control number of this kind.
    #[must_use]
    pub const fn max_number(self) -> u16 {
        match self {
            Self::Note | Self::Cc | Self::Program => 127,
            Self::Cc14 => 31,
            Self::Nrpn => MAX_14BIT,
            Self::PitchBend => 0,
        }
    }

    /// The resolution of this kind's values, as far as the kind tells.
    #[must_use]
    pub const fn max_value(self) -> u16 {
        match self {
            Self::Note | Self::Cc | Self::Program => MAX_7BIT,
            Self::Cc14 | Self::Nrpn | Self::PitchBend => MAX_14BIT,
        }
    }
}

/// A control of one device: the channel (1 to 16), the kind of message
/// and its number. Two devices may have the same keys; `ControlId` adds
/// the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ControlKey {
    /// 1 to 16, as printed on devices.
    pub channel: u8,
    /// The kind of message.
    pub kind: ControlKind,
    /// The note, controller, NRPN or program number (0 for pitch bend).
    pub number: u16,
}

impl ControlKey {
    /// A key, if its channel and number are possible for its kind.
    #[must_use]
    pub fn new(channel: u8, kind: ControlKind, number: u16) -> Option<Self> {
        ((1..=16).contains(&channel) && number <= kind.max_number()).then_some(Self { channel, kind, number })
    }

    /// The same control, whatever its resolution: a 14-bit control counts
    /// as its CC n. A 14-bit fader is found after a few messages
    /// (`assemble.rs`): what was assigned or remembered before still is.
    #[must_use]
    pub const fn same_at_any_resolution(self) -> Self {
        match self.kind {
            ControlKind::Cc14 => Self { kind: ControlKind::Cc, ..self },
            _ => self,
        }
    }

    /// Whether the two are one control, whatever their resolution.
    #[must_use]
    pub fn same_control(self, other: Self) -> bool {
        self.same_at_any_resolution() == other.same_at_any_resolution()
    }

    /// The message, in French, as the control list shows it: « CC 7 »,
    /// « Note 36 », « Pitch bend »…, then « · canal 2 ».
    #[must_use]
    pub fn label(self) -> String {
        let message = match self.kind {
            ControlKind::Note => format!("Note {}", self.number),
            ControlKind::Cc => format!("CC {}", self.number),
            ControlKind::Cc14 => format!("CC {} (14 bits)", self.number),
            ControlKind::Nrpn => format!("NRPN {}", self.number),
            ControlKind::PitchBend => "Pitch bend".to_owned(),
            ControlKind::Program => format!("Programme {}", self.number),
        };
        format!("{message} · canal {}", self.channel)
    }

    /// The status byte's low nibble for this key's channel.
    const fn nibble(self) -> u8 {
        self.channel.saturating_sub(1) & 0x0F
    }
}

/// A value as a control sent it: `value` out of `max` (127 for 7-bit
/// messages, 16383 for 14-bit ones; a note's velocity, 0 when released).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Raw {
    /// What the control sent.
    pub value: u16,
    /// The largest value it can send at this resolution (never 0).
    pub max: u16,
}

impl Raw {
    /// A 7-bit value.
    #[must_use]
    pub const fn seven(value: u8) -> Self {
        Self { value: value as u16, max: MAX_7BIT }
    }

    /// A 14-bit value.
    #[must_use]
    pub const fn fourteen(value: u16) -> Self {
        Self { value, max: MAX_14BIT }
    }

    /// The value from 0 to 1.
    #[must_use]
    pub fn unit(self) -> f32 {
        f32::from(self.value.min(self.max)) / f32::from(self.max.max(1))
    }

    /// Pressed, for a button: anything above 0.
    #[must_use]
    pub const fn pressed(self) -> bool {
        self.value > 0
    }
}

/// `unit` (0 to 1) at the resolution `max`, rounded.
#[must_use]
pub fn scaled(unit: f32, max: u16) -> u16 {
    let unit = if unit.is_finite() { unit.clamp(0.0, 1.0) } else { 0.0 };
    // A value between 0 and `max`, so it fits in 16 bits.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let value = (unit * f32::from(max)).round() as u16;
    value.min(max)
}

/// The low 7 bits of a value, as a data byte.
#[must_use]
pub fn low7(value: u16) -> u8 {
    u8::try_from(value & 0x7F).unwrap_or(0)
}

/// The high 7 bits of a 14-bit value, as a data byte.
#[must_use]
pub fn high7(value: u16) -> u8 {
    u8::try_from((value >> 7) & 0x7F).unwrap_or(0)
}

/// The bytes that send `value` (out of `max`) back to `key` on its own
/// message: what a generic controller understands (an LED ring at the
/// knob's value, a motor fader to its place, a pad lit by its velocity).
/// A 14-bit control gets its MSB then its LSB; an NRPN its parameter
/// number then its data (the LSB only when `max` is 14-bit). A program
/// change has nothing to receive: no bytes.
#[must_use]
pub fn encode(key: ControlKey, value: u16, max: u16) -> Vec<u8> {
    let nibble = key.nibble();
    let number = u8::try_from(key.number & 0x7F).unwrap_or(0);
    match key.kind {
        ControlKind::Note => vec![0x90 | nibble, number, low7(value.min(MAX_7BIT))],
        ControlKind::Cc => vec![0xB0 | nibble, number, low7(value.min(MAX_7BIT))],
        ControlKind::Cc14 => {
            let value = value.min(MAX_14BIT);
            vec![0xB0 | nibble, number, high7(value), 0xB0 | nibble, number + 32, low7(value)]
        }
        ControlKind::PitchBend => {
            let value = value.min(MAX_14BIT);
            vec![0xE0 | nibble, low7(value), high7(value)]
        }
        ControlKind::Nrpn => {
            let mut bytes = vec![0xB0 | nibble, 99, high7(key.number), 0xB0 | nibble, 98, low7(key.number)];
            if max > MAX_7BIT {
                let value = value.min(MAX_14BIT);
                bytes.extend([0xB0 | nibble, 6, high7(value), 0xB0 | nibble, 38, low7(value)]);
            } else {
                bytes.extend([0xB0 | nibble, 6, low7(value.min(MAX_7BIT))]);
            }
            bytes
        }
        ControlKind::Program => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(channel: u8, kind: ControlKind, number: u16) -> ControlKey {
        ControlKey::new(channel, kind, number).unwrap()
    }

    #[test]
    fn keys_refuse_impossible_channels_and_numbers() {
        assert!(ControlKey::new(0, ControlKind::Cc, 7).is_none());
        assert!(ControlKey::new(17, ControlKind::Cc, 7).is_none());
        assert!(ControlKey::new(1, ControlKind::Cc, 128).is_none());
        assert!(ControlKey::new(1, ControlKind::Cc14, 32).is_none(), "an LSB is not a 14-bit control of its own");
        assert!(ControlKey::new(1, ControlKind::PitchBend, 1).is_none());
        assert!(ControlKey::new(16, ControlKind::Nrpn, 16383).is_some());
    }

    #[test]
    fn labels_say_the_message_and_the_channel() {
        assert_eq!(key(1, ControlKind::Cc, 7).label(), "CC 7 · canal 1");
        assert_eq!(key(10, ControlKind::Note, 36).label(), "Note 36 · canal 10");
        assert_eq!(key(9, ControlKind::PitchBend, 0).label(), "Pitch bend · canal 9");
        assert_eq!(key(1, ControlKind::Cc14, 1).label(), "CC 1 (14 bits) · canal 1");
    }

    #[test]
    fn a_control_is_the_same_in_7_and_14_bits() {
        assert!(key(1, ControlKind::Cc, 1).same_control(key(1, ControlKind::Cc14, 1)));
        assert!(!key(1, ControlKind::Cc, 1).same_control(key(2, ControlKind::Cc14, 1)), "another channel");
        assert!(!key(1, ControlKind::Note, 1).same_control(key(1, ControlKind::Cc, 1)));
    }

    #[test]
    fn values_scale_both_ways() {
        assert!((Raw::seven(127).unit() - 1.0).abs() < 1e-6);
        assert!((Raw::fourteen(8192).unit() - 0.5).abs() < 1e-3);
        assert_eq!(scaled(0.5, MAX_7BIT), 64);
        assert_eq!(scaled(1.0, MAX_14BIT), 16383);
        assert_eq!(scaled(f32::NAN, MAX_7BIT), 0);
        assert_eq!(scaled(3.0, MAX_7BIT), 127);
        assert!(!Raw::seven(0).pressed() && Raw::seven(1).pressed());
    }

    #[test]
    fn feedback_goes_back_on_the_same_message() {
        assert_eq!(encode(key(1, ControlKind::Cc, 7), 64, MAX_7BIT), [0xB0, 7, 64]);
        assert_eq!(encode(key(3, ControlKind::Note, 36), 127, MAX_7BIT), [0x92, 36, 127]);
        assert_eq!(encode(key(1, ControlKind::PitchBend, 0), 8192, MAX_14BIT), [0xE0, 0x00, 0x40]);
        assert_eq!(encode(key(2, ControlKind::Cc14, 1), 0x3FFF, MAX_14BIT), [0xB1, 1, 0x7F, 0xB1, 33, 0x7F]);
        assert_eq!(encode(key(1, ControlKind::Nrpn, 300), 1000, MAX_14BIT), [0xB0, 99, 2, 0xB0, 98, 44, 0xB0, 6, 7, 0xB0, 38, 104]);
        assert_eq!(encode(key(1, ControlKind::Nrpn, 5), 100, MAX_7BIT), [0xB0, 99, 0, 0xB0, 98, 5, 0xB0, 6, 100]);
        assert!(encode(key(1, ControlKind::Program, 4), 127, MAX_7BIT).is_empty());
        assert_eq!(encode(key(1, ControlKind::Cc, 7), 400, MAX_14BIT), [0xB0, 7, 127], "clamped to 7 bits");
    }
}
