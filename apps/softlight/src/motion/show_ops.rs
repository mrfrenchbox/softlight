//! The movement rules applied to the show: each fixture's limits (by its
//! type), each pan or tilt effect's cycle as played, the « Vitesse P/T »
//! channel held at its fastest during effects, and the simulated motors.
//!
//! `fitted_effect` and `hold_speed_fastest` run inside `Show::update`
//! (`model/playback.rs`) and `advance_motors` right after it, on every
//! tick, under the application's lock; `effect_fit` and `drawn_attr` are
//! read by the inspector and the plan every frame.

use std::collections::BTreeSet;

use super::fit::{BEATS_PER_BAR, Fit, fit, min_cycle_seconds};
use super::limits::Limits;
use super::motors::{Goal, Goals};
use crate::fixtures::{Attribute, AttributeEffect};
use crate::model::Show;
use crate::state::{Setting, State, Value};

/// The axes a motor turns, in the motors' order.
const AXES: [Attribute; 2] = [Attribute::Pan, Attribute::Tilt];
/// The shortest cycle an effect plays, in bars (as `AttributeEffect::apply`).
const MIN_BARS: f32 = 0.0625;

/// The other axis of a moving head.
const fn partner(attribute: Attribute) -> Option<Attribute> {
    match attribute {
        Attribute::Pan => Some(Attribute::Tilt),
        Attribute::Tilt => Some(Attribute::Pan),
        _ => None,
    }
}

impl Show {
    /// The maker and model a fixture's limits are kept under: its real
    /// type's, or « hors patch » no maker and its profile's name.
    #[must_use]
    pub fn motion_key(&self, fixture: usize) -> Option<(&str, &str)> {
        match self.real_types.of(fixture) {
            Some(real) => Some((real.maker.as_str(), real.model.as_str())),
            None => self.elements.get(fixture).map(|e| ("", e.profile.name)),
        }
    }

    /// How fast and how far a fixture turns: its type's entry in the
    /// table; else the travel its patch type gives (`patch_travel`) at the
    /// prudent speeds; else the prudent defaults.
    #[must_use]
    pub fn motion_limits(&self, fixture: usize) -> Limits {
        let Some((maker, model)) = self.motion_key(fixture) else { return Limits::PRUDENT };
        if let Some(entry) = self.motion.entry(maker, model) {
            return entry.limits;
        }
        let mut limits = Limits::PRUDENT;
        for (axis, attribute) in [(&mut limits.pan, Attribute::Pan), (&mut limits.tilt, Attribute::Tilt)] {
            axis.degrees = self.patch_travel(fixture, attribute).unwrap_or(axis.degrees);
        }
        limits
    }

    /// The travel in degrees of a patched fixture's pan or tilt, from the
    /// physical range its type's channel function keeps (GDTF
    /// `PhysicalFrom` / `PhysicalTo`, saved with the patch): known even
    /// for a type read before softlight kept its speeds.
    #[must_use]
    pub fn patch_travel(&self, fixture: usize, attribute: Attribute) -> Option<f32> {
        let course = self.real_types.of(fixture)?.courses.get(attribute)?;
        let span = course.functions.all().iter().find_map(|f| f.physical.filter(|s| !s.flat()))?;
        Some((span.to - span.from).abs()).filter(|d| super::limits::DEGREES_RANGE.contains(d))
    }

    /// The cycle of the effect `state` runs on `attribute` (pan or tilt) of
    /// `fixture`, as chosen and as played. When pan and tilt of a fixture
    /// both adapt with the same cycle, they keep playing the same one (the
    /// longer), so a circle stays a circle. `None` without such an effect.
    #[must_use]
    pub fn effect_fit(&self, fixture: usize, attribute: Attribute, state: &State) -> Option<Fit> {
        let fx = state.effect(Setting::AttrFx(fixture, attribute))?;
        let limits = self.motion_limits(fixture);
        let own = self.own_fit(&limits, attribute, &fx)?;
        let other = partner(attribute).and_then(|p| Some((p, state.effect(Setting::AttrFx(fixture, p))?)));
        let together = other.filter(|(_, o)| fx.adapt && o.adapt && (o.bars - fx.bars).abs() < f32::EPSILON);
        let partner_fit = together.and_then(|(p, o)| self.own_fit(&limits, p, &o));
        Some(partner_fit.map_or(own, |p| Fit { beats: own.beats.max(p.beats), ..own }))
    }

    /// One axis's cycle, from its own effect only.
    fn own_fit(&self, limits: &Limits, attribute: Attribute, fx: &AttributeEffect) -> Option<Fit> {
        let axis = limits.axis(attribute)?;
        let swing = fx.size.clamp(0.0, 1.0) * axis.degrees;
        let chosen = fx.bars.max(MIN_BARS) * BEATS_PER_BAR;
        Some(fit(chosen, min_cycle_seconds(fx.wave, swing, axis.speed), self.bpm, fx.adapt))
    }

    /// The effect of `fx_setting` as it plays: on pan and tilt, with the
    /// cycle adapted to the fixture (`effect_fit`); others unchanged.
    #[must_use]
    pub(crate) fn fitted_effect(&self, fx_setting: Setting, fx: AttributeEffect, state: &State) -> AttributeEffect {
        let Setting::AttrFx(fixture, attribute) = fx_setting else { return fx };
        match self.effect_fit(fixture, attribute, state) {
            Some(f) if f.changed() => AttributeEffect { bars: f.beats / BEATS_PER_BAR, ..fx },
            _ => fx,
        }
    }

    /// While an effect moves a fixture's pan or tilt, its « Vitesse P/T »
    /// channel goes to its fastest, unless something sets it (the scene, a
    /// cue, the user's hand).
    pub(crate) fn hold_speed_fastest(&self, out: &mut State) {
        let moving: BTreeSet<usize> = out
            .iter()
            .filter_map(|(s, v)| match (s, v) {
                (Setting::AttrFx(i, Attribute::Pan | Attribute::Tilt), Value::Effect(fx)) if fx.size > 0.0 => Some(*i),
                _ => None,
            })
            .collect();
        for fixture in moving {
            let speed = Setting::Attr(fixture, Attribute::PanTiltSpeed);
            if self.has_attribute(fixture, Attribute::PanTiltSpeed) && !out.contains(speed) {
                out.set(speed, Value::Number(self.motion_limits(fixture).speed_fast_end));
            }
        }
    }

    /// Moves every simulated head toward what is sent out now, at its
    /// type's top speed (`motors.rs`).
    pub(crate) fn advance_motors(&mut self) {
        let goals: Vec<Goals> = (0..self.elements.len())
            .map(|fixture| {
                let limits = self.motion_limits(fixture);
                AXES.map(|a| {
                    let speed = limits.axis(a).map_or(f32::INFINITY, super::limits::AxisLimits::units_per_second);
                    self.has_attribute(fixture, a).then(|| Goal { target: self.attr(fixture, a), units_per_second: speed })
                })
            })
            .collect();
        let now = self.now;
        self.motors.advance(now, &goals);
    }

    /// The value the plan draws: for pan and tilt, where the simulated
    /// motor is; for the rest, what is sent out (`Show::attr`).
    #[must_use]
    pub fn drawn_attr(&self, fixture: usize, attribute: Attribute) -> f32 {
        AXES.iter()
            .position(|a| *a == attribute)
            .and_then(|axis| self.motors.position(fixture, axis))
            .unwrap_or_else(|| self.attr(fixture, attribute))
    }
}

#[cfg(test)]
mod tests;
