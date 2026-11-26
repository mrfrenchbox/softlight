//! When to send a value back to a control (`Gate`), so feedback helps
//! instead of fighting the hand or flooding the device:
//! - only when what it should show changed (or a full refresh asks); what
//!   it was made from is kept (`shows`), so an unchanged value is not
//!   even encoded again at each tick;
//! - at most `MAX_PER_SECOND` messages per control (a 14-bit value is
//!   two, an NRPN up to four): what changes faster waits for the next
//!   allowed moment and is sent then, latest first;
//! - nothing to a control for `ECHO_HOLD` after its own input, so a
//!   motor fader never pulls against the hand that moves it;
//! - nothing to a Mackie fader while it is touched;
//! - and the other way round: a value that comes back from a control
//!   just after softlight sent it (a device that echoes what it is told)
//!   is not taken as the hand (`is_echo`), nor are the positions a motor
//!   fader without touch sensing reports on its way to it (`is_travel`).
//!
//! What a pad or a button shows (`Led`) is decided by the app; how it is
//! said in bytes by the device's profile (`profile.rs`).
//!
//! One `Gate` per control that receives feedback, owned by the app's MIDI
//! state and used by its tick, under the application's lock.

use std::time::{Duration, Instant};

/// The most messages sent to one control per second.
pub const MAX_PER_SECOND: u32 = 30;
/// No feedback to a control for this long after it moved.
pub const ECHO_HOLD: Duration = Duration::from_millis(300);
/// A value coming back this soon after it was sent is the device's echo.
pub const ECHO_WINDOW: Duration = Duration::from_millis(500);
/// A motor fader takes this long at most to reach a position sent.
pub const MOTOR_TRAVEL: Duration = Duration::from_millis(600);

/// The shortest time between two messages to one control.
#[must_use]
pub fn min_interval() -> Duration {
    Duration::from_secs(1) / MAX_PER_SECOND
}

/// What a pad or a button LED shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Led {
    /// Dark: nothing there, or switched off.
    Off,
    /// A setting switched on (toggle or flash), the blackout, the video.
    On,
    /// A scene or cue that can be played.
    Available,
    /// The scene or cue playing.
    Running,
    /// The scene fading in: blinks.
    Fading,
}

/// When feedback may go to one control (see the module's header). Each
/// update is known by a code (a value at the control's resolution, an
/// LED state…): the same code is not sent twice in a row.
#[derive(Debug, Clone, Default)]
pub struct Gate {
    /// The last code sent and when.
    sent: Option<(u64, Instant)>,
    /// How long that update keeps the control busy.
    rest: Duration,
    /// When the control last moved.
    moved_at: Option<Instant>,
    /// Held by the hand (a Mackie fader's touch).
    touched: bool,
    /// The last position the control sent.
    heard: Option<u16>,
    /// The way a motor goes after softlight sent it a position.
    travel: Option<Travel>,
    /// What the last update sent was made from (`sent_from`), while the
    /// control still shows it.
    shown: Option<u64>,
}

/// A motor fader on its way to the position softlight sent: from where it
/// was, to where it goes, when it was sent, and the closest it came yet.
#[derive(Debug, Clone, Copy)]
struct Travel {
    from: u16,
    to: u16,
    at: Instant,
    closest: u16,
}

impl Travel {
    /// How far a motor may wobble around its way, in the control's units.
    fn slack(self) -> u16 {
        (self.from.abs_diff(self.to) / 16).max(2)
    }
}

impl Gate {
    /// Whether `code`, an update of `messages` MIDI messages, should be
    /// sent now. When it may, it counts as sent.
    pub fn allows(&mut self, code: u64, messages: u32, now: Instant) -> bool {
        if self.touched || self.moved_at.is_some_and(|at| now.saturating_duration_since(at) < ECHO_HOLD) {
            return false;
        }
        match self.sent {
            Some((last, _)) if last == code => false,
            Some((_, at)) if now.saturating_duration_since(at) < self.rest => false,
            _ => {
                self.sent = Some((code, now));
                self.rest = min_interval() * messages.max(1);
                true
            }
        }
    }

