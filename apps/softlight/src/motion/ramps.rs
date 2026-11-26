//! Movements that never jump. A movement started from the Palettes panel
//! grows from no swing to its size, one stopped shrinks to nothing, over
//! `RAMP_SECONDS`; a movement changed while it plays (another shape, ÷2,
//! ×2, its size, its spread) blends from what it played to the new one
//! over `CROSS_SECONDS`.
//!
//! - A shrinking effect still plays (its raw effect is added to the tick's
//!   state), on the same cycle, so it ends exactly where the head rests.
//! - A ramp turned round (stopped while growing, an undo of a start or of a
//!   stop) goes on from the scale it had reached.
//! - The settings the panel started or stopped are « managed »: when their
//!   effect later appears or vanishes on its own (an undo, « Revenir à la
//!   scène », « Tout relâcher »), it grows or shrinks too.
//! - A blend plays the old effect as it was playing at the last tick
//!   (cycle and offset included), so it starts exactly where the head is.
//!
//! Kept in `motion::live::Runtime::ramps`, never saved; started by the
//! panel's clicks (`tiles/give.rs`) on the window's thread, read and fed
//! by `Show::update` (`model/playback.rs`) on every tick, under the
//! application's lock.

use std::collections::{HashMap, HashSet};

use crate::fixtures::AttributeEffect;
use crate::state::{Setting, State};

/// How long a movement takes to grow or to shrink, in seconds.
pub const RAMP_SECONDS: f64 = 1.5;
/// How long a changed movement blends from the old to the new, in seconds.
pub const CROSS_SECONDS: f64 = 1.0;
/// Ramps, managed settings and remembered effects kept at most.
const MAX_KEPT: usize = 4096;

/// What a ramp does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// The swing's scale goes from `from` to `to` (0 or 1).
    Size {
        /// The scale at the start.
        from: f32,
        /// The scale at the end.
        to: f32,
    },
    /// Blends from `old` (as it played) to the effect now playing.
    Cross {
        /// The old effect, as played (cycle and offset in it).
        old: AttributeEffect,
    },
}

/// One effect growing, shrinking or blending.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ramp {
    /// The effect's setting (`Setting::AttrFx`).
    setting: Setting,
    /// What it does.
    kind: Kind,
    /// When it started (seconds, `Show::now`).
    started: f64,
}

impl Ramp {
    /// How long it lasts.
    const fn seconds(&self) -> f64 {
        match self.kind {
            Kind::Size { .. } => RAMP_SECONDS,
            Kind::Cross { .. } => CROSS_SECONDS,
        }
    }

    /// How far it has gone at `now` (0..1).
    fn progress(&self, now: f64) -> f32 {
        let t = (now - self.started) / self.seconds();
        #[allow(clippy::cast_possible_truncation)] // 0..1
        let t = if t.is_finite() { t.clamp(0.0, 1.0) as f32 } else { 1.0 };
        t
    }

    /// The swing's scale at `now` (1 for a blend).
    fn scale(&self, now: f64) -> f32 {
        match self.kind {
            Kind::Size { from, to } => from + (to - from) * eased(self.progress(now)),
            Kind::Cross { .. } => 1.0,
        }
    }

    /// Whether it shrinks to nothing.
    fn falling(&self) -> bool {
        matches!(self.kind, Kind::Size { to, .. } if to < 0.5)
    }
}

/// An effect as the ramps have it this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scaled {
    /// The effect's setting.
    pub setting: Setting,
    /// The raw effect to add to the tick's state, for one shrinking.
    pub added: Option<AttributeEffect>,
    /// How much of its swing plays now (0..1).
    pub scale: f32,
    /// The old effect it blends from, and how far towards the new (0..1).
    pub blend: Option<(AttributeEffect, f32)>,
}

/// Every effect growing, shrinking or blending (see the module doc).
#[derive(Debug, Default)]
pub struct Ramps {
    /// The ramps running.
    ramps: Vec<Ramp>,
    /// Each pan or tilt effect at the last tick: raw, and as played.
    last: HashMap<Setting, (AttributeEffect, AttributeEffect)>,
    /// The settings with an effect from the show (not a ramp) last tick.
    present: HashSet<Setting>,
    /// The settings the panel started or stopped.
    managed: HashSet<Setting>,
}

impl Ramps {
    /// `setting`'s effect was just started: it grows from where it is.
    pub fn rise(&mut self, setting: Setting, now: f64) {
        let from = self.scale_now(setting, now).unwrap_or(0.0);
        self.push(Ramp { setting, kind: Kind::Size { from, to: 1.0 }, started: now });
    }

    /// `setting`'s effect was just taken away: it shrinks from where it
    /// is, playing on as it did (stopped twice, it goes on shrinking).
    pub fn fall(&mut self, setting: Setting, now: f64) {
        if self.ramps.iter().any(|r| r.setting == setting && r.falling()) {
            return;
        }
        let from = self.scale_now(setting, now).unwrap_or(1.0);
        self.push(Ramp { setting, kind: Kind::Size { from, to: 0.0 }, started: now });
    }

