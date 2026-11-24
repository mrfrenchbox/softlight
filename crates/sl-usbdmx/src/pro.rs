//! The ENTTEC DMX USB Pro protocol ("Pro widget API"), spoken by the ENTTEC
//! DMX USB Pro and Pro Mk2 (first universe), ENTTEC DMXIS, the DMXking
//! ultraDMX family and the Eurolite USB-DMX512 PRO. Bytes only, no I/O,
//! never blocks: `enttec.rs` builds and reads these messages on the box's
//! own thread, and the transports carry them (`serial.rs`, or `raw_usb.rs`
//! for a Eurolite PRO without a COM port).
//!
//! A message is `0x7E, label, length LSB, length MSB, data…, 0xE7`, the
//! length counting the data bytes only (ENTTEC API v1.44; OLA
//! `BaseUsbProWidget`). Label 6 sends one DMX frame: start code 0x00 then
//! the slots. softlight always sends the 512 slots (518 bytes in all), as
//! QLC+ does: the API reads the length as the universe size. The widget
//! keeps repeating the last frame by itself at its own rate (40 frames a
//! second at most).
//!
//! Requests other than labels 3 and 6 turn the widget's port into an
//! input, so probing (`enttec.rs`: `ask_outputs`, `ask`) happens before
//! the first frame, and only for DMXking boxes.

use sl_dmx::{DMX_SLOTS, DmxFrame};

/// Start of every message.
pub const START: u8 = 0x7E;
/// End of every message.
pub const END: u8 = 0xE7;
/// Label 6, "Output Only Send DMX Packet Request".
pub const SEND_DMX: u8 = 0x06;
/// Label 3, "Get Widget Parameters" (firmware, break, MAB, rate).
pub const GET_PARAMETERS: u8 = 0x03;
/// Label 10, "Get Widget Serial Number": every Pro-protocol widget answers.
pub const GET_SERIAL: u8 = 0x0A;
/// Label 77 (DMXking extension): manufacturer ESTA id and name.
pub const GET_MANUFACTURER: u8 = 0x4D;
/// Label 78 (DMXking extension): device id and name.
pub const GET_DEVICE: u8 = 0x4E;
/// Labels 100 and 101: DMXking ultraDMX Pro outputs 1-2 and 3-4 (and
/// 0x64 + port on the ultraDMX MAX), same data as label 6.
pub const SEND_DMX_PORT_A: u8 = 0x64;
/// The longest data a message may carry (API v1.44; OLA drops longer).
pub const MAX_DATA: usize = 600;
/// Bytes of a DMX message: header (4), start code, 512 slots, end.
pub const DMX_MESSAGE_LEN: usize = 4 + 1 + DMX_SLOTS + 1;

/// The label 6 message for `frame` (start code 0 and 512 slots), written
/// into `out` without allocating. `label` is 6, or 0x64 + port on DMXking
/// boxes with several outputs.
pub fn dmx_message(label: u8, frame: &DmxFrame, out: &mut [u8; DMX_MESSAGE_LEN]) {
    // 513 data bytes: the start code and the 512 slots.
    let [low, high] = u16::try_from(DMX_SLOTS + 1).unwrap_or(u16::MAX).to_le_bytes();
    out[..5].copy_from_slice(&[START, label, low, high, 0x00]);
    out[5..5 + DMX_SLOTS].copy_from_slice(frame.slots());
    out[DMX_MESSAGE_LEN - 1] = END;
}

/// A request without much data (probes): `0x7E, label, length, data, 0xE7`.
/// Returns `None` when `data` is longer than a message may carry.
#[must_use]
pub fn request(label: u8, data: &[u8]) -> Option<Vec<u8>> {
    if data.len() > MAX_DATA {
        return None;
    }
    let [low, high] = u16::try_from(data.len()).ok()?.to_le_bytes();
    let mut message = Vec::with_capacity(data.len() + 5);
    message.extend_from_slice(&[START, label, low, high]);
    message.extend_from_slice(data);
    message.push(END);
    Some(message)
}

/// One message read back from a widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub label: u8,
    pub data: Vec<u8>,
}

/// Where the reader is inside a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Waiting for 0x7E; anything else is skipped.
    Start,
    Label,
    LengthLow,
    LengthHigh,
    Data,
    End,
}

/// Reads messages out of a byte stream. Data is read by its length (it
/// may hold 0x7E or 0xE7); a message whose length is impossible or whose
/// end byte is missing is dropped, and reading starts again at the next
/// 0x7E, as OLA does.
#[derive(Debug, Clone)]
pub struct Parser {
    step: Step,
    label: u8,
    length: usize,
    data: Vec<u8>,
}

impl Default for Parser {
    fn default() -> Self {
        Self { step: Step::Start, label: 0, length: 0, data: Vec::new() }
    }
}

