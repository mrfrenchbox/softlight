//! Palettes (the « presets » of the specification, 4.5): a colour, a gobo,
//! a position or a beam look recorded once from the selected fixtures and
//! applied with one click to any selection. Four pools: Couleur, Gobo,
//! Position, Faisceau. A palette keeps the values it was recorded with,
//! and for each the model it came from and the name of the named range it
//! was on (« Gobo 3 », « Rouge »), so that applying it:
//!
//! - gives a fixture of the same model exactly the recorded value;
//! - gives another model its own range of the same name;
//! - gives a fixture whose only colour is its wheel the slot nearest to
//!   the palette's colour (the user's decided rule);
//! - gives a plain channel (no named ranges) the recorded value;
//! - leaves alone a fixture that has none of the pool's attributes.
//!
//! Values are copied when applied: a scene that used a palette keeps its
//! values when the palette is updated later (palettes are not linked).
//!
//! Saved with the show's canvas (`document.rs`, `palettes`), read entry by
//! entry (`read`): a damaged palette is left out with a warning, never the
//! show. Recorded and applied on the user's clicks in the inspector
//! (`inspector_fixtures/palettes.rs`), on the window's thread.

use egui::Color32;
use serde::{Deserialize, Serialize};

use crate::fixtures::{Attribute, Family};
use crate::model::{Show, attr_setting};
use crate::real_types::courses::{Course, raw, unit};
use sl_show::functions::Unit;
use crate::state::{Setting, Value};

/// Palettes kept at most, every pool together.
const MAX_PALETTES: usize = 1024;
/// Values kept at most in one palette.
const MAX_VALUES: usize = 64;
/// Characters kept at most in a palette's name.
const MAX_NAME: usize = 64;

/// A pool of palettes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pool {
    /// Colour: the swatch colour, the colour wheel, the CTO.
    Color,
    /// Gobo wheels and their rotation.
    Gobo,
    /// Pan and tilt.
    Position,
    /// Prism, iris, frost, zoom and focus.
    Beam,
}

impl Pool {
    /// Its name on screen.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Color => "Couleur",
            Self::Gobo => "Gobo",
            Self::Position => "Position",
            Self::Beam => "Faisceau",
        }
    }

    /// The attributes it records.
    #[must_use]
    pub const fn attributes(self) -> &'static [Attribute] {
        match self {
            Self::Color => &[Attribute::ColorWheel, Attribute::Cto],
            Self::Gobo => &[Attribute::Gobo1, Attribute::Gobo1Rotation, Attribute::Gobo2],
            Self::Position => &[Attribute::Pan, Attribute::Tilt],
            Self::Beam => &[Attribute::Prism, Attribute::PrismRotation, Attribute::Iris, Attribute::Frost, Attribute::Zoom, Attribute::Focus],
        }
    }

    /// The pool whose palettes an inspector section shows.
    #[must_use]
    pub const fn of_family(family: Family) -> Option<Self> {
        match family {
            Family::Color => Some(Self::Color),
            Family::Gobo => Some(Self::Gobo),
            Family::Position => Some(Self::Position),
            Family::Beam => Some(Self::Beam),
            Family::Dimmer | Family::Focus | Family::Other => None,
        }
    }
}

/// One recorded value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    /// The attribute.
    pub attribute: Attribute,
    /// Its value (0..1 of the channel's course).
    pub value: f32,
    /// The model it came from (`RealType::describe`), `None` « hors
    /// patch ».
    #[serde(default)]
    pub model: Option<String>,
    /// The function it was in, when the file names it.
    #[serde(default)]
    pub function: Option<String>,
    /// The named range it was on (« Gobo 3 »), when there is one.
    #[serde(default)]
    pub range: Option<String>,
    /// Its physical value (degrees, kelvins…) when the file gives one, and
    /// the unit's key (`Unit::key`).
    #[serde(default)]
    pub physical: Option<(f32, String)>,
}

/// A palette.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    /// Its name (« Rouge », « Chant »).
    pub name: String,
    /// Its pool.
    pub pool: Pool,
    /// The colour of a colour palette.
    #[serde(default)]
    pub color: Option<Color32>,
    /// Its values.
    #[serde(default)]
    pub values: Vec<Stored>,
}

