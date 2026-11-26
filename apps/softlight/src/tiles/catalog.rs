//! The automatic tiles: read from the types of the fixtures in the show,
//! nothing to save. Each colour wheel's slots and each gobo (with its
//! picture) by type, the rotations, prism, frost, zoom and shutter
//! whenever a fixture has them, the group's positions and movements when
//! a fixture moves, each type's programmes (other channels whose GDTF
//! name says effect, macro, programme, show or sound, with named
//! ranges), the intensity levels, then the user's own palettes in their
//! family.
//!
//! `tiles` is called by the Palettes panel every frame it is shown, on the
//! window's thread: it reads each type once (types are shared by their
//! fixtures), a few hundred tiles at most.

use egui::Color32;
use sl_show::Attribute as Real;

use super::aim::Look;
use super::colors::{STANDARD, takes_color};
use super::moves::Pattern;
use super::{Action, Family, PrismRole, Tile, ZoomRole};
use crate::fixtures::Attribute;
use crate::inspector_fixtures::course_rules::ShutterChoice;
use crate::model::Show;
use crate::real_types::RealType;
use crate::real_types::courses::Way;

/// A slow rotation (0 slow, 1 fast).
pub const SLOW: f32 = 0.2;
/// A fast rotation.
pub const FAST: f32 = 0.9;
/// A slow strobe, in flashes per second.
pub const STROBE_SLOW: f32 = 3.0;
/// A fast strobe, in flashes per second.
pub const STROBE_FAST: f32 = 15.0;
/// The intensity tiles: name and level.
const LEVELS: [(&str, f32); 5] = [("Éteint", 0.0), ("25 %", 0.25), ("50 %", 0.5), ("75 %", 0.75), ("Plein feu", 1.0)];
/// Words of a GDTF channel name that say it plays programmes.
const PROGRAM_WORDS: [&str; 7] = ["effect", "macro", "program", "prog", "auto", "show", "sound"];
/// The tiles one panel can show, at most.
const MAX_TILES: usize = 2048;

/// Every tile for `show`, family by family in the panel's order is up to
/// the panel; here the automatic ones, then the user's palettes.
#[must_use]
pub fn tiles(show: &Show) -> Vec<Tile> {
    let types = types_in(show);
    let has = |attribute: Attribute| (0..show.elements.len()).any(|i| show.has_attribute(i, attribute));
    let mut tiles = Vec::new();
    if (0..show.elements.len()).any(|i| takes_color(show, i)) {
        tiles.extend(STANDARD.iter().map(|(name, rgb)| tile(Family::Color, "Couleurs", name, Action::Mix(*rgb)).colored(Some(rgb_color(*rgb)))));
    }
    for real in &types {
        tiles.extend(wheel_tiles(real, Attribute::ColorWheel, Family::Color));
    }
    for real in &types {
        for attribute in [Attribute::Gobo1, Attribute::Gobo2] {
            tiles.extend(wheel_tiles(real, attribute, Family::Gobo));
        }
    }
    for attribute in [Attribute::Gobo1Rotation, Attribute::PrismRotation] {
        if types.iter().any(|r| r.courses.get(attribute).is_some_and(|c| c.rotation.is_some())) {
            tiles.extend(rotation_tiles(attribute));
        }
    }
    tiles.extend(beam_tiles(&has));
    if has(Attribute::Pan) || has(Attribute::Tilt) {
        tiles.extend(Look::ALL.iter().map(|l| tile(Family::Position, "Positions du groupe", l.label(), Action::Position(*l))));
        tiles.extend(Pattern::ALL.iter().map(|p| tile(Family::Movement, "Mouvements du groupe", p.label(), Action::Move(*p))));
    }
    for real in &types {
        tiles.extend(program_tiles(real));
    }
    if has(Attribute::Dimmer) {
        tiles.extend(LEVELS.iter().map(|(name, level)| tile(Family::Intensity, "Niveaux", name, Action::Intensity(*level))));
    }
    let mut tiles = deduplicated(tiles);
    tiles.extend(palette_tiles(show));
    tiles
}

/// A tile without colour nor picture.
fn tile(family: Family, row: &str, label: &str, action: Action) -> Tile {
    Tile { family, row: row.to_owned(), label: label.to_owned(), action, color: None, picture: None }
}

impl Tile {
    /// The same tile with a colour.
    fn colored(self, color: Option<Color32>) -> Self {
        Self { color, ..self }
    }
}

