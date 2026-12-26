//! The light of every cell (pixel) of every fixture at one moment, laid
//! flat in one list: a show with hundreds of LED bars has thousands of
//! them, given again at every tick. `render_cells` reads them before the
//! values of the whole fixtures (`Values`), and memory is kept from one tick
//! to the next (`reset`).
//!
//! Filled by the application for each fixture that has cells, at every tick,
//! under its lock; then read by `render_cells`.

use std::collections::HashMap;
use std::ops::Range;

use crate::fixture_type::{Attribute, CMY_FLAGS};
use crate::patch::FixtureId;
use crate::render::unit;

/// What one cell's channels are given, 0..=1; `None` where nothing is set.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CellLight {
    /// Its dimmer.
    pub dimmer: Option<f32>,
    /// Its white.
    pub white: Option<f32>,
    /// Its red, green and blue.
    pub rgb: Option<[f32; 3]>,
    /// Its amber.
    pub amber: Option<f32>,
    /// Its cyan, magenta and yellow flags (`CMY_FLAGS`), 0 open.
    pub cmy: Option<[f32; 3]>,
}

impl CellLight {
    /// The level of one attribute.
    #[must_use]
    pub fn level(&self, attribute: &Attribute) -> Option<f32> {
        match attribute {
            Attribute::Dimmer => self.dimmer,
            Attribute::White => self.white,
            Attribute::Red => self.rgb.map(|[r, ..]| r),
            Attribute::Green => self.rgb.map(|[_, g, _]| g),
            Attribute::Blue => self.rgb.map(|[.., b]| b),
            Attribute::Amber => self.amber,
            Attribute::Other(name) => CMY_FLAGS.iter().position(|flag| flag == name).and_then(|i| self.cmy.and_then(|flags| flags.get(i).copied())),
            _ => None,
        }
    }

    /// Every level within 0..=1 (not a number: 0), as `Values` keeps them.
    fn clamped(self) -> Self {
        Self { dimmer: self.dimmer.map(unit), white: self.white.map(unit), rgb: self.rgb.map(|rgb| rgb.map(unit)), amber: self.amber.map(unit), cmy: self.cmy.map(|cmy| cmy.map(unit)) }
    }
}

/// The light of every cell, flat (see the module doc).
#[derive(Debug, Default)]
pub struct CellLights {
    /// Every fixture's cells one after the other, cell 1 first.
    lights: Vec<CellLight>,
    /// Where each fixture's are in `lights`.
    of: HashMap<FixtureId, Range<usize>>,
}

impl CellLights {
    /// Forgets every light, keeping the memory for the next ones.
    pub fn reset(&mut self) {
        self.lights.clear();
        self.of.clear();
    }

    /// Gives a fixture's cells their light, cell 1 first (given again, the
    /// later one counts). Levels are kept within 0..=1.
    pub fn give(&mut self, fixture: FixtureId, lights: impl Iterator<Item = CellLight>) {
        let start = self.lights.len();
        self.lights.extend(lights.map(CellLight::clamped));
        self.of.insert(fixture, start..self.lights.len());
    }

    /// A fixture's cells, cell 1 first; none when nothing was given.
    #[must_use]
    pub fn of(&self, fixture: FixtureId) -> &[CellLight] {
        self.of.get(&fixture).and_then(|range| self.lights.get(range.clone())).unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIM: CellLight = CellLight { dimmer: Some(0.5), white: None, rgb: None, amber: None, cmy: None };

    #[test]
    fn each_fixture_has_its_own_cells_in_order() {
        let mut cells = CellLights::default();
        cells.give(FixtureId(7), [DIM, CellLight { white: Some(0.25), ..DIM }].into_iter());
        cells.give(FixtureId(3), std::iter::once(CellLight { rgb: Some([0.1, 0.2, 0.3]), ..CellLight::default() }));
        assert_eq!(cells.of(FixtureId(7)).len(), 2);
        assert_eq!(cells.of(FixtureId(7))[1].level(&Attribute::White), Some(0.25));
        assert_eq!(cells.of(FixtureId(3))[0].level(&Attribute::Blue), Some(0.3));
        assert!(cells.of(FixtureId(9)).is_empty());
        cells.reset();
        assert!(cells.of(FixtureId(7)).is_empty());
    }

    #[test]
    fn levels_are_kept_within_range_and_only_light_attributes_have_one() {
        let mut cells = CellLights::default();
        cells.give(FixtureId(1), std::iter::once(CellLight { dimmer: Some(f32::NAN), white: Some(2.0), rgb: Some([-1.0, f32::INFINITY, 0.5]), amber: Some(-0.5), cmy: Some([0.25, 3.0, f32::NAN]) }));
        let light = cells.of(FixtureId(1))[0];
        assert_eq!((light.dimmer, light.white, light.rgb), (Some(0.0), Some(1.0), Some([0.0, 0.0, 0.5])));
        assert_eq!((light.amber, light.cmy), (Some(0.0), Some([0.25, 1.0, 0.0])));
        assert_eq!(light.level(&Attribute::Pan), None);
        assert_eq!(light.level(&Attribute::Other("Blade".to_owned())), None);
        // The flags by their GDTF names.
        let flag = |name: &str| light.level(&Attribute::Other(name.to_owned()));
        assert_eq!((flag("ColorSub_C"), flag("ColorSub_M"), flag("ColorSub_Y")), (Some(0.25), Some(1.0), Some(0.0)));
        assert_eq!(light.level(&Attribute::Amber), Some(0.0));
    }
}