impl Parser {
    /// Feeds bytes; returns every complete message they finish.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Reply> {
        let mut replies = Vec::new();
        for &byte in bytes {
            if let Some(reply) = self.push(byte) {
                replies.push(reply);
            }
        }
        replies
    }

    fn push(&mut self, byte: u8) -> Option<Reply> {
        match self.step {
            Step::Start => {
                if byte == START {
                    self.step = Step::Label;
                }
            }
            Step::Label => {
                self.label = byte;
                self.step = Step::LengthLow;
            }
            Step::LengthLow => {
                self.length = usize::from(byte);
                self.step = Step::LengthHigh;
            }
            Step::LengthHigh => {
                self.length |= usize::from(byte) << 8;
                self.data.clear();
                self.step = match self.length {
                    0 => Step::End,
                    n if n > MAX_DATA => Step::Start,
                    _ => Step::Data,
                };
            }
            Step::Data => {
                self.data.push(byte);
                if self.data.len() == self.length {
                    self.step = Step::End;
                }
            }
            Step::End => {
                self.step = Step::Start;
                if byte == END {
                    return Some(Reply { label: self.label, data: std::mem::take(&mut self.data) });
                }
            }
        }
        None
    }
}

/// A widget serial number from its label 10 reply: four BCD bytes, lowest
/// first ("02123691" from 0x91 0x36 0x12 0x02). `None` for a unit never
/// programmed (0xFFFFFFFF) or a reply of the wrong size.
#[must_use]
pub fn serial_number(data: &[u8]) -> Option<String> {
    let bytes: [u8; 4] = data.try_into().ok()?;
    if bytes == [0xFF; 4] {
        return None;
    }
    Some(bytes.iter().rev().map(|b| format!("{:02X}", b)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_sent_with_its_start_code_and_all_512_slots() {
        // The worked example: slots 1..3 = 255, 128, 0, the rest 0.
        let frame = DmxFrame::from_leading_slots(&[255, 128, 0]).unwrap();
        let mut out = [0; DMX_MESSAGE_LEN];
        dmx_message(SEND_DMX, &frame, &mut out);
        assert_eq!(out.len(), 518);
        assert_eq!(out[..10], [0x7E, 0x06, 0x01, 0x02, 0x00, 0xFF, 0x80, 0x00, 0x00, 0x00]);
        assert!(out[8..517].iter().all(|b| *b == 0));
        assert_eq!(out[517], 0xE7);
    }

    #[test]
    fn dmxking_outputs_use_their_own_label() {
        let mut out = [0; DMX_MESSAGE_LEN];
        dmx_message(SEND_DMX_PORT_A + 1, &DmxFrame::default(), &mut out);
        assert_eq!(out[..4], [0x7E, 0x65, 0x01, 0x02]);
    }

    #[test]
    fn requests_match_ola_test_vectors() {
        assert_eq!(request(0x00, &[]), Some(vec![0x7E, 0x00, 0x00, 0x00, 0xE7]));
        assert_eq!(request(GET_SERIAL, &[]), Some(vec![0x7E, 0x0A, 0x00, 0x00, 0xE7]));
        assert_eq!(request(0x0B, &[0xDE, 0xAD, 0xBE, 0xEF]), Some(vec![0x7E, 0x0B, 0x04, 0x00, 0xDE, 0xAD, 0xBE, 0xEF, 0xE7]));
        assert_eq!(request(GET_PARAMETERS, &[0, 0]), Some(vec![0x7E, 0x03, 0x02, 0x00, 0x00, 0x00, 0xE7]));
        assert_eq!(request(SEND_DMX, &[0; MAX_DATA + 1]), None);
    }

    #[test]
    fn the_reader_keeps_good_messages_and_drops_broken_ones() {
        // OLA's own receive test: three good messages among junk, one
        // message too long and one without its end byte.
        let stream = [
            0x7E, 0x00, 0x00, 0x00, 0xE7, //
            0x7E, 0x0B, 0x04, 0x00, 0xDE, 0xAD, 0xBE, 0xEF, 0xE7, //
            0xAA, 0xBB, //
            0x7E, 0xFF, 0xFF, 0xFF, 0xE7, //
            0x7E, 0x0A, 0x04, 0x00, 0xE7, 0xE7, 0x7E, 0xE7, 0xE7, //
            0x7E, 0x02, 0x04, 0x00, 0xDE, 0xAD, 0xBE, 0xEF, 0xAA,
        ];
        let replies = Parser::default().feed(&stream);
        assert_eq!(
            replies,
            vec![
                Reply { label: 0x00, data: vec![] },
                Reply { label: 0x0B, data: vec![0xDE, 0xAD, 0xBE, 0xEF] },
                Reply { label: 0x0A, data: vec![0xE7, 0xE7, 0x7E, 0xE7] },
            ]
        );
    }

    #[test]
    fn a_reply_split_across_reads_is_put_back_together() {
        let mut parser = Parser::default();
        assert!(parser.feed(&[0x7E, 0x0A, 0x04]).is_empty());
        assert_eq!(parser.feed(&[0x00, 0x91, 0x36, 0x12, 0x02, 0xE7]), vec![Reply { label: 0x0A, data: vec![0x91, 0x36, 0x12, 0x02] }]);
    }

    #[test]
    fn serial_numbers_are_read_from_bcd() {
        assert_eq!(serial_number(&[0x91, 0x36, 0x12, 0x02]).as_deref(), Some("02123691"));
        assert_eq!(serial_number(&[0xFF; 4]), None, "never programmed");
        assert_eq!(serial_number(&[0x01, 0x02]), None);
    }
}
