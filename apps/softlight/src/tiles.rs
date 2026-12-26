//! The tiles of the Palettes panel: everything the fixtures of the show
//! can do, ready to play with one click, without saving anything first.
//! Six families: Couleur (standard colours, each colour wheel's slots),
//! Gobo (each gobo, with its picture, and the gobo rotations), Faisceau
//! (prism, frost, zoom, shutter and strobe), Position (ready positions for
//! the group, `aim.rs`), Mouvements (tempo movements for the group,
//! `moves.rs`, and each fixture's own programmes) and Intensité. The
//! automatic tiles are read from the fixtures' types (`catalog.rs`); the
//! user's saved palettes follow them in their family.
//!
//! A click applies a tile to the selected fixtures, or to every fixture
//! when nothing is selected (`targets`): only those that can do it, each
//! in its own way (`apply.rs`). What it sets is set by hand (over the
//! cues, `model/by_hand.rs`), undoable, and stored by « Mémoriser » and
//! « Nouvelle cue avec ces réglages » like any setting. A tile whose
//! settings are what the live state holds shows a badge (`is_active`).
//!
//! The panel's own choices (how the heads hang, the movements' size,
//! speed and spread) are saved with the show (`Choices`, canvas field
//! `tiles`). Everything here runs on the window's thread, under the
//! application's lock, when the panel is drawn or clicked.

use std::collections::HashSet;

use egui::Color32;
use serde::{Deserialize, Serialize};
use sl_show::functions::Image;

use crate::fixtures::Attribute;
use crate::inspector_fixtures::course_rules::ShutterChoice;
use crate::model::Show;
use crate::real_types::courses::Way;

/// Ready positions, as geometry.
pub mod aim;
/// Movements, as tempo effects.
pub mod moves;
/// The standard colours and how each fixture takes a colour.
pub mod colors;
/// The automatic tiles, read from the fixtures' types.
mod catalog;
/// What a tile gives each fixture, and whether it is active.
mod apply;
/// Giving a tile's changes to the show.
mod give;

pub use apply::{aim_at, changes, is_active, stop_moves};
pub use catalog::tiles;
pub use give::give;

/// One change a tile makes: a setting and its new value, or `None` to take
/// it away (a movement stopped).
pub type Change = (crate::state::Setting, Option<crate::state::Value>);

/// The families of the panel, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// Colours.
    Color,
    /// Gobos and their rotations.
    Gobo,
    /// Prism, frost, zoom, shutter.
    Beam,
    /// Ready positions.
    Position,
    /// Movements and programmes.
    Movement,
    /// Intensity levels.
    Intensity,
}

impl Family {
    /// Every family, in the panel's order.
    pub const ALL: [Self; 6] = [Self::Color, Self::Gobo, Self::Beam, Self::Position, Self::Movement, Self::Intensity];

    /// Its name on the panel.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Color => "Couleur",
            Self::Gobo => "Gobo",
            Self::Beam => "Faisceau",
            Self::Position => "Position",
            Self::Movement => "Mouvements",
            Self::Intensity => "Intensité",
        }
    }

    /// The pool of the user's palettes shown in it, if any.
    #[must_use]
    pub const fn pool(self) -> Option<crate::fixture_palettes::Pool> {
        use crate::fixture_palettes::Pool;
        match self {
            Self::Color => Some(Pool::Color),
            Self::Gobo => Some(Pool::Gobo),
            Self::Beam => Some(Pool::Beam),
            Self::Position => Some(Pool::Position),
            Self::Movement | Self::Intensity => None,
        }
    }
}

/// What a prism tile asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrismRole {
    /// No prism in the beam.
    Off,
    /// The prism in, still.
    On,
    /// The prism turning.
    Turning,
}

/// What a zoom tile asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ZoomRole {
    /// The narrowest beam.
    Narrow,
    /// Halfway.
    Middle,
    /// The widest beam.
    Wide,
}

