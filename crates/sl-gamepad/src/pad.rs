//! What a gamepad is made of, whatever its maker: buttons (a PlayStation
//! pad's cross is an Xbox pad's A, the « South » button), two sticks and
//! two triggers as numbers, and what changes between two readings.
//!
//! Plain values, built by the reading threads (`hub.rs`, `system.rs`,
//! `hid.rs`) and read by the application's tick through `Tracker`.

use serde::{Deserialize, Serialize};

/// A gamepad's button, named by its place (the PlayStation and Xbox names
/// are in `label`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Button {
    /// Cross on a PlayStation pad, A on an Xbox pad.
    South,
    /// Circle, B.
    East,
    /// Square, X.
    West,
    /// Triangle, Y.
    North,
    /// L1, LB.
    L1,
    /// R1, RB.
    R1,
    /// L2, LT, pressed (its depth is `Axis::L2`).
    L2,
    /// R2, RT, pressed (its depth is `Axis::R2`).
    R2,
    /// Create (DualSense), Share (DualShock 4), View or Back (Xbox).
    Select,
    /// Options, Menu or Start.
    Start,
    /// The PS or Xbox button.
    Home,
    /// The left stick pressed.
    L3,
    /// The right stick pressed.
    R3,
    /// The directional pad.
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    /// The touchpad pressed (PlayStation).
    Touchpad,
    /// The microphone button (DualSense).
    Mute,
}

impl Button {
    /// Every button, in the order the screen lists them.
    pub const ALL: [Self; 19] = [
        Self::South,
        Self::East,
        Self::West,
        Self::North,
        Self::L1,
        Self::R1,
        Self::L2,
        Self::R2,
        Self::DpadUp,
        Self::DpadDown,
        Self::DpadLeft,
        Self::DpadRight,
        Self::Select,
        Self::Start,
        Self::Home,
        Self::L3,
        Self::R3,
        Self::Touchpad,
        Self::Mute,
    ];

    /// Its bit in `PadState::buttons`.
    const fn bit(self) -> u32 {
        1 << (self as u32)
    }

    /// Its name, PlayStation then Xbox (French).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::South => "Croix · A",
            Self::East => "Rond · B",
            Self::West => "Carré · X",
            Self::North => "Triangle · Y",
            Self::L1 => "L1 · LB",
            Self::R1 => "R1 · RB",
            Self::L2 => "L2 · LT",
            Self::R2 => "R2 · RT",
            Self::Select => "Create · View",
            Self::Start => "Options · Menu",
            Self::Home => "PS · Xbox",
            Self::L3 => "L3 (stick gauche enfoncé)",
            Self::R3 => "R3 (stick droit enfoncé)",
            Self::DpadUp => "Flèche haut",
            Self::DpadDown => "Flèche bas",
            Self::DpadLeft => "Flèche gauche",
            Self::DpadRight => "Flèche droite",
            Self::Touchpad => "Pavé tactile",
            Self::Mute => "Micro",
        }
    }

    /// A short name for the live view.
    #[must_use]
    pub const fn short(self) -> &'static str {
        match self {
            Self::South => "✕ A",
            Self::East => "○ B",
            Self::West => "□ X",
            Self::North => "△ Y",
            Self::L1 => "L1",
            Self::R1 => "R1",
            Self::L2 => "L2",
            Self::R2 => "R2",
            Self::Select => "Create",
            Self::Start => "Options",
            Self::Home => "PS",
            Self::L3 => "L3",
            Self::R3 => "R3",
            Self::DpadUp => "↑",
            Self::DpadDown => "↓",
            Self::DpadLeft => "←",
            Self::DpadRight => "→",
            Self::Touchpad => "Pavé",
            Self::Mute => "Micro",
        }
    }
}

/// A gamepad's numbers: sticks from −1 to 1 (right and up positive),
/// triggers from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Axis {
    /// The left stick, across.
    LeftX,
    /// The left stick, up and down (up positive).
    LeftY,
    /// The right stick, across.
    RightX,
    /// The right stick, up and down (up positive).
    RightY,
    /// The left trigger's depth.
    L2,
    /// The right trigger's depth.
    R2,
}

impl Axis {
    /// Every axis, in `PadState::axes` order.
    pub const ALL: [Self; 6] = [Self::LeftX, Self::LeftY, Self::RightX, Self::RightY, Self::L2, Self::R2];

    /// Its place in `PadState::axes`.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Whether it is a trigger (0..1) rather than a stick (−1..1).
    #[must_use]
    pub const fn is_trigger(self) -> bool {
        matches!(self, Self::L2 | Self::R2)
    }
}

/// One of the two sticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stick {
    Left,
    Right,
}

/// One of the two triggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Trigger {
    L2,
    R2,
}

