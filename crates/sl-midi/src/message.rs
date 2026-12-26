//! Raw MIDI bytes into messages. A port may hand over several messages
//! in one buffer (CoreMIDI packets), use running status (a channel
//! message without its status byte, repeating the last one), slip a
//! real-time byte (clock) into the middle of another message, or send a
//! system-exclusive message of any length: `Parser` reads all of that,
//! one byte at a time, and keeps system-exclusive messages up to
//! `SYSEX_LIMIT` bytes (longer ones are dropped whole).
//!
//! One `Parser` per input port, owned by that port's callback (`hub.rs`):
//! it runs on the system's MIDI thread (midir's callback), for every
//! buffer the port receives. It never blocks; it allocates only to hold a
//! system-exclusive message.

/// The longest system-exclusive message kept, `F0` and `F7` included.
/// Controllers answer identity requests and send short dumps; anything
/// longer is not for softlight and is dropped.
pub const SYSEX_LIMIT: usize = 256;

/// A decoded MIDI message. Channels are numbered 1 to 16, as printed on
/// devices and in their manuals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// A key or pad pressed (velocity 1 to 127).
    NoteOn { channel: u8, note: u8, velocity: u8 },
    /// A key or pad released; a note-on with velocity 0 is one too.
    NoteOff { channel: u8, note: u8 },
    /// A control change: fader, knob, encoder or button (0 to 127).
    ControlChange { channel: u8, control: u8, value: u8 },
    /// A program change: some foot switches and pads send these.
    ProgramChange { channel: u8, program: u8 },
    /// Pitch bend, 0 to 16383 (8192 in the middle): the motor faders of
    /// Mackie Control surfaces send their position this way.
    PitchBend { channel: u8, value: u16 },
    /// One of the 24 clock pulses per beat.
    Clock,
    /// The sender's transport started from the beginning.
    Start,
    /// The sender's transport went on from where it stopped.
    Continue,
    /// The sender's transport stopped (its clock may keep running).
    Stop,
    /// A piece of a timecode: the data byte of a quarter frame.
    QuarterFrame(u8),
    /// A system-exclusive message, `F0` to `F7` included.
    SysEx(Vec<u8>),
}

const NOTE_OFF: u8 = 0x80;
const NOTE_ON: u8 = 0x90;
const POLY_PRESSURE: u8 = 0xA0;
const CONTROL_CHANGE: u8 = 0xB0;
const PROGRAM_CHANGE: u8 = 0xC0;
const CHANNEL_PRESSURE: u8 = 0xD0;
const PITCH_BEND: u8 = 0xE0;
const SYSEX_START: u8 = 0xF0;
const SYSEX_END: u8 = 0xF7;
const QUARTER_FRAME: u8 = 0xF1;
const CLOCK: u8 = 0xF8;
const START: u8 = 0xFA;
const CONTINUE: u8 = 0xFB;
const STOP: u8 = 0xFC;
/// First real-time status byte: these may come between any two bytes.
const REAL_TIME: u8 = 0xF8;

/// The messages in `bytes`, one after the other, to send: each from its
/// status byte up to the next one (a system-exclusive message keeps its
/// end). Ports take one message at a time. Data before any status byte
/// is left out.
pub fn split(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let is_start = |byte: &u8| *byte >= 0x80 && *byte != SYSEX_END;
    let mut rest = bytes.iter().position(is_start).map_or(&[][..], |first| &bytes[first..]);
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let next = rest.iter().skip(1).position(is_start).map_or(rest.len(), |i| i + 1);
        let (message, after) = rest.split_at(next);
        rest = after;
        Some(message)
    })
}

/// Where the parser is inside the stream.
#[derive(Debug, Default)]
enum Inside {
    /// Between messages, or after a system message that ended running
    /// status: data bytes without a status are dropped.
    #[default]
    Nothing,
    /// A channel message: its status, the data bytes so far, how many.
    Channel { status: u8, data: [u8; 2], len: usize },
    /// A quarter frame, waiting for its data byte.
    QuarterFrame,
    /// A system common message's data bytes, read and dropped.
    Skipping { left: usize },
    /// A system-exclusive message; `None` once it grew too long.
    SysEx(Option<Vec<u8>>),
}

/// Reads a MIDI byte stream into messages (see the module's header).
#[derive(Debug, Default)]
pub struct Parser {
    inside: Inside,
}

impl Parser {
    /// A parser between messages.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads `bytes`, handing each complete message to `out`, in order.
    /// What is left unfinished waits for the next call.
    pub fn feed(&mut self, bytes: &[u8], out: &mut impl FnMut(Message)) {
        for &byte in bytes {
            self.byte(byte, out);
        }
    }