/// What a tile does.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// A colour: mixed, or the wheel's nearest slot.
    Mix([u8; 3]),
    /// A named range of an attribute's channel (a colour wheel's slot, a
    /// gobo): each fixture its own range of that name; a colour slot's
    /// colour is mixed or taken from the nearest slot by fixtures without
    /// that name.
    Named {
        /// The attribute.
        attribute: Attribute,
        /// The function it is in.
        function: String,
        /// The named range.
        range: String,
        /// The slot's colour, for a colour wheel.
        color: Option<[u8; 3]>,
        /// The type it was read from (its slot in `RealTypes`) and its value
        /// there: exact on that type.
        source: (usize, f32),
    },
    /// A rotation (gobo, prism) one way at a speed (0 slow, 1 fast), or
    /// stopped.
    Rotate(Attribute, Way, f32),
    /// The shutter: open, closed, or strobing.
    Shutter(ShutterChoice),
    /// The prism.
    Prism(PrismRole),
    /// The frost in (`true`) or out.
    Frost(bool),
    /// The zoom.
    Zoom(ZoomRole),
    /// A named range of one of a type's other channels (a programme), by
    /// the channel's GDTF name.
    Program {
        /// The channel's GDTF name (« EffectsSync »).
        channel: String,
        /// The function it is in.
        function: String,
        /// The named range (« Show auto 1 »).
        range: String,
        /// The type it was read from (its slot) and its value there.
        source: (usize, f32),
    },
    /// The intensity at a level (0..1).
    Intensity(f32),
    /// A ready position for the group.
    Position(aim::Look),
    /// A movement for the group.
    Move(moves::Pattern),
    /// One of the user's palettes, by its place in `Show::palettes`.
    Palette(usize),
}

/// A tile: its family, the line it is on, its name, what it does, and
/// what it shows (a colour, a gobo's picture).
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    /// Its family.
    pub family: Family,
    /// The line of its family it is on (« Roue · Hero Spot 90 »).
    pub row: String,
    /// Its name.
    pub label: String,
    /// What it does.
    pub action: Action,
    /// Its colour, for a colour tile.
    pub color: Option<Color32>,
    /// Its picture, for a gobo with one in its file.
    pub picture: Option<Image>,
}

/// The panel's own choices, saved with the show (canvas field `tiles`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// The heads stand on the floor (else they hang).
    pub floor: bool,
    /// Pan turns the other way.
    pub pan_reversed: bool,
    /// Tilt turns the other way.
    pub tilt_reversed: bool,
    /// The movements' size, from one end to the other, in degrees.
    pub degrees: f32,
    /// One cycle of a movement, in beats.
    pub beats: f32,
    /// How movements are spread along a group.
    pub spread: moves::Spread,
}

/// The size of a movement, in degrees, at most and at least.
pub const DEGREES_RANGE: std::ops::RangeInclusive<f32> = 5.0..=360.0;
/// The cycle of a movement, in beats, at most and at least.
pub const BEATS_RANGE: std::ops::RangeInclusive<f32> = 0.25..=32.0;

impl Default for Choices {
    fn default() -> Self {
        Self { floor: false, pan_reversed: false, tilt_reversed: false, degrees: 60.0, beats: 8.0, spread: moves::Spread::Offset }
    }
}

impl Choices {
    /// The choices brought within bounds (a file edited by hand): a size or
    /// a speed that is not a number takes its default.
    #[must_use]
    pub fn repaired(self) -> Self {
        let default = Self::default();
        let within = |v: f32, range: &std::ops::RangeInclusive<f32>, d: f32| if v.is_finite() { v.clamp(*range.start(), *range.end()) } else { d };
        Self { degrees: within(self.degrees, &DEGREES_RANGE, default.degrees), beats: within(self.beats, &BEATS_RANGE, default.beats), ..self }
    }

    /// The choices a show file holds: absent (a show from before), the
    /// defaults; unreadable, the defaults with a warning; impossible
    /// values brought within bounds.
    pub fn read(saved: Option<serde_json::Value>, warnings: &mut Vec<String>) -> Self {
        let Some(saved) = saved else { return Self::default() };
        match serde_json::from_value::<Self>(saved) {
            Ok(choices) => choices.repaired(),
            Err(_) => {
                warnings.push("réglages du panneau Palettes illisibles : remis par défaut".to_owned());
                Self::default()
            }
        }
    }

