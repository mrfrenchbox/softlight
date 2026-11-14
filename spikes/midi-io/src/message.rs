//! Decoding of the channel messages a controller sends, and the feedback
//! message that lights its LED or moves its motor fader back.

/// A decoded MIDI channel message. Channels are 1..=16, as printed on devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiMessage {
    NoteOn { channel: u8, note: u8, velocity: u8 },
    NoteOff { channel: u8, note: u8 },
    ControlChange { channel: u8, control: u8, value: u8 },
    PitchBend { channel: u8, value: u16 },
    Other,
}

const NOTE_OFF: u8 = 0x80;
const NOTE_ON: u8 = 0x90;
const CONTROL_CHANGE: u8 = 0xB0;
const PITCH_BEND: u8 = 0xE0;
/// Velocity sent back to turn a pad LED fully on.
const LED_ON: u8 = 127;

/// Decodes one MIDI message. Anything unexpected becomes `Other`.
#[must_use]
pub fn decode(bytes: &[u8]) -> MidiMessage {
    let [status, data1, data2] = match bytes {
        [s, d1, d2, ..] => [*s, *d1 & 0x7F, *d2 & 0x7F],
        _ => return MidiMessage::Other,
    };
    let channel = (status & 0x0F) + 1;
    match status & 0xF0 {
        NOTE_ON if data2 > 0 => MidiMessage::NoteOn {
            channel,
            note: data1,
            velocity: data2,
        },
        // A note-on with velocity 0 is a note-off by convention.
        NOTE_ON | NOTE_OFF => MidiMessage::NoteOff {
            channel,
            note: data1,
        },
        CONTROL_CHANGE => MidiMessage::ControlChange {
            channel,
            control: data1,
            value: data2,
        },
        PITCH_BEND => MidiMessage::PitchBend {
            channel,
            value: u16::from(data1) | (u16::from(data2) << 7),
        },
        _ => MidiMessage::Other,
    }
}

/// The message to send back so the controller shows the new state:
/// pad LED on while pressed, fader or knob LED ring at the received value.
#[must_use]
pub fn feedback(message: MidiMessage) -> Option<[u8; 3]> {
    let status = |kind: u8, channel: u8| kind | (channel.saturating_sub(1) & 0x0F);
    match message {
        MidiMessage::NoteOn { channel, note, .. } => Some([status(NOTE_ON, channel), note, LED_ON]),
        MidiMessage::NoteOff { channel, note } => Some([status(NOTE_ON, channel), note, 0]),
        MidiMessage::ControlChange {
            channel,
            control,
            value,
        } => Some([status(CONTROL_CHANGE, channel), control, value]),
        MidiMessage::PitchBend { .. } | MidiMessage::Other => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_note_on_with_channel_numbered_from_one() {
        assert_eq!(
            decode(&[0x91, 60, 100]),
            MidiMessage::NoteOn {
                channel: 2,
                note: 60,
                velocity: 100
            }
        );
    }

    #[test]
    fn note_on_with_zero_velocity_is_a_note_off() {
        assert_eq!(
            decode(&[0x90, 60, 0]),
            MidiMessage::NoteOff {
                channel: 1,
                note: 60
            }
        );
        assert_eq!(
            decode(&[0x80, 60, 64]),
            MidiMessage::NoteOff {
                channel: 1,
                note: 60
            }
        );
    }

    #[test]
    fn decodes_control_change_and_pitch_bend() {
        assert_eq!(
            decode(&[0xB0, 7, 127]),
            MidiMessage::ControlChange {
                channel: 1,
                control: 7,
                value: 127
            }
        );
        assert_eq!(
            decode(&[0xE0, 0x00, 0x40]),
            MidiMessage::PitchBend {
                channel: 1,
                value: 8192
            }
        );
    }

    #[test]
    fn short_or_system_messages_are_other() {
        assert_eq!(decode(&[0xF8]), MidiMessage::Other);
        assert_eq!(decode(&[0xF0, 1, 2, 0xF7]), MidiMessage::Other);
    }

    #[test]
    fn feedback_lights_pads_and_echoes_faders() {
        assert_eq!(
            feedback(MidiMessage::NoteOn {
                channel: 3,
                note: 36,
                velocity: 20
            }),
            Some([0x92, 36, 127])
        );
        assert_eq!(
            feedback(MidiMessage::NoteOff {
                channel: 3,
                note: 36
            }),
            Some([0x92, 36, 0])
        );
        assert_eq!(
            feedback(MidiMessage::ControlChange {
                channel: 1,
                control: 48,
                value: 64
            }),
            Some([0xB0, 48, 64])
        );
        assert_eq!(feedback(MidiMessage::Other), None);
    }
}
