//! Turns the show into DMX: every patched fixture's attributes, at their
//! set value or their resting value, written at 8 or 16 bits into its
//! universe. A pixel (a channel's cell, 1 and up) takes its own value, or
//! else the whole fixture's. The master scales the dimmer (or the cells'
//! dimmers, or, without any, the colours: `Dimmers`), and every intensity
//! channel is marked so the emergency blackout can find them. A laser that
//! may not light up is cut here, last, whatever its values (`Lasers`).
//!
//! `render` runs on the window's thread on each of its frames
//! (`apps/softlight/src/patch_bridge.rs`, `frames`), with the values the
//! canvas gives right now rather than the show's stored ones. Each call
//! walks every patched fixture's channels and builds new frames (one map,
//! one `UniverseFrame` per universe): small work for a show's size.

use std::collections::BTreeMap;

use sl_dmx::DmxFrame;
use sl_engine::{Frames, UniverseFrame};

use crate::cell_lights::CellLights;
use crate::dimmers::Dimmers;
use crate::fixture_type::{Attribute, Home};
use crate::lasers::Lasers;
use crate::patch::{FixtureId, Patch};

/// Values set by the user, 0.0..=1.0, per fixture, cell and attribute.
/// Cell 0 is the whole fixture (`get`, `set`); a pixel's attribute with no
/// value of its own takes the whole fixture's (`render`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values {
    /// Only the values set: an attribute missing here rests at its home
    /// value. Every value is within 0..=1 (`set_cell` makes sure). A
    /// fixture's, sorted by cell then attribute (`position`), so a value is
    /// found without copying its attribute; never an empty list but after
    /// `reset`.
    map: BTreeMap<FixtureId, Vec<Entry>>,
}

/// One value: its cell, its attribute.
type Entry = (u16, Attribute, f32);

/// Where a value is in a fixture's list, or where it would go.
fn position(entries: &[Entry], cell: u16, attribute: &Attribute) -> Result<usize, usize> {
    entries.binary_search_by(|(c, a, _)| c.cmp(&cell).then_with(|| a.cmp(attribute)))
}

impl Values {
    /// The value set on one attribute of a whole fixture; `None` when it
    /// rests at its home value.
    #[must_use]
    pub fn get(&self, fixture: FixtureId, attribute: &Attribute) -> Option<f32> {
        self.get_cell(fixture, 0, attribute)
    }

    /// Sets (clamped to 0..=1) or clears a value of a whole fixture;
    /// returns the previous one.
    pub fn set(&mut self, fixture: FixtureId, attribute: Attribute, value: Option<f32>) -> Option<f32> {
        self.set_cell(fixture, 0, attribute, value)
    }

    /// The value set on one attribute of one cell (0: the whole fixture),
    /// that cell's own only.
    #[must_use]
    pub fn get_cell(&self, fixture: FixtureId, cell: u16, attribute: &Attribute) -> Option<f32> {
        value_of(self.entries(fixture), cell, attribute)
    }

    /// A fixture's values, sorted by cell then attribute.
    fn entries(&self, fixture: FixtureId) -> &[Entry] {
        self.map.get(&fixture).map_or(&[], Vec::as_slice)
    }

    /// Sets (clamped to 0..=1) or clears a value of one cell (0: the whole
    /// fixture); returns the previous one.
    pub fn set_cell(&mut self, fixture: FixtureId, cell: u16, attribute: Attribute, value: Option<f32>) -> Option<f32> {
        let Some(value) = value else { return self.unset(fixture, cell, &attribute) };
        let entries = self.map.entry(fixture).or_default();
        match position(entries, cell, &attribute) {
            Ok(found) => entries.get_mut(found).map(|(_, _, v)| std::mem::replace(v, unit(value))),
            Err(place) => {
                entries.insert(place, (cell, attribute, unit(value)));
                None
            }
        }
    }