    /// The movements' size, speed and spread.
    #[must_use]
    pub const fn shape(self) -> moves::Shape {
        moves::Shape { degrees: self.degrees, beats: self.beats, spread: self.spread }
    }
}

/// The fixtures a click reaches: the selection, in group order; with
/// nothing selected, every fixture of the show, in group order.
#[must_use]
pub fn targets(show: &Show) -> Vec<usize> {
    let selected = show.selection_in_order();
    if !selected.is_empty() {
        return selected;
    }
    every_fixture(show)
}

/// Every fixture of the show, in group order (those in no group last).
/// Also what the AI's « tous » reaches (`ai_bridge`).
#[must_use]
pub fn every_fixture(show: &Show) -> Vec<usize> {
    let mut seen: HashSet<usize> = HashSet::with_capacity(show.elements.len());
    let in_groups = (0..show.groups.len()).flat_map(|g| show.group_members(g).collect::<Vec<_>>());
    in_groups.chain(0..show.elements.len()).filter(|i| *i < show.elements.len() && seen.insert(*i)).collect()
}

/// What the automatic tiles and the palettes' tiles are read from: each
/// fixture's type (its slot, which always names the same type) or profile,
/// and each palette's name, pool and colour.
#[must_use]
pub fn catalogue_key(show: &Show) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for (i, element) in show.elements.iter().enumerate() {
        (show.real_types.slot(i), element.profile.name).hash(&mut hasher);
    }
    for palette in &show.palettes {
        (&palette.name, palette.pool.label(), palette.color.map(|c| c.to_array())).hash(&mut hasher);
    }
    show.elements.len().hash(&mut hasher);
    hasher.finish()
}

/// The tiles, read again only when what they are read from changed
/// (`catalogue_key`): the panel asks every frame.
#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    /// The key the tiles were read for.
    key: Option<u64>,
    /// The tiles.
    tiles: std::sync::Arc<[Tile]>,
}

impl Catalogue {
    /// The tiles for `show`, read again when needed.
    pub fn tiles(&mut self, show: &Show) -> std::sync::Arc<[Tile]> {
        let key = catalogue_key(show);
        if self.key != Some(key) {
            self.tiles = tiles(show).into();
            self.key = Some(key);
        }
        std::sync::Arc::clone(&self.tiles)
    }
}

/// The intensity above which a click on every fixture is asked first.
const ASK_ABOVE: f32 = 0.5;

/// Whether a click, with nothing selected (so on every fixture), asks
/// « Tous les projecteurs ? » first: beams at the audience, more than half
/// intensity, and strobes, which can blind or surprise a room.
#[must_use]
pub fn needs_confirmation(action: &Action, nothing_selected: bool) -> bool {
    nothing_selected
        && match action {
            Action::Position(look) => *look == aim::Look::Audience,
            Action::Intensity(level) => *level > ASK_ABOVE,
            Action::Shutter(choice) => matches!(choice, ShutterChoice::Strobe(_)),
            _ => false,
        }
}

/// `fixtures` split by group, each in its group's order: a fixture in
/// several groups goes with the first; those in none make one more set,
/// in the order given. Fans and crossings open within each set.
#[must_use]
pub fn sets(show: &Show, fixtures: &[usize]) -> Vec<Vec<usize>> {
    let wanted: HashSet<usize> = fixtures.iter().copied().collect();
    let mut taken: HashSet<usize> = HashSet::new();
    let mut sets = Vec::new();
    for g in 0..show.groups.len() {
        let set: Vec<usize> = show.group_members(g).filter(|i| wanted.contains(i) && !taken.contains(i)).collect();
        if !set.is_empty() {
            taken.extend(&set);
            sets.push(set);
        }
    }
    let rest: Vec<usize> = fixtures.iter().copied().filter(|i| !taken.contains(i)).collect();
    if !rest.is_empty() {
        sets.push(rest);
    }
    sets
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod review_tests;