    /// The control moved at `at`: no feedback to it for a moment.
    pub fn moved(&mut self, at: Instant) {
        self.moved_at = Some(at);
    }

    /// The control sent position `value` (a hand's or a motor's).
    pub fn heard(&mut self, value: u16) {
        self.heard = Some(value);
    }

    /// softlight sent the control position `to` at `at`: a motor now goes
    /// there from where it was last heard.
    pub fn sent_position(&mut self, to: u16, at: Instant) {
        let from = self.heard.unwrap_or(to);
        self.travel = Some(Travel { from, to, at, closest: from });
    }

    /// Whether `value`, just received, is a motor on its way to what
    /// softlight sent (not a hand): within `MOTOR_TRAVEL` of the send,
    /// between where it was and where it goes, never going back. A hand
    /// that pulls against it, or comes later, is a hand.
    pub fn is_travel(&mut self, value: u16, at: Instant) -> bool {
        let Some(travel) = self.travel.as_mut() else { return false };
        if at.saturating_duration_since(travel.at) > MOTOR_TRAVEL {
            return false;
        }
        let slack = travel.slack();
        let low = travel.from.min(travel.to).saturating_sub(slack);
        let high = travel.from.max(travel.to).saturating_add(slack);
        let closer = value.abs_diff(travel.to) <= travel.closest.abs_diff(travel.to).saturating_add(slack);
        if !(low..=high).contains(&value) || !closer {
            return false;
        }
        if value.abs_diff(travel.to) < travel.closest.abs_diff(travel.to) {
            travel.closest = value;
        }
        true
    }

    /// Whether `code`, just received from the control, is only what
    /// softlight sent it a moment ago.
    #[must_use]
    pub fn is_echo(&self, code: u64, at: Instant) -> bool {
        self.sent.is_some_and(|(last, sent_at)| last == code && at.saturating_duration_since(sent_at) < ECHO_WINDOW)
    }

    /// The hand holds the control, or let it go. Once let go, it is sent
    /// its value again.
    pub fn touch(&mut self, touched: bool) {
        if self.touched && !touched {
            self.forget();
        }
        self.touched = touched;
    }

    /// Whether the hand holds the control.
    #[must_use]
    pub const fn touched(&self) -> bool {
        self.touched
    }

    /// Whether the control already shows what `source` gives (any number
    /// its caller makes from a value, a light or a text): sent, and not
    /// forgotten since. Its message need not be made again.
    #[must_use]
    pub fn shows(&self, source: u64) -> bool {
        self.shown == Some(source)
    }

    /// The update just sent, or found already sent (`has_sent`), was made
    /// from `source` (see `shows`).
    pub fn sent_from(&mut self, source: u64) {
        self.shown = Some(source);
    }

    /// Whether `code` is the last update sent, and not forgotten since.
    #[must_use]
    pub fn has_sent(&self, code: u64) -> bool {
        self.sent.is_some_and(|(last, _)| last == code)
    }