    /// Clears a value; returns it.
    fn unset(&mut self, fixture: FixtureId, cell: u16, attribute: &Attribute) -> Option<f32> {
        let entries = self.map.get_mut(&fixture)?;
        let found = position(entries, cell, attribute).ok()?;
        let (_, _, value) = entries.remove(found);
        if entries.is_empty() {
            self.map.remove(&fixture);
        }
        Some(value)
    }

    /// Every value of one fixture, with its cell, whole fixture first.
    #[must_use]
    pub fn of(&self, fixture: FixtureId) -> Vec<(u16, Attribute, f32)> {
        self.entries(fixture).to_vec()
    }

    /// Removes every value of one fixture.
    pub fn clear(&mut self, fixture: FixtureId) {
        self.map.remove(&fixture);
    }

    /// Forgets every value, keeping the memory of each fixture's for the
    /// next ones: for values given again at every tick.
    pub fn reset(&mut self) {
        for entries in self.map.values_mut() {
            entries.clear();
        }
    }
}

/// The value of one cell's attribute in a fixture's list.
fn value_of(entries: &[Entry], cell: u16, attribute: &Attribute) -> Option<f32> {
    position(entries, cell, attribute).ok().and_then(|found| entries.get(found)).map(|(_, _, value)| *value)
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
    render_cells(patch, values, &CellLights::default(), &Lasers::default(), master)
}

/// The DMX frames of the whole show, as `render`, with the light of the
/// cells given flat: it comes before their value in `values`. `lasers`:
/// the fixtures that are lasers, and whether they may light up.
#[must_use]
pub fn render_cells(patch: &Patch, values: &Values, cells: &CellLights, lasers: &Lasers, master: f32) -> Frames {
    let master = unit(master);
    let mut universes: BTreeMap<u16, UniverseFrame> = BTreeMap::new();
    for fixture in &patch.fixtures {
        let (Some(address), Ok(mode)) = (fixture.address, patch.mode_of(fixture)) else { continue };
        let universe = universes.entry(address.universe).or_insert_with(|| UniverseFrame::new(address.universe));
        // Whatever the dimmers, the master is counted once (a dimmer and
        // the colours behind it, both at half, give a quarter the light).
        let dimmers = Dimmers::of(mode);
        let (set, lights) = (values.entries(fixture.id), cells.of(fixture.id));
        let laser = lasers.of(fixture.id);
        for channel in &mode.channels {
            // `patch` is public, so the checks made at patch time cannot
            // be relied on here: compute without any chance of wrapping.
            let Some(first) = address.channel.checked_add(channel.offset) else { continue };
            let slots = Slots { coarse: first, fine: channel.fine_slot().and_then(|slot| address.channel.checked_add(slot)) };
            let light = channel.cell.checked_sub(1).and_then(|cell| lights.get(usize::from(cell)));
            let own = || value_of(set, channel.cell, &channel.attribute);
            let whole = || if channel.cell == 0 { None } else { value_of(set, 0, &channel.attribute) };
            let given = light.and_then(|l| l.level(&channel.attribute)).or_else(own).or_else(whole);
            let mut value = given.unwrap_or_else(|| channel.home.unit());
            if dimmers.dims(channel) {
                value *= master;
            }
            // Full is the top of its dimming, not the strobe above it; out
            // stays out.
            if let Some(range) = channel.dimming().filter(|_| value > 0.0) {
                value = Home::exact(range.at(value)).unit();
            }
            let cut = laser.and_then(|l| l.cut(&channel.attribute));
            if let Some(level) = cut {
                // The blackout cuts a laser's channels too, each where it
                // is cut, in the output itself.
                write_value(&mut universe.cut, slots, level);
                if laser.is_some_and(|l| !l.armed) {
                    value = level;
                }
            }
            write_value(&mut universe.levels, slots, value);
            if cut.is_some() || channel.attribute.is_intensity() {
                for slot in std::iter::once(slots.coarse).chain(slots.fine) {
                    universe.intensities.insert(slot);
                }
            }
        }
    }
    Frames { universes: universes.into_values().collect() }
}

