//! Control commands (reset, lamp on…) being sent: the value of one
//! control channel of a fixture, held for `HOLD` seconds after the user
//! confirmed it, then let go so the channel goes back to its resting
//! value. A command names its fixture by its number in the patch and its
//! channel by its patch attribute (each control channel has its own:
//! `real_types::courses::Control`), so a fixture removed or moved in the
//! list meanwhile never gets another's command, and a fixture's other
//! control channels are never touched. Commands of fixtures that left the
//! patch, or whose type changed, are let go (`keep_only`).
//!
//! Never saved, never in a scene, a cue or a timeline: a stored reset
//! would start again at every launch. Kept in the canvas show's aids
//! (`EditAids::controls`), started by the inspector's control section
//! (`inspector_fixtures/controls.rs`, window's thread), read at every tick
//! by `patch_bridge::live_values` and pruned by `real_types::sync` when the
//! patch changes (window's thread or playback thread, under the
//! application's lock).

use sl_show::Attribute as Real;

/// How long a command is held, in seconds. Most fixtures want a few
/// seconds; the Varytec Hero Spot 90's reset wants about 10 (its manual:
/// « Reset (after 10 seconds) »).
pub const HOLD: f64 = 12.0;
/// Commands held at most at once.
const MAX_HELD: usize = 4096;

/// One command being held.
#[derive(Debug, Clone, PartialEq)]
struct Held {
    /// The fixture's number in the patch.
    fixture: u32,
    /// Its control channel's patch attribute.
    channel: Real,
    /// The value the channel takes (0..1).
    value: f32,
    /// When it is let go, on the show's clock (`Show::now`).
    until: f64,
}

/// The commands being held.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Holds(Vec<Held>);

impl Holds {
    /// Holds `value` on the control channel `channel` of the fixture
    /// numbered `fixture` from `now`, replacing a command that channel was
    /// holding.
    pub fn start(&mut self, fixture: u32, channel: &Real, value: f32, now: f64) {
        self.0.retain(|h| h.until > now && !(h.fixture == fixture && h.channel == *channel));
        if self.0.len() < MAX_HELD {
            self.0.push(Held { fixture, channel: channel.clone(), value, until: now + HOLD });
        }
    }

    /// The value held on one control channel of a fixture at `now`, if any.
    #[must_use]
    pub fn value(&self, fixture: u32, channel: &Real, now: f64) -> Option<f32> {
        self.0.iter().find(|h| h.fixture == fixture && h.channel == *channel && h.until > now).map(|h| h.value)
    }

    /// Whether a fixture holds any command at `now`.
    #[cfg(test)]
    #[must_use]
    pub fn holds(&self, fixture: u32, now: f64) -> bool {
        self.0.iter().any(|h| h.fixture == fixture && h.until > now)
    }

    /// The seconds left before the last command of `fixtures` is let go.
    #[must_use]
    pub fn remaining(&self, fixtures: &[u32], now: f64) -> Option<f64> {
        self.0.iter().filter(|h| fixtures.contains(&h.fixture) && h.until > now).map(|h| h.until - now).reduce(f64::max)
    }

    /// Lets go of every command of `fixtures` now (« Arrêter »).
    pub fn stop(&mut self, fixtures: &[u32]) {
        self.0.retain(|h| !fixtures.contains(&h.fixture));
    }

    /// Lets go of the commands of fixtures `keep` refuses (no longer in the
    /// patch, or of another type now).
    pub fn keep_only(&mut self, keep: impl Fn(u32) -> bool) {
        self.0.retain(|h| keep(h.fixture));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reset() -> Real {
        Real::Control
    }

    fn lamp() -> Real {
        Real::Other("LampControl".to_owned())
    }

    #[test]
    fn a_command_is_held_on_its_channel_then_let_go() {
        let mut holds = Holds::default();
        holds.start(7, &reset(), 0.98, 100.0);
        holds.start(8, &reset(), 0.98, 100.0);
        assert_eq!(holds.value(7, &reset(), 105.0), Some(0.98));
        assert_eq!(holds.value(7, &lamp(), 105.0), None, "the fixture's other control channel is untouched");
        assert_eq!(holds.value(9, &reset(), 105.0), None, "only the fixtures asked");
        assert_eq!(holds.value(7, &reset(), 100.0 + HOLD + 0.1), None, "back to rest");
        assert!((holds.remaining(&[7], 104.0).unwrap() - (HOLD - 4.0)).abs() < 1e-9);
        holds.start(7, &reset(), 0.5, 106.0);
        assert_eq!(holds.value(7, &reset(), 107.0), Some(0.5), "the new command replaces the old");
        holds.start(7, &lamp(), 0.3, 106.0);
        assert_eq!(holds.value(7, &reset(), 107.0), Some(0.5), "a command on another channel leaves it");
        holds.stop(&[8]);
        assert_eq!(holds.value(8, &reset(), 107.0), None);
        holds.keep_only(|n| n != 7);
        assert!(!holds.holds(7, 107.0), "a fixture gone from the patch lets go");
    }

    #[test]
    fn commands_are_bounded() {
        let mut holds = Holds::default();
        for n in 0..10_000 {
            holds.start(n, &reset(), 1.0, 0.0);
        }
        assert_eq!(holds.0.len(), MAX_HELD);
    }
}