/// The palettes of a show saved by a softlight that knows them, read entry
/// by entry: an entry that cannot be read is left out, with a warning.
pub fn read(saved: Option<serde_json::Value>, warnings: &mut Vec<String>) -> Vec<Palette> {
    let Some(serde_json::Value::Array(entries)) = saved else { return Vec::new() };
    let total = entries.len();
    let mut palettes: Vec<Palette> = entries.into_iter().take(MAX_PALETTES).filter_map(|e| serde_json::from_value::<Palette>(e).ok()).map(cleaned).collect();
    let dropped = total - palettes.len();
    if dropped > 0 {
        warnings.push(format!("{dropped} palette(s) illisible(s) laissée(s) de côté"));
    }
    palettes.retain(|p| !p.values.is_empty() || p.color.is_some());
    palettes
}

/// A palette brought within bounds: name length, value count, values in
/// 0..1.
fn cleaned(mut palette: Palette) -> Palette {
    palette.name = palette.name.chars().take(MAX_NAME).collect();
    palette.values.truncate(MAX_VALUES);
    for stored in &mut palette.values {
        stored.value = sl_show::render::unit(stored.value);
    }
    palette
}

/// « Couleur 1 », « Couleur 2 »…: the first free name of the pool.
#[must_use]
pub fn next_name(palettes: &[Palette], pool: Pool) -> String {
    (1..=palettes.len() + 1).map(|n| format!("{} {n}", pool.label())).find(|name| !palettes.iter().any(|p| &p.name == name)).unwrap_or_else(|| pool.label().to_owned())
}

/// A fixture's course of an attribute, when its type describes one.
fn course(show: &Show, index: usize, attribute: Attribute) -> Option<&Course> {
    show.real_types.of(index)?.courses.get(attribute)
}

/// Whether the colour swatches reach a fixture (RGB or white emitters),
/// or it is « hors patch » (they colour the plan).
fn takes_swatches(show: &Show, index: usize) -> bool {
    show.real_types.of(index).is_none_or(|real| real.color.takes_swatches())
}

/// What the selection is on now, for a palette of `pool` named `name`;
/// `None` when no selected fixture has anything the pool records.
#[must_use]
pub fn record(show: &Show, selected: &[usize], pool: Pool, name: String) -> Option<Palette> {
    let mut values = Vec::new();
    for &attribute in pool.attributes() {
        let Some(&i) = selected.iter().find(|i| show.has_attribute(**i, attribute)) else { continue };
        let value = show.attr(i, attribute);
        let named = course(show, i, attribute).and_then(|c| c.functions.at(raw(value)));
        values.push(Stored {
            attribute,
            value,
            model: show.real_types.of(i).map(crate::real_types::RealType::describe),
            function: named.map(|(_, f)| f.name.clone()),
            range: named.and_then(|(_, f)| f.set_at(raw(value))).map(|s| s.name.clone()),
            physical: named.and_then(|(_, f)| Some((f.physical_at(raw(value))?, f.unit))).filter(|(_, unit)| *unit != Unit::None).map(|(p, unit)| (p, unit.key().to_owned())),
        });
    }
    let color = (pool == Pool::Color).then(|| recorded_color(show, selected)).flatten();
    (!values.is_empty() || color.is_some()).then_some(Palette { name, pool, color, values })
}

/// The colour a colour palette records: the swatch colour of the first
/// fixture it reaches; else the colour of the wheel slot the first
/// fixture with a colour wheel is on.
fn recorded_color(show: &Show, selected: &[usize]) -> Option<Color32> {
    if let Some(&i) = selected.iter().find(|i| show.real_types.of(**i).is_some_and(|r| r.color.takes_swatches())) {
        return Some(show.output.color(Setting::FixtureColor(i), Color32::WHITE));
    }
    selected.iter().find_map(|&i| slot_color(course(show, i, Attribute::ColorWheel)?, show.attr(i, Attribute::ColorWheel)))
}

