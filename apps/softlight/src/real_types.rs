//! What each canvas fixture really is, according to the patch: its maker,
//! model, mode and channel count, the look the plan gives it (the spot
//! drawing or the wash drawing), which of the canvas attributes it has
//! (the same table as the DMX: `patch_bridge::offered`), their resting
//! values, its colour system and the channels softlight cannot set yet. A
//! mirror of the patch kept in the canvas show (`Show::real_types`), never
//! saved: the sidebar's model filter, the inspector, the plan, the
//! timeline, the palette and the right-click menu read it without needing
//! the patch. A fixture with no readable type (the demo, a fixture « hors
//! patch », a broken link) has no entry and falls back to its saved
//! profile (`Element::profile`) and the canvas defaults.
//!
//! The types are stored once per identical type (maker, model, mode and
//! channels: `RealType`), so a GDTF file imported twice is one type, and
//! each element points at its type's slot: a mode decides everything here,
//! with whether the fixture is a laser (`laser.rs`), which changes what it
//! is offered. The lasers of the patch are listed at the same time, for
//! the DMX (`RealTypes::lasers`).
//!
//! `sync` runs at the start of every frame, on the window's thread
//! (`DesignApp::frame`), in every tick of the playback thread, and again
//! before the DMX is computed (`tick.rs`, which reads each
//! type's attributes and light: `patch_bridge::live_values`). It does
//! nothing while the patch's revision and the number of canvas elements
//! are unchanged; otherwise it rebuilds the per-element table in O(n),
//! with one map from fixture numbers to patch fixtures. Elements added
//! during a frame (the add dialog) use their profile until the next one.
//! The `Show` accessors below are read every frame by the panels and the
//! plan, and by `Show::update` (resting values).

use std::collections::HashMap;

use sl_show::fixture_type::Home;
use sl_show::{Attribute as Real, Fixture, Mode, Patch};

use crate::fixtures::{self, AttrSet, Attribute, Profile};
use crate::model::{Element, Kind, Show};

/// The colour system and the other channels of a mode.
pub mod channels;
/// What each channel does along its course: functions, named ranges,
/// wheels, control commands, shutter.
pub mod courses;
/// Where a fixture's settings go when its type or mode changes.
pub mod new_places;

pub use channels::ColorSystem;
use new_places::NewPlaces;

/// How the plan draws a moving head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Small body: the fixture has a gobo, a prism or an iris.
    Spot,
    /// Wider body with a soft halo: none of those.
    Wash,
}

/// One fixture type in one mode, as the patch describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealType {
    /// Manufacturer (« Robe », « Générique »…).
    pub maker: String,
    /// The model (« MegaPointe »), the type's name in the patch.
    pub model: String,
    /// The mode's name (« Standard »…).
    pub mode: String,
    /// DMX channels the mode takes.
    pub channels: u16,
    /// The plan drawing its channels call for.
    pub look: Look,
    /// The canvas attributes softlight sets on it (`patch_bridge::offered`):
    /// what the inspector, the timeline and the plan offer.
    pub attributes: AttrSet,
    /// The resting value of each attribute's channel, on the 16-bit scale,
    /// by `Attribute::index` (0 where it has none).
    homes: [u16; 24],
    /// The first DMX slot of each attribute's channel, by
    /// `Attribute::index`: what tells the same channel described better.
    slots: [Option<u16>; 24],
    /// How it makes colour.
    pub color: ColorSystem,
    /// Where the DMX sends its intensity and colour, cell by cell, and how
    /// many pixels it has (`live_values`).
    pub light: crate::patch_bridge::light::Layout,
    /// The channels softlight cannot set yet, by name (« Autres canaux »).
    pub others: Vec<String>,
    /// What its channels do along their course, when its GDTF file says.
    pub courses: courses::Courses,
    /// Its other channels with a row of their own, by GDTF name, in the
    /// order of `Attribute::EXTRAS` (`patch_bridge::extra_channels`).
    pub extras: Vec<Real>,
    /// A laser (`laser.rs`): offered its intensity through its shutter,
    /// and cut while the « Laser » switch is off.
    pub laser: bool,
}

/// Whether a patch fixture is a laser: as the user marked it on the plan,
/// else by its type's name.
fn is_laser(patch: &Patch, fixture: &Fixture, marked: Option<bool>) -> bool {
    marked.unwrap_or_else(|| patch.types.get(fixture.fixture_type).is_some_and(|t| crate::laser::named(&t.manufacturer, &t.name)))
}

