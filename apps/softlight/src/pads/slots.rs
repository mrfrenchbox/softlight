//! The previous or next colour or gobo of each selected fixture, from a
//! gamepad's arrows. A wheel whose GDTF file names its slots (the named
//! ranges of `real_types/courses.rs`) steps through them, within the
//! function it is in (the plain slots, not their shake or spin), each
//! fixture from its own slot; a wheel without names steps by eighths of
//! its channel. A fixture without a colour wheel (red, green, blue, white
//! or a fixture « hors patch ») steps through the inspector's swatches.
//! Past the last slot, the first comes back.
//!
//! Pure rules on the show, called by the tick that applies gamepad input
//! (`pads.rs`), under the application's lock; what they give is set as a
//! controller does (`Show::set_from_controller`).

use sl_show::functions::{Function, NamedRange};

use crate::fixtures::Attribute;
use crate::inspector_fixtures::color::SWATCHES;
use crate::inspector_fixtures::course_rules::course_of;
use crate::model::Show;
use crate::real_types::courses::{raw, unit};
use crate::state::{Setting, Value};

/// Slots taken on a wheel whose file names none.
const BLIND_SLOTS: f32 = 8.0;

/// Which wheel the arrows step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wheel {
    Color,
    Gobo,
}

impl Wheel {
    const fn attribute(self) -> Attribute {
        match self {
            Self::Color => Attribute::ColorWheel,
            Self::Gobo => Attribute::Gobo1,
        }
    }
}

/// What a step gives: settings and their values, and the name of the slot
/// the first fixture reaches (for the status bar).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stepped {
    pub values: Vec<(Setting, Value)>,
    pub first: Option<String>,
}

/// One step of `wheel` on the `selected` fixtures, `forward` or back.
#[must_use]
pub fn step(show: &Show, selected: &[usize], wheel: Wheel, forward: bool) -> Stepped {
    let attribute = wheel.attribute();
    let mut stepped = Stepped::default();
    for &fixture in selected.iter().filter(|i| show.has_attribute(**i, attribute)) {
        let at = show.base_number(Setting::Attr(fixture, attribute)).unwrap_or_else(|| show.attr_default(fixture, attribute));
        let (value, name) = match course_of(show, fixture, attribute).and_then(|c| named_step(c.functions.all(), at, forward)) {
            Some((value, name)) => (value, Some(name)),
            None => (blind_step(at, forward), None),
        };
        if stepped.first.is_none() {
            stepped.first = Some(name.unwrap_or_else(|| format!("{} {:.0} %", attribute.label(), value * 100.0)));
        }
        stepped.values.push((Setting::Attr(fixture, attribute), Value::Number(value)));
    }
    if wheel == Wheel::Color {
        swatch_step(show, selected, forward, &mut stepped);
    }
    stepped
}

/// The next named slot from `at` (0..1 of the channel) within the
/// function it is in (or the first function with names): its middle and
/// its name. `None` when the wheel names no slot.
#[must_use]
pub fn named_step(functions: &[Function], at: f32, forward: bool) -> Option<(f32, String)> {
    let here = raw(at);
    let function = functions.iter().find(|f| f.range.contains(here) && !f.sets.is_empty()).or_else(|| functions.iter().find(|f| !f.sets.is_empty()))?;
    let slots: &[NamedRange] = &function.sets;
    let next = match slots.iter().position(|s| s.range.contains(here)) {
        Some(i) if forward => (i + 1) % slots.len(),
        Some(i) => (i + slots.len() - 1) % slots.len(),
        None if forward => slots.iter().position(|s| s.range.from > here).unwrap_or(0),
        None => slots.iter().rposition(|s| s.range.to < here).unwrap_or(slots.len() - 1),
    };
    let slot = slots.get(next)?;
    Some((unit(slot.range.middle()), slot.name.clone()))
}

/// The next of eight equal slots, at its middle.
#[must_use]
pub fn blind_step(at: f32, forward: bool) -> f32 {
    let at = if at.is_finite() { at.clamp(0.0, 1.0) } else { 0.0 };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..8
    let current = ((at * BLIND_SLOTS).floor() as i32).min(7);
    let next = (current + if forward { 1 } else { -1 }).rem_euclid(8);
    #[allow(clippy::cast_precision_loss)] // 0..8
    let middle = (next as f32 + 0.5) / BLIND_SLOTS;
    middle
}

