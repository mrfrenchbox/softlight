//! The movement rules on every tick: each fixture's identity and limits
//! worked out once per type (`refresh_motion`), pan and tilt effects
//! played at the cycle their motor follows, continuous when it changes
//! (`play_effects`, `cycles.rs`), the « Vitesse P/T » channel held at its
//! fastest (`hold_speed_fastest`), and the simulated motors moved on
//! (`advance_motors`).
//!
//! Called by `Show::update` (`model/playback.rs`) in that order, on every
//! tick, under the application's lock; `drawn_attr` by the plan every
//! frame.

use std::collections::BTreeSet;

use super::cycles::Request;
use super::fit::BEATS_PER_BAR;
use super::limits::Limits;
use super::live::identity;
use super::motors::{Goal, Goals};
use crate::fixtures::{Attribute, AttributeEffect};
use crate::model::Show;
use crate::state::{Setting, State, Value};

/// The axes a motor turns, in the motors' order.
const AXES: [Attribute; 2] = [Attribute::Pan, Attribute::Tilt];
/// How close a head must be to its target to have arrived (0..1 of the
/// channel: a tenth of a degree on a 540° pan).
const ARRIVED: f32 = 2e-4;

impl Show {
    /// Each fixture's identity and limits for this tick, the limits worked
    /// out once per type.
    pub(crate) fn refresh_motion(&mut self) {
        let limits = {
            let mut by_type: Vec<((&str, &str), Limits)> = Vec::new();
            (0..self.elements.len())
                .map(|i| {
                    let Some(key) = self.motion_key(i) else { return Limits::PRUDENT };
                    if let Some((_, known)) = by_type.iter().find(|(k, _)| *k == key) {
                        return *known;
                    }
                    let limits = self.motion_limits(i);
                    by_type.push((key, limits));
                    limits
                })
                .collect()
        };
        self.motion_live.keys = self.elements.iter().map(identity).collect();
        self.motion_live.limits = limits;
    }

    /// The effects of `effects` as they play this tick, in order: pan and
    /// tilt at the cycle their motor follows (`cycles.rs`: lengthened at
    /// once, shortened with a margin, the swing kept where it was when the
    /// cycle changes); the others as they are.
    pub(crate) fn play_effects(&mut self, effects: &[(Setting, AttributeEffect)], state: &State) -> Vec<AttributeEffect> {
        let mut requests = Vec::new();
        let mut slots = Vec::new();
        for (slot, (setting, fx)) in effects.iter().enumerate() {
            let Setting::AttrFx(fixture, attribute) = *setting else { continue };
            let (Some((fit, partner)), Some(key)) = (self.fit_and_partner(fixture, attribute, state), self.motion_live.keys.get(fixture).copied()) else { continue };
            requests.push(Request { key: (key, attribute), partner: partner.map(|p| (key, p)), fit, adapt: fx.adapt });
            slots.push(slot);
        }
        let beat = self.beat_clock;
        let playing = self.motion_live.cycles.play(&requests, beat);
        let mut played: Vec<AttributeEffect> = effects.iter().map(|(_, fx)| *fx).collect();
        for (slot, p) in slots.into_iter().zip(playing) {
            if let Some(fx) = played.get_mut(slot) {
                #[allow(clippy::cast_possible_truncation)] // a fraction of a cycle
                let phase = fx.phase + p.offset as f32;
                *fx = AttributeEffect { bars: p.cycle / BEATS_PER_BAR, phase, ..*fx };
            }
        }
        played
    }

    /// While an effect moves a fixture's pan or tilt, its « Vitesse P/T »
    /// channel goes to its fastest, unless something sets it (the scene, a
    /// cue, the user's hand). When the effect stops, it stays there until
    /// the head has reached where it now goes, then rests: the head never
    /// slows down on its way back.
    pub(crate) fn hold_speed_fastest(&mut self, out: &mut State) {
        let moving: BTreeSet<usize> = out
            .iter()
            .filter_map(|(s, v)| match (s, v) {
                (Setting::AttrFx(i, Attribute::Pan | Attribute::Tilt), Value::Effect(fx)) if fx.size > 0.0 => Some(*i),
                _ => None,
            })
            .collect();
        let mut held = BTreeSet::new();
        for fixture in 0..self.elements.len() {
            let Some(key) = self.motion_live.keys.get(fixture).copied() else { continue };
            let returning = self.motion_live.held.contains(&key) && self.head_on_its_way(fixture, key, out);
            if !(moving.contains(&fixture) || returning) {
                continue;
            }
            held.insert(key);
            let speed = Setting::Attr(fixture, Attribute::PanTiltSpeed);
            if self.has_attribute(fixture, Attribute::PanTiltSpeed) && !out.contains(speed) {
                out.set(speed, Value::Number(self.tick_limits(fixture).speed_fast_end));
            }
        }
        self.motion_live.held = held;
    }

    /// Whether a fixture's simulated head (as of the last tick) is still
    /// away from what `out` sends it to.
    fn head_on_its_way(&self, fixture: usize, key: u64, out: &State) -> bool {
        let motors = &self.motion_live.motors;
        if motors.key(fixture) != Some(key) {
            return false;
        }
        AXES.iter().enumerate().any(|(axis, a)| {
            let target = out.number(Setting::Attr(fixture, *a), self.attr_default(fixture, *a));
            motors.position(fixture, axis).is_some_and(|at| (at - target).abs() > ARRIVED)
        })
    }

    /// Moves every simulated head toward what is sent out now, at its
    /// type's top speed (`motors.rs`).
    pub(crate) fn advance_motors(&mut self) {
        let goals: Vec<(u64, Goals)> = (0..self.elements.len())
            .map(|fixture| {
                let limits = self.tick_limits(fixture);
                let goals = AXES.map(|a| {
                    let speed = limits.axis(a).map_or(f32::INFINITY, super::limits::AxisLimits::units_per_second);
                    self.has_attribute(fixture, a).then(|| Goal { target: self.attr(fixture, a), units_per_second: speed })
                });
                let key = self.motion_live.keys.get(fixture).copied().unwrap_or_else(|| self.elements.get(fixture).map_or(0, identity));
                (key, goals)
            })
            .collect();
        let now = self.now;
        self.motion_live.motors.advance(now, &goals);
    }

    /// The value the plan draws: for pan and tilt, where the simulated
    /// motor is; for the rest, what is sent out (`Show::attr`).
    #[must_use]
    pub fn drawn_attr(&self, fixture: usize, attribute: Attribute) -> f32 {
        AXES.iter()
            .position(|a| *a == attribute)
            .and_then(|axis| self.motion_live.motors.position(fixture, axis))
            .unwrap_or_else(|| self.attr(fixture, attribute))
    }
}

#[cfg(test)]
mod tests;