    /// Sends the next code whatever was sent before (a full refresh), as
    /// soon as the rate allows.
    pub fn forget(&mut self) {
        self.shown = None;
        if let Some((_, at)) = self.sent {
            // u64::MAX is never a real code: the next one differs from it.
            self.sent = Some((u64::MAX, at));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn later(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn a_change_is_sent_once() {
        let start = Instant::now();
        let mut gate = Gate::default();
        assert!(gate.allows(64, 1, start));
        assert!(!gate.allows(64, 1, later(start, 100)), "nothing changed");
        assert!(gate.allows(65, 1, later(start, 200)));
    }

    #[test]
    fn at_most_thirty_updates_a_second_the_latest_goes_out() {
        let start = Instant::now();
        let mut gate = Gate::default();
        let mut sent = Vec::new();
        // A timeline sweeping a value every 5 ms for one second.
        for ms in (0..1000).step_by(5) {
            if gate.allows(ms, 1, later(start, ms)) {
                sent.push(ms);
            }
        }
        assert!(sent.len() <= 30 && sent.len() >= 25, "{} updates", sent.len());
        assert!(sent.windows(2).all(|w| w[1] - w[0] >= 33));
    }

    #[test]
    fn an_update_of_several_messages_counts_for_as_many() {
        let start = Instant::now();
        let mut gate = Gate::default();
        // An NRPN is four messages: seven updates a second at most.
        let sent = (0..1000u64).step_by(5).filter(|ms| gate.allows(*ms, 4, later(start, *ms))).count();
        assert!((6..=8).contains(&sent), "{sent} updates of four messages");
    }

    #[test]
    fn nothing_goes_to_a_control_while_the_hand_moves_it() {
        let start = Instant::now();
        let mut gate = Gate::default();
        gate.moved(start);
        assert!(!gate.allows(10, 1, later(start, 100)));
        assert!(!gate.allows(10, 1, later(start, 299)));
        assert!(gate.allows(10, 1, later(start, 300)), "300 ms after the last move");
    }

    #[test]
    fn a_touched_fader_gets_nothing_and_its_value_once_let_go() {
        let start = Instant::now();
        let mut gate = Gate::default();
        assert!(gate.allows(100, 1, start));
        gate.touch(true);
        assert!(!gate.allows(200, 1, later(start, 100)));
        gate.touch(false);
        assert!(gate.allows(100, 1, later(start, 200)), "the same value is sent again after the release");
    }

    #[test]
    fn an_echo_is_known_for_a_moment() {
        let start = Instant::now();
        let mut gate = Gate::default();
        assert!(gate.allows(77, 1, start));
        assert!(gate.is_echo(77, later(start, 20)));
        assert!(!gate.is_echo(78, later(start, 20)));
        assert!(!gate.is_echo(77, later(start, 600)));
    }

    #[test]
    fn a_motor_fader_on_its_way_is_not_a_hand() {
        let start = Instant::now();
        let mut gate = Gate::default();
        gate.heard(0);
        // softlight recalls 100 (of 127): the motor reports its way there.
        gate.sent_position(100, start);
        for (ms, value) in [(20, 20), (60, 55), (100, 90), (140, 100), (180, 99)] {
            assert!(gate.is_travel(value, later(start, ms)), "{value} at {ms} ms");
            gate.heard(value);
        }
        // A hand pulling it back down is a hand at once.
        assert!(!gate.is_travel(60, later(start, 200)));
    }

    #[test]
    fn a_hand_against_the_motor_or_after_a_while_is_a_hand() {
        let start = Instant::now();
        let mut gate = Gate::default();
        gate.heard(50);
        gate.sent_position(100, start);
        assert!(!gate.is_travel(30, later(start, 30)), "away from both ends");
        assert!(!gate.is_travel(120, later(start, 30)), "past the target");
        gate.heard(70);
        assert!(gate.is_travel(80, later(start, 60)));
        assert!(!gate.is_travel(90, later(start, 1_000)), "long after the recall");
        let mut quiet = Gate::default();
        assert!(!quiet.is_travel(64, start), "nothing sent: always a hand");
        quiet.forget();
    }

    #[test]
    fn what_a_control_shows_is_not_made_again_until_forgotten() {
        let start = Instant::now();
        let mut gate = Gate::default();
        assert!(!gate.shows(7) && !gate.has_sent(64), "nothing sent yet");
        assert!(gate.allows(64, 1, start));
        gate.sent_from(7);
        assert!(gate.shows(7) && !gate.shows(8));
        assert!(gate.has_sent(64) && !gate.has_sent(65));
        gate.forget();
        assert!(!gate.shows(7), "a refresh, a press or a hand let go: made again");
        assert!(!gate.has_sent(64));
        gate.sent_from(7);
        gate.touch(true);
        gate.touch(false);
        assert!(!gate.shows(7));
    }

    #[test]
    fn a_full_refresh_sends_again() {
        let start = Instant::now();
        let mut gate = Gate::default();
        assert!(gate.allows(5, 1, start));
        gate.forget();
        assert!(!gate.allows(5, 1, later(start, 10)), "the rate still holds");
        assert!(gate.allows(5, 1, later(start, 40)));
    }
}
