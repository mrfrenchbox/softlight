//! Turns the show into DMX: every patched fixture's attributes, at their
//! set value or their resting value, written at 8 or 16 bits into its
//! universe. The master scales intensities only, and intensity channels
//! are marked so the emergency blackout can find them.

use std::collections::BTreeMap;

use sl_engine::{Frames, UniverseFrame};

use crate::fixture_type::{Attribute, Resolution};
use crate::patch::{FixtureId, Patch};

/// Values set by the user, 0.0..=1.0, per fixture and attribute.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values {
    map: BTreeMap<(FixtureId, Attribute), f32>,
}

impl Values {
    #[must_use]
    pub fn get(&self, fixture: FixtureId, attribute: &Attribute) -> Option<f32> {
        self.map.get(&(fixture, attribute.clone())).copied()
    }

    /// Sets (clamped to 0..=1) or clears a value; returns the previous one.
    pub fn set(&mut self, fixture: FixtureId, attribute: Attribute, value: Option<f32>) -> Option<f32> {
        match value {
            Some(v) => self.map.insert((fixture, attribute), v.clamp(0.0, 1.0)),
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

/// The DMX frames of the whole show. Fixtures whose type or mode is
/// unknown are skipped (the patch refuses them anyway).
#[must_use]
pub fn render(patch: &Patch, values: &Values, master: f32) -> Frames {
    let mut universes: BTreeMap<u16, UniverseFrame> = BTreeMap::new();
    for fixture in &patch.fixtures {
        let (Some(address), Ok(mode)) = (fixture.address, patch.mode_of(fixture)) else { continue };
        let universe = universes.entry(address.universe).or_insert_with(|| UniverseFrame::new(address.universe));
        for channel in &mode.channels {
            let mut value = values.get(fixture.id, &channel.attribute).unwrap_or_else(|| channel.home.unit());
            if channel.attribute.is_intensity() {
                value *= master.clamp(0.0, 1.0);
            }
            let first = address.channel + channel.offset;
            write_value(universe, first, channel.resolution, value);
            if channel.attribute.is_intensity() {
                for c in first..first + channel.resolution.width() {
                    universe.intensities.insert(c);
                }
            }
        }
    }
    Frames { universes: universes.into_values().collect() }
}

/// Writes a 0..1 value at 8 bits, or at 16 bits as coarse then fine.
fn write_value(universe: &mut UniverseFrame, channel: u16, resolution: Resolution, value: f32) {
    let value = value.clamp(0.0, 1.0);
    // Channels were checked when patched; a failure here would only drop
    // a value, never panic.
    match resolution {
        Resolution::Coarse => {
            let _ = universe.levels.set(channel, to_u8(value));
        }
        Resolution::Fine => {
            let [coarse, fine] = to_u16(value).to_be_bytes();
            let _ = universe.levels.set(channel, coarse);
            let _ = universe.levels.set(channel + 1, fine);
        }
    }
}

fn to_u8(v: f32) -> u8 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..=255
    let b = (v * 255.0).round() as u8;
    b
}

fn to_u16(v: f32) -> u16 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..=65535
    let w = (v * 65535.0).round() as u16;
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin;
    use crate::patch::{Address, Fixture};

    fn patch() -> Patch {
        let at = |id: u32, ty: usize, channel: u16| Fixture { id: FixtureId(id), name: String::new(), fixture_type: ty, mode: 0, address: Some(Address { universe: 1, channel }) };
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
    fn unpatched_fixtures_send_nothing() {
        let mut p = patch();
        for f in &mut p.fixtures {
            f.address = None;
        }
        assert!(render(&p, &Values::default(), 1.0).universes.is_empty());
    }
}
