//! Sony pads read as HID devices: which USB numbers are a DualSense or a
//! DualShock 4, and what their input reports say, byte by byte. Used when
//! the system's game controller layer does not show the pad (`hid.rs`).
//!
//! The layouts (as documented by the Linux `hid-playstation` and
//! `hid-sony` drivers and SDL's `SDL_hidapi_ps4.c` / `SDL_hidapi_ps5.c`),
//! the report id first, as hidapi gives it:
//!
//! | Pad, link | Report | Sticks LX LY RX RY | L2 R2 | Buttons |
//! |---|---|---|---|---|
//! | DualSense, USB | `0x01`, 64 bytes | 1–4 | 5, 6 | 8, 9, 10 |
//! | DualSense, Bluetooth (simple) | `0x01`, 10 bytes | 1–4 | 8, 9 | 5, 6, 7 |
//! | DualSense, Bluetooth (full) | `0x31`, 78 bytes | 2–5 | 6, 7 | 9, 10, 11 |
//! | DualShock 4, USB or Bluetooth (simple) | `0x01` | 1–4 | 8, 9 | 5, 6, 7 |
//! | DualShock 4, Bluetooth (full) | `0x11` | 3–6 | 10, 11 | 7, 8, 9 |
//!
//! First button byte: the directional pad as a hat in the low four bits
//! (0 up, then clockwise by eighths, 8 and more at rest), then square,
//! cross, circle, triangle. Second: L1, R1, L2, R2, Create/Share, Options,
//! L3, R3. Third: PS, touchpad, mute (DualSense). Sticks are 0..255 with
//! 128 in the middle and down positive; triggers 0..255.
//!
//! Pure functions, called by a HID pad's reading thread for each report.

use crate::pad::{Axis, Button, PadState};

/// Sony's USB vendor number.
pub const SONY: u16 = 0x054c;

/// Which Sony pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// PlayStation 5 (and the Edge).
    DualSense,
    /// PlayStation 4.
    DualShock4,
}

impl Model {
    /// The pad with these USB numbers, if it is one of Sony's.
    #[must_use]
    pub const fn of(vendor: u16, product: u16) -> Option<Self> {
        if vendor != SONY {
            return None;
        }
        match product {
            0x0ce6 | 0x0df2 => Some(Self::DualSense),
            0x05c4 | 0x09cc | 0x0ba0 => Some(Self::DualShock4),
            _ => None,
        }
    }

    /// Its name, for the screen.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::DualSense => "DualSense (PS5)",
            Self::DualShock4 => "DualShock 4 (PS4)",
        }
    }
}

/// Where a report keeps each part.
#[derive(Debug, Clone, Copy)]
struct Layout {
    /// The first stick byte (LX, then LY, RX, RY).
    sticks: usize,
    /// L2 and R2.
    triggers: usize,
    /// The three button bytes.
    buttons: usize,
    /// The shortest report holding all of them.
    length: usize,
}

/// The layout of a report, from its id and length.
const fn layout(model: Model, report: &[u8]) -> Option<Layout> {
    let (Some(&id), length) = (report.first(), report.len()) else { return None };
    let found = match (model, id) {
        (Model::DualSense, 0x01) if length >= 64 => Layout { sticks: 1, triggers: 5, buttons: 8, length: 11 },
        (Model::DualSense, 0x01) => Layout { sticks: 1, triggers: 8, buttons: 5, length: 10 },
        (Model::DualSense, 0x31) => Layout { sticks: 2, triggers: 6, buttons: 9, length: 12 },
        (Model::DualShock4, 0x01) => Layout { sticks: 1, triggers: 8, buttons: 5, length: 10 },
        (Model::DualShock4, 0x11) => Layout { sticks: 3, triggers: 10, buttons: 7, length: 12 },
        _ => return None,
    };
    if length < found.length { None } else { Some(found) }
}

