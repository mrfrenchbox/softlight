//! Where a fixture's settings go when its type or its mode changes under
//! it: an attribute keeps its values when its channel does the same thing
//! in both (`same_use`); an « autre canal », kept by rank
//! (`Attribute::Extra1`…), follows its GDTF name to its new rank; what the
//! new mode has no channel for is forgotten. So a value never drives
//! another channel than the one it was made for: « Gobo 3 » never becomes
//! another gobo, nor a programme's value a blade. A type corrected in the
//! editor (same maker, model and mode) keeps the values of every channel
//! still at its slot, its ranges renamed or moved: it is the same channel
//! of the same fixture, only better described. The intensity, the
//! colour, the pixel mapping and the place belong to every fixture: they
//! stay.
//!
//! Noted by the mirror of the patch when it sees a fixture change
//! (`RealTypes::sync`) and applied everywhere by `real_types::sync`, on the
//! window's thread or the playback thread, under the application's lock.
//! The undo history works out the same for its step, both ways (`between`,
//! `history::step`): what played since follows the change back
//! (`Show::renumber_playing`).

use std::collections::HashMap;

use sl_show::{Fixture, Patch};

use super::courses::Course;
use super::{RealType, by_number, is_laser};
use crate::fixtures::Attribute;
use crate::model::Element;
use crate::state::Setting;

/// Each attribute's new place, by `Attribute::index`; `None` forgets it.
type Places = [Option<Attribute>; Attribute::ALL.len()];

/// Where the settings of each fixture that changed go, by canvas element.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewPlaces(HashMap<usize, Places>);

impl NewPlaces {
    /// Whether no setting has to move.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Notes that `element` went from one type to another.
    pub(super) fn note(&mut self, element: usize, before: &RealType, after: &RealType) {
        if let Some(places) = places(before, after) {
            self.0.insert(element, places);
        }
    }

    /// Where the settings of `elements` go when the patch goes from
    /// `before` to `after`.
    #[must_use]
    pub fn between(elements: &[Element], before: &Patch, after: &Patch) -> Self {
        let (was, is) = (by_number(before), by_number(after));
        // Heads of one type changed together go the same way: worked out once.
        let mut known: HashMap<_, Option<Places>> = HashMap::new();
        let mut found = Self::default();
        for (index, element) in elements.iter().enumerate() {
            let Some((was, is)) = element.fixture.and_then(|id| Some((*was.get(&id)?, *is.get(&id)?))) else { continue };
            let change = ((was.fixture_type, was.mode), (is.fixture_type, is.mode));
            // The same place in the list may hold another description
            // (`Command::ReplaceType`).
            if change.0 == change.1 && before.types.get(was.fixture_type) == after.types.get(is.fixture_type) {
                continue;
            }
            let real = |patch: &Patch, fixture: &Fixture| RealType::of_fixture(patch, fixture, is_laser(patch, fixture, element.laser));
            let places = known.entry((change, element.laser)).or_insert_with(|| places(&real(before, was)?, &real(after, is)?));
            if let Some(places) = places {
                found.0.insert(index, *places);
            }
        }
        found
    }

    /// Where a setting goes; `None` forgets it.
    #[must_use]
    pub fn setting(&self, setting: Setting) -> Option<Setting> {
        let (Setting::Attr(element, attribute) | Setting::AttrFx(element, attribute)) = setting else { return Some(setting) };
        let Some(places) = self.0.get(&element) else { return Some(setting) };
        let to = places.get(attribute.index()).copied().flatten()?;
        Some(if matches!(setting, Setting::Attr(..)) { Setting::Attr(element, to) } else { Setting::AttrFx(element, to) })
    }
}

/// Where every attribute goes from one type to another; `None`: nothing
/// moves. So it is between a fixture marked a laser and the same one that
/// is not: their channels are the same.
fn places(before: &RealType, after: &RealType) -> Option<Places> {
    if same_channels(before, after) {
        return None;
    }
    let mut places = [None; Attribute::ALL.len()];
    for attribute in Attribute::ALL {
        if let Some(place) = places.get_mut(attribute.index()) {
            *place = place_of(attribute, before, after);
        }
    }
    Some(places)
}

/// Whether two types are one mode's channels, whatever else tells them
/// apart (a laser is offered less than the same fixture that is not).
fn same_channels(before: &RealType, after: &RealType) -> bool {
    let same_offer = before.laser != after.laser || before.attributes == after.attributes;
    same_offer && before.maker == after.maker && before.model == after.model && before.mode == after.mode && before.channels == after.channels && before.extras == after.extras && before.courses == after.courses
}

/// Where an attribute's values go from one type to another, if anywhere
/// (see the module's header).
fn place_of(attribute: Attribute, before: &RealType, after: &RealType) -> Option<Attribute> {
    // The intensity: every fixture has one, whatever its channels.
    if attribute == Attribute::Dimmer {
        return Some(attribute);
    }
    let to = match attribute.extra_index() {
        Some(rank) => {
            let name = before.extras.get(rank)?;
            *Attribute::EXTRAS.get(after.extras.iter().position(|extra| extra == name)?)?
        }
        None => attribute,
    };
    let there = before.attributes.has(attribute) && after.attributes.has(to);
    let slot = |of: &RealType, attribute: Attribute| of.slots.get(attribute.index()).copied().flatten();
    let same_mode = before.maker == after.maker && before.model == after.model && before.mode == after.mode;
    let same_channel = same_mode && slot(before, attribute).is_some() && slot(before, attribute) == slot(after, to);
    (there && (same_channel || same_use(before.courses.get(attribute), after.courses.get(to)))).then_some(to)
}

/// Whether a value does the same thing on two channels: the same functions
/// and the same named ranges start at the same 8-bit values. A channel of
/// one function without named ranges is a plain course, like one whose
/// file says nothing.
fn same_use(before: Option<&Course>, after: Option<&Course>) -> bool {
    uses(before) == uses(after)
}

/// What a channel's values do: where each function and each named range
/// starts (0..=255, the same for 8 and 16 bits), and which it is.
fn uses(course: Option<&Course>) -> Vec<(u16, &str)> {
    let Some(functions) = course.map(|c| c.functions.all()).filter(|all| all.len() > 1 || all.iter().any(|f| !f.sets.is_empty())) else { return Vec::new() };
    functions.iter().flat_map(|f| std::iter::once((f.range.from >> 8, f.attribute.as_str())).chain(f.sets.iter().map(|set| (set.range.from >> 8, set.name.as_str())))).collect()
}

#[cfg(test)]
pub(crate) mod tests;
