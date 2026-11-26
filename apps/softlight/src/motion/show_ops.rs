//! The movement rules applied to the show, read side: each fixture's
//! limits (by its type), the travel its patch type keeps, and each pan or
//! tilt effect's cycle as chosen, as needed and as played. The tick's
//! work (effects played, speed channel, motors) is in `show_tick.rs`.
//!
//! `motion_limits` and `effect_fit` are read by the inspector every frame
//! and by `show_tick.rs` on every tick, under the application's lock.

use super::fit::{BEATS_PER_BAR, Fit, fit, min_cycle_seconds};
use super::limits::{DEGREES_RANGE, Limits};
use crate::fixtures::{Attribute, AttributeEffect};
use crate::model::Show;
use crate::state::{Setting, State};

/// The shortest cycle an effect plays, in bars (as `AttributeEffect::apply`).
const MIN_BARS: f32 = 0.0625;
/// Values on a channel's 16-bit scale.
const DMX_STEPS: f32 = 65_536.0;

/// The other axis of a moving head.
pub(super) const fn partner(attribute: Attribute) -> Option<Attribute> {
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

    /// The limits of a fixture this tick (worked out once per type at the
    /// start of the tick, `Show::refresh_motion`), else as `motion_limits`.
    #[must_use]
    pub(crate) fn tick_limits(&self, fixture: usize) -> Limits {
        self.motion_live.limits.get(fixture).copied().unwrap_or_else(|| self.motion_limits(fixture))
    }

    /// The travel in degrees of a patched fixture's pan or tilt, from the
    /// physical range its type keeps in the patch (GDTF `PhysicalFrom` /
    /// `PhysicalTo`): the function covering most of the channel, its range
    /// stretched to the whole channel (a pan of 540° on the first half of
    /// the channel turns 1080° over all of it). Known even for a type read
    /// before softlight kept its speeds.
    #[must_use]
    pub fn patch_travel(&self, fixture: usize, attribute: Attribute) -> Option<f32> {
        let course = self.real_types.of(fixture)?.courses.get(attribute)?;
        let widest = course
            .functions
            .all()
            .iter()
            .filter_map(|f| Some((f.physical.filter(|s| !s.flat())?, f.range)))
            .max_by_key(|(_, range)| range.to - range.from)?;
        let (span, range) = widest;
        let share = (f32::from(range.to - range.from) + 1.0) / DMX_STEPS;
        Some((span.to - span.from).abs() / share).filter(|d| DEGREES_RANGE.contains(d))
    }

    /// The cycle of the effect `state` runs on `attribute` (pan or tilt) of
    /// `fixture`: as chosen, as played (the last tick's, `cycles.rs`) and
    /// what the motor needs. `None` without such an effect.
    #[must_use]
    pub fn effect_fit(&self, fixture: usize, attribute: Attribute, state: &State) -> Option<Fit> {
        let (fit, _) = self.fit_and_partner(fixture, attribute, state)?;
        let identity = self.motion_live.keys.get(fixture).copied().or_else(|| self.elements.get(fixture).map(super::live::identity));
        let key = (identity?, attribute);
        Some(Fit { beats: self.motion_live.cycles.cycle(key).unwrap_or(fit.beats), ..fit })
    }

    /// The fit of an effect this tick, and the other axis it plays with:
    /// when pan and tilt of a fixture both adapt with the same cycle, they
    /// play the same one (the longer), so a circle stays a circle.
    pub(super) fn fit_and_partner(&self, fixture: usize, attribute: Attribute, state: &State) -> Option<(Fit, Option<Attribute>)> {
        let fx = state.effect(Setting::AttrFx(fixture, attribute))?;
        let limits = self.tick_limits(fixture);
        let own = self.own_fit(&limits, attribute, &fx)?;
        let other = partner(attribute).and_then(|p| Some((p, state.effect(Setting::AttrFx(fixture, p))?)));
        let together = other.filter(|(_, o)| fx.adapt && o.adapt && (o.bars - fx.bars).abs() < f32::EPSILON);
        let Some((p, o)) = together else { return Some((own, None)) };
        let Some(theirs) = self.own_fit(&limits, p, &o) else { return Some((own, None)) };
        Some((Fit { beats: own.beats.max(theirs.beats), needed: own.needed.max(theirs.needed), ..own }, Some(p)))
    }

    /// One axis's cycle, from its own effect only.
    fn own_fit(&self, limits: &Limits, attribute: Attribute, fx: &AttributeEffect) -> Option<Fit> {
        let axis = limits.axis(attribute)?;
        let swing = fx.size.clamp(0.0, 1.0) * axis.degrees;
        let chosen = fx.bars.max(MIN_BARS) * BEATS_PER_BAR;
        Some(fit(chosen, min_cycle_seconds(fx.wave, swing, axis.speed), self.bpm, fx.adapt))
    }
}

#[cfg(test)]
mod tests;