    fn byte(&mut self, byte: u8, out: &mut impl FnMut(Message)) {
        if byte >= REAL_TIME {
            if let Some(message) = real_time(byte) {
                out(message);
            }
            return;
        }
        if byte >= 0x80 {
            self.status(byte, out);
            return;
        }
        self.data(byte, out);
    }

    /// A status byte (not real-time): the start of a new message.
    fn status(&mut self, byte: u8, out: &mut impl FnMut(Message)) {
        if byte == SYSEX_END {
            if let Inside::SysEx(Some(mut bytes)) = std::mem::take(&mut self.inside) {
                bytes.push(SYSEX_END);
                out(Message::SysEx(bytes));
            }
            return;
        }
        self.inside = match byte {
            SYSEX_START => Inside::SysEx(Some(vec![SYSEX_START])),
            QUARTER_FRAME => Inside::QuarterFrame,
            // Song select: one data byte; song position: two; tune request
            // and undefined: none.
            0xF3 => Inside::Skipping { left: 1 },
            0xF2 => Inside::Skipping { left: 2 },
            0xF4..=0xF6 => Inside::Nothing,
            status => Inside::Channel { status, data: [0; 2], len: 0 },
        };
    }

    /// A data byte: part of the message in progress, if any.
    fn data(&mut self, byte: u8, out: &mut impl FnMut(Message)) {
        match &mut self.inside {
            Inside::Nothing => {}
            Inside::QuarterFrame => {
                self.inside = Inside::Nothing;
                out(Message::QuarterFrame(byte));
            }
            Inside::Skipping { left } => {
                *left = left.saturating_sub(1);
                if *left == 0 {
                    self.inside = Inside::Nothing;
                }
            }
            Inside::SysEx(bytes) => {
                if let Some(kept) = bytes {
                    if kept.len() + 1 < SYSEX_LIMIT {
                        kept.push(byte);
                    } else {
                        *bytes = None;
                    }
                }
            }
            Inside::Channel { status, data, len } => {
                if let Some(slot) = data.get_mut(*len) {
                    *slot = byte;
                }
                *len += 1;
                if *len == data_length(*status) {
                    // Running status: the next data bytes repeat this status.
                    *len = 0;
                    if let Some(message) = channel_message(*status, *data) {
                        out(message);
                    }
                }
            }
        }
    }
}

/// The message of a real-time byte softlight listens to; active sensing,
/// reset and the undefined ones are dropped.
const fn real_time(byte: u8) -> Option<Message> {
    match byte {
        CLOCK => Some(Message::Clock),
        START => Some(Message::Start),
        CONTINUE => Some(Message::Continue),
        STOP => Some(Message::Stop),
        _ => None,
    }
}

/// How many data bytes follow a channel status byte.
const fn data_length(status: u8) -> usize {
    match status & 0xF0 {
        PROGRAM_CHANGE | CHANNEL_PRESSURE => 1,
        _ => 2,
    }
}

