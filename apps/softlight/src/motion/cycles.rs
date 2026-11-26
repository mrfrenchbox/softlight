//! Where each pan or tilt effect is in its playing, from one tick to the
//! next: the cycle it plays and the offset that keeps its swing where it
//! was when that cycle changed. Never saved.
//!
//! The cycle changes when the motor's need changes (tempo, amplitude,
//! limits, « Adapter à la lyre », a cue with another effect): it gets
//! longer at once and shorter only with a margin (`fit::next_cycle`), and
//! the offset keeps the value continuous (`fit::continued_offset`). Pan and
//! tilt of a fixture adapted together take the longer of their two
//! decisions, so they never part.
//!
//! `Cycles::play` runs once per tick in `Show::update`, under the
//! application's lock; the inspector reads `cycle`.

use std::collections::HashMap;

use super::fit::{Fit, continued_offset, next_cycle};
use crate::fixtures::Attribute;

/// An effect: its fixture's identity (`live::identity`) and its axis.
pub type EffectKey = (u64, Attribute);

/// How an effect plays now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Playing {
    /// The cycle, in beats.
    pub cycle: f32,
    /// Added to the effect's phase, in cycles (0..1).
    pub offset: f64,
}

/// One pan or tilt effect running this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Request {
    /// The effect.
    pub key: EffectKey,
    /// The other axis of the same fixture, when both adapt together.
    pub partner: Option<EffectKey>,
    /// Its cycle as chosen and as the motor needs it this tick.
    pub fit: Fit,
    /// « Adapter à la lyre ».
    pub adapt: bool,
}

/// Every effect's playing (see the module doc).
#[derive(Debug, Default)]
pub struct Cycles {
    playing: HashMap<EffectKey, Playing>,
}

impl Cycles {
    /// The cycle an effect played at the last tick.
    #[must_use]
    pub fn cycle(&self, key: EffectKey) -> Option<f32> {
        self.playing.get(&key).map(|p| p.cycle)
    }

    /// This tick's playing of each request, in order, at `beat` of the
    /// beat clock. Every decision reads the last tick only, so pan and tilt
    /// decide alike whichever comes first; effects not asked for any more
    /// are forgotten (one that comes back starts on the beat again).
    pub fn play(&mut self, requests: &[Request], beat: f64) -> Vec<Playing> {
        let decided: Vec<f32> = requests
            .iter()
            .map(|r| {
                let own = next_cycle(self.cycle(r.key), r.fit, r.adapt);
                r.partner.map_or(own, |p| own.max(next_cycle(self.cycle(p), r.fit, r.adapt)))
            })
            .collect();
        let mut next = HashMap::with_capacity(requests.len());
        let played = requests
            .iter()
            .zip(decided)
            .map(|(r, cycle)| {
                let offset = match self.playing.get(&r.key) {
                    Some(p) if (p.cycle - cycle).abs() > f32::EPSILON => continued_offset(beat, p.cycle, p.offset, cycle),
                    Some(p) => p.offset,
                    None => 0.0,
                };
                let playing = Playing { cycle, offset };
                next.insert(r.key, playing);
                playing
            })
            .collect();
        self.playing = next;
        played
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Wave;
    use crate::motion::fit::fit;

    fn request(key: EffectKey, needed_beats: f32) -> Request {
        Request { key, partner: None, fit: fit(1.0, needed_beats / 2.0, 120.0, true), adapt: true }
    }

    #[test]
    fn a_new_effect_starts_on_the_beat_and_keeps_its_cycle() {
        let mut cycles = Cycles::default();
        let first = cycles.play(&[request((1, Attribute::Pan), 3.0)], 5.0);
        assert_eq!(first, [Playing { cycle: 4.0, offset: 0.0 }]);
        assert_eq!(cycles.play(&[request((1, Attribute::Pan), 3.0)], 6.0), first);
        assert_eq!(cycles.cycle((1, Attribute::Pan)), Some(4.0));
    }

    #[test]
    fn a_changed_cycle_keeps_the_swing_where_it_was() {
        let mut cycles = Cycles::default();
        let before = cycles.play(&[request((1, Attribute::Pan), 3.0)], 5.0)[0];
        let after = cycles.play(&[request((1, Attribute::Pan), 12.0)], 5.0)[0];
        assert_eq!(after.cycle, 16.0);
        let value = |p: Playing| Wave::Sine.at(5.0 / f64::from(p.cycle) + p.offset);
        assert!((value(before) - value(after)).abs() < 1e-4);
    }

    #[test]
    fn pan_and_tilt_together_never_part() {
        let mut cycles = Cycles::default();
        let (pan, tilt) = ((1, Attribute::Pan), (1, Attribute::Tilt));
        let together = |key, partner| Request { partner: Some(partner), ..request(key, 7.9) };
        // The pan alone first, lengthened to 16 by a moment of need.
        cycles.play(&[request(pan, 9.0)], 0.0);
        // Then the tilt joins with the same choice: both play 16.
        let both = cycles.play(&[together(pan, tilt), together(tilt, pan)], 1.0);
        assert_eq!((both[0].cycle, both[1].cycle), (16.0, 16.0));
        // Once the need is clearly lower, both shorten on the same tick.
        let calm = |key, partner| Request { partner: Some(partner), ..request(key, 1.5) };
        let both = cycles.play(&[calm(pan, tilt), calm(tilt, pan)], 2.0);
        assert_eq!((both[0].cycle, both[1].cycle), (2.0, 2.0));
    }

    #[test]
    fn an_effect_that_stops_is_forgotten() {
        let mut cycles = Cycles::default();
        cycles.play(&[request((1, Attribute::Pan), 12.0)], 1.0);
        cycles.play(&[], 2.0);
        assert_eq!(cycles.cycle((1, Attribute::Pan)), None);
    }
}
