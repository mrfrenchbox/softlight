//! Pads seen by the system's game controller layer, through gilrs
//! (Windows.Gaming.Input on Windows, IOKit on macOS, with SDL's mapping
//! database): gilrs' buttons and axes in softlight's names, and which of
//! them to keep quiet because their Sony pad is read directly as HID
//! (`hid.rs`), so one pad never counts twice.
//!
//! Run on the « softlight manettes » thread (`hub.rs`), which owns the
//! `Gilrs` context; the translations are pure functions.

use crate::pad::{Axis, Button, Change, PadId, PadInfo, Source};

/// A gilrs button in softlight's names (`None`: one a show never uses).
#[must_use]
pub const fn button(button: gilrs::Button) -> Option<Button> {
    use gilrs::Button as G;
    Some(match button {
        G::South => Button::South,
        G::East => Button::East,
        G::West => Button::West,
        G::North => Button::North,
        G::LeftTrigger => Button::L1,
        G::RightTrigger => Button::R1,
        G::LeftTrigger2 => Button::L2,
        G::RightTrigger2 => Button::R2,
        G::Select => Button::Select,
        G::Start => Button::Start,
        G::Mode => Button::Home,
        G::LeftThumb => Button::L3,
        G::RightThumb => Button::R3,
        G::DPadUp => Button::DpadUp,
        G::DPadDown => Button::DpadDown,
        G::DPadLeft => Button::DpadLeft,
        G::DPadRight => Button::DpadRight,
        _ => return None,
    })
}

/// A directional pad given as an axis counts as pressed past half-way.
const DPAD_AXIS: f32 = 0.5;

/// What a gilrs axis moving to `value` changes.
#[must_use]
pub fn axis(axis: gilrs::Axis, value: f32) -> Vec<Change> {
    use gilrs::Axis as G;
    let one = |a: Axis| vec![Change::Axis(a, value)];
    match axis {
        G::LeftStickX => one(Axis::LeftX),
        G::LeftStickY => one(Axis::LeftY),
        G::RightStickX => one(Axis::RightX),
        G::RightStickY => one(Axis::RightY),
        G::DPadX => vec![Change::Button(Button::DpadLeft, value < -DPAD_AXIS), Change::Button(Button::DpadRight, value > DPAD_AXIS)],
        G::DPadY => vec![Change::Button(Button::DpadDown, value < -DPAD_AXIS), Change::Button(Button::DpadUp, value > DPAD_AXIS)],
        _ => Vec::new(),
    }
}

/// What a gilrs event changes (`Connected` is made by the caller, which
/// knows the pad).
#[must_use]
pub fn changes(event: &gilrs::EventType) -> Vec<Change> {
    use gilrs::EventType as E;
    match *event {
        E::ButtonPressed(b, _) => button(b).map(|b| Change::Button(b, true)).into_iter().collect(),
        E::ButtonReleased(b, _) => button(b).map(|b| Change::Button(b, false)).into_iter().collect(),
        // The triggers' depth comes as a button's value.
        E::ButtonChanged(gilrs::Button::LeftTrigger2, value, _) => vec![Change::Axis(Axis::L2, value)],
        E::ButtonChanged(gilrs::Button::RightTrigger2, value, _) => vec![Change::Axis(Axis::R2, value)],
        E::AxisChanged(a, value, _) => axis(a, value),
        E::Disconnected => vec![Change::Disconnected],
        _ => Vec::new(),
    }
}

/// The pad's id for softlight (gilrs' own number).
#[must_use]
pub fn pad_id(id: gilrs::GamepadId) -> PadId {
    PadId(usize::from(id) as u64)
}

/// What a gilrs pad is.
#[must_use]
pub fn info(pad: &gilrs::Gamepad<'_>) -> PadInfo {
    PadInfo { name: pad.name().to_owned(), source: Source::System, vendor: pad.vendor_id(), product: pad.product_id() }
}

/// Whether a pad with these numbers is read as HID right now (`serving`):
/// its gilrs twin is kept quiet.
#[must_use]
pub fn twin_of_hid(info: &PadInfo, serving: &[(u16, u16)]) -> bool {
    match (info.vendor, info.product) {
        (Some(v), Some(p)) => serving.contains(&(v, p)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gilrs_buttons_take_softlight_s_names() {
        assert_eq!(button(gilrs::Button::South), Some(Button::South));
        assert_eq!(button(gilrs::Button::LeftTrigger), Some(Button::L1));
        assert_eq!(button(gilrs::Button::RightTrigger2), Some(Button::R2));
        assert_eq!(button(gilrs::Button::Mode), Some(Button::Home));
        assert_eq!(button(gilrs::Button::C), None);
    }

    #[test]
    fn a_directional_pad_given_as_axes_becomes_buttons() {
        assert_eq!(axis(gilrs::Axis::DPadX, -1.0), vec![Change::Button(Button::DpadLeft, true), Change::Button(Button::DpadRight, false)]);
        assert_eq!(axis(gilrs::Axis::DPadY, 1.0), vec![Change::Button(Button::DpadDown, false), Change::Button(Button::DpadUp, true)]);
        assert_eq!(axis(gilrs::Axis::LeftStickY, 0.25), vec![Change::Axis(Axis::LeftY, 0.25)]);
        assert!(axis(gilrs::Axis::LeftZ, 0.25).is_empty());
    }

    #[test]
    fn a_pad_read_as_hid_keeps_its_gilrs_twin_quiet() {
        let sony = PadInfo { name: "DualSense".to_owned(), source: Source::System, vendor: Some(0x054c), product: Some(0x0ce6) };
        assert!(twin_of_hid(&sony, &[(0x054c, 0x0ce6)]));
        assert!(!twin_of_hid(&sony, &[]));
        let unknown = PadInfo { vendor: None, ..sony };
        assert!(!twin_of_hid(&unknown, &[(0x054c, 0x0ce6)]));
    }
}
