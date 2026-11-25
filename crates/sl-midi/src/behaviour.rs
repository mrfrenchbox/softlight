//! What a control does to the value it drives (its behaviour), as pure
//! rules with the little state each needs:
//! - `Direct`: the value follows the control (motor faders, knobs whose
//!   LED ring softlight sets);
//! - `Pickup` (soft takeover): a fader acts only once it has passed the
//!   value it drives, so it never makes it jump after a scene change;
//! - `Relative`: an endless encoder moves the value by its steps, faster
//!   when turned fast, in one of three encodings, found from its first
//!   values (`EncodingGuess`) unless chosen;
//! - `Toggle`, `Flash`, `Trigger`: a button switches, holds, or fires.
//!
//! Called by the tick that applies MIDI input (`apps/softlight/src/midi`),
//! once per message, under the application's lock. No allocation.

use serde::{Deserialize, Serialize};

/// How close a fader must come to the value to pick it up, as a share of
/// its range (also what counts as "the value moved without it").
pub const PICKUP_WINDOW: f32 = 0.02;
/// One encoder step, as a share of the range, at a slow turn.
pub const STEP: f32 = 1.0 / 128.0;
/// Steps closer together than this (in seconds) speed the encoder up…
const FAST_TURN: f64 = 0.060;
/// …up to this many times.
const MAX_ACCELERATION: f32 = 4.0;

/// What a control does to what it drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Behaviour {
    /// The value follows the control.
    Direct,
    /// The control acts once it passes the value (soft takeover).
    Pickup,
    /// Steps of an endless encoder.
    Relative(Encoding),
    /// A press switches on, the next switches off.
    Toggle,
    /// On while held.
    Flash,
    /// A press fires (a scene, a cue, Go, Tap).
    Trigger,
}

impl Behaviour {
    /// The French name the control list shows.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Direct => "Direct",
            Self::Pickup => "Prise au passage",
            Self::Relative(Encoding::Auto) => "Relatif (codage deviné)",
            Self::Relative(Encoding::TwosComplement) => "Relatif · complément à deux",
            Self::Relative(Encoding::SignBit) => "Relatif · bit de signe",
            Self::Relative(Encoding::Offset64) => "Relatif · décalage 64",
            Self::Toggle => "Bascule",
            Self::Flash => "Flash",
            Self::Trigger => "Déclenche",
        }
    }

    /// Whether the behaviour reads a button (pressed or not) rather than
    /// a position.
    #[must_use]
    pub const fn is_button(self) -> bool {
        matches!(self, Self::Toggle | Self::Flash | Self::Trigger)
    }
}

/// How an endless encoder says "n steps up" or "n steps down" in one
/// 7-bit value. A slow turn sends ±1; a fast one, more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding {
    /// Found from the first values (`EncodingGuess`).
    #[default]
    Auto,
    /// 1 to 63 up, 127 down to 65 for −1 to −63 (Akai, Novation, many).
    TwosComplement,
    /// 1 to 63 up, 65 to 127 for −1 to −63 (Mackie V-Pots).
    SignBit,
    /// 65 to 127 for +1 to +63, 63 down to 0 for −1 to −64
    /// (MIDI Fighter Twister "ENC 3FH/41H", Behringer "relative 2").
    Offset64,
}

/// The steps `value` stands for in `encoding` (`Auto` reads it as two's
/// complement, the most common).
#[must_use]
pub fn steps(encoding: Encoding, value: u16) -> i16 {
    let value = i16::try_from(value & 0x7F).unwrap_or(0);
    match encoding {
        Encoding::Auto | Encoding::TwosComplement => {
            if value >= 64 {
                value - 128
            } else {
                value
            }
        }
        Encoding::SignBit => {
            if value >= 64 {
                -(value - 64)
            } else {
                value
            }
        }
        Encoding::Offset64 => value - 64,
    }
}