/// What one input report says; `None` for a report that is not an input
/// report this reader knows, or too short.
#[must_use]
pub fn parse(model: Model, report: &[u8]) -> Option<PadState> {
    let at = layout(model, report)?;
    let byte = |i: usize| report.get(i).copied().unwrap_or(0);
    let mut state = PadState::default();
    let sticks = [(Axis::LeftX, false), (Axis::LeftY, true), (Axis::RightX, false), (Axis::RightY, true)];
    for (offset, (axis, flipped)) in sticks.into_iter().enumerate() {
        let value = stick(byte(at.sticks + offset));
        state.set_axis(axis, if flipped { -value } else { value });
    }
    state.set_axis(Axis::L2, f32::from(byte(at.triggers)) / 255.0);
    state.set_axis(Axis::R2, f32::from(byte(at.triggers + 1)) / 255.0);
    buttons(&mut state, [byte(at.buttons), byte(at.buttons + 1), byte(at.buttons + 2)], model);
    Some(state)
}

/// A stick byte as −1..1 (128 in the middle).
fn stick(raw: u8) -> f32 {
    ((f32::from(raw) - 127.5) / 127.5).clamp(-1.0, 1.0)
}

/// The three button bytes.
fn buttons(state: &mut PadState, [first, second, third]: [u8; 3], model: Model) {
    let hat = first & 0x0f;
    // Up, up-right, right, down-right, down, down-left, left, up-left.
    state.set(Button::DpadUp, matches!(hat, 0 | 1 | 7));
    state.set(Button::DpadRight, matches!(hat, 1..=3));
    state.set(Button::DpadDown, matches!(hat, 3..=5));
    state.set(Button::DpadLeft, matches!(hat, 5..=7));
    let bits = [
        (first, 0x10, Button::West),
        (first, 0x20, Button::South),
        (first, 0x40, Button::East),
        (first, 0x80, Button::North),
        (second, 0x01, Button::L1),
        (second, 0x02, Button::R1),
        (second, 0x04, Button::L2),
        (second, 0x08, Button::R2),
        (second, 0x10, Button::Select),
        (second, 0x20, Button::Start),
        (second, 0x40, Button::L3),
        (second, 0x80, Button::R3),
        (third, 0x01, Button::Home),
        (third, 0x02, Button::Touchpad),
    ];
    for (byte, mask, button) in bits {
        state.set(button, byte & mask != 0);
    }
    // The DualShock 4 counts its reports in the rest of that byte.
    state.set(Button::Mute, model == Model::DualSense && third & 0x04 != 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report of `length` bytes, at rest: sticks centred, hat at rest.
    fn at_rest(id: u8, length: usize, sticks: usize, buttons: usize) -> Vec<u8> {
        let mut report = vec![0; length];
        report[0] = id;
        report[sticks..sticks + 4].fill(0x80);
        report[buttons] = 0x08;
        report
    }

    #[test]
    fn sony_pads_are_known_by_their_numbers() {
        assert_eq!(Model::of(0x054c, 0x0ce6), Some(Model::DualSense));
        assert_eq!(Model::of(0x054c, 0x0df2), Some(Model::DualSense));
        assert_eq!(Model::of(0x054c, 0x09cc), Some(Model::DualShock4));
        assert_eq!(Model::of(0x054c, 0x1234), None);
        assert_eq!(Model::of(0x045e, 0x0ce6), None, "not Sony");
    }

    #[test]
    fn a_dualsense_on_usb_at_rest_reads_nothing_held() {
        let report = at_rest(0x01, 64, 1, 8);
        let state = parse(Model::DualSense, &report).unwrap();
        assert_eq!(state.buttons, 0);
        assert!(state.axis(Axis::LeftX).abs() < 0.01 && state.axis(Axis::RightY).abs() < 0.01);
        assert_eq!(state.axis(Axis::L2), 0.0);
    }

    #[test]
    fn a_dualsense_on_usb_says_its_sticks_triggers_and_buttons() {
        let mut report = at_rest(0x01, 64, 1, 8);
        report[1] = 0xff; // left stick right
        report[2] = 0x00; // left stick up
        report[4] = 0xff; // right stick down
        report[5] = 0x80; // L2 half
        report[6] = 0xff; // R2 full
        report[8] = 0x20 | 0x02; // cross, hat right
        report[9] = 0x01 | 0x20; // L1, Options
        report[10] = 0x01 | 0x04; // PS, mute
        let state = parse(Model::DualSense, &report).unwrap();
        assert!((state.axis(Axis::LeftX) - 1.0).abs() < 1e-6);
        assert!((state.axis(Axis::LeftY) - 1.0).abs() < 1e-6, "up is positive");
        assert!((state.axis(Axis::RightY) + 1.0).abs() < 1e-6);
        assert!((state.axis(Axis::L2) - 128.0 / 255.0).abs() < 1e-6);
        assert!((state.axis(Axis::R2) - 1.0).abs() < 1e-6);
        let held: Vec<Button> = state.held().collect();
        assert_eq!(held, vec![Button::South, Button::L1, Button::DpadRight, Button::Start, Button::Home, Button::Mute]);
    }

    #[test]
    fn a_dualsense_on_bluetooth_reads_its_simple_and_full_reports() {
        let mut simple = at_rest(0x01, 10, 1, 5);
        simple[5] = 0x40 | 0x04; // circle, hat down
        simple[6] = 0x02; // R1
        simple[9] = 0xff; // R2
        let state = parse(Model::DualSense, &simple).unwrap();
        assert_eq!(state.held().collect::<Vec<_>>(), vec![Button::East, Button::R1, Button::DpadDown]);
        assert!((state.axis(Axis::R2) - 1.0).abs() < 1e-6);
        let mut full = at_rest(0x31, 78, 2, 9);
        full[1] = 0x10; // sequence and tag
        full[2] = 0x00; // left stick left
        full[6] = 0xff; // L2
        full[9] = 0x80 | 0x06; // triangle, hat left
        full[10] = 0x10; // Create
        full[11] = 0x02; // touchpad
        let state = parse(Model::DualSense, &full).unwrap();
        assert!((state.axis(Axis::LeftX) + 1.0).abs() < 1e-6);
        assert!((state.axis(Axis::L2) - 1.0).abs() < 1e-6);
        assert_eq!(state.held().collect::<Vec<_>>(), vec![Button::North, Button::DpadLeft, Button::Select, Button::Touchpad]);
    }

    #[test]
    fn a_dualshock_4_reads_on_usb_and_bluetooth() {
        let mut usb = at_rest(0x01, 64, 1, 5);
        usb[5] = 0x10 | 0x07; // square, hat up-left
        usb[7] = 0x01 | 0x04 | 0xf8; // PS, then the report counter: not mute
        usb[8] = 0xff;
        let state = parse(Model::DualShock4, &usb).unwrap();
        assert_eq!(state.held().collect::<Vec<_>>(), vec![Button::West, Button::DpadUp, Button::DpadLeft, Button::Home]);
        assert!((state.axis(Axis::L2) - 1.0).abs() < 1e-6);
        let mut bluetooth = at_rest(0x11, 78, 3, 7);
        bluetooth[8] = 0x80; // R3
        bluetooth[11] = 0x80;
        let state = parse(Model::DualShock4, &bluetooth).unwrap();
        assert_eq!(state.held().collect::<Vec<_>>(), vec![Button::R3]);
        assert!((state.axis(Axis::R2) - 128.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn unknown_or_short_reports_are_left_out() {
        assert_eq!(parse(Model::DualSense, &[]), None);
        assert_eq!(parse(Model::DualSense, &[0x01, 0x80, 0x80]), None);
        assert_eq!(parse(Model::DualSense, &at_rest(0x05, 64, 1, 8)), None, "a feature report");
        assert_eq!(parse(Model::DualShock4, &[0x11, 0, 0, 0x80]), None);
        assert_eq!(parse(Model::DualShock4, &at_rest(0x31, 78, 2, 9)), None, "a DualSense report id");
    }
}
