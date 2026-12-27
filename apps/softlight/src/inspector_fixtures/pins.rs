//! « Épinglés », at the top of the fixtures' inspector (sketch B of the
//! right column, chosen by the user on 25 December 2026): the rows and the
//! sections one touches most stay above the rest, which is folded. Pinned
//! and unpinned by a right-click on a row (`row_menu.rs`) or on a
//! section's title. A preference of this computer (`preferences.rs`, keys
//! `epingles_reglages` and `epingles_sections`), the operator's habit like
//! the tempo's source: never a step of the history, never in the show,
//! which another computer opens with its own pins. Only what the selection
//! has is shown. The « autres canaux » (`Attribute::Extra1` to `Extra8`)
//! are not pinned: what each one is changes from one type to the next.
//!
//! Read by `inspector_fixtures::fixtures_panel` every frame and changed by
//! its right-clicks; `main_panels.rs` keeps a change (`Files::remember_pins`).

use serde_json::Value;

use crate::fixtures::{Attribute, Family};

/// Pins kept at most, of each kind: a damaged file cannot fill the panel
/// (there are 16 rows that can be pinned).
const MOST: usize = 16;

/// A section of the fixtures' inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// « Fiche »: name, type, mode and DMX address (`card.rs`).
    Card,
    /// A family's section (Dimmer, Position, Couleur, Gobo, Faisceau).
    Family(Family),
    /// « Laser », for a selection of lasers.
    Laser,
}

/// The sections that can be pinned, with their key in the preferences
/// file; Focus and Autres have no section of their own.
const SECTIONS: [(Section, &str); 7] = [
    (Section::Card, "fiche"),
    (Section::Family(Family::Dimmer), "dimmer"),
    (Section::Family(Family::Position), "position"),
    (Section::Family(Family::Color), "couleur"),
    (Section::Family(Family::Gobo), "gobo"),
    (Section::Family(Family::Beam), "faisceau"),
    (Section::Laser, "laser"),
];

impl Section {
    /// Its title in the inspector.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Card => "Fiche",
            Self::Family(family) => family.label(),
            Self::Laser => "Laser",
        }
    }

    /// Whether it can be pinned.
    #[must_use]
    pub fn can_pin(self) -> bool {
        Self::key(self).is_some()
    }

    /// Its key in the preferences file.
    fn key(self) -> Option<&'static str> {
        SECTIONS.iter().find(|(section, _)| *section == self).map(|(_, key)| *key)
    }

    /// The section of `key` in the preferences file.
    fn of_key(key: &str) -> Option<Self> {
        SECTIONS.iter().find(|(_, k)| *k == key).map(|(section, _)| *section)
    }
}

/// What is pinned, each kind in the order it was pinned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pins {
    rows: Vec<Attribute>,
    sections: Vec<Section>,
}

impl Default for Pins {
    /// The intensity, at hand as it always was; no section.
    fn default() -> Self {
        Self { rows: vec![Attribute::Dimmer], sections: Vec::new() }
    }
}

impl Pins {
    /// Whether `attribute`'s row can be pinned: not an « autre canal ».
    #[must_use]
    pub fn can_pin(attribute: Attribute) -> bool {
        attribute.extra_index().is_none()
    }

    /// The pinned rows, in the order they were pinned.
    #[must_use]
    pub fn rows(&self) -> &[Attribute] {
        &self.rows
    }

    /// The pinned sections, in the order they were pinned.
    #[must_use]
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    /// Whether `attribute`'s row is pinned.
    #[must_use]
    pub fn has_row(&self, attribute: Attribute) -> bool {
        self.rows.contains(&attribute)
    }

    /// Whether `section` is pinned.
    #[must_use]
    pub fn has_section(&self, section: Section) -> bool {
        self.sections.contains(&section)
    }

    /// These pins with `attribute`'s row pinned last, or unpinned if it was.
    #[must_use]
    pub fn with_row_toggled(&self, attribute: Attribute) -> Self {
        Self { rows: toggled(&self.rows, attribute, Self::can_pin(attribute)), sections: self.sections.clone() }
    }

    /// These pins with `section` pinned last, or unpinned if it was.
    #[must_use]
    pub fn with_section_toggled(&self, section: Section) -> Self {
        Self { rows: self.rows.clone(), sections: toggled(&self.sections, section, section.can_pin()) }
    }