/// Finds an encoder's encoding from the values it sends. Small values
/// (1 to 15) mean "up" in both two's complement and sign bit; values near
/// 127 can only be two's complement going down; 49 to 63 only offset 64
/// going down; 65 to 79 is either sign bit going down or offset 64 going
/// up, settled by any small value (sign bit). Until then the guess is the
/// likeliest one for what was seen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EncodingGuess {
    small: bool,
    near_top: bool,
    below_middle: bool,
    above_middle: bool,
}

impl EncodingGuess {
    /// One more value from the encoder.
    pub fn observe(&mut self, value: u16) {
        match value {
            1..=15 => self.small = true,
            113..=127 => self.near_top = true,
            49..=63 => self.below_middle = true,
            65..=79 => self.above_middle = true,
            _ => {}
        }
    }

    /// The encoding, as far as the values tell.
    #[must_use]
    pub const fn encoding(self) -> Encoding {
        if self.near_top {
            Encoding::TwosComplement
        } else if self.below_middle {
            Encoding::Offset64
        } else if self.small && self.above_middle {
            Encoding::SignBit
        } else if self.above_middle {
            Encoding::Offset64
        } else {
            Encoding::TwosComplement
        }
    }
}

/// How much `steps` move the value, given the seconds since the previous
/// step of the same encoder (`None` for the first): one `STEP` each at a
/// slow turn, up to `MAX_ACCELERATION` times more when turned fast.
#[must_use]
pub fn relative_change(steps: i16, since_previous: Option<f64>) -> f32 {
    let speed = match since_previous {
        Some(seconds) if seconds > 0.0 && seconds < FAST_TURN => {
            // A ratio between 1 and `MAX_ACCELERATION`.
            #[allow(clippy::cast_possible_truncation)]
            let ratio = (FAST_TURN / seconds) as f32;
            ratio.clamp(1.0, MAX_ACCELERATION)
        }
        _ => 1.0,
    };
    f32::from(steps) * STEP * speed
}

/// Soft takeover: what a fader remembers between its messages.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pickup {
    /// Whether the fader drives the value right now.
    engaged: bool,
    /// Where the fader was at its previous message.
    last_input: Option<f32>,
    /// The value it last set, to notice the value moving without it (a
    /// scene, a cue, the mouse): it must then be picked up again.
    last_set: Option<f32>,
}

impl Pickup {
    /// The fader is at `input` (0 to 1) while the value it drives is
    /// `current`. Returns the value to set, once picked up.
    pub fn take(&mut self, input: f32, current: f32) -> Option<f32> {
        if self.engaged && self.last_set.is_some_and(|set| (set - current).abs() > PICKUP_WINDOW) {
            self.engaged = false;
        }
        if !self.engaged {
            let crossed = self.last_input.is_some_and(|before| (before - current) * (input - current) <= 0.0);
            self.engaged = crossed || (input - current).abs() <= PICKUP_WINDOW;
        }
        self.last_input = Some(input);
        if self.engaged {
            self.last_set = Some(input);
            Some(input)
        } else {
            None
        }
    }

    /// Whether the fader drives its value now (the control list can say
    /// "à rattraper" otherwise).
    #[must_use]
    pub const fn engaged(&self) -> bool {
        self.engaged
    }
}

/// A button's edge: pressed now and not before, or released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// Just pressed.
    Press,
    /// Just released.
    Release,
}

/// What a button remembers: whether it is held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Button {
    held: bool,
}

