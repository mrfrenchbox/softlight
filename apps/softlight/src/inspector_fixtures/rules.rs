//! The inspector's rules for a selection of fixtures, as pure functions so
//! they are tested without a window. The selection may mix models: every
//! attribute any selected fixture has gets a row (`rows`), and a row acts
//! only on the fixtures that have it (`Row::having`): its value, its tempo
//! effect (spread over those only), its MIDI key and the position presets.
//! A row shows the value of the first of them, in selection order.
//!
//! Called by `inspector_fixtures` every frame while fixtures have the
//! focus, and on the user's actions there, on the window's thread.

use std::collections::BTreeSet;

use crate::fixtures::{Attribute, AttributeEffect};
use crate::model::{MidiTarget, Show, attr_setting};
use crate::patch_bridge::light::Follows;
use crate::state::{Setting, Value};

/// One row of the inspector: an attribute and the selected fixtures that
/// have it, in selection order (never empty).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The attribute.
    pub attribute: Attribute,
    /// The selected fixtures that have it, by index into `Show::elements`.
    pub having: Vec<usize>,
}

impl Row {
    /// The count shown when only part of the `total` selected fixtures
    /// have it (« 16/40 »); `None` when they all do. The inspector shows
    /// the same count, narrowed to those a move really reaches
    /// (`row_tools`, `course_rules::reach`).
    #[cfg(test)]
    #[must_use]
    pub fn coverage(&self, total: usize) -> Option<String> {
        (self.having.len() < total).then(|| format!("{}/{total}", self.having.len()))
    }

    /// The fixture whose value the row shows: the first that has it.
    #[must_use]
    pub fn first(&self) -> Option<usize> {
        self.having.first().copied()
    }
}

/// Every attribute any of `selected` has, in the inspector's order
/// (`Attribute::ALL`), each with the fixtures that have it.
#[must_use]
pub fn rows(show: &Show, selected: &[usize]) -> Vec<Row> {
    let sets: Vec<(usize, crate::fixtures::AttrSet)> = selected.iter().map(|i| (*i, show.fixture_attributes(*i))).collect();
    Attribute::ALL
        .into_iter()
        .map(|attribute| Row { attribute, having: sets.iter().filter(|(_, set)| set.has(attribute)).map(|(i, _)| *i).collect() })
        .filter(|row| !row.having.is_empty())
        .flat_map(|row| split_by_channel(show, row))
        .collect()
}

/// A row of one of the other channels (`Attribute::Extra1`…) split by what
/// that channel really is on each fixture (its GDTF name and course): the
/// same `Extra1` is a programme on one type and a blade on another, and a
/// row, its effect, its MIDI key or a palette must act on one of them
/// only. Other rows come back whole.
fn split_by_channel(show: &Show, row: Row) -> Vec<Row> {
    let Some(k) = row.attribute.extra_index() else { return vec![row] };
    let identity = |i: usize| show.real_types.of(i).map(|real| (real.extras.get(k), real.courses.get(row.attribute)));
    let mut groups: Vec<Row> = Vec::new();
    for &i in &row.having {
        match groups.iter_mut().find(|g| g.first().is_some_and(|f| identity(f) == identity(i))) {
            Some(group) => group.having.push(i),
            None => groups.push(Row { attribute: row.attribute, having: vec![i] }),
        }
    }
    groups
}

/// Gives `value` to the row's attribute on the fixtures that have it, by
/// hand: it passes over the cues until released (`model/by_hand.rs`).
pub fn set_value(show: &mut Show, row: &Row, value: f32) {
    for i in &row.having {
        show.set_by_hand(attr_setting(*i, row.attribute), Value::Number(value));
    }
}

/// Gives each fixture its own value of the row's attribute, by hand
/// (`course_rules`: named buttons on a mixed selection).
pub fn set_values(show: &mut Show, attribute: Attribute, values: &[(usize, f32)]) {
    for (i, value) in values {
        show.set_by_hand(attr_setting(*i, attribute), Value::Number(*value));
    }
}

/// Starts (`Some`) or stops a tempo effect on the row's attribute, spread
/// along the fixtures that have it only. Started, it is held by hand;
/// stopped, let go.
pub fn set_effect(show: &mut Show, row: &Row, effect: Option<AttributeEffect>, spread: f32) {
    show.set_attr_effect(&row.having, row.attribute, effect, spread);
    for i in &row.having {
        show.set_held(Setting::AttrFx(*i, row.attribute), effect.is_some());
    }
}

/// The spread of the row's effect, read back from the phase of the second
/// fixture that has it.
#[must_use]
pub fn current_spread(show: &Show, row: &Row) -> f32 {
    let Some(&second) = row.having.get(1) else { return 0.0 };
    #[allow(clippy::cast_precision_loss)] // small counts
    let count = row.having.len() as f32;
    show.live.effect(Setting::AttrFx(second, row.attribute)).map_or(0.0, |fx| fx.phase * count)
}