/// A complete channel message; aftertouch is not used and gives none.
fn channel_message(status: u8, data: [u8; 2]) -> Option<Message> {
    let channel = (status & 0x0F) + 1;
    let [first, second] = data;
    match status & 0xF0 {
        NOTE_ON if second > 0 => Some(Message::NoteOn { channel, note: first, velocity: second }),
        NOTE_ON | NOTE_OFF => Some(Message::NoteOff { channel, note: first }),
        CONTROL_CHANGE => Some(Message::ControlChange { channel, control: first, value: second }),
        PROGRAM_CHANGE => Some(Message::ProgramChange { channel, program: first }),
        PITCH_BEND => Some(Message::PitchBend { channel, value: u16::from(first) | (u16::from(second) << 7) }),
        POLY_PRESSURE | CHANNEL_PRESSURE => None,
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(chunks: &[&[u8]]) -> Vec<Message> {
        let mut parser = Parser::new();
        let mut found = Vec::new();
        for chunk in chunks {
            parser.feed(chunk, &mut |m| found.push(m));
        }
        found
    }

    #[test]
    fn channels_are_numbered_from_one() {
        assert_eq!(parse(&[&[0x91, 60, 100]]), [Message::NoteOn { channel: 2, note: 60, velocity: 100 }]);
        assert_eq!(parse(&[&[0xBF, 7, 127]]), [Message::ControlChange { channel: 16, control: 7, value: 127 }]);
    }

    #[test]
    fn a_note_on_with_no_velocity_is_a_note_off() {
        assert_eq!(parse(&[&[0x90, 60, 0], &[0x80, 61, 64]]), [Message::NoteOff { channel: 1, note: 60 }, Message::NoteOff { channel: 1, note: 61 }]);
    }

    #[test]
    fn pitch_bend_program_change_and_running_status() {
        assert_eq!(parse(&[&[0xE0, 0x00, 0x40]]), [Message::PitchBend { channel: 1, value: 8192 }]);
        assert_eq!(parse(&[&[0xE0, 0x7F, 0x7F]]), [Message::PitchBend { channel: 1, value: 16383 }]);
        assert_eq!(parse(&[&[0xC2, 5]]), [Message::ProgramChange { channel: 3, program: 5 }]);
        // One status, three control changes: a fader moved fast.
        let found = parse(&[&[0xB0, 7, 10, 7, 11], &[7, 12]]);
        assert_eq!(found.len(), 3);
        assert_eq!(found[2], Message::ControlChange { channel: 1, control: 7, value: 12 });
    }

    #[test]
    fn several_messages_in_one_buffer_and_split_across_buffers() {
        let found = parse(&[&[0x90, 36, 127, 0xB0, 1], &[64]]);
        assert_eq!(found, [Message::NoteOn { channel: 1, note: 36, velocity: 127 }, Message::ControlChange { channel: 1, control: 1, value: 64 }]);
    }

    #[test]
    fn real_time_bytes_slip_into_other_messages() {
        let found = parse(&[&[0xB0, 0xF8, 7, 0xFE, 99, 0xFA, 0xFC, 0xFB]]);
        assert_eq!(found, [Message::Clock, Message::ControlChange { channel: 1, control: 7, value: 99 }, Message::Start, Message::Stop, Message::Continue]);
    }

    #[test]
    fn bytes_to_send_are_cut_into_whole_messages() {
        let nrpn = [0xB0, 99, 2, 0xB0, 98, 44, 0xB0, 6, 7, 0xB0, 38, 104];
        let cut: Vec<&[u8]> = split(&nrpn).collect();
        assert_eq!(cut, [&nrpn[0..3], &nrpn[3..6], &nrpn[6..9], &nrpn[9..12]]);
        let mixed = [0xF0, 1, 2, 0xF7, 0xC0, 5, 0x90, 1, 127];
        let cut: Vec<&[u8]> = split(&mixed).collect();
        assert_eq!(cut, [&mixed[0..4], &mixed[4..6], &mixed[6..9]]);
        assert_eq!(split(&[]).count(), 0);
        assert_eq!(split(&[0xF0, 1, 0x90]).count(), 2, "a system exclusive without its end is cut by what follows");
        assert_eq!(split(&[1, 2, 0x90, 3, 4]).collect::<Vec<_>>(), [&[0x90, 3, 4][..]], "data without a status is dropped");
    }

    #[test]
    fn data_without_a_status_and_aftertouch_are_dropped() {
        assert!(parse(&[&[7, 99, 12]]).is_empty());
        assert!(parse(&[&[0xA0, 60, 10, 0xD0, 30]]).is_empty());
        // A system common message ends running status.
        assert!(parse(&[&[0xB0, 7, 1, 0xF2, 0, 0, 7, 2]]).len() == 1);
    }

    #[test]
    fn system_exclusive_is_kept_whole_or_dropped_when_too_long() {
        let identity = [0xF0, 0x7E, 0x00, 0x06, 0x02, 0x47, 0xF7];
        assert_eq!(parse(&[&identity[..3], &identity[3..]]), [Message::SysEx(identity.to_vec())]);
        let mut long = vec![0xF0];
        long.extend(std::iter::repeat_n(0x11, SYSEX_LIMIT));
        long.push(0xF7);
        long.extend([0x90, 1, 2]);
        assert_eq!(parse(&[&long]), [Message::NoteOn { channel: 1, note: 1, velocity: 2 }], "the long dump is dropped, what follows is read");
        // A clock pulse in the middle of a dump does not cut it.
        assert_eq!(parse(&[&[0xF0, 1, 0xF8, 2, 0xF7]]), [Message::Clock, Message::SysEx(vec![0xF0, 1, 2, 0xF7])]);
    }

    #[test]
    fn a_quarter_frame_comes_between_two_channel_messages() {
        let found = parse(&[&[0xF1, 0x23, 0x90, 60, 100], &[0xF1], &[0x45]]);
        assert_eq!(found, [Message::QuarterFrame(0x23), Message::NoteOn { channel: 1, note: 60, velocity: 100 }, Message::QuarterFrame(0x45)]);
    }
}