/// Everything a pad says at one moment.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PadState {
    /// Each `Axis`, raw (no dead zone), by `Axis::index`.
    pub axes: [f32; 6],
    /// The buttons held, one bit each.
    pub buttons: u32,
}

impl PadState {
    /// Whether `button` is held.
    #[must_use]
    pub const fn pressed(&self, button: Button) -> bool {
        self.buttons & button.bit() != 0
    }

    /// Holds or lets go of `button`.
    pub const fn set(&mut self, button: Button, held: bool) {
        if held {
            self.buttons |= button.bit();
        } else {
            self.buttons &= !button.bit();
        }
    }

    /// An axis as it was read, within its range (a number that is not one
    /// reads as rest).
    #[must_use]
    pub fn axis(&self, axis: Axis) -> f32 {
        self.axes.get(axis.index()).copied().unwrap_or(0.0)
    }

    /// Sets an axis, kept within its range.
    pub fn set_axis(&mut self, axis: Axis, value: f32) {
        let value = if !value.is_finite() {
            0.0
        } else if axis.is_trigger() {
            value.clamp(0.0, 1.0)
        } else {
            value.clamp(-1.0, 1.0)
        };
        if let Some(slot) = self.axes.get_mut(axis.index()) {
            *slot = value;
        }
    }

    /// The buttons held.
    pub fn held(&self) -> impl Iterator<Item = Button> + '_ {
        Button::ALL.into_iter().filter(|b| self.pressed(*b))
    }
}

/// Which pad, for as long as it stays connected (a pad unplugged and
/// plugged again may come back with another).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PadId(pub u64);

/// How softlight reads a pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Through the system's game controllers (gilrs).
    System,
    /// Read directly as a HID device (Sony pads the system layer misses).
    Hid,
}

/// What a pad is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadInfo {
    /// Its name, as the system or its maker says.
    pub name: String,
    /// How it is read.
    pub source: Source,
    /// Its USB numbers, when known.
    pub vendor: Option<u16>,
    pub product: Option<u16>,
}

/// One change of a pad.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// It appeared.
    Connected(PadInfo),
    /// It went (unplugged, switched off, out of range).
    Disconnected,
    /// A button was pressed (`true`) or let go.
    Button(Button, bool),
    /// An axis moved, to this value.
    Axis(Axis, f32),
    /// Everything it says now (after changes were lost: the queue was full).
    Full(PadState),
}

/// A change and the pad it comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct Incoming {
    /// The pad.
    pub pad: PadId,
    /// What changed.
    pub change: Change,
}

/// Axes closer than this are the same reading (a step of an 8-bit axis
/// is 1/127 of a stick).
const AXIS_EPSILON: f32 = 1e-4;

/// The changes from `old` to `new`: buttons first, then axes.
#[must_use]
pub fn changes(old: &PadState, new: &PadState) -> Vec<Change> {
    let buttons = Button::ALL.into_iter().filter(|b| old.pressed(*b) != new.pressed(*b)).map(|b| Change::Button(b, new.pressed(b)));
    let axes = Axis::ALL.into_iter().filter(|a| (old.axis(*a) - new.axis(*a)).abs() > AXIS_EPSILON).map(|a| Change::Axis(a, new.axis(a)));
    buttons.chain(axes).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_are_held_and_let_go_one_by_one() {
        let mut state = PadState::default();
        state.set(Button::South, true);
        state.set(Button::Mute, true);
        assert!(state.pressed(Button::South) && state.pressed(Button::Mute) && !state.pressed(Button::East));
        state.set(Button::South, false);
        assert_eq!(state.held().collect::<Vec<_>>(), vec![Button::Mute]);
    }

    #[test]
    fn axes_stay_within_their_range() {
        let mut state = PadState::default();
        state.set_axis(Axis::LeftX, 3.0);
        state.set_axis(Axis::L2, -1.0);
        state.set_axis(Axis::RightY, f32::NAN);
        assert_eq!((state.axis(Axis::LeftX), state.axis(Axis::L2), state.axis(Axis::RightY)), (1.0, 0.0, 0.0));
    }

    #[test]
    fn changes_list_buttons_then_axes() {
        let old = PadState::default();
        let mut new = old;
        new.set(Button::R1, true);
        new.set_axis(Axis::R2, 0.5);
        assert_eq!(changes(&old, &new), vec![Change::Button(Button::R1, true), Change::Axis(Axis::R2, 0.5)]);
        assert!(changes(&new, &new).is_empty());
    }

    #[test]
    fn every_button_has_its_own_bit() {
        let bits: std::collections::BTreeSet<u32> = Button::ALL.iter().map(|b| b.bit()).collect();
        assert_eq!(bits.len(), Button::ALL.len());
    }
}