/// What a MIDI control drives for this row: one setting when one fixture
/// has it, otherwise the attribute on that set of fixtures (keyed by their
/// numbers, not their names). The key text is the one used before rows
/// followed the real types whenever every selected fixture has it.
#[must_use]
pub fn midi_target(show: &Show, row: &Row) -> MidiTarget {
    let attribute = row.attribute;
    if let [only] = row.having.as_slice() {
        return MidiTarget::of(attr_setting(*only, attribute));
    }
    let mut ids = row.having.clone();
    ids.sort_unstable();
    let names: Vec<&str> = row.having.iter().take(2).filter_map(|i| show.elements.get(*i)).map(|e| e.name.as_str()).collect();
    let label = format!("{}… ({}) · {}", names.join(", "), row.having.len(), attribute.label().to_lowercase());
    MidiTarget::attribute(attribute, ids, &label)
}

/// A position preset: pan on the fixtures that have pan, tilt on those
/// that have tilt, by hand, their movements stopped.
pub fn recall_position(show: &mut Show, selected: &[usize], pan: f32, tilt: f32) {
    for (attribute, value) in [(Attribute::Pan, pan), (Attribute::Tilt, tilt)] {
        let having: Vec<usize> = selected.iter().copied().filter(|i| show.has_attribute(*i, attribute)).collect();
        for i in &having {
            show.set_by_hand(Setting::Attr(*i, attribute), Value::Number(value));
        }
        set_effect(show, &Row { attribute, having }, None, 0.0);
    }
}

/// The channels softlight cannot set yet among the selected fixtures'
/// real types, each with how many of them have it, in order of first
/// appearance.
#[must_use]
pub fn other_channels(show: &Show, selected: &[usize]) -> Vec<(String, usize)> {
    let mut found: Vec<(String, usize)> = Vec::new();
    for real in selected.iter().filter_map(|i| show.real_types.of(*i)) {
        for name in &real.others {
            match found.iter_mut().find(|(n, _)| n == name) {
                Some((_, count)) => *count += 1,
                None => found.push((name.clone(), 1)),
            }
        }
    }
    found
}

/// The colour systems of the selection, each once, in selection order.
#[must_use]
pub fn color_labels(show: &Show, selected: &[usize]) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();
    for label in selected.iter().map(|i| show.color_label(*i)) {
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    labels
}

/// How many selected fixtures of the patch the colour swatches do not
/// reach in DMX (a colour wheel alone, or no colour at all).
#[must_use]
pub fn beyond_swatches(show: &Show, selected: &[usize]) -> usize {
    selected.iter().filter_map(|i| show.real_types.of(*i)).filter(|real| !real.color.takes_swatches()).count()
}

/// How many selected fixtures of the patch cannot follow the picture under
/// them in DMX yet (a colour wheel alone): they keep their own colour.
#[must_use]
pub fn beyond_picture(show: &Show, selected: &[usize]) -> usize {
    selected.iter().filter_map(|i| show.real_types.of(*i)).filter(|real| real.light.follows == Follows::Nothing).count()
}

/// How many selected fixtures of the patch take only the brightness of the
/// picture under them (a dimmer alone, a white emitter).
#[must_use]
pub fn brightness_only(show: &Show, selected: &[usize]) -> usize {
    selected.iter().filter_map(|i| show.real_types.of(*i)).filter(|real| real.light.follows == Follows::Luminance).count()
}

/// How many selected fixtures of the patch softlight cannot set the light
/// of (no dimmer, no colour, no white).
#[must_use]
pub fn without_light(show: &Show, selected: &[usize]) -> usize {
    selected.iter().filter_map(|i| show.real_types.of(*i)).filter(|real| !real.attributes.has(Attribute::Dimmer)).count()
}

/// « ce projecteur », « ces projecteurs » or « 3 des 40 projecteurs »:
/// `count` of the `total` selected, for the inspector's notes.
#[must_use]
pub fn fixtures_text(count: usize, total: usize) -> String {
    match (count, total) {
        (1, 1) => "ce projecteur".to_owned(),
        (c, t) if c == t => "ces projecteurs".to_owned(),
        (c, t) => format!("{c} des {t} projecteurs"),
    }
}

/// Narrows the selection to a model's `members` (`remove` false: only
/// them stay) or takes them out of it (`remove` true).
pub fn narrow(selection: &mut BTreeSet<usize>, members: &[usize], remove: bool) {
    if remove {
        for m in members {
            selection.remove(m);
        }
    } else {
        selection.retain(|i| members.contains(i));
    }
}

#[cfg(test)]
mod tests;
