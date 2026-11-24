//! The bytes of feedback: a value sent back to a control (an LED ring, a
//! motor fader), what a pad or button LED shows, and the text of a
//! Mackie scribble strip. With a profile that knows the control, its
//! feedback address, LED codes and colours are used; otherwise, as on a
//! generic device, the value goes back on the control's own message and
//! an LED is lit by 127 and dark at 0.
//!
//! Pure functions, called by the app's MIDI feedback in the tick, under
//! the application's lock; the bytes then go to the output thread.

use crate::control::{self, ControlKey, ControlKind, MAX_7BIT, low7, scaled};
use crate::feedback::Led;
use crate::profile::{Control, Feedback, Lcd, LedCode, Profile, RingStyle};

/// The Mackie ring mode that fills the ring from the left ("wrap").
const MACKIE_RING_FILL: u8 = 2;
/// Positions of a Mackie ring (0 is all off).
const MACKIE_RING_POSITIONS: u16 = 11;

/// The bytes that show `unit` (0 to 1) on `key`; `max` is the resolution
/// the control sends at (127 or 16383; it decides 7- or 14-bit NRPN).
#[must_use]
pub fn value_bytes(profile: Option<&Profile>, key: ControlKey, unit: f32, max: u16) -> Vec<u8> {
    let known = profile.and_then(|p| p.control(key)).and_then(|c| c.group.feedback.map(|f| (f, c.index)));
    match known {
        Some((feedback, index)) => feedback_value(feedback, index, unit),
        None => control::encode(key, scaled(unit, max), max),
    }
}

/// A value at a feedback address of the profile.
fn feedback_value(feedback: Feedback, index: u16, unit: f32) -> Vec<u8> {
    let number = low7(feedback.first + index);
    let nibble = feedback.channel.saturating_sub(1) & 0x0F;
    let value = match feedback.style {
        RingStyle::Value => low7(scaled(unit, MAX_7BIT)),
        RingStyle::MackieRing => (MACKIE_RING_FILL << 4) | low7(scaled(unit, MACKIE_RING_POSITIONS)),
    };
    let status = if feedback.kind == ControlKind::Note { 0x90 } else { 0xB0 };
    vec![status | nibble, number, value]
}

/// The bytes that make `key`'s LED show `led`. `blink_on` is the phase
/// of softlight's own blinking, for a fading scene on a device that does
/// not blink by itself.
#[must_use]
pub fn led_bytes(profile: Option<&Profile>, key: ControlKey, led: Led, blink_on: bool) -> Vec<u8> {
    let Some((profile, control)) = profile.and_then(|p| Some((p, p.control(key)?))) else {
        let lit = match led {
            Led::On | Led::Running => true,
            Led::Fading => blink_on,
            Led::Off | Led::Available => false,
        };
        let max = key.kind.max_value();
        return control::encode(key, if lit { max } else { 0 }, max);
    };
    // A control the profile knows to have no light: nothing to send.
    let Some(leds) = profile.leds_of(control.group) else { return Vec::new() };
    let code = match led {
        Led::Off => leds.off,
        Led::On => leds.on,
        Led::Available => leds.available,
        Led::Running => leds.running,
        Led::Fading => leds.fading.unwrap_or(if blink_on { leds.running } else { leds.off }),
    };
    code_bytes(profile, led_address(control).unwrap_or(key), code)
}

/// Where a control's LED is addressed: its own message, or its group's
/// feedback address.
fn led_address(control: Control<'_>) -> Option<ControlKey> {
    match control.group.feedback {
        Some(feedback) => ControlKey::new(feedback.channel, feedback.kind, feedback.first + control.index),
        None => Some(control.key),
    }
}

/// One LED code on `key`: a colour message, or the control's message
/// with the code's value, on the code's channel if it has one.
fn code_bytes(profile: &Profile, key: ControlKey, code: LedCode) -> Vec<u8> {
    if let (Some([r, g, b]), Some((prefix, suffix))) = (code.rgb, &profile.rgb) {
        let mut bytes = prefix.clone();
        bytes.extend([low7(key.number), r & 0x7F, g & 0x7F, b & 0x7F]);
        bytes.extend(suffix);
        return bytes;
    }
    let channel = code.channel.unwrap_or(key.channel);
    let nibble = channel.saturating_sub(1) & 0x0F;
    let status = if key.kind == ControlKind::Note { 0x90 } else { 0xB0 };
    vec![status | nibble, low7(key.number), code.value & 0x7F]
}