impl Button {
    /// The button sent `pressed`; its edge, if it changed. A control that
    /// sends positions counts as pressed above half its range. `again`: a
    /// press while held is a new one (a note, a program change, the same
    /// value sent twice), for the buttons that never say they are
    /// released; a fader moving on above its middle is not.
    pub fn edge(&mut self, pressed: bool, again: bool) -> Option<Edge> {
        let before = std::mem::replace(&mut self.held, pressed);
        match (before, pressed) {
            (false, true) => Some(Edge::Press),
            (true, true) if again => Some(Edge::Press),
            (true, false) => Some(Edge::Release),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_encodings_read_up_and_down() {
        assert_eq!((steps(Encoding::TwosComplement, 1), steps(Encoding::TwosComplement, 127), steps(Encoding::TwosComplement, 125)), (1, -1, -3));
        assert_eq!((steps(Encoding::SignBit, 1), steps(Encoding::SignBit, 65), steps(Encoding::SignBit, 67)), (1, -1, -3));
        assert_eq!((steps(Encoding::Offset64, 65), steps(Encoding::Offset64, 63), steps(Encoding::Offset64, 0)), (1, -1, -64));
    }

    fn guess(values: &[u16]) -> Encoding {
        let mut guess = EncodingGuess::default();
        for value in values {
            guess.observe(*value);
        }
        guess.encoding()
    }

    #[test]
    fn the_encoding_is_found_from_the_first_values() {
        assert_eq!(guess(&[1, 1, 127]), Encoding::TwosComplement);
        assert_eq!(guess(&[1, 2, 65]), Encoding::SignBit, "Mackie V-Pot: 1 up, 65 down");
        assert_eq!(guess(&[65, 65, 63]), Encoding::Offset64);
        assert_eq!(guess(&[63]), Encoding::Offset64);
        assert_eq!(guess(&[65]), Encoding::Offset64, "65 alone: offset 64 is likelier than sign bit going down");
        assert_eq!(guess(&[1]), Encoding::TwosComplement, "1 is +1 in both two's complement and sign bit");
    }

    #[test]
    fn a_fast_turn_moves_further() {
        assert!((relative_change(1, None) - STEP).abs() < 1e-6);
        assert!((relative_change(-2, Some(0.5)) + 2.0 * STEP).abs() < 1e-6, "slow: one step each");
        assert!((relative_change(1, Some(0.030)) - 2.0 * STEP).abs() < 1e-6);
        assert!((relative_change(1, Some(0.001)) - MAX_ACCELERATION * STEP).abs() < 1e-6, "never more than the ceiling");
    }

    #[test]
    fn a_fader_picks_the_value_up_when_it_passes_it() {
        let mut pickup = Pickup::default();
        // The scene put the value at 0.6; the fader is at the bottom.
        assert_eq!(pickup.take(0.1, 0.6), None);
        assert_eq!(pickup.take(0.4, 0.6), None);
        assert!(!pickup.engaged());
        // It passes 0.6 between two messages: from then on it drives it.
        assert_eq!(pickup.take(0.65, 0.6), Some(0.65));
        assert_eq!(pickup.take(0.3, 0.65), Some(0.3));
        // A scene change moves the value to 0.9: the fader lets go…
        assert_eq!(pickup.take(0.31, 0.9), None);
        // …until it reaches it again (within the window counts).
        assert_eq!(pickup.take(0.89, 0.9), Some(0.89));
    }

    #[test]
    fn a_fader_already_at_the_value_drives_it_at_once() {
        let mut pickup = Pickup::default();
        assert_eq!(pickup.take(0.505, 0.5), Some(0.505));
    }

    #[test]
    fn buttons_have_edges() {
        let mut button = Button::default();
        assert_eq!(button.edge(true, false), Some(Edge::Press));
        assert_eq!(button.edge(true, false), None, "a fader used as a button, moved on above its middle");
        assert_eq!(button.edge(false, false), Some(Edge::Release));
        assert_eq!(button.edge(false, true), None);
    }

    #[test]
    fn a_button_that_never_says_it_is_released_fires_at_each_press() {
        let mut button = Button::default();
        for _ in 0..3 {
            assert_eq!(button.edge(true, true), Some(Edge::Press));
        }
    }

    #[test]
    fn behaviours_have_french_names() {
        assert_eq!(Behaviour::Pickup.label(), "Prise au passage");
        assert_eq!(Behaviour::Relative(Encoding::SignBit).label(), "Relatif · bit de signe");
        assert!(Behaviour::Flash.is_button() && !Behaviour::Direct.is_button());
    }
}