/// Where a channel's bytes go in its universe (1..=512).
#[derive(Clone, Copy)]
struct Slots {
    coarse: u16,
    /// On 16 bits.
    fine: Option<u16>,
}

/// Writes a 0..1 value at 8 bits, or at 16 bits as coarse then fine.
fn write_value(levels: &mut DmxFrame, slots: Slots, value: f32) {
    let value = unit(value);
    // A channel past 512 is refused by `set`: the value is dropped, never
    // written elsewhere.
    match slots.fine {
        None => {
            let _ = levels.set(slots.coarse, to_u8(value));
        }
        Some(place) => {
            let [coarse, fine] = to_u16(value).to_be_bytes();
            let _ = levels.set(slots.coarse, coarse);
            let _ = levels.set(place, fine);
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
    use crate::fixture_type::Resolution;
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
    fn a_dimmer_that_strobes_at_the_top_never_strobes_at_full() {
        use crate::fixture_type::{Channel, FixtureType, Home, Mode};
        use crate::functions::{Function, Functions, Range, Unit};
        let part = |attribute: &str, from: u16, to: u16| Function { name: attribute.to_owned(), attribute: attribute.to_owned(), range: Range::new(from * 257, to * 257), default: from * 257, physical: None, unit: Unit::None, wheel: None, depends_on: None, sets: Vec::new() };
        let level = |functions: Vec<Function>, value: f32, master: f32| {
            let channel = Channel { functions: Functions::new(functions), ..Channel::plain(Attribute::Dimmer, 0, Resolution::Coarse, Home::ZERO, 0) };
            let mut patch = patch();
            patch.types[builtin::RGB] = FixtureType { modes: vec![Mode { name: "M".to_owned(), channels: vec![channel] }], ..FixtureType::default() };
            let mut values = Values::default();
            values.set(FixtureId(1), Attribute::Dimmer, Some(value));
            render(&patch, &values, master).universe(1).unwrap().levels.get(1).unwrap()
        };
        let par = || vec![part("NoFeature", 0, 9), part("Dimmer", 10, 189), part("Shutter1Strobe", 190, 255)];
        assert_eq!([0.0, 0.5, 1.0].map(|v| level(par(), v, 1.0)), [0, 100, 189]);
        assert_eq!((level(par(), 1.0, 0.0), level(par(), 1.0, 0.5)), (0, 100), "the master dims along the same course");
        assert_eq!(level(vec![part("Dimmer", 0, 255)], 1.0, 1.0), 255, "a plain dimmer as ever");
        assert_eq!(level(vec![part("Dimmer", 0, 127), part("Dimmer", 128, 255)], 1.0, 1.0), 255, "one course said in two parts");
    }

    #[test]
    fn a_fine_byte_apart_from_its_coarse_one_is_sent_where_it_sits() {
        use crate::fixture_type::{Channel, FixtureType, Home, Mode, Resolution};
        let split = |attribute, offset, fine| Channel::plain(attribute, offset, Resolution::Split(fine), Home::ZERO, 0);
        let mode = Mode { name: "M".to_owned(), channels: vec![split(Attribute::Pan, 0, 2), split(Attribute::Dimmer, 1, 3)] };
        let mut patch = patch();
        patch.types[builtin::RGB] = FixtureType { modes: vec![mode], ..FixtureType::default() };
        let mut values = Values::default();
        values.set(FixtureId(1), Attribute::Pan, Some(f32::from(0x1234_u16) / 65535.0));
        values.set(FixtureId(1), Attribute::Dimmer, Some(1.0));
        let frames = render(&patch, &values, 1.0);
        let u = frames.universe(1).unwrap();
        assert_eq!((1..=4).map(|c| u.levels.get(c).unwrap()).collect::<Vec<_>>(), [0x12, 255, 0x34, 255]);
        assert_eq!((1..=4).filter(|c| u.intensities.contains(*c)).collect::<Vec<_>>(), [2, 4], "the blackout cuts both bytes of the dimmer only");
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

    /// A bar of 4 RGB pixels behind a master dimmer, at channel 1.
    fn bar() -> Patch {
        use crate::fixture_type::{FixtureType, Home, Resolution::Coarse, pixel_mode};
        let rgb = [(Attribute::Red, Coarse, Home::ZERO), (Attribute::Green, Coarse, Home::ZERO), (Attribute::Blue, Coarse, Home::ZERO)];
        let mode = pixel_mode("Pixels", &[(Attribute::Dimmer, Coarse, Home::ZERO)], &rgb, 4);
        let ty = FixtureType { manufacturer: String::new(), name: "Barre".to_owned(), modes: vec![mode], wheels: Vec::new() };
        Patch { types: vec![ty], fixtures: vec![Fixture { id: FixtureId(7), name: String::new(), fixture_type: 0, mode: 0, address: Some(Address { universe: 1, channel: 1 }), position: Position::default() }] }
    }

    #[test]
    fn a_pixel_takes_its_own_value_or_else_the_whole_fixture_s() {
        let mut values = Values::default();
        values.set(FixtureId(7), Attribute::Dimmer, Some(1.0));
        values.set(FixtureId(7), Attribute::Red, Some(1.0));
        values.set_cell(FixtureId(7), 2, Attribute::Red, Some(0.0));
        values.set_cell(FixtureId(7), 3, Attribute::Blue, Some(0.5));
        let u = render(&bar(), &values, 0.5).universes.remove(0);
        assert_eq!(u.levels.get(1), Ok(128), "the master dimmer, the master on it");
        let pixel = |p: u16| [0, 1, 2].map(|c| u.levels.get(2 + (p - 1) * 3 + c).unwrap());
        assert_eq!(pixel(1), [255, 0, 0], "the whole bar's red");
        assert_eq!(pixel(2), [0, 0, 0], "its own red");
        assert_eq!(pixel(3), [255, 0, 128]);
        assert!((2..=13).all(|c| u.intensities.contains(c)), "the blackout cuts every pixel");
        assert_eq!(values.get_cell(FixtureId(7), 0, &Attribute::Red), values.get(FixtureId(7), &Attribute::Red), "cell 0 is the whole fixture");
    }

    /// The bytes sent at half master by a fixture of these whole channels
    /// then these cells, every channel 8 bits and at full.
    fn at_half_master(whole: &[Attribute], cells: &[&[Attribute]]) -> Vec<u8> {
        use crate::fixture_type::{Channel, FixtureType, Home, Mode};
        let layouts = std::iter::once(whole).chain(cells.iter().copied());
        let flat = (0u16..).zip(layouts).flat_map(|(cell, layout)| layout.iter().map(move |a| (cell, a.clone())));
        let channels: Vec<Channel> = (0u16..).zip(flat).map(|(offset, (cell, attribute))| Channel::plain(attribute, offset, Resolution::Coarse, Home::FULL, cell)).collect();
        let count = u16::try_from(channels.len()).unwrap();
        let ty = FixtureType { manufacturer: String::new(), name: "Test".to_owned(), modes: vec![Mode { name: "M".to_owned(), channels }], wheels: Vec::new() };
        let fixture = Fixture { id: FixtureId(1), name: String::new(), fixture_type: 0, mode: 0, address: Some(Address { universe: 1, channel: 1 }), position: Position::default() };
        let u = render(&Patch { types: vec![ty], fixtures: vec![fixture] }, &Values::default(), 0.5).universes.remove(0);
        (1..=count).map(|c| u.levels.get(c).unwrap()).collect()
    }

    #[test]
    fn the_master_is_counted_once_however_the_dimmers_are_laid() {
        use Attribute::{Blue as B, Dimmer as D, Green as G, Pan, Red as R, White as W};
        let rgb = [R, G, B];
        // A dimmer for the whole fixture: on it alone.
        assert_eq!(at_half_master(&[D], &[&[D, R, G, B], &[D, R, G, B]]), [128, 255, 255, 255, 255, 255, 255, 255, 255], "not on the pixels' own dimmers too");
        assert_eq!(at_half_master(&[D], &[&rgb, &rgb]), [128, 255, 255, 255, 255, 255, 255]);
        // Pixels with their own dimmers: on each of them, not their colours.
        assert_eq!(at_half_master(&[], &[&[D, R, G, B]]), [128, 255, 255, 255]);
        assert_eq!(at_half_master(&[], &[&[D], &[D]]), [128, 128]);
        // No dimmer anywhere: on the colours.
        assert_eq!(at_half_master(&[], &[&rgb]), [128, 128, 128]);
        assert_eq!(at_half_master(&[R, G, B, Pan], &[]), [128, 128, 128, 255]);
        // A pixel with a dimmer next to one without.
        assert_eq!(at_half_master(&[], &[&[D, R], &[R]]), [128, 255, 128]);
        // One colour for the whole, seen through each cell's dimmer.
        assert_eq!(at_half_master(&rgb, &[&[D], &[D]]), [255, 255, 255, 128, 128], "once, on the cells' dimmers");
        assert_eq!(at_half_master(&[W], &[&[D]]), [255, 128]);
        // Cells with their own colours: the whole's is another light.
        assert_eq!(at_half_master(&rgb, &[&[D, R, G, B]]), [128, 128, 128, 128, 255, 255, 255]);
    }

    #[test]
    fn cells_given_flat_render_as_their_values_do() {
        use crate::cell_lights::{CellLight, CellLights};
        // The bar's 4 pixels, each its own red and green; the third without
        // any (the whole bar's), the fourth cell missing.
        let mut values = Values::default();
        values.set(FixtureId(7), Attribute::Dimmer, Some(0.8));
        values.set(FixtureId(7), Attribute::Red, Some(0.5));
        let mut by_map = values.clone();
        for (cell, (red, green)) in (1u16..).zip([(0.1, 0.2), (0.3, 0.4)]) {
            for (attribute, value) in [(Attribute::Red, red), (Attribute::Green, green), (Attribute::Blue, 0.0)] {
                by_map.set_cell(FixtureId(7), cell, attribute, Some(value));
            }
        }
        let mut flat = CellLights::default();
        let light = |red, green| CellLight { rgb: Some([red, green, 0.0]), ..CellLight::default() };
        flat.give(FixtureId(7), [light(0.1, 0.2), light(0.3, 0.4), CellLight::default()].into_iter());
        assert_eq!(render_cells(&bar(), &values, &flat, &Lasers::default(), 0.5), render(&bar(), &by_map, 0.5));
        // A fixture with nothing given flat is as before.
        assert_eq!(render_cells(&bar(), &by_map, &CellLights::default(), &Lasers::default(), 0.5), render(&bar(), &by_map, 0.5));
    }

    #[test]
    fn a_cell_s_amber_and_colour_flags_reach_their_channels() {
        use crate::cell_lights::{CellLight, CellLights};
        use crate::fixture_type::{CMY_FLAGS, FixtureType, Home, Resolution::Coarse, pixel_mode};
        // Two cells of an amber and three flags, behind a dimmer of the
        // whole fixture, at channel 1.
        let flag = |i: usize| Attribute::Other(CMY_FLAGS[i].to_owned());
        let cell = [(Attribute::Amber, Coarse, Home::ZERO), (flag(0), Coarse, Home::ZERO), (flag(1), Coarse, Home::ZERO), (flag(2), Coarse, Home::ZERO)];
        let mode = pixel_mode("Cellules", &[(Attribute::Dimmer, Coarse, Home::ZERO)], &cell, 2);
        let ty = FixtureType { manufacturer: String::new(), name: "Essai".to_owned(), modes: vec![mode], wheels: Vec::new() };
        let p = Patch { types: vec![ty], fixtures: vec![Fixture { id: FixtureId(7), name: String::new(), fixture_type: 0, mode: 0, address: Some(Address { universe: 1, channel: 1 }), position: Position::default() }] };
        let mut flat = CellLights::default();
        flat.give(FixtureId(7), [CellLight { amber: Some(1.0), cmy: Some([0.0, 0.5, 1.0]), ..CellLight::default() }, CellLight::default()].into_iter());
        let u = render_cells(&p, &Values::default(), &flat, &Lasers::default(), 0.5).universes.remove(0);
        assert_eq!([2, 3, 4, 5].map(|c| u.levels.get(c)), [Ok(255), Ok(0), Ok(128), Ok(255)], "amber, cyan, magenta, yellow: the master is on the dimmer");
        assert_eq!([6, 7, 8, 9].map(|c| u.levels.get(c)), [Ok(0); 4], "nothing given: at rest");
        assert!(u.intensities.contains(2), "the blackout cuts the amber");
        assert!(!(3..=5).any(|c| u.intensities.contains(c)), "not the flags: they give no light");
    }

    #[test]
    fn a_value_is_found_and_replaced_by_its_cell_and_attribute() {
        let mut values = Values::default();
        // In no order, unknown names among them.
        let other = |name: &str| Attribute::Other(name.to_owned());
        for (cell, attribute, value) in [(2, Attribute::Red, 0.1), (0, other("Z"), 0.2), (1, Attribute::Blue, 0.3), (0, Attribute::Dimmer, 0.4), (1, Attribute::Red, 0.5), (0, other("A"), 0.6)] {
            assert_eq!(values.set_cell(FixtureId(1), cell, attribute, Some(value)), None);
        }
        assert_eq!(values.get_cell(FixtureId(1), 1, &Attribute::Red), Some(0.5));
        assert_eq!(values.get(FixtureId(1), &other("Z")), Some(0.2));
        assert_eq!(values.set_cell(FixtureId(1), 1, Attribute::Red, Some(0.7)), Some(0.5), "the previous one");
        assert_eq!(values.set(FixtureId(1), other("A"), None), Some(0.6));
        assert_eq!(values.of(FixtureId(1)).iter().map(|(cell, ..)| *cell).collect::<Vec<_>>(), [0, 0, 1, 1, 2], "whole fixture first");
        for (cell, attribute, _) in values.of(FixtureId(1)) {
            values.set_cell(FixtureId(1), cell, attribute, None);
        }
        assert_eq!(values, Values::default(), "nothing left once the last value is cleared");
    }

    #[test]
    fn a_fixture_s_values_are_listed_and_cleared_with_their_cells() {
        let mut values = Values::default();
        values.set(FixtureId(7), Attribute::Red, Some(1.0));
        values.set_cell(FixtureId(7), 4, Attribute::Green, Some(0.25));
        values.set(FixtureId(8), Attribute::Red, Some(1.0));
        assert_eq!(values.of(FixtureId(7)), vec![(0, Attribute::Red, 1.0), (4, Attribute::Green, 0.25)]);
        values.clear(FixtureId(7));
        assert!(values.of(FixtureId(7)).is_empty());
        assert_eq!(values.of(FixtureId(8)).len(), 1);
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
        let broken = Channel::plain(Attribute::Pan, u16::MAX - 1, Resolution::Fine, Home::ZERO, 0);
        let ty = FixtureType { manufacturer: String::new(), name: String::new(), modes: vec![Mode { name: String::new(), channels: vec![broken] }], wheels: Vec::new() };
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
