//! The simulated motors of the plan: for each fixture, where its head
//! really is, on pan and on tilt. Each tick it moves toward the value sent
//! out, no faster than the fixture's top speed, so a jump or an effect too
//! fast for the fixture looks on the plan as it does on stage. Never saved
//! and never sent: the DMX carries the value asked for, the motor of the
//! real fixture does the rest.
//!
//! `Motors::advance` runs at the end of every `Show::update`, under the
//! application's lock (window frame or playback thread); the plan reads
//! `position` while drawing each frame.

/// Pan and tilt, by index.
const AXES: usize = 2;

/// Where one axis goes this tick and how fast it may get there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    /// The value sent out, 0..1 of the channel.
    pub target: f32,
    /// The top speed, in channel per second (`AxisLimits::units_per_second`).
    pub units_per_second: f32,
}

/// What each fixture's axes aim at this tick: `[pan, tilt]`, `None` for an
/// axis the fixture does not have.
pub type Goals = [Option<Goal>; AXES];

/// A head: the identity of its fixture (`live::identity`) and where it
/// is, `[pan, tilt]`, `None` for an axis it lacks.
type Head = (u64, [Option<f32>; AXES]);

/// The heads of every fixture, in the order of the fixtures at the last
/// step (see the module doc).
#[derive(Debug, Default)]
pub struct Motors {
    /// Each fixture's head, by index.
    heads: Vec<Head>,
    /// The time of the last step, in seconds (`Show::now`).
    last: Option<f64>,
}

impl Motors {
    /// Moves every head toward its goal for the time since the last call.
    /// `goals` gives each fixture's identity and goals, in the fixtures'
    /// order. A head keeps its place when fixtures are added, deleted or
    /// put back (it is found by identity); a new head, and a newly present
    /// axis, start straight on their target: the plan opens where the
    /// fixtures already are.
    pub fn advance(&mut self, now: f64, goals: &[(u64, Goals)]) {
        let elapsed = self.last.map_or(0.0, |last| now - last);
        #[allow(clippy::cast_possible_truncation)] // a frame's time
        let elapsed = if elapsed.is_finite() { elapsed.max(0.0) as f32 } else { 0.0 };
        if now.is_finite() {
            self.last = Some(now);
        }
        let same_fixtures = self.heads.len() == goals.len() && self.heads.iter().zip(goals).all(|(h, g)| h.0 == g.0);
        if !same_fixtures {
            self.heads = goals.iter().map(|(key, _)| (*key, self.place_of(*key))).collect();
        }
        for ((_, head), (_, goal)) in self.heads.iter_mut().zip(goals) {
            for (position, goal) in head.iter_mut().zip(goal) {
                *position = match (*position, goal) {
                    (_, None) => None,
                    (None, Some(g)) => Some(g.target),
                    (Some(at), Some(g)) => Some(step(at, g.target, g.units_per_second * elapsed)),
                };
            }
        }
    }

    /// Where the head of fixture `key` was at the last step (nowhere for a
    /// new fixture).
    fn place_of(&self, key: u64) -> [Option<f32>; AXES] {
        self.heads.iter().find(|h| h.0 == key).map_or([None; AXES], |h| h.1)
    }

    /// Where a fixture's head is on `axis` (0 pan, 1 tilt), once simulated.
    #[must_use]
    pub fn position(&self, fixture: usize, axis: usize) -> Option<f32> {
        self.heads.get(fixture)?.1.get(axis).copied().flatten()
    }

    /// The identity of the fixture whose head is at `fixture` (the order
    /// of the last step).
    #[must_use]
    pub fn key(&self, fixture: usize) -> Option<u64> {
        self.heads.get(fixture).map(|h| h.0)
    }
}

/// From `at` toward `target`, by at most `max_step`. A target that is not
/// a number is not followed.
#[must_use]
pub fn step(at: f32, target: f32, max_step: f32) -> f32 {
    if !target.is_finite() {
        return at;
    }
    if !at.is_finite() {
        return target;
    }
    let max_step = if max_step.is_finite() { max_step.max(0.0) } else { f32::MAX };
    at + (target - at).clamp(-max_step, max_step)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixture `key`'s pan aiming at `target`.
    fn pan(key: u64, target: f32, units_per_second: f32) -> (u64, Goals) {
        (key, [Some(Goal { target, units_per_second }), None])
    }

    #[test]
    fn a_step_never_goes_past_the_target_nor_faster_than_allowed() {
        assert!((step(0.0, 1.0, 0.25) - 0.25).abs() < 1e-6);
        assert!((step(0.9, 1.0, 0.25) - 1.0).abs() < 1e-6);
        assert!((step(1.0, 0.0, 0.25) - 0.75).abs() < 1e-6);
        assert_eq!(step(0.4, f32::NAN, 0.25), 0.4);
        assert_eq!(step(f32::NAN, 0.7, 0.25), 0.7);
        assert_eq!(step(0.2, 0.7, f32::INFINITY), 0.7);
    }

    #[test]
    fn the_head_starts_on_its_target_then_follows_at_its_speed() {
        let mut motors = Motors::default();
        motors.advance(10.0, &[pan(7, 0.0, 0.4)]);
        assert_eq!(motors.position(0, 0), Some(0.0), "opened where it is");
        assert_eq!(motors.position(0, 1), None, "no tilt");
        assert_eq!(motors.key(0), Some(7));
        // A jump to the other end: 40 % a second, so 2.5 s for the whole.
        motors.advance(11.0, &[pan(7, 1.0, 0.4)]);
        assert!((motors.position(0, 0).unwrap() - 0.4).abs() < 1e-5);
        motors.advance(12.0, &[pan(7, 1.0, 0.4)]);
        motors.advance(13.0, &[pan(7, 1.0, 0.4)]);
        assert_eq!(motors.position(0, 0), Some(1.0));
    }

    #[test]
    fn time_going_backwards_moves_nothing() {
        let mut motors = Motors::default();
        motors.advance(5.0, &[pan(1, 0.0, 0.4)]);
        motors.advance(4.0, &[pan(1, 1.0, 0.4)]);
        assert_eq!(motors.position(0, 0), Some(0.0));
        motors.advance(f64::NAN, &[pan(1, 1.0, 0.4)]);
        assert_eq!(motors.position(0, 0), Some(0.0));
    }

    #[test]
    fn heads_keep_their_place_when_fixtures_come_and_go() {
        let mut motors = Motors::default();
        motors.advance(0.0, &[pan(1, 0.0, 0.4), pan(2, 0.0, 0.4)]);
        motors.advance(1.0, &[pan(1, 1.0, 0.4), pan(2, 1.0, 0.4)]);
        // The first deleted: the second is still on its way, now first.
        motors.advance(1.0, &[pan(2, 1.0, 0.4)]);
        assert!((motors.position(0, 0).unwrap() - 0.4).abs() < 1e-5);
        // A new one in front: it starts on its target, the other keeps going.
        motors.advance(1.0, &[pan(3, 0.3, 0.4), pan(2, 1.0, 0.4)]);
        assert_eq!(motors.position(0, 0), Some(0.3));
        assert!((motors.position(1, 0).unwrap() - 0.4).abs() < 1e-5, "found again by identity");
        assert_eq!(motors.position(5, 0), None);
    }
}
