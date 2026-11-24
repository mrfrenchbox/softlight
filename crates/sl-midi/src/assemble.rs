//! Messages into control inputs: notes, 7-bit controls, 14-bit controls
//! (an MSB on CC n then an LSB on CC n + 32), NRPNs, pitch bend, program
//! changes; and the clock, start and stop of a sender's transport.
//!
//! A pair of controls is taken as one 14-bit control only once its LSB
//! has twice followed its MSB within `PAIR_WINDOW_US`: a real 14-bit
//! fader sends both in the same instant, while a button on CC n + 32
//! pressed just after fader n moved (the nanoKONTROL2's S buttons sit on
//! CC 32 to 39, right above its faders on CC 0 to 7) must stay a button.
//! Until then, and for every other control, CC n is a 7-bit control. As
//! the MIDI specification asks, an MSB alone sets the low part to 0 and
//! the LSB that follows completes the value.
//!
//! One `Assembler` per input port, next to its `Parser`, on the port's
//! callback thread (`hub.rs`). Fixed-size state, no allocation.

use crate::control::{ControlKey, ControlKind, MAX_7BIT, MAX_14BIT, Raw};
use crate::message::Message;

/// How close an LSB must follow its MSB to count as its pair, in
/// microseconds (the port's own timestamps).
pub const PAIR_WINDOW_US: u64 = 3_000;
/// How many close pairs make a 14-bit control.
const PAIRS_NEEDED: u8 = 2;
/// The NRPN parameter number, MSB and LSB.
const NRPN_MSB: u8 = 99;
const NRPN_LSB: u8 = 98;
/// The RPN parameter number, MSB and LSB (registered: pitch bend range,
/// tuning… a synthesizer's business, not softlight's).
const RPN_MSB: u8 = 101;
const RPN_LSB: u8 = 100;
/// Data entry, MSB and LSB.
const DATA_MSB: u8 = 6;
const DATA_LSB: u8 = 38;
/// Data increment and decrement.
const DATA_INCREMENT: u8 = 96;
const DATA_DECREMENT: u8 = 97;
/// The "no parameter" value of both parameter bytes.
const NULL_PARAMETER: u8 = 127;

/// What a port's messages mean to softlight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// A control moved, pressed or released.
    Control { key: ControlKey, raw: Raw },
    /// The sender's clock or transport.
    Clock(Clock),
    /// A system-exclusive message (at most `SYSEX_LIMIT` bytes).
    SysEx(Vec<u8>),
}

/// The clock and transport messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// One of 24 pulses per beat.
    Pulse,
    /// Transport started from the beginning.
    Start,
    /// Transport went on.
    Continue,
    /// Transport stopped.
    Stop,
}

/// Which parameter data entry goes to, per channel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Parameter {
    /// None chosen: CC 6 and 38 are ordinary controls.
    #[default]
    None,
    /// An NRPN, its number so far.
    Nrpn { msb: u8, lsb: u8 },
    /// An RPN: its data is swallowed.
    Rpn { msb: u8, lsb: u8 },
}

/// What one channel remembers.
#[derive(Debug, Clone, Copy, Default)]
struct Channel {
    /// The last MSB value of each CC 0 to 31.
    msb: [u8; 32],
    /// The last MSB control number and when it came, for pairing.
    last_msb: Option<(u8, u64)>,
    /// Close pairs seen so far, per CC 0 to 31 (`PAIRS_NEEDED` makes it
    /// a 14-bit control).
    pairs: [u8; 32],
    /// The parameter data entry goes to.
    parameter: Parameter,
    /// The data entry MSB, and whether an LSB was ever seen (the NRPN is
    /// then 14-bit).
    data_msb: u8,
    data_fine: bool,
}

/// Turns one port's messages into inputs (see the module's header).
#[derive(Debug, Default)]
pub struct Assembler {
    channels: [Channel; 16],
}

impl Assembler {
    /// An assembler that has seen nothing yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// What `message`, received at `at_us` (the port's timestamp, in
    /// microseconds), means; `None` when it only prepares another one
    /// (an NRPN number, an RPN) or is not used.
    pub fn take(&mut self, message: Message, at_us: u64) -> Option<Input> {
        match message {
            Message::NoteOn { channel, note, velocity } => control(channel, ControlKind::Note, note.into(), Raw::seven(velocity)),
            Message::NoteOff { channel, note } => control(channel, ControlKind::Note, note.into(), Raw::seven(0)),
            Message::ProgramChange { channel, program } => control(channel, ControlKind::Program, program.into(), Raw::seven(127)),
            Message::PitchBend { channel, value } => control(channel, ControlKind::PitchBend, 0, Raw::fourteen(value)),
            Message::ControlChange { channel, control: number, value } => self.control_change(channel, number, value, at_us),
            Message::Clock => Some(Input::Clock(Clock::Pulse)),
            Message::Start => Some(Input::Clock(Clock::Start)),
            Message::Continue => Some(Input::Clock(Clock::Continue)),
            Message::Stop => Some(Input::Clock(Clock::Stop)),
            Message::SysEx(bytes) => Some(Input::SysEx(bytes)),
        }
    }