/// The fixtures without a colour wheel step through the swatches, from
/// the first one's colour.
fn swatch_step(show: &Show, selected: &[usize], forward: bool, stepped: &mut Stepped) {
    let mixing: Vec<usize> = selected.iter().copied().filter(|i| !show.has_attribute(*i, Attribute::ColorWheel)).collect();
    let Some(&first) = mixing.first() else { return };
    // A colour held by hand is the live one at once (several steps in a tick).
    let setting = Setting::FixtureColor(first);
    let held = show.held_by_hand(setting).then(|| show.live.get(setting).cloned()).flatten();
    let current = match held.unwrap_or_else(|| show.current_value(setting)) {
        Value::Color(color) => SWATCHES.iter().position(|(_, c)| *c == color),
        _ => None,
    };
    let count = SWATCHES.len();
    let next = match current {
        Some(i) if forward => (i + 1) % count,
        Some(i) => (i + count - 1) % count,
        None if forward => 0,
        None => count - 1,
    };
    let Some((name, color)) = SWATCHES.get(next) else { return };
    for fixture in mixing {
        stepped.values.push((Setting::FixtureColor(fixture), Value::Color(*color)));
        stepped.values.push((Setting::FixturePixelMap(fixture), Value::Flag(false)));
    }
    if stepped.first.is_none() {
        stepped.first = Some((*name).to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{SPOT, WASH};
    use crate::motion::testing::{hero_show, show_of};

    /// The Hero Spot 90's own named slots of `attribute`, in order.
    fn names(show: &Show, attribute: Attribute) -> Vec<String> {
        let course = course_of(show, 0, attribute).unwrap();
        let function = course.functions.all().iter().find(|f| !f.sets.is_empty()).unwrap();
        function.sets.iter().map(|s| s.name.clone()).collect()
    }

    fn apply(show: &mut Show, stepped: &Stepped) {
        for (setting, value) in &stepped.values {
            show.set_from_controller(*setting, value.clone());
        }
    }

    #[test]
    fn a_named_wheel_steps_through_its_slots_and_comes_round() {
        let (mut show, _patch) = hero_show(false);
        let slots = names(&show, Attribute::Gobo1);
        assert!(slots.len() > 2, "{slots:?}");
        let mut seen = Vec::new();
        for _ in 0..slots.len() + 1 {
            let stepped = step(&show, &[0], Wheel::Gobo, true);
            seen.push(stepped.first.clone().unwrap());
            apply(&mut show, &stepped);
        }
        assert_eq!(seen.len(), slots.len() + 1);
        assert_eq!(seen.first(), seen.last(), "round again: {seen:?}");
        let back = step(&show, &[0], Wheel::Gobo, false);
        assert_eq!(back.first.as_ref(), seen.get(seen.len() - 2), "one back");
    }

    #[test]
    fn a_colour_wheel_steps_its_own_names() {
        let (show, _patch) = hero_show(false);
        let slots = names(&show, Attribute::ColorWheel);
        let stepped = step(&show, &[0], Wheel::Color, true);
        let name = stepped.first.unwrap();
        assert!(slots.contains(&name), "{name} in {slots:?}");
        assert!(matches!(stepped.values.as_slice(), [(Setting::Attr(0, Attribute::ColorWheel), Value::Number(_))]), "no swatch for a wheel");
    }

    #[test]
    fn named_slots_are_found_from_anywhere_on_the_channel() {
        use sl_show::functions::Range;
        let slot = |name: &str, from, to| NamedRange { name: name.to_owned(), range: Range::new(from, to), physical: None, slot: None };
        let function = |name: &str, from, to, sets| Function { name: name.to_owned(), attribute: String::new(), range: Range::new(from, to), default: from, physical: None, unit: sl_show::functions::Unit::None, wheel: None, depends_on: None, sets };
        let gobos = function("Gobo", 0, 30_000, vec![slot("Open", 0, 9_999), slot("Gobo 1", 10_000, 19_999), slot("Gobo 2", 20_000, 30_000)]);
        let functions = [gobos, function("Spin", 30_001, 65_535, Vec::new())];
        assert_eq!(named_step(&functions, 0.0, true).map(|s| s.1), Some("Gobo 1".to_owned()));
        assert_eq!(named_step(&functions, unit(25_000), true).map(|s| s.1), Some("Open".to_owned()), "round again");
        assert_eq!(named_step(&functions, 0.0, false).map(|s| s.1), Some("Gobo 2".to_owned()));
        assert_eq!(named_step(&functions, 0.9, true).map(|s| s.1), Some("Open".to_owned()), "from the spin: the named function");
        assert!(named_step(&functions[1..], 0.9, true).is_none(), "no names at all");
    }

    #[test]
    fn a_wheel_without_names_steps_by_eighths() {
        assert!((blind_step(0.0, true) - 0.1875).abs() < 1e-6);
        assert!((blind_step(0.99, true) - 0.0625).abs() < 1e-6, "round again");
        assert!((blind_step(0.0, false) - 0.9375).abs() < 1e-6);
        let show = show_of(&[SPOT]);
        let stepped = step(&show, &[0], Wheel::Gobo, true);
        assert_eq!(stepped.values.len(), 1);
    }

    #[test]
    fn fixtures_without_a_wheel_step_through_the_swatches() {
        let mut show = show_of(&[WASH, WASH]);
        let stepped = step(&show, &[0, 1], Wheel::Color, true);
        assert_eq!(stepped.first.as_deref(), Some(SWATCHES[0].0));
        apply(&mut show, &stepped);
        let stepped = step(&show, &[0, 1], Wheel::Color, true);
        assert_eq!(stepped.first.as_deref(), Some(SWATCHES[1].0));
        assert!(stepped.values.contains(&(Setting::FixtureColor(1), Value::Color(SWATCHES[1].1))));
        assert!(stepped.values.contains(&(Setting::FixturePixelMap(0), Value::Flag(false))));
        assert!(step(&show, &[0], Wheel::Gobo, true).values.is_empty(), "a wash has no gobo");
    }
}
