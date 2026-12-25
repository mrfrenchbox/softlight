//! The lasers among the patched fixtures, and whether they may light up:
//! the last word before the DMX, whatever scenes, cues, timelines and
//! hands ask (`render::render_cells`).
//!
//! A laser that may not light up has every channel at 0, not only the one
//! that lights it: party lasers do not agree on which one that is, and
//! with all of them at 0 a pattern, a colour or a mode is chosen on none.
//! Two exceptions: a shutter whose file says where it closes is closed
//! there, and the channels that only move the fixture (pan, tilt, their
//! speed) stay where they are, so a laser on a moving head never sweeps
//! the room when it lights up again.
//!
//! The same channels are the ones the emergency blackout cuts in the
//! output itself (`sl_engine::UniverseFrame::cut`), at once.
//!
//! Filled at every tick by the application (`patch_bridge::frames`), its
//! memory kept from one to the next, on the thread that ticks.

use std::collections::BTreeMap;

use crate::fixture_type::Attribute;
use crate::patch::FixtureId;
use crate::render::unit;

/// The lasers of a show, as `render_cells` treats them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lasers {
    /// They may light up: the application's laser switch is on, and
    /// nothing above it (blackout, master) says otherwise.
    armed: bool,
    /// Each laser, with the value that closes its shutter (0..=1).
    closed: BTreeMap<FixtureId, f32>,
}

/// One laser, as `render_cells` treats its channels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Laser {
    /// It may light up.
    pub armed: bool,
    /// The value that closes its shutter (0..=1).
    closed: f32,
}

impl Lasers {
    /// No laser any more; those added next may light up or not (`armed`).
    pub fn reset(&mut self, armed: bool) {
        self.armed = armed;
        self.closed.clear();
    }

    /// `fixture` is a laser, whose shutter, if it has one, closes at
    /// `closed` (0..=1).
    pub fn add(&mut self, fixture: FixtureId, closed: f32) {
        self.closed.insert(fixture, unit(closed));
    }

    /// The laser `fixture` is, if it is one.
    #[must_use]
    pub fn of(&self, fixture: FixtureId) -> Option<Laser> {
        self.closed.get(&fixture).map(|closed| Laser { armed: self.armed, closed: *closed })
    }
}

impl Laser {
    /// What a channel is given while the laser is cut (0..=1); `None` for
    /// one that only moves it.
    #[must_use]
    pub const fn cut(self, attribute: &Attribute) -> Option<f32> {
        match attribute {
            Attribute::Pan | Attribute::Tilt | Attribute::PanTiltSpeed => None,
            Attribute::Shutter => Some(self.closed),
            _ => Some(0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell_lights::CellLights;
    use crate::fixture_type::{Home, Resolution, mode};
    use crate::patch::{Address, Fixture, Patch, Position};
    use crate::render::{Values, render_cells};
    use crate::{Attribute as A, FixtureType};
    use sl_engine::UniverseFrame;

    /// A laser on a yoke at channel 1: pan on two channels, then the
    /// shutter, a pattern, red on two channels, and a speed; and a dimmer
    /// at channel 20.
    fn patch() -> Patch {
        let layout = [
            (A::Pan, Resolution::Fine, Home::HALF),
            (A::Shutter, Resolution::Coarse, Home::FULL),
            (A::Gobo1, Resolution::Coarse, Home::HALF),
            (A::Red, Resolution::Fine, Home::ZERO),
            (A::Other("Vitesse".to_owned()), Resolution::Coarse, Home::HALF),
        ];
        let of = |name: &str, layout: &[(A, Resolution, Home)]| FixtureType { manufacturer: "Test".to_owned(), name: name.to_owned(), modes: vec![mode("M", layout)], wheels: Vec::new() };
        let at = |id: u32, ty: usize, channel: u16| Fixture { id: FixtureId(id), name: String::new(), fixture_type: ty, mode: 0, address: Some(Address { universe: 1, channel }), position: Position::default() };
        Patch { types: vec![of("Laser", &layout), of("Gradateur", &[(A::Dimmer, Resolution::Coarse, Home::ZERO)])], fixtures: vec![at(1, 0, 1), at(2, 1, 20)] }
    }

    /// The universe with everything a scene can ask, the laser armed or
    /// not, its shutter closing at `closed`.
    fn lit(armed: bool, closed: f32) -> UniverseFrame {
        let mut values = Values::default();
        for attribute in [A::Pan, A::Shutter, A::Gobo1, A::Red, A::Other("Vitesse".to_owned())] {
            values.set(FixtureId(1), attribute, Some(1.0));
        }
        values.set(FixtureId(2), A::Dimmer, Some(1.0));
        let mut lasers = Lasers::default();
        lasers.reset(armed);
        lasers.add(FixtureId(1), closed);
        render_cells(&patch(), &values, &CellLights::default(), &lasers, 1.0).universes.remove(0)
    }

    fn levels(u: &UniverseFrame, channels: std::ops::RangeInclusive<u16>) -> Vec<u8> {
        channels.map(|c| u.levels.get(c).unwrap()).collect()
    }

    #[test]
    fn a_laser_that_may_not_light_up_has_every_channel_at_zero_but_its_movement() {
        let u = lit(false, 0.0);
        assert_eq!(levels(&u, 1..=7), [255, 255, 0, 0, 0, 0, 0], "pan stays, the rest is cut");
        assert_eq!(u.levels.get(20), Ok(255), "the other fixtures are not concerned");
    }

    #[test]
    fn its_shutter_closes_where_its_file_says() {
        let u = lit(false, 40.0 / 255.0);
        assert_eq!(levels(&u, 1..=7), [255, 255, 40, 0, 0, 0, 0]);
    }

    #[test]
    fn armed_it_plays_like_any_fixture() {
        assert_eq!(levels(&lit(true, 0.0), 1..=7), [255; 7]);
    }

    #[test]
    fn the_blackout_cuts_all_of_it_in_the_output_itself() {
        let mut dark = sl_dmx::DmxFrame::default();
        lit(true, 40.0 / 255.0).blacked_out_into(&mut dark);
        let sent: Vec<u8> = (1..=7).map(|c| dark.get(c).unwrap()).collect();
        assert_eq!(sent, [255, 255, 40, 0, 0, 0, 0], "without waiting for the next frames of the show");
        assert_eq!(dark.get(20), Ok(0));
    }

    #[test]
    fn a_show_without_lasers_is_rendered_as_before() {
        let mut values = Values::default();
        values.set(FixtureId(1), A::Red, Some(1.0));
        let u = render_cells(&patch(), &values, &CellLights::default(), &Lasers::default(), 1.0).universes.remove(0);
        assert_eq!(levels(&u, 1..=7), [128, 0, 255, 128, 255, 255, 128]);
        assert!(!u.intensities.contains(3) && !u.intensities.contains(4), "only its light is cut");
    }
}