    fn control_change(&mut self, channel: u8, number: u8, value: u8, at_us: u64) -> Option<Input> {
        let state = self.channels.get_mut(usize::from(channel.checked_sub(1)?))?;
        match number {
            NRPN_MSB | NRPN_LSB | RPN_MSB | RPN_LSB => {
                state.parameter = chosen(state.parameter, number, value);
                state.data_fine = false;
                None
            }
            DATA_MSB | DATA_LSB | DATA_INCREMENT | DATA_DECREMENT if state.parameter != Parameter::None => data_entry(state, channel, number, value),
            0..=31 => {
                let index = usize::from(number);
                state.msb[index] = value;
                state.last_msb = Some((number, at_us));
                if state.pairs[index] >= PAIRS_NEEDED {
                    control(channel, ControlKind::Cc14, number.into(), Raw::fourteen(u16::from(value) << 7))
                } else {
                    control(channel, ControlKind::Cc, number.into(), Raw::seven(value))
                }
            }
            32..=63 => lsb(state, channel, number, value, at_us),
            _ => {
                state.last_msb = None;
                control(channel, ControlKind::Cc, number.into(), Raw::seven(value))
            }
        }
    }
}

/// A control input, if the key is possible.
fn control(channel: u8, kind: ControlKind, number: u16, raw: Raw) -> Option<Input> {
    ControlKey::new(channel, kind, number).map(|key| Input::Control { key, raw })
}

/// The parameter chosen after CC `number` (99, 98, 101 or 100) gave
/// `value`. 127 on both bytes means no parameter (the "null" RPN/NRPN).
fn chosen(before: Parameter, number: u8, value: u8) -> Parameter {
    let (msb, lsb) = match (number, before) {
        (NRPN_MSB, Parameter::Nrpn { lsb, .. }) | (RPN_MSB, Parameter::Rpn { lsb, .. }) => (value, lsb),
        (NRPN_MSB | RPN_MSB, _) => (value, 0),
        (NRPN_LSB, Parameter::Nrpn { msb, .. }) | (RPN_LSB, Parameter::Rpn { msb, .. }) => (msb, value),
        _ => (0, value),
    };
    if msb == NULL_PARAMETER && lsb == NULL_PARAMETER {
        return Parameter::None;
    }
    if matches!(number, NRPN_MSB | NRPN_LSB) { Parameter::Nrpn { msb, lsb } } else { Parameter::Rpn { msb, lsb } }
}

/// Data entry for the chosen parameter: an NRPN gives its value (7-bit
/// until an LSB was seen, then 14-bit); an RPN's is swallowed, and so
/// are increments and decrements.
fn data_entry(state: &mut Channel, channel: u8, number: u8, value: u8) -> Option<Input> {
    let Parameter::Nrpn { msb, lsb } = state.parameter else { return None };
    let parameter = (u16::from(msb) << 7) | u16::from(lsb);
    match number {
        DATA_MSB => {
            state.data_msb = value;
            let raw = if state.data_fine { Raw::fourteen(u16::from(value) << 7) } else { Raw::seven(value) };
            control(channel, ControlKind::Nrpn, parameter, raw)
        }
        DATA_LSB => {
            state.data_fine = true;
            let full = (u16::from(state.data_msb) << 7) | u16::from(value);
            control(channel, ControlKind::Nrpn, parameter, Raw { value: full, max: MAX_14BIT })
        }
        _ => None,
    }
}