/// The patch's fixtures by their number.
fn by_number(patch: &Patch) -> HashMap<u32, &Fixture> {
    patch.fixtures.iter().map(|f| (f.id.0, f)).collect()
}

impl RealType {
    /// The type of a patch fixture, for a laser or not; `None` when the
    /// patch has no readable type for it.
    fn of_fixture(patch: &Patch, fixture: &Fixture, laser: bool) -> Option<Self> {
        let mode = patch.mode_of(fixture).ok()?;
        patch.types.get(fixture.fixture_type).map(|t| Self::of(t, mode, laser))
    }

    /// The type of a patch fixture's mode, for a laser or not.
    fn of(fixture_type: &sl_show::FixtureType, mode: &Mode, laser: bool) -> Self {
        let attributes = crate::patch_bridge::offered(mode);
        let courses = courses::Courses::of(mode, &fixture_type.wheels, attributes);
        let attributes = if laser { crate::laser::offered(attributes, &courses) } else { attributes };
        let extras = crate::patch_bridge::extra_channels(mode);
        let (mut homes, mut slots) = ([0; 24], [None; 24]);
        for attribute in attributes.iter() {
            let channel = crate::patch_bridge::real_of(attribute, &extras).and_then(|real| mode.channel(&real));
            if let Some(slot) = slots.get_mut(attribute.index()) {
                *slot = channel.map(|c| c.offset);
            }
            // The shutter rests open when its file says where (constat 2).
            let open = (attribute == Attribute::Strobe).then_some(courses.shutter_open).flatten();
            let home = open.or_else(|| channel.map(|c| c.home.raw()));
            if let (Some(home), Some(slot)) = (home, homes.get_mut(attribute.index())) {
                *slot = home;
            }
        }
        Self {
            maker: fixture_type.manufacturer.clone(),
            model: fixture_type.name.clone(),
            mode: mode.name.clone(),
            channels: mode.footprint(),
            look: look_of(mode),
            attributes,
            homes,
            slots,
            color: channels::color_system(mode),
            light: crate::patch_bridge::light::Layout::of(mode),
            others: channels::other_channels(mode).into_iter().filter(|n| (n != "Control" || courses.controls.is_empty()) && !extras.iter().any(|e| matches!(e, Real::Other(x) if x == n))).collect(),
            courses,
            extras,
            laser,
        }
    }

    /// Where an attribute rests when nothing sets it (0..1): its channel's
    /// home value (for the strobe, where its shutter is open when the file
    /// says). `None` when the type lacks it, and for the intensity (which
    /// always rests at zero).
    #[must_use]
    pub fn home(&self, attribute: Attribute) -> Option<f32> {
        if attribute == Attribute::Dimmer || !self.attributes.has(attribute) {
            return None;
        }
        self.homes.get(attribute.index()).map(|raw| Home::exact(*raw).unit())
    }

    /// The name of its other channel `k` (`extras`): its only function's
    /// name when the file gives one (« Programmes PT »), else its GDTF name.
    #[must_use]
    pub fn extra_label(&self, k: usize) -> Option<String> {
        let Real::Other(name) = self.extras.get(k)? else { return None };
        let course = Attribute::EXTRAS.get(k).and_then(|a| self.courses.get(*a));
        let only = course.and_then(|c| match c.functions.all() {
            [one] if one.name != *name => Some(one.name.clone()),
            _ => None,
        });
        Some(only.unwrap_or_else(|| name.clone()))
    }

    /// « Générique · Lyre basique · Standard · 11 canaux », and its pixels
    /// when it has some: « … · 24 canaux · 8 pixels »; « · laser » for a
    /// laser its name does not tell.
    #[must_use]
    pub fn describe(&self) -> String {
        let pixels = if self.light.pixels() > 0 { format!(" · {} pixels", self.light.pixels()) } else { String::new() };
        let laser = if self.laser && !crate::laser::named(&self.maker, &self.model) { " · laser" } else { "" };
        format!("{} · {} · {} · {} canaux{pixels}{laser}", self.maker, self.model, self.mode, self.channels)
    }
}

