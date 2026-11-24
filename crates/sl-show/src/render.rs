//! Turns the show into DMX: every patched fixture's attributes, at their
//! set value or their resting value, written at 8 or 16 bits into its
//! universe. The master scales the dimmer (or, on a fixture without one,
//! its colours), and every intensity channel is marked so the emergency
//! blackout can find them.
//!
//! `render` runs on the window's thread on each of its frames
//! (`apps/softlight/src/patch_bridge.rs`, `frames`), with the values the
//! canvas gives right now rather than the show's stored ones. Each call
//! walks every patched fixture's channels and builds new frames (one map,
//! one `UniverseFrame` per universe): small work for a show's size.

use std::collections::BTreeMap;

use sl_engine::{Frames, UniverseFrame};

use crate::fixture_type::{Attribute, Resolution};
use crate::patch::{FixtureId, Patch};

/// Values set by the user, 0.0..=1.0, per fixture and attribute.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values {
    /// Only the values set: an attribute missing here rests at its home
    /// value. Every value is within 0..=1 (`set` makes sure).
    map: BTreeMap<(FixtureId, Attribute), f32>,
}

impl Values {
    /// The value set on one attribute of one fixture; `None` when it rests
    /// at its home value.
    #[must_use]
    pub fn get(&self, fixture: FixtureId, attribute: &Attribute) -> Option<f32> {
        self.map.get(&(fixture, attribute.clone())).copied()
    }

    /// Sets (clamped to 0..=1) or clears a value; returns the previous one.
    pub fn set(&mut self, fixture: FixtureId, attribute: Attribute, value: Option<f32>) -> Option<f32> {
        match value {
            Some(v) => self.map.insert((fixture, attribute), unit(v)),
            None => self.map.remove(&(fixture, attribute)),
        }
    }

    /// Every value of one fixture.
    #[must_use]
    pub fn of(&self, fixture: FixtureId) -> Vec<(Attribute, f32)> {
        self.map.iter().filter(|((f, _), _)| *f == fixture).map(|((_, a), v)| (a.clone(), *v)).collect()
    }

    /// Removes every value of one fixture.
    pub fn clear(&mut self, fixture: FixtureId) {
        self.map.retain(|(f, _), _| *f != fixture);
    }
}

/// A value brought into 0..=1; NaN and infinities count as 0 so they are
/// never stored.
#[must_use]
pub fn unit(value: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 }
}

/// The DMX frames of the whole show. Fixtures whose type or mode is
/// unknown are skipped (the patch refuses them anyway), and so is any
/// channel that would fall outside its universe.
#[must_use]
pub fn render(patch: &Patch, values: &Values, master: f32) -> Frames {
    let master = unit(master);
    let mut universes: BTreeMap<u16, UniverseFrame> = BTreeMap::new();
    for fixture in &patch.fixtures {
        let (Some(address), Ok(mode)) = (fixture.address, patch.mode_of(fixture)) else { continue };
        let universe = universes.entry(address.universe).or_insert_with(|| UniverseFrame::new(address.universe));
        // With a dimmer, the master acts on it alone: scaling the colours
        // too would count it twice (half the master, a quarter the light).
        let has_dimmer = mode.channel(&Attribute::Dimmer).is_some();
        for channel in &mode.channels {
            // `patch` is public, so the checks made at patch time cannot
            // be relied on here: compute without any chance of wrapping.
            let Some(first) = address.channel.checked_add(channel.offset) else { continue };
            let Some(end) = first.checked_add(channel.resolution.width()) else { continue };
            let mut value = values.get(fixture.id, &channel.attribute).unwrap_or_else(|| channel.home.unit());
            if channel.attribute.is_intensity() && (!has_dimmer || channel.attribute == Attribute::Dimmer) {
                value *= master;
            }
            write_value(universe, first, channel.resolution, value);
            if channel.attribute.is_intensity() {
                for c in first..end {
                    universe.intensities.insert(c);
                }
            }
        }
    }
    Frames { universes: universes.into_values().collect() }
}

/// Writes a 0..1 value at 8 bits, or at 16 bits as coarse then fine.
/// `channel + 1` cannot wrap: the caller checked `channel + width`.
fn write_value(universe: &mut UniverseFrame, channel: u16, resolution: Resolution, value: f32) {
    let value = unit(value);
    // A channel past 512 is refused by `set`: the value is dropped, never
    // written elsewhere.
    match resolution {
        Resolution::Coarse => {
            let _ = universe.levels.set(channel, to_u8(value));
        }
        Resolution::Fine => {
            let [coarse, fine] = to_u16(value).to_be_bytes();
            let _ = universe.levels.set(channel, coarse);
            let _ = universe.levels.set(channel.saturating_add(1), fine);
        }
    }
}

/// A 0..=1 value on 8 bits, rounded.
fn to_u8(v: f32) -> u8 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..=255
    let b = (v * 255.0).round() as u8;
    b
}

