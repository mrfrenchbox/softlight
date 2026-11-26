//! Movements that start and stop smoothly. A movement started from the
//! Palettes panel grows from no swing to its size, and one stopped there
//! shrinks to nothing, around the value it moves, over `RAMP_SECONDS`:
//! the heads never jump. While it shrinks the stopped effect still plays
//! (added to the tick's state), on the same cycle, so it ends exactly
//! where the head rests.
//!
//! Kept in `motion::live::Runtime::ramps`, never saved; started by the
//! panel's clicks (`tiles/give.rs`) on the window's thread, read by
//! `Show::update` (`model/playback.rs`) on every tick, under the
//! application's lock.

use crate::fixtures::AttributeEffect;
use crate::state::{Setting, State};

/// How long a movement takes to grow or to shrink, in seconds.
pub const RAMP_SECONDS: f64 = 1.5;
/// Ramps kept at most (one per effect: two per head).
const MAX_RAMPS: usize = 4096;

/// Which way a ramp goes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    /// Growing: the effect is in the live state.
    Rising,
    /// Shrinking: the effect was taken away, it plays on here until done.
    Falling(AttributeEffect),
}

/// One effect growing or shrinking.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ramp {
    /// The effect's setting (`Setting::AttrFx`).
    setting: Setting,
    /// Growing or shrinking.
    way: Way,
    /// When it started (seconds, `Show::now`).
    started: f64,
}

/// An effect as a ramp has it this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scaled {
    /// The effect's setting.
    pub setting: Setting,
    /// The effect to add to the tick's state, for one shrinking.
    pub added: Option<AttributeEffect>,
    /// How much of its size plays now (0..1).
    pub scale: f32,
}

/// Every effect growing or shrinking.
#[derive(Debug, Default)]
pub struct Ramps(Vec<Ramp>);

impl Ramps {
    /// `setting`'s effect was just started: it grows from now.
    pub fn rise(&mut self, setting: Setting, now: f64) {
        self.push(Ramp { setting, way: Way::Rising, started: now });
    }

    /// `setting`'s effect, playing `effect`, was just taken away: it
    /// shrinks from now.
    pub fn fall(&mut self, setting: Setting, effect: AttributeEffect, now: f64) {
        if self.0.iter().any(|r| r.setting == setting && matches!(r.way, Way::Falling(_))) {
            return; // Already shrinking: stopped twice.
        }
        self.push(Ramp { setting, way: Way::Falling(effect), started: now });
    }

    /// Adds a ramp, in place of any other of the same setting.
    fn push(&mut self, ramp: Ramp) {
        self.0.retain(|r| r.setting != ramp.setting);
        if self.0.len() >= MAX_RAMPS {
            self.0.remove(0);
        }
        self.0.push(ramp);
    }

    /// The ramps at `now`, against the tick's state `out` (before effects
    /// play). A ramp that is over is dropped; so is a growing one whose
    /// effect is gone, and a shrinking one whose setting plays an effect
    /// again (a cue, an undo).
    pub fn tick(&mut self, now: f64, out: &State) -> Vec<Scaled> {
        let playing = |s: Setting| out.effect(s).is_some_and(|fx| fx.size > 0.0);
        self.0.retain(|r| progress(r.started, now) < 1.0 && (r.way == Way::Rising) == playing(r.setting));
        self.0
            .iter()
            .map(|r| {
                let grown = eased(progress(r.started, now));
                match r.way {
                    Way::Rising => Scaled { setting: r.setting, added: None, scale: grown },
                    Way::Falling(effect) => Scaled { setting: r.setting, added: Some(effect), scale: 1.0 - grown },
                }
            })
            .collect()
    }

    /// Whether nothing grows or shrinks.
    #[cfg(test)]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// How much of `setting`'s size plays this tick (1 without a ramp).
#[must_use]
pub fn scale_of(ramps: &[Scaled], setting: Setting) -> f32 {
    ramps.iter().find(|r| r.setting == setting).map_or(1.0, |r| r.scale)
}

/// How far a ramp started at `started` has gone at `now` (0..1).
fn progress(started: f64, now: f64) -> f32 {
    let t = (now - started) / RAMP_SECONDS;
    #[allow(clippy::cast_possible_truncation)] // 0..1
    let t = if t.is_finite() { t.clamp(0.0, 1.0) as f32 } else { 1.0 };
    t
}

/// A smooth start and end (0..1 to 0..1).
fn eased(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{Attribute, Wave};
    use crate::state::Value;

    const PAN: Setting = Setting::AttrFx(0, Attribute::Pan);

    fn circle() -> AttributeEffect {
        AttributeEffect { wave: Wave::Sine, bars: 1.0, size: 0.4, phase: 0.0, adapt: true }
    }

    fn with_effect() -> State {
        let mut state = State::default();
        state.set(PAN, Value::Effect(circle()));
        state
    }

    #[test]
    fn a_started_movement_grows_from_nothing_to_its_size() {
        let mut ramps = Ramps::default();
        ramps.rise(PAN, 10.0);
        let out = with_effect();
        let scales: Vec<f32> = [10.0, 10.75, 11.4, 11.6].iter().map(|now| scale_of(&ramps.tick(*now, &out), PAN)).collect();
        assert!(scales[0] < 1e-6 && (scales[1] - 0.5).abs() < 1e-6 && scales[2] > 0.9, "{scales:?}");
        assert!((scales[3] - 1.0).abs() < 1e-6 && ramps.is_empty(), "over: the effect plays whole");
    }

    #[test]
    fn a_stopped_movement_plays_on_shrinking_then_is_gone() {
        let mut ramps = Ramps::default();
        ramps.fall(PAN, circle(), 0.0);
        let out = State::default();
        let now = ramps.tick(0.3, &out);
        assert_eq!(now[0].added, Some(circle()), "still played this tick");
        assert!(now[0].scale > 0.8 && now[0].scale < 1.0);
        assert!(ramps.tick(2.0, &out).is_empty() && ramps.is_empty());
    }

    #[test]
    fn a_movement_started_again_cuts_its_shrinking() {
        let mut ramps = Ramps::default();
        ramps.fall(PAN, circle(), 0.0);
        assert!(ramps.tick(0.2, &with_effect()).is_empty(), "an undo put it back: it plays whole");
        ramps.rise(PAN, 1.0);
        assert!(ramps.tick(1.2, &State::default()).is_empty(), "taken away while growing");
    }

    #[test]
    fn stopping_twice_does_not_start_the_shrinking_again() {
        let mut ramps = Ramps::default();
        ramps.fall(PAN, circle(), 0.0);
        ramps.fall(PAN, circle(), 1.0);
        let scale = scale_of(&ramps.tick(1.4, &State::default()), PAN);
        assert!(scale < 0.1, "{scale}");
    }

    #[test]
    fn a_silent_effect_does_not_cut_a_shrinking() {
        let mut ramps = Ramps::default();
        ramps.fall(PAN, circle(), 0.0);
        let mut silent = State::default();
        silent.set(PAN, Value::Effect(AttributeEffect { size: 0.0, ..circle() }));
        assert_eq!(ramps.tick(0.5, &silent).len(), 1);
    }
}