/// The colour of the wheel slot a colour wheel's value is on.
fn slot_color(course: &Course, value: f32) -> Option<Color32> {
    let (_, function) = course.functions.at(raw(value))?;
    let slot = function.set_at(raw(value))?.slot?;
    let [r, g, b] = course.wheel(function)?.slots.get(usize::from(slot))?.color?;
    Some(Color32::from_rgb(r, g, b))
}

/// The settings applying `palette` to `selected` gives, each fixture its
/// own (see the module doc).
#[must_use]
pub fn apply(show: &Show, selected: &[usize], palette: &Palette) -> Vec<(Setting, Value)> {
    let mut settings = Vec::new();
    for &i in selected {
        let model = show.real_types.of(i).map(crate::real_types::RealType::describe);
        let mut wheel_set = false;
        for stored in palette.values.iter().filter(|s| show.has_attribute(i, s.attribute)) {
            if let Some(value) = value_for(course(show, i, stored.attribute), stored, model.as_deref()) {
                wheel_set |= stored.attribute == Attribute::ColorWheel;
                settings.push((attr_setting(i, stored.attribute), Value::Number(value)));
            }
        }
        let Some(color) = palette.color else { continue };
        if takes_swatches(show, i) {
            settings.push((Setting::FixtureColor(i), Value::Color(color)));
        } else if !wheel_set && show.has_attribute(i, Attribute::ColorWheel) {
            settings.extend(nearest_slot(show, i, color));
        }
    }
    settings
}

/// The value a recorded one gives a fixture of `model` whose channel has
/// `course`: exact for the same model and mode; else its own range of the
/// same name; else the same physical value (degrees, kelvins…) in its own
/// function of that unit; else, on a channel without named ranges, the
/// recorded value. `None` when its channel has named ranges but not that
/// one, nor that unit.
fn value_for(course: Option<&Course>, stored: &Stored, model: Option<&str>) -> Option<f32> {
    let Some(course) = course else { return Some(stored.value) };
    if model.is_some() && stored.model.as_deref() == model {
        return Some(stored.value);
    }
    let functions = course.functions.all();
    if let Some(name) = stored.range.as_deref() {
        let in_function = stored.function.as_deref().and_then(|f| functions.iter().find(|g| g.name == f)).and_then(|f| f.sets.iter().find(|s| s.name == name));
        if let Some(set) = in_function.or_else(|| functions.iter().flat_map(|f| &f.sets).find(|s| s.name == name)) {
            return Some(unit(set.range.middle()));
        }
    }
    if let Some((physical, key)) = &stored.physical {
        let same_unit = |f: &&sl_show::functions::Function| f.unit.key() == key && f.physical.is_some_and(|s| !s.flat());
        let function = stored.function.as_deref().and_then(|name| functions.iter().filter(same_unit).find(|f| f.name == name)).or_else(|| functions.iter().find(same_unit));
        if let Some(raw) = function.and_then(|f| f.raw_for(*physical)) {
            return Some(unit(raw));
        }
    }
    functions.iter().all(|f| f.sets.is_empty()).then_some(stored.value)
}

/// A wheel-only fixture's colour wheel on the slot nearest to `color`,
/// and the plan's colour of that slot.
fn nearest_slot(show: &Show, index: usize, color: Color32) -> Vec<(Setting, Value)> {
    let Some(course) = course(show, index, Attribute::ColorWheel) else { return Vec::new() };
    let wanted = [color.r(), color.g(), color.b()];
    for function in course.functions.all() {
        let Some(wheel) = course.wheel(function) else { continue };
        let Some(slot) = sl_show::functions::nearest_slot(wheel, wanted) else { continue };
        let Some(set) = function.sets.iter().find(|s| s.slot.map(usize::from) == Some(slot)) else { continue };
        let mut settings = vec![(attr_setting(index, Attribute::ColorWheel), Value::Number(unit(set.range.middle())))];
        if let Some([r, g, b]) = wheel.slots.get(slot).and_then(|s| s.color) {
            settings.push((Setting::FixtureColor(index), Value::Color(Color32::from_rgb(r, g, b))));
        }
        return settings;
    }
    Vec::new()
}

#[cfg(test)]
mod tests;