/// CC 32 to 63: the LSB of CC n − 32 when it pairs with it, otherwise a
/// 7-bit control of its own.
fn lsb(state: &mut Channel, channel: u8, number: u8, value: u8, at_us: u64) -> Option<Input> {
    let base = number - 32;
    let index = usize::from(base);
    let close = matches!(state.last_msb, Some((msb, at)) if msb == base && at_us.saturating_sub(at) <= PAIR_WINDOW_US);
    state.last_msb = None;
    if close && state.pairs[index] < PAIRS_NEEDED {
        state.pairs[index] += 1;
    }
    if state.pairs[index] >= PAIRS_NEEDED {
        let full = (u16::from(state.msb[index]) << 7) | u16::from(value);
        return control(channel, ControlKind::Cc14, base.into(), Raw { value: full, max: MAX_14BIT });
    }
    control(channel, ControlKind::Cc, number.into(), Raw { value: u16::from(value), max: MAX_7BIT })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cc(channel: u8, control: u8, value: u8) -> Message {
        Message::ControlChange { channel, control, value }
    }

    fn key(channel: u8, kind: ControlKind, number: u16) -> ControlKey {
        ControlKey::new(channel, kind, number).unwrap()
    }

    #[test]
    fn notes_controls_bends_and_programs() {
        let mut a = Assembler::new();
        assert_eq!(a.take(Message::NoteOn { channel: 1, note: 36, velocity: 90 }, 0), Some(Input::Control { key: key(1, ControlKind::Note, 36), raw: Raw::seven(90) }));
        assert_eq!(a.take(Message::NoteOff { channel: 1, note: 36 }, 0), Some(Input::Control { key: key(1, ControlKind::Note, 36), raw: Raw::seven(0) }));
        assert_eq!(a.take(cc(2, 70, 5), 0), Some(Input::Control { key: key(2, ControlKind::Cc, 70), raw: Raw::seven(5) }));
        assert_eq!(a.take(Message::PitchBend { channel: 9, value: 16383 }, 0), Some(Input::Control { key: key(9, ControlKind::PitchBend, 0), raw: Raw::fourteen(16383) }));
        assert_eq!(a.take(Message::ProgramChange { channel: 1, program: 4 }, 0), Some(Input::Control { key: key(1, ControlKind::Program, 4), raw: Raw::seven(127) }));
        assert_eq!(a.take(Message::Clock, 0), Some(Input::Clock(Clock::Pulse)));
        assert_eq!(a.take(Message::Stop, 0), Some(Input::Clock(Clock::Stop)));
    }

    #[test]
    fn a_14_bit_fader_is_found_by_its_pairs() {
        let mut a = Assembler::new();
        // First pair: still 7-bit, the pair is noted.
        assert_eq!(a.take(cc(1, 1, 0x40), 1_000), Some(Input::Control { key: key(1, ControlKind::Cc, 1), raw: Raw::seven(0x40) }));
        assert_eq!(a.take(cc(1, 33, 0x10), 1_200), Some(Input::Control { key: key(1, ControlKind::Cc, 33), raw: Raw::seven(0x10) }));
        // Second close pair: from now on one 14-bit control.
        a.take(cc(1, 1, 0x41), 50_000);
        assert_eq!(a.take(cc(1, 33, 0x20), 50_100), Some(Input::Control { key: key(1, ControlKind::Cc14, 1), raw: Raw::fourteen((0x41 << 7) | 0x20) }));
        // An MSB alone sets the low part to 0, the LSB then completes it.
        assert_eq!(a.take(cc(1, 1, 0x42), 90_000), Some(Input::Control { key: key(1, ControlKind::Cc14, 1), raw: Raw::fourteen(0x42 << 7) }));
        assert_eq!(a.take(cc(1, 33, 0x01), 200_000), Some(Input::Control { key: key(1, ControlKind::Cc14, 1), raw: Raw::fourteen((0x42 << 7) | 1) }), "a fine adjustment sends the LSB alone");
        // Another channel knows nothing of it.
        assert_eq!(a.take(cc(2, 1, 3), 0), Some(Input::Control { key: key(2, ControlKind::Cc, 1), raw: Raw::seven(3) }));
    }

    #[test]
    fn a_button_on_cc_n_plus_32_pressed_after_fader_n_stays_a_button() {
        let mut a = Assembler::new();
        // nanoKONTROL2: fader 1 on CC 0, its S button on CC 32, pressed
        // a tenth of a second after the fader moved, several times.
        for round in 0..5u64 {
            a.take(cc(1, 0, 60), round * 1_000_000);
            let pressed = a.take(cc(1, 32, 127), round * 1_000_000 + 100_000);
            assert_eq!(pressed, Some(Input::Control { key: key(1, ControlKind::Cc, 32), raw: Raw::seven(127) }));
        }
        assert_eq!(a.take(cc(1, 0, 61), 9_000_000), Some(Input::Control { key: key(1, ControlKind::Cc, 0), raw: Raw::seven(61) }));
    }

    #[test]
    fn nrpn_values_in_7_and_14_bits() {
        let mut a = Assembler::new();
        assert_eq!(a.take(cc(1, 99, 1), 0), None);
        assert_eq!(a.take(cc(1, 98, 2), 0), None);
        let number = (1 << 7) | 2;
        assert_eq!(a.take(cc(1, 6, 100), 0), Some(Input::Control { key: key(1, ControlKind::Nrpn, number), raw: Raw::seven(100) }));
        assert_eq!(a.take(cc(1, 38, 5), 0), Some(Input::Control { key: key(1, ControlKind::Nrpn, number), raw: Raw::fourteen((100 << 7) | 5) }));
        // Now 14-bit: an MSB alone counts as MSB << 7.
        assert_eq!(a.take(cc(1, 6, 1), 0), Some(Input::Control { key: key(1, ControlKind::Nrpn, number), raw: Raw::fourteen(1 << 7) }));
        assert_eq!(a.take(cc(1, 96, 1), 0), None, "increments are not used");
        // The null parameter gives CC 6 back to ordinary use.
        a.take(cc(1, 99, 127), 0);
        a.take(cc(1, 98, 127), 0);
        assert_eq!(a.take(cc(1, 6, 9), 0), Some(Input::Control { key: key(1, ControlKind::Cc, 6), raw: Raw::seven(9) }));
    }

    #[test]
    fn rpn_data_is_swallowed() {
        let mut a = Assembler::new();
        a.take(cc(1, 101, 0), 0);
        a.take(cc(1, 100, 0), 0);
        assert_eq!(a.take(cc(1, 6, 2), 0), None);
        assert_eq!(a.take(cc(1, 38, 0), 0), None);
        assert_eq!(a.take(cc(1, 7, 2), 0), Some(Input::Control { key: key(1, ControlKind::Cc, 7), raw: Raw::seven(2) }));
    }
}
