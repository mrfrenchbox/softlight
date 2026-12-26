//! The standard colours of the Palettes panel, and how each fixture takes
//! a colour: red, green, blue (and white) emitters mix it (the white the
//! three share goes to the white emitter, `patch_bridge/light.rs`); a white
//! emitter alone takes the colour's brightness, never black; a
//! fixture whose only colour is its wheel takes the slot nearest to it
//! (the user's decided rule, `sl_show::functions::nearest_slot`), and the
//! plan shows that slot's colour; a fixture « hors patch » shows it on the
//! plan. Pure rules, tested without a window.
//!
//! Called by `tiles/apply.rs` on a click or to draw a badge, on the
//! window's thread.

use egui::Color32;

use crate::fixtures::Attribute;
use crate::model::{Show, attr_setting};
use crate::real_types::channels::Mixing;
use crate::real_types::courses::unit;
use crate::state::{Setting, Value};

/// The standard colours, in the panel's order: name and sRGB.
pub const STANDARD: [(&str, [u8; 3]); 12] = [
    ("Rouge", [255, 0, 0]),
    ("Orange", [255, 96, 0]),
    ("Ambre", [255, 150, 20]),
    ("Jaune", [255, 220, 0]),
    ("Vert", [0, 255, 0]),
    ("Cyan", [0, 230, 255]),
    ("Bleu", [0, 0, 255]),
    ("Lavande", [150, 110, 255]),
    ("Magenta", [255, 0, 200]),
    ("Rose", [255, 90, 150]),
    ("Blanc chaud", [255, 200, 130]),
    ("Blanc", [255, 255, 255]),
];

/// Whether a fixture can show a colour: emitters that mix it, a colour
/// wheel, or « hors patch » (the plan shows it).
#[must_use]
pub fn takes_color(show: &Show, index: usize) -> bool {
    match show.real_types.of(index) {
        Some(real) => real.color.takes_swatches() || show.has_attribute(index, Attribute::ColorWheel),
        None => show.elements.get(index).is_some(),
    }
}

/// Whether the colour swatches reach a fixture (emitters or CMY flags),
/// or it is « hors patch ».
fn mixes(show: &Show, index: usize) -> bool {
    show.real_types.of(index).is_none_or(|real| real.color.takes_swatches())
}

/// What showing `rgb` gives a fixture: mixed, or its wheel's nearest slot
/// (with the plan's colour of that slot). Nothing for one that cannot.
#[must_use]
pub fn color_on(show: &Show, index: usize, rgb: [u8; 3]) -> Vec<(Setting, Value)> {
    let white_only = show.real_types.of(index).is_some_and(|real| real.color.mixing == Mixing::White);
    let color = if white_only { grey_of(rgb) } else { Color32::from_rgb(rgb[0], rgb[1], rgb[2]) };
    if mixes(show, index) {
        return vec![(Setting::FixtureColor(index), Value::Color(color))];
    }
    nearest_slot(show, index, rgb)
}

/// The grey as bright as `rgb` (Rec. 709 luminance): what a white emitter
/// alone can show of a colour. The DMX bridge gives a white emitter the
/// white the three colours share, so a pure red would be black on it.
fn grey_of([r, g, b]: [u8; 3]) -> Color32 {
    let luminance = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=255
    let level = luminance.round().clamp(0.0, 255.0) as u8;
    Color32::from_gray(level)
}

/// A wheel-only fixture's colour wheel on the slot nearest to `rgb`, and
/// the plan's colour of that slot.
fn nearest_slot(show: &Show, index: usize, rgb: [u8; 3]) -> Vec<(Setting, Value)> {
    let Some(course) = show.real_types.of(index).and_then(|r| r.courses.get(Attribute::ColorWheel)) else { return Vec::new() };
    for function in course.functions.all() {
        let Some(wheel) = course.wheel(function) else { continue };
        let Some(slot) = sl_show::functions::nearest_slot(wheel, rgb) else { continue };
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
mod tests {
    use super::*;

    #[test]
    fn the_standard_colours_are_all_different_and_named() {
        for (i, (name, rgb)) in STANDARD.iter().enumerate() {
            assert!(!name.is_empty());
            assert!(STANDARD.iter().skip(i + 1).all(|(n, c)| n != name && c != rgb), "{name}");
        }
    }
}