/// The messages that write `text` on scribble strip `strip`: one per row,
/// the text running on from the first row to the next, cut to fit,
/// padded with spaces, accents dropped (the strips know ASCII only).
#[must_use]
pub fn lcd_bytes(lcd: &Lcd, strip: u8, text: &str) -> Vec<Vec<u8>> {
    let width = usize::from(lcd.width);
    let mut chars: Vec<u8> = text.chars().map(ascii).take(width * usize::from(lcd.rows)).collect();
    chars.resize(width * usize::from(lcd.rows), b' ');
    (0..lcd.rows)
        .map(|row| {
            let offset = u16::from(row) * u16::from(lcd.row_length) + u16::from(strip) * u16::from(lcd.width);
            let start = usize::from(row) * width;
            let mut bytes = lcd.header.clone();
            bytes.push(low7(offset));
            bytes.extend(chars.get(start..start + width).unwrap_or_default());
            bytes.push(0xF7);
            bytes
        })
        .collect()
}

/// A character as the strips can show it.
fn ascii(c: char) -> u8 {
    let folded = match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
        'À' | 'Â' | 'Ä' | 'Á' => 'A',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'î' | 'ï' | 'í' => 'i',
        'Î' | 'Ï' => 'I',
        'ô' | 'ö' | 'ó' | 'œ' => 'o',
        'Ô' | 'Ö' | 'Œ' => 'O',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'Ù' | 'Û' | 'Ü' => 'U',
        'ç' => 'c',
        'Ç' => 'C',
        '·' | '…' => '.',
        '«' | '»' => '"',
        other => other,
    };
    if folded.is_ascii() && !folded.is_ascii_control() { u8::try_from(folded).unwrap_or(b'?') } else { b'?' }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::MAX_14BIT;

    fn key(channel: u8, kind: ControlKind, number: u16) -> ControlKey {
        ControlKey::new(channel, kind, number).unwrap()
    }

    #[test]
    fn a_generic_device_gets_values_and_leds_on_the_same_message() {
        assert_eq!(value_bytes(None, key(1, ControlKind::Cc, 7), 0.5, 127), [0xB0, 7, 64]);
        assert_eq!(value_bytes(None, key(1, ControlKind::PitchBend, 0), 1.0, MAX_14BIT), [0xE0, 0x7F, 0x7F]);
        assert_eq!(led_bytes(None, key(1, ControlKind::Note, 36), Led::Running, false), [0x90, 36, 127]);
        assert_eq!(led_bytes(None, key(1, ControlKind::Note, 36), Led::Available, false), [0x90, 36, 0]);
        assert_eq!(led_bytes(None, key(2, ControlKind::Cc, 20), Led::On, false), [0xB1, 20, 127]);
        assert_eq!(led_bytes(None, key(1, ControlKind::Note, 36), Led::Fading, true), [0x90, 36, 127], "softlight blinks it");
        assert_eq!(led_bytes(None, key(1, ControlKind::Note, 36), Led::Fading, false), [0x90, 36, 0]);
    }

    #[test]
    fn strips_get_ascii_text_padded_on_two_rows() {
        let lcd = Lcd { header: vec![0xF0, 0x00, 0x00, 0x66, 0x14, 0x12], strips: 8, width: 7, rows: 2, row_length: 56 };
        let rows = lcd_bytes(&lcd, 1, "Spot 1 · intensité");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], [0xF0, 0x00, 0x00, 0x66, 0x14, 0x12, 7, b'S', b'p', b'o', b't', b' ', b'1', b' ', 0xF7]);
        assert_eq!(rows[1], [0xF0, 0x00, 0x00, 0x66, 0x14, 0x12, 56 + 7, b'.', b' ', b'i', b'n', b't', b'e', b'n', 0xF7]);
        let blank = lcd_bytes(&lcd, 7, "");
        assert_eq!(&blank[1][6..], [56 + 49, b' ', b' ', b' ', b' ', b' ', b' ', b' ', 0xF7]);
        assert_eq!(ascii('é'), b'e');
        assert_eq!(ascii('→'), b'?');
    }
}
