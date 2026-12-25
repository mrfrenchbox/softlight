//! The time another machine sends (a mixing desk, a player, another
//! console), so that a show follows it: hours, minutes, seconds, frames.
//!
//! - `mtc`: MIDI timecode, from its messages;
//! - `ltc`: the sound of a timecode (SMPTE LTC), from its samples;
//! - `follow`: a clock that goes on between two messages, and says when
//!   the timecode stands still or is gone.
//!
//! Art-Net's timecode packet is read by `sl-dmx`, with the rest of
//! Art-Net. Pure: ports and devices belong to the callers (`sl-midi`,
//! `sl-beat`, the application's network search).

pub mod follow;
pub mod ltc;
pub mod mtc;

pub use follow::{Follower, Heard};

/// How many frames a second a timecode counts, as MIDI and Art-Net number
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rate {
    /// Film.
    F24,
    /// European television.
    F25,
    /// American television: 30 numbers for 29.97 frames, two numbers left
    /// out nearly every minute so that it tells the time.
    F30Drop,
    F30,
}

impl Rate {
    /// The rate numbered `code` in MIDI and Art-Net.
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::F24),
            1 => Some(Self::F25),
            2 => Some(Self::F30Drop),
            3 => Some(Self::F30),
            _ => None,
        }
    }

    /// Frame numbers in a second.
    #[must_use]
    pub const fn numbers(self) -> u8 {
        match self {
            Self::F24 => 24,
            Self::F25 => 25,
            Self::F30Drop | Self::F30 => 30,
        }
    }

    /// Frames in a real second.
    #[must_use]
    pub fn per_second(self) -> f64 {
        match self {
            Self::F30Drop => 30_000.0 / 1001.0,
            other => f64::from(other.numbers()),
        }
    }
}

/// The number of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timecode {
    hours: u8,
    minutes: u8,
    seconds: u8,
    frames: u8,
    rate: Rate,
}

impl Timecode {
    /// `None` when no clock can show it.
    #[must_use]
    pub const fn new((hours, minutes, seconds, frames): (u8, u8, u8, u8), rate: Rate) -> Option<Self> {
        if hours < 24 && minutes < 60 && seconds < 60 && frames < rate.numbers() { Some(Self { hours, minutes, seconds, frames, rate }) } else { None }
    }

    #[must_use]
    pub const fn rate(self) -> Rate {
        self.rate
    }

    /// Where it is, in seconds from 00:00:00:00.
    #[must_use]
    pub fn in_seconds(self) -> f64 {
        let minutes = u32::from(self.hours) * 60 + u32::from(self.minutes);
        let number = (minutes * 60 + u32::from(self.seconds)) * u32::from(self.rate.numbers()) + u32::from(self.frames);
        let left_out = if self.rate == Rate::F30Drop { 2 * (minutes - minutes / 10) } else { 0 };
        f64::from(number.saturating_sub(left_out)) / self.rate.per_second()
    }
}

impl std::fmt::Display for Timecode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mark = if self.rate == Rate::F30Drop { ';' } else { ':' };
        write!(f, "{:02}:{:02}:{:02}{mark}{:02}", self.hours, self.minutes, self.seconds, self.frames)
    }
}

/// A timecode received: the frame, and where its sender is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub timecode: Timecode,
    /// Seconds, at the instant it was received: the frame is a little old
    /// by then.
    pub seconds: f64,
}

impl Reading {
    /// `timecode` whose frame began `ago` frames before it was read.
    #[must_use]
    pub fn begun(timecode: Timecode, ago: f64) -> Self {
        Self { timecode, seconds: timecode.in_seconds() + ago / timecode.rate.per_second() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(time: (u8, u8, u8, u8), rate: Rate) -> Timecode {
        Timecode::new(time, rate).unwrap()
    }

    #[test]
    fn a_timecode_says_its_place_in_seconds() {
        assert!((at((1, 2, 3, 12), Rate::F24).in_seconds() - 3723.5).abs() < 1e-9);
        assert!((at((0, 0, 10, 5), Rate::F25).in_seconds() - 10.2).abs() < 1e-9);
        // With its numbers left out, an hour is an hour.
        assert!((at((1, 0, 0, 0), Rate::F30Drop).in_seconds() - 3600.0).abs() < 0.01);
        assert!((at((0, 1, 0, 2), Rate::F30Drop).in_seconds() - at((0, 0, 59, 29), Rate::F30Drop).in_seconds() - 1001.0 / 30_000.0).abs() < 1e-9);
    }

    #[test]
    fn it_is_written_as_everyone_writes_it() {
        assert_eq!(at((1, 2, 3, 4), Rate::F25).to_string(), "01:02:03:04");
        assert_eq!(at((23, 59, 59, 29), Rate::F30Drop).to_string(), "23:59:59;29");
    }

    #[test]
    fn an_impossible_time_is_refused() {
        for time in [(24, 0, 0, 0), (0, 60, 0, 0), (0, 0, 60, 0), (0, 0, 0, 25)] {
            assert_eq!(Timecode::new(time, Rate::F25), None);
        }
        assert_eq!(Rate::from_code(4), None);
    }
}