/// The mirror of the patch for every canvas element (see the module doc).
#[derive(Debug, Default)]
pub struct RealTypes {
    /// The patch revision and element count it was built for; `None`
    /// before the first build.
    stamp: Option<(u64, usize)>,
    /// Every type met in this show, never removed: a slot always names the
    /// same type, so the sidebar's filter keeps meaning the same model
    /// after the patch changes (a type no fixture uses any more just lists
    /// no one).
    types: Vec<RealType>,
    /// For each element, by index, its type's slot in `types`.
    of_element: Vec<Option<usize>>,
    /// The slot each patch fixture had at the last rebuild, by its number,
    /// kept for fixtures that left the patch: one that comes back with
    /// another type or mode is seen (`retyped`).
    by_fixture: HashMap<u32, usize>,
    /// Elements whose type or mode changed at the last rebuild, with their
    /// slots before and after.
    retyped: Vec<(usize, usize, usize)>,
    /// The patch revision and element count the address labels were last
    /// written for (`addresses_due`); `None` before the first time.
    addresses: Option<(u64, usize)>,
    /// The patch fixtures that are lasers, by number, with the value that
    /// closes each one's shutter (0..1, 0 when its file does not say).
    lasers: Vec<(u32, f32)>,
}

impl RealTypes {
    /// Brings the mirror up to date with the patch; does nothing while the
    /// patch revision and the element count are unchanged. Returns whether
    /// it rebuilt.
    pub fn sync(&mut self, elements: &[Element], patch: &sl_show::Show) -> bool {
        let stamp = (patch.revision(), elements.len());
        if self.stamp == Some(stamp) {
            return false;
        }
        self.stamp = Some(stamp);
        let patch = patch.patch();
        let numbered = by_number(patch);
        let mut of_element = Vec::with_capacity(elements.len());
        let mut lasers = Vec::new();
        // One type per (type, mode, laser or not) of the patch, worked out once.
        let mut known: HashMap<(usize, usize, bool), Option<usize>> = HashMap::new();
        for element in elements {
            let Some(f) = element.fixture.and_then(|n| numbered.get(&n).copied()) else {
                of_element.push(None);
                continue;
            };
            let laser = is_laser(patch, f, element.laser);
            let slot = match known.get(&(f.fixture_type, f.mode, laser)) {
                Some(slot) => *slot,
                None => {
                    let slot = RealType::of_fixture(patch, f, laser).map(|t| self.slot_for(t));
                    known.insert((f.fixture_type, f.mode, laser), slot);
                    slot
                }
            };
            if let Some(slot) = slot {
                if let Some(before) = self.by_fixture.insert(f.id.0, slot).filter(|before| *before != slot) {
                    self.retyped.push((of_element.len(), before, slot));
                }
                if laser {
                    lasers.push((f.id.0, self.types.get(slot).and_then(|t| t.courses.shutter_closed).map_or(0.0, courses::unit)));
                }
            }
            of_element.push(slot);
        }
        // A laser of the patch no canvas fixture drives is cut too.
        let driven: std::collections::HashSet<u32> = elements.iter().filter_map(|e| e.fixture).collect();
        for f in patch.fixtures.iter().filter(|f| !driven.contains(&f.id.0) && is_laser(patch, f, None)) {
            let closed = RealType::of_fixture(patch, f, true).and_then(|t| t.courses.shutter_closed);
            lasers.push((f.id.0, closed.map_or(0.0, courses::unit)));
        }
        self.of_element = of_element;
        self.lasers = lasers;
        true
    }

    /// The patch fixtures that are lasers, by number, each with the value
    /// that closes its shutter (0..1), as of the last rebuild.
    #[must_use]
    pub fn lasers(&self) -> &[(u32, f32)] {
        &self.lasers
    }

    /// Whether patch fixture `number` is a laser.
    #[must_use]
    pub fn drives_laser(&self, number: u32) -> bool {
        self.lasers.iter().any(|(n, _)| *n == number)
    }

    /// The elements whose type or mode changed at the last rebuild, and
    /// where their settings go; emptied.
    fn take_retyped(&mut self) -> (Vec<usize>, NewPlaces) {
        let retyped = std::mem::take(&mut self.retyped);
        let mut places = NewPlaces::default();
        for (element, before, after) in &retyped {
            if let (Some(before), Some(after)) = (self.types.get(*before), self.types.get(*after)) {
                places.note(*element, before, after);
            }
        }
        (retyped.into_iter().map(|(element, ..)| element).collect(), places)
    }