/// An sRGB triple as a colour.
const fn rgb_color([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// The distinct types of the show's fixtures, in the order first met.
fn types_in(show: &Show) -> Vec<&RealType> {
    let mut slots: Vec<usize> = Vec::new();
    for i in 0..show.elements.len() {
        if let Some(slot) = show.real_types.slot(i).filter(|s| !slots.contains(s)) {
            slots.push(slot);
        }
    }
    slots.into_iter().filter_map(|s| show.real_types.get(s)).collect()
}

/// One tile per wheel slot of a type's channel for `attribute`: each named
/// range showing a slot, with the slot's colour or picture.
fn wheel_tiles(real: &RealType, attribute: Attribute, family: Family) -> Vec<Tile> {
    let Some(course) = real.courses.get(attribute) else { return Vec::new() };
    let mut tiles = Vec::new();
    for function in course.functions.all() {
        let Some(wheel) = course.wheel(function) else { continue };
        let row = format!("{} · {}", wheel.name, real.model);
        for set in &function.sets {
            let Some(slot) = set.slot.and_then(|s| wheel.slots.get(usize::from(s))) else { continue };
            let color = if family == Family::Color { slot.color } else { None };
            let action = Action::Named { attribute, function: function.name.clone(), range: set.name.clone(), color };
            tiles.push(Tile { picture: slot.image.clone(), ..tile(family, &row, &set.name, action).colored(color.map(rgb_color)) });
        }
    }
    tiles
}

/// Stop, left and right at two speeds, for a rotation attribute.
fn rotation_tiles(attribute: Attribute) -> Vec<Tile> {
    let (family, row, what) = match attribute {
        Attribute::PrismRotation => (Family::Beam, "Rotation du prisme", "Prisme"),
        _ => (Family::Gobo, "Rotation des gobos", "Gobo"),
    };
    let ways = [("arrêté", Way::Stop, 0.0), ("gauche lent", Way::Left, SLOW), ("gauche rapide", Way::Left, FAST), ("droite lent", Way::Right, SLOW), ("droite rapide", Way::Right, FAST)];
    ways.iter().map(|(name, way, speed)| tile(family, row, &format!("{what} {name}"), Action::Rotate(attribute, *way, *speed))).collect()
}

/// Prism, frost, zoom and shutter, for those some fixture has.
fn beam_tiles(has: &dyn Fn(Attribute) -> bool) -> Vec<Tile> {
    let mut tiles = Vec::new();
    if has(Attribute::Prism) {
        let roles = [("Sans prisme", PrismRole::Off), ("Prisme", PrismRole::On), ("Prisme tournant", PrismRole::Turning)];
        tiles.extend(roles.iter().map(|(name, role)| tile(Family::Beam, "Prisme", name, Action::Prism(*role))));
    }
    if has(Attribute::Frost) {
        tiles.extend([("Sans frost", false), ("Frost", true)].iter().map(|(name, on)| tile(Family::Beam, "Frost", name, Action::Frost(*on))));
    }
    if has(Attribute::Zoom) {
        let roles = [("Zoom serré", ZoomRole::Narrow), ("Zoom moyen", ZoomRole::Middle), ("Zoom large", ZoomRole::Wide)];
        tiles.extend(roles.iter().map(|(name, role)| tile(Family::Beam, "Zoom", name, Action::Zoom(*role))));
    }
    if has(Attribute::Strobe) {
        let choices = [("Ouvert", ShutterChoice::Open), ("Strobe lent", ShutterChoice::Strobe(STROBE_SLOW)), ("Strobe rapide", ShutterChoice::Strobe(STROBE_FAST))];
        tiles.extend(choices.into_iter().map(|(name, choice)| tile(Family::Beam, "Shutter", name, Action::Shutter(choice))));
    }
    tiles
}

/// A type's programmes: each named range of its other channels whose GDTF
/// name says programmes.
fn program_tiles(real: &RealType) -> Vec<Tile> {
    let mut tiles = Vec::new();
    for (k, extra) in real.extras.iter().enumerate() {
        let Real::Other(channel) = extra else { continue };
        let lower = channel.to_lowercase();
        if !PROGRAM_WORDS.iter().any(|w| lower.contains(w)) {
            continue;
        }
        let Some(course) = Attribute::EXTRAS.get(k).and_then(|a| real.courses.get(*a)) else { continue };
        let row = format!("{} · {}", real.extra_label(k).unwrap_or_else(|| channel.clone()), real.model);
        for function in course.functions.all() {
            for set in &function.sets {
                let action = Action::Program { channel: channel.clone(), function: function.name.clone(), range: set.name.clone() };
                tiles.push(tile(Family::Movement, &row, &set.name, action));
            }
        }
    }
    tiles
}

/// The user's palettes, each in its family, on the line « Mes palettes ».
fn palette_tiles(show: &Show) -> Vec<Tile> {
    let family_of = |pool| Family::ALL.into_iter().find(|f| f.pool() == Some(pool));
    show.palettes
        .iter()
        .enumerate()
        .filter_map(|(j, p)| Some(tile(family_of(p.pool)?, "Mes palettes", &p.name, Action::Palette(j)).colored(p.color)))
        .collect()
}

/// The tiles with each (family, line, name) once, the first kept (two
/// modes of one model give the same lines), bounded.
fn deduplicated(tiles: Vec<Tile>) -> Vec<Tile> {
    let mut seen: std::collections::HashSet<(Family, String, String)> = std::collections::HashSet::new();
    tiles.into_iter().filter(|t| seen.insert((t.family, t.row.clone(), t.label.clone()))).take(MAX_TILES).collect()
}