    /// `setting`'s effect was just changed while it plays: it blends from
    /// what it played. Nothing while it grows, shrinks or already blends
    /// (the blend goes on towards the newest effect), nor when it did not
    /// play at the last tick.
    pub fn cross(&mut self, setting: Setting, now: f64) {
        self.managed.insert(setting);
        if self.ramps.iter().any(|r| r.setting == setting) {
            return;
        }
        if let Some((_, old)) = self.last.get(&setting).copied() {
            self.push(Ramp { setting, kind: Kind::Cross { old }, started: now });
        }
    }

    /// The scale of `setting`'s size ramp at `now`, if it has one.
    fn scale_now(&self, setting: Setting, now: f64) -> Option<f32> {
        self.ramps.iter().find(|r| r.setting == setting && matches!(r.kind, Kind::Size { .. })).map(|r| r.scale(now))
    }

    /// Adds a ramp, in place of any other of the same setting.
    fn push(&mut self, ramp: Ramp) {
        self.ramps.retain(|r| r.setting != ramp.setting);
        if self.ramps.len() >= MAX_KEPT {
            self.ramps.remove(0);
        }
        if self.managed.len() < MAX_KEPT {
            self.managed.insert(ramp.setting);
        }
        self.ramps.push(ramp);
    }

    /// The ramps at `now`, against the tick's state `out` before effects
    /// play: a growing effect gone shrinks from where it was, a shrinking
    /// one back grows again; a managed effect appearing grows, vanishing
    /// shrinks; what is over is dropped.
    pub fn tick(&mut self, now: f64, out: &State) -> Vec<Scaled> {
        let plays = |s: Setting| out.effect(s).is_some_and(|fx| fx.size > 0.0);
        let mut turned: Vec<Ramp> = Vec::new();
        for ramp in &self.ramps {
            let playing = plays(ramp.setting);
            let turn = match ramp.kind {
                Kind::Size { to, .. } => (to > 0.5) != playing,
                // A blend whose effect stopped shrinks instead.
                Kind::Cross { .. } => !playing,
            };
            if turn {
                turned.push(Ramp { kind: Kind::Size { from: ramp.scale(now), to: if playing { 1.0 } else { 0.0 } }, started: now, ..*ramp });
            }
        }
        for setting in &self.managed {
            if self.ramps.iter().any(|r| r.setting == *setting) {
                continue;
            }
            match (self.present.contains(setting), plays(*setting)) {
                (true, false) => turned.push(Ramp { setting: *setting, kind: Kind::Size { from: 1.0, to: 0.0 }, started: now }),
                (false, true) => turned.push(Ramp { setting: *setting, kind: Kind::Size { from: 0.0, to: 1.0 }, started: now }),
                _ => {}
            }
        }
        for ramp in turned {
            self.push(ramp);
        }
        // A shrinking effect without a remembered effect cannot play on.
        let last = &self.last;
        self.ramps.retain(|r| r.progress(now) < 1.0 && (!r.falling() || last.contains_key(&r.setting)));
        self.present = out.iter().filter(|(s, v)| matches!(s, Setting::AttrFx(..)) && matches!(v, crate::state::Value::Effect(fx) if fx.size > 0.0)).map(|(s, _)| *s).collect();
        self.ramps.iter().map(|r| self.scaled(r, now)).collect()
    }

    /// One ramp as it plays at `now`.
    fn scaled(&self, ramp: &Ramp, now: f64) -> Scaled {
        let added = if ramp.falling() { self.last.get(&ramp.setting).map(|(raw, _)| *raw) } else { None };
        let blend = match ramp.kind {
            Kind::Cross { old } => Some((old, eased(ramp.progress(now)))),
            Kind::Size { .. } => None,
        };
        Scaled { setting: ramp.setting, added, scale: ramp.scale(now), blend }
    }

    /// Remembers this tick's pan and tilt effects, raw and as played (the
    /// ones a blend or a shrinking starts from).
    pub fn remember(&mut self, effects: impl IntoIterator<Item = (Setting, AttributeEffect, AttributeEffect)>) {
        self.last = effects.into_iter().filter(|(s, _, _)| matches!(s, Setting::AttrFx(..))).take(MAX_KEPT).map(|(s, raw, played)| (s, (raw, played))).collect();
    }

    /// Whether nothing grows, shrinks or blends.
    #[cfg(test)]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ramps.is_empty()
    }
}

/// The value `played` gives around `base` at `beats`, through its ramp:
/// its swing scaled, blended from the old effect.
#[must_use]
pub fn value_of(ramps: &[Scaled], setting: Setting, played: AttributeEffect, base: f32, beats: f64) -> f32 {
    let Some(ramp) = ramps.iter().find(|r| r.setting == setting) else { return played.apply(base, beats) };
    let new = AttributeEffect { size: played.size * ramp.scale, ..played }.apply(base, beats);
    match ramp.blend {
        Some((old, toward)) => old.apply(base, beats) + (new - old.apply(base, beats)) * toward,
        None => new,
    }
}

/// A smooth start and end (0..1 to 0..1).
fn eased(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests;