    /// Whether the elements' address labels must be written again
    /// (`patch_bridge::sync_addresses`): the patch's revision or the
    /// element count changed since the last time this answered yes.
    pub fn addresses_due(&mut self, patch_revision: u64, elements: usize) -> bool {
        let stamp = Some((patch_revision, elements));
        if self.addresses == stamp {
            return false;
        }
        self.addresses = stamp;
        true
    }

    /// The elements changed places (fixtures deleted) or a fixture was
    /// marked a laser or not: the table is built again at the next `sync`,
    /// and the address labels written again, whatever the patch's revision
    /// and the element count say.
    pub fn outdated(&mut self) {
        self.stamp = None;
        self.addresses = None;
    }

    /// The slot of `found`, adding it when it is new. Two types are one
    /// only when everything matches: a GDTF file imported twice is one
    /// type, two revisions of a file with different channels are two.
    fn slot_for(&mut self, found: RealType) -> usize {
        if let Some(slot) = self.types.iter().position(|t| *t == found) {
            return slot;
        }
        self.types.push(found);
        self.types.len() - 1
    }

    /// The slot of an element's type, if the patch has one for it.
    #[must_use]
    pub fn slot(&self, element: usize) -> Option<usize> {
        self.of_element.get(element).copied().flatten()
    }

    /// The type in a slot.
    #[must_use]
    pub fn get(&self, slot: usize) -> Option<&RealType> {
        self.types.get(slot)
    }

    /// An element's type, if the patch has one for it.
    #[must_use]
    pub fn of(&self, element: usize) -> Option<&RealType> {
        self.slot(element).and_then(|s| self.get(s))
    }
}

/// Brings `show`'s mirror of the patch up to date (start of each frame).
/// The settings of a fixture whose type or mode changed follow its
/// channels everywhere, or are forgotten (`new_places.rs`).
pub fn sync(show: &mut Show, patch: &sl_show::Show) {
    let places = follow(show, patch);
    if !places.is_empty() {
        show.rebind_settings(|s| places.setting(s));
    }
}

/// The same once a step undone or redone put the patch or the fixtures
/// back (`history/step/put.rs`), whatever the patch's revision and the
/// element count say. The step put every setting back where this patch has
/// it: none moves again.
pub fn put_back(show: &mut Show, patch: &sl_show::Show) {
    show.real_types.outdated();
    follow(show, patch);
}

/// The mirror up to date, and the commands held by fixtures that left the
/// patch or changed type let go. Returns where the settings of those that
/// changed go.
fn follow(show: &mut Show, patch: &sl_show::Show) -> NewPlaces {
    if !show.real_types.sync(&show.elements, patch) {
        return NewPlaces::default();
    }
    let (retyped, places) = show.real_types.take_retyped();
    let present: std::collections::HashSet<u32> = patch.patch().fixtures.iter().map(|f| f.id.0).collect();
    let changed: std::collections::HashSet<u32> = retyped.iter().filter_map(|i| show.elements.get(*i)?.fixture).collect();
    show.aids.controls.keep_only(|n| present.contains(&n) && !changed.contains(&n));
    places
}

impl Show {
    /// How the plan draws a fixture: from its real type, otherwise from its
    /// saved profile.
    #[must_use]
    pub fn fixture_look(&self, index: usize) -> Look {
        match self.real_types.of(index) {
            Some(real) => real.look,
            None => self.elements.get(index).map_or(Look::Spot, |e| profile_look(&e.profile)),
        }
    }

    /// The attributes a fixture has: its real type's, otherwise its saved
    /// profile's (nothing for an index out of range).
    #[must_use]
    pub fn fixture_attributes(&self, index: usize) -> AttrSet {
        match self.real_types.of(index) {
            Some(real) => real.attributes,
            None => self.elements.get(index).map_or(AttrSet::EMPTY, |e| e.profile.set()),
        }
    }

    /// Whether a fixture has `attribute` (`fixture_attributes`).
    #[must_use]
    pub fn has_attribute(&self, index: usize, attribute: Attribute) -> bool {
        self.fixture_attributes(index).has(attribute)
    }

    /// The value of an attribute nothing sets: the fixture's resting value
    /// when its real type has the attribute, otherwise the canvas default.
    /// The intensity always rests at zero. Read by `Show::attr`, the
    /// inspector, tempo effects and fades, so none of them jumps.
    #[must_use]
    pub fn attr_default(&self, index: usize, attribute: Attribute) -> f32 {
        self.real_types.of(index).and_then(|real| real.home(attribute)).unwrap_or_else(|| attribute.default_value())
    }

