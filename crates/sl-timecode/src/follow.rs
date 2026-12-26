//! A clock that follows a timecode: it goes on by itself between two
//! messages and through a short silence, and says whether the sender plays
//! or stands still.
//!
//! Fed with each reading and the instant it came, asked at every tick of
//! the show. Pure: the instants are given.

use std::time::{Duration, Instant};

use crate::Reading;

/// A reading this close to where the clock is goes on with it, in seconds.
const IN_STEP: f64 = 0.1;
/// Readings in step before the sender is said to play: one alone may be a
/// place it was sent to.
const NEEDED: u8 = 2;
/// Without news for this long, the sender stopped (or its cable is out).
const SILENCE: Duration = Duration::from_millis(500);
/// The same reading again this soon is the same message heard twice (by
/// two network cards).
const TWICE: Duration = Duration::from_millis(12);

/// Where a sender is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// In seconds from 00:00:00:00.
    pub position: f64,
    /// It plays; otherwise it stands there, or nothing comes any more.
    pub running: bool,
}

/// Follows one sender (see the module's header).
#[derive(Debug, Clone, Default)]
pub struct Follower {
    last: Option<(Reading, Instant)>,
    in_step: u8,
}

impl Follower {
    /// A reading came, received at `at`.
    pub fn receive(&mut self, reading: Reading, at: Instant) {
        if let Some((last, before)) = self.last {
            let since = at.saturating_duration_since(before);
            if last.timecode == reading.timecode && since < TWICE {
                return;
            }
            let gone = reading.seconds - last.seconds;
            let goes_on = gone > 0.0 && since < SILENCE && (gone - since.as_secs_f64()).abs() < IN_STEP;
            self.in_step = if goes_on { self.in_step.saturating_add(1) } else { 0 };
        }
        self.last = Some((reading, at));
    }

    /// The last reading, for the eye.
    #[must_use]
    pub fn last(&self) -> Option<&Reading> {
        self.last.as_ref().map(|(reading, _)| reading)
    }

    /// Where the sender is `now`; `None` as long as it never spoke. Once
    /// silent, it stays where the clock had got to.
    #[must_use]
    pub fn heard(&self, now: Instant) -> Option<Heard> {
        let (reading, at) = self.last?;
        if self.in_step < NEEDED {
            return Some(Heard { position: reading.seconds, running: false });
        }
        let since = now.saturating_duration_since(at);
        Some(Heard { position: reading.seconds + since.min(SILENCE).as_secs_f64(), running: since < SILENCE })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rate, Timecode};

    fn frame(number: u8) -> Reading {
        Reading::begun(Timecode::new((1, 0, number / 25, number % 25), Rate::F25).unwrap(), 0.0)
    }

    fn ms(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    /// Ten frames, one every 40 ms.
    fn playing(start: Instant) -> Follower {
        let mut follower = Follower::default();
        for n in 0..10_u8 {
            follower.receive(frame(n), ms(start, u64::from(n) * 40));
        }
        follower
    }

    #[test]
    fn it_goes_on_between_two_messages_then_stays_where_it_got_to() {
        let start = Instant::now();
        assert_eq!(Follower::default().heard(start), None);
        let follower = playing(start);
        let heard = follower.heard(ms(start, 370)).unwrap();
        assert!(heard.running && (heard.position - 3600.37).abs() < 1e-6, "{heard:?}");
        let stopped = follower.heard(ms(start, 5000)).unwrap();
        assert!(!stopped.running && (stopped.position - 3600.86).abs() < 1e-6, "{stopped:?}");
        assert_eq!(follower.heard(ms(start, 9000)), Some(stopped));
    }

    #[test]
    fn a_place_it_is_sent_to_is_not_playing() {
        let start = Instant::now();
        let mut follower = Follower::default();
        follower.receive(frame(200), start);
        assert_eq!(follower.heard(ms(start, 100)), Some(Heard { position: 3608.0, running: false }));
        // Standing still, it repeats the same frame.
        let mut follower = playing(start);
        follower.receive(frame(9), ms(start, 400));
        assert_eq!(follower.heard(ms(start, 410)).map(|h| h.running), Some(false));
    }

    #[test]
    fn a_message_heard_twice_changes_nothing() {
        let start = Instant::now();
        let mut follower = Follower::default();
        for n in 0..10_u8 {
            follower.receive(frame(n), ms(start, u64::from(n) * 40));
            follower.receive(frame(n), ms(start, u64::from(n) * 40 + 3));
        }
        assert!(follower.heard(ms(start, 365)).unwrap().running);
    }
}