/// A 0..=1 value on 16 bits, rounded.
fn to_u16(v: f32) -> u16 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..=65535
    let w = (v * 65535.0).round() as u16;
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin;
    use crate::patch::{Address, Fixture, Position};

    fn patch() -> Patch {
        let at = |id: u32, ty: usize, channel: u16| Fixture { id: FixtureId(id), name: String::new(), fixture_type: ty, mode: 0, address: Some(Address { universe: 1, channel }), position: Position::default() };
        Patch { types: builtin::types(), fixtures: vec![at(1, builtin::RGB, 1), at(2, builtin::MOVING_HEAD, 10)] }
    }

    #[test]
    fn set_values_and_resting_values_reach_their_channels() {
        let mut values = Values::default();
        values.set(FixtureId(1), Attribute::Red, Some(1.0));
        let frames = render(&patch(), &values, 1.0);
        let u = frames.universe(1).unwrap();
        assert_eq!(u.levels.get(1), Ok(255), "red");
        assert_eq!(u.levels.get(2), Ok(0), "green at rest");
        assert_eq!(u.levels.get(10), Ok(128), "pan rests in the middle (coarse)");
        assert_eq!(u.levels.get(14), Ok(0), "speed");
        assert_eq!(u.levels.get(16), Ok(255), "shutter rests open");
    }

    #[test]
    fn sixteen_bit_values_split_into_coarse_and_fine() {
        let mut values = Values::default();
        values.set(FixtureId(2), Attribute::Pan, Some(0.25));
        let u = render(&patch(), &values, 1.0).universes.remove(0);
        // 0.25 × 65535 = 16384 (rounded) = 0x4000.
        assert_eq!(u.levels.get(10), Ok(0x40));
        assert_eq!(u.levels.get(11), Ok(0x00));
    }

    #[test]
    fn the_master_dims_intensities_only() {
        let mut values = Values::default();
        values.set(FixtureId(1), Attribute::Red, Some(1.0));
        values.set(FixtureId(2), Attribute::Dimmer, Some(1.0));
        values.set(FixtureId(2), Attribute::Pan, Some(1.0));
        let u = render(&patch(), &values, 0.5).universes.remove(0);
        assert_eq!(u.levels.get(1), Ok(128), "red at half");
        assert_eq!(u.levels.get(15), Ok(128), "dimmer at half");
        assert_eq!(u.levels.get(10), Ok(255), "pan untouched");
        assert!(u.intensities.contains(1) && u.intensities.contains(15));
        assert!(!u.intensities.contains(10));
    }

    #[test]
    fn with_a_dimmer_the_master_is_counted_once() {
        let at = Fixture { id: FixtureId(5), name: String::new(), fixture_type: builtin::RGBW, mode: 1, address: Some(Address { universe: 1, channel: 1 }), position: Position::default() };
        let p = Patch { types: builtin::types(), fixtures: vec![at] };
        let mut values = Values::default();
        values.set(FixtureId(5), Attribute::Dimmer, Some(1.0));
        values.set(FixtureId(5), Attribute::Red, Some(1.0));
        let u = render(&p, &values, 0.5).universes.remove(0);
        assert_eq!(u.levels.get(1), Ok(128), "dimmer at half");
        assert_eq!(u.levels.get(2), Ok(255), "red untouched: the dimmer already halves it");
        assert!(u.intensities.contains(2), "the blackout still cuts the colours");
    }

    #[test]
    fn values_that_are_not_numbers_are_stored_as_zero() {
        let mut values = Values::default();
        values.set(FixtureId(1), Attribute::Red, Some(f32::NAN));
        values.set(FixtureId(1), Attribute::Green, Some(f32::INFINITY));
        assert_eq!(values.get(FixtureId(1), &Attribute::Red), Some(0.0));
        assert_eq!(values.get(FixtureId(1), &Attribute::Green), Some(0.0));
    }

    #[test]
    fn a_broken_type_near_the_top_of_the_range_does_not_panic() {
        use crate::fixture_type::{Channel, FixtureType, Home, Mode};
        let broken = Channel { attribute: Attribute::Pan, offset: u16::MAX - 1, resolution: Resolution::Fine, home: Home::ZERO };
        let ty = FixtureType { manufacturer: String::new(), name: String::new(), modes: vec![Mode { name: String::new(), channels: vec![broken] }] };
        let p = Patch { types: vec![ty], fixtures: vec![Fixture { id: FixtureId(1), name: String::new(), fixture_type: 0, mode: 0, address: Some(Address { universe: 1, channel: 1 }), position: Position::default() }] };
        let frames = render(&p, &Values::default(), 1.0);
        assert!(frames.universe(1).is_some_and(|u| u.levels.get(1) == Ok(0)));
    }

    #[test]
    fn unpatched_fixtures_send_nothing() {
        let mut p = patch();
        for f in &mut p.fixtures {
            f.address = None;
        }
        assert!(render(&p, &Values::default(), 1.0).universes.is_empty());
    }
}