    /// The pins a preferences file holds: `rows`, the attributes' names,
    /// and `sections`, their keys. Absent or not a list: as usual (the
    /// intensity, no section); an empty list: none. What cannot be (an
    /// unknown name, an « autre canal », twice, past 16) is left out.
    #[must_use]
    pub fn read(rows: Option<&Value>, sections: Option<&Value>) -> Self {
        let usual = Self::default();
        let rows = rows.and_then(Value::as_array).map_or(usual.rows, |list| kept(list, |v| serde_json::from_value::<Attribute>(v.clone()).ok().filter(|a| Self::can_pin(*a))));
        let sections = sections.and_then(Value::as_array).map_or(usual.sections, |list| kept(list, |v| v.as_str().and_then(Section::of_key)));
        Self { rows, sections }
    }

    /// As the preferences file keeps them: the rows' names, then the
    /// sections' keys.
    #[must_use]
    pub fn written(&self) -> (Value, Value) {
        let rows = self.rows.iter().filter_map(|a| serde_json::to_value(a).ok()).collect();
        let sections = self.sections.iter().filter_map(|s| s.key()).map(Value::from).collect();
        (Value::Array(rows), Value::Array(sections))
    }
}

/// `list` with `item` added last, or taken out if it was there; as it is
/// when `item` may not be pinned or the list is full.
fn toggled<T: Copy + PartialEq>(list: &[T], item: T, may: bool) -> Vec<T> {
    if list.contains(&item) {
        list.iter().copied().filter(|x| *x != item).collect()
    } else if may && list.len() < MOST {
        list.iter().copied().chain(std::iter::once(item)).collect()
    } else {
        list.to_vec()
    }
}

/// What `read` makes of a list from the file, each once, `MOST` at most.
fn kept<T: PartialEq>(list: &[Value], read: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    let mut items = Vec::new();
    for item in list.iter().filter_map(read) {
        if !items.contains(&item) && items.len() < MOST {
            items.push(item);
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_intensity_is_pinned_at_first_and_a_toggle_gives_new_pins() {
        let usual = Pins::default();
        assert_eq!((usual.rows(), usual.sections()), (&[Attribute::Dimmer][..], &[][..]));
        let zoom = usual.with_row_toggled(Attribute::Zoom);
        assert_eq!(zoom.rows(), [Attribute::Dimmer, Attribute::Zoom], "pinned last");
        assert_eq!(usual, Pins::default(), "the first pins are left as they were");
        assert_eq!(zoom.with_row_toggled(Attribute::Dimmer).rows(), [Attribute::Zoom]);
        assert_eq!(zoom.with_row_toggled(Attribute::Extra1), zoom, "an « autre canal » is not pinned");
        let color = Section::Family(Family::Color);
        let pinned = zoom.with_section_toggled(color).with_section_toggled(Section::Laser);
        assert_eq!(pinned.sections(), [color, Section::Laser]);
        assert!(pinned.has_section(color) && pinned.has_row(Attribute::Zoom) && !pinned.has_row(Attribute::Gobo1));
        assert_eq!(pinned.with_section_toggled(Section::Family(Family::Focus)), pinned, "Focus has no section");
        assert_eq!(pinned.with_section_toggled(color).sections(), [Section::Laser]);
        let card = Pins::default().with_section_toggled(Section::Card);
        assert_eq!(card.written().1, json!(["fiche"]));
        assert_eq!(Pins::read(None, Some(&json!(["fiche"]))), card);
    }

    #[test]
    fn the_pins_are_written_and_read_back_and_a_damaged_list_keeps_what_can_be() {
        let pins = Pins::default().with_row_toggled(Attribute::Gobo1).with_section_toggled(Section::Family(Family::Position));
        let (rows, sections) = pins.written();
        assert_eq!((rows.clone(), sections.clone()), (json!(["Dimmer", "Gobo1"]), json!(["position"])));
        assert_eq!(Pins::read(Some(&rows), Some(&sections)), pins);
        assert_eq!(Pins::read(None, None), Pins::default(), "nothing in the file: as usual");
        assert_eq!(Pins::read(Some(&json!("oui")), Some(&json!(3))), Pins::default(), "not lists: as usual");
        let none = Pins::read(Some(&json!([])), Some(&json!([])));
        assert!(none.rows().is_empty() && none.sections().is_empty(), "everything unpinned stays so");
        let damaged = Pins::read(Some(&json!(["Zoom", "Zoom", "Extra1", "Lasers", 3, "Dimmer"])), Some(&json!(["couleur", "focus", "laser", "couleur", null])));
        assert_eq!(damaged.rows(), [Attribute::Zoom, Attribute::Dimmer]);
        assert_eq!(damaged.sections(), [Section::Family(Family::Color), Section::Laser]);
        let every: Vec<Value> = Attribute::ALL.iter().map(|a| serde_json::to_value(a).unwrap()).collect();
        assert_eq!(Pins::read(Some(&Value::Array(every)), None).rows().len(), MOST, "every row but the « autres canaux »");
    }
}
