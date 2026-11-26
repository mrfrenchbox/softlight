//! Control commands (reset, lamp on…) being sent: the value of a fixture's
//! control channel, held for `HOLD` seconds after the user confirmed it,
//! then let go so the channel goes back to its resting value. Fixtures
//! are named by their number in the patch, so a fixture removed or moved
//! in the list meanwhile never gets another's command.
//!
//! Never saved, never in a scene, a cue or a timeline: a stored reset
//! would start again at every launch. Kept in the canvas show's aids
//! (`EditAids::controls`), started by the inspector's control section
//! (`inspector_fixtures/controls.rs`, window's thread) and read at every
//! tick by `patch_bridge::live_values` (window's thread or playback
//! thread, under the application's lock).

/// How long a command is held, in seconds. Most fixtures want a few
/// seconds; the Varytec Hero Spot 90's reset wants about 10 (its manual:
/// « Reset (after 10 seconds) »).
pub const HOLD: f64 = 12.0;
/// Commands held at most at once (one per fixture).
const MAX_HELD: usize = 4096;

/// One command being held.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Held {
    /// The fixture's number in the patch.
    fixture: u32,
    /// The value its control channel takes (0..1).
    value: f32,
    /// When it is let go, on the show's clock (`Show::now`).
    until: f64,
}

/// The commands being held.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Holds(Vec<Held>);

impl Holds {
    /// Holds `value` on the control channel of each fixture of `fixtures`
    /// (patch numbers) from `now`, replacing a command they were holding.
    pub fn start(&mut self, fixtures: &[u32], value: f32, now: f64) {
        self.0.retain(|h| h.until > now && !fixtures.contains(&h.fixture));
        let room = MAX_HELD.saturating_sub(self.0.len());
        self.0.extend(fixtures.iter().take(room).map(|&fixture| Held { fixture, value, until: now + HOLD }));
    }

    /// The value held on a fixture's control channel at `now`, if any.
    #[must_use]
    pub fn value(&self, fixture: u32, now: f64) -> Option<f32> {
        self.0.iter().find(|h| h.fixture == fixture && h.until > now).map(|h| h.value)
    }

    /// The seconds left before the last command of `fixtures` is let go.
    #[must_use]
    pub fn remaining(&self, fixtures: &[u32], now: f64) -> Option<f64> {
        self.0.iter().filter(|h| fixtures.contains(&h.fixture) && h.until > now).map(|h| h.until - now).reduce(f64::max)
    }

    /// Lets go of every command now (« Arrêter »).
    pub fn stop(&mut self, fixtures: &[u32]) {
        self.0.retain(|h| !fixtures.contains(&h.fixture));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_held_then_let_go() {
        let mut holds = Holds::default();
        holds.start(&[7, 8], 0.98, 100.0);
        assert_eq!(holds.value(7, 105.0), Some(0.98));
        assert_eq!(holds.value(9, 105.0), None, "only the fixtures asked");
        assert_eq!(holds.value(7, 100.0 + HOLD + 0.1), None, "back to rest");
        assert!((holds.remaining(&[7], 104.0).unwrap() - (HOLD - 4.0)).abs() < 1e-9);
        holds.start(&[7], 0.5, 106.0);
        assert_eq!(holds.value(7, 107.0), Some(0.5), "the new command replaces the old");
        holds.stop(&[7, 8]);
        assert_eq!(holds.value(8, 107.0), None);
    }

    #[test]
    fn commands_are_bounded() {
        let mut holds = Holds::default();
        let many: Vec<u32> = (0..10_000).collect();
        holds.start(&many, 1.0, 0.0);
        assert_eq!(holds.0.len(), MAX_HELD);
    }
}