    /// The inspector's grey line for one fixture: its real type, or its
    /// profile « hors patch ».
    #[must_use]
    pub fn type_line(&self, index: usize) -> String {
        match (self.real_types.of(index), self.elements.get(index)) {
            (Some(real), _) => real.describe(),
            (None, Some(e)) => format!("Profil type {} · hors patch", e.profile.label),
            (None, None) => String::new(),
        }
    }

    /// The colour system the inspector names for a fixture: its real one,
    /// otherwise its profile's text.
    #[must_use]
    pub fn color_label(&self, index: usize) -> String {
        match (self.real_types.of(index), self.elements.get(index)) {
            (Some(real), _) => real.color.label(),
            (None, Some(e)) => e.profile.color.to_owned(),
            (None, None) => String::new(),
        }
    }
}

/// How the plan draws a fixture's strobe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Flash {
    /// Steady light (no strobe, or a shutter whose course is not known).
    Steady,
    /// Shutter closed: no light.
    Dark,
    /// Flashing, this many times a second.
    Rate(f32),
}

/// Flashes per second a strobe without a known speed is drawn at.
const UNKNOWN_RATE: f32 = 8.0;

impl Show {
    /// How the plan draws a fixture's strobe: a patched fixture's shutter
    /// as its file describes it (closed, open, real flashes per second);
    /// a fixture « hors patch », its Strobe value (2 to 20 a second).
    #[must_use]
    pub fn plan_strobe(&self, index: usize) -> Flash {
        let value = self.attr(index, Attribute::Strobe);
        let Some(real) = self.real_types.of(index) else {
            return if value < 0.05 { Flash::Steady } else { Flash::Rate(2.0 + value * 18.0) };
        };
        // Not offered (a laser whose shutter does not strobe): nothing sets
        // it, and its resting value says nothing of the light.
        if !real.attributes.has(Attribute::Strobe) {
            return Flash::Steady;
        }
        let Some((course, shutter)) = real.courses.get(Attribute::Strobe).and_then(|c| Some((c, c.shutter.as_ref()?))) else { return Flash::Steady };
        match shutter.state(course, value) {
            courses::ShutterState::Open => Flash::Steady,
            courses::ShutterState::Closed => Flash::Dark,
            courses::ShutterState::Strobe(Some(hz)) if hz <= 0.0 => Flash::Steady,
            courses::ShutterState::Strobe(hz) => Flash::Rate(hz.unwrap_or(UNKNOWN_RATE)),
            courses::ShutterState::Other(_) => Flash::Rate(UNKNOWN_RATE),
        }
    }
}

/// Whether a mode has a gobo, a prism or an iris: what makes a spot.
#[must_use]
pub fn has_spot_parts(mode: &Mode) -> bool {
    [Real::Gobo1, Real::Prism, Real::Iris].iter().any(|a| mode.channel(a).is_some())
}

/// Whether a mode moves: pan or tilt. Such a fixture goes to Lyres.
#[must_use]
pub fn moves(mode: &Mode) -> bool {
    [Real::Pan, Real::Tilt].iter().any(|a| mode.channel(a).is_some())
}

/// The plan look of a mode's fixture.
#[must_use]
pub fn look_of(mode: &Mode) -> Look {
    if has_spot_parts(mode) { Look::Spot } else { Look::Wash }
}

/// The plan look of a fixture known only by its saved profile.
#[must_use]
pub fn profile_look(profile: &Profile) -> Look {
    if [fixtures::Attribute::Gobo1, fixtures::Attribute::Prism, fixtures::Attribute::Iris].iter().any(|a| profile.has(*a)) { Look::Spot } else { Look::Wash }
}

/// The typical profile a new fixture keeps (`Element::profile`), from its
/// real mode: a gobo, a prism or an iris gives the spot; otherwise pan or
/// tilt gives the wash; otherwise the bar.
#[must_use]
pub fn fallback_profile(mode: &Mode) -> Profile {
    if has_spot_parts(mode) {
        fixtures::SPOT
    } else if moves(mode) {
        fixtures::WASH
    } else {
        fixtures::BAR
    }
}

/// The canvas tab a mode's fixtures go to by default: Lyres when it
/// moves, otherwise Fixes.
#[must_use]
pub fn tab_kind(mode: &Mode) -> Kind {
    if moves(mode) { Kind::MovingHead } else { Kind::LedBar }
}

#[cfg(test)]
pub(crate) mod tests;
