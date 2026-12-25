//! What a gamepad does to the show: the sticks turn the selected heads at
//! a speed that follows the push (rate control: a stick let go leaves them
//! where they are), the triggers move their intensity or zoom the same
//! way, a button steps the selection through the groups (or the fixtures
//! of one), and « Revenir à la scène » lets the selection go.
//!
//! Everything is set as a controller does (`Show::set_from_controller`):
//! held by hand over the cues, never a step of the undo history. Pure
//! rules on the show, called by the tick that applies gamepad input
//! (`pads.rs`), under the application's lock.

use std::collections::BTreeSet;

use crate::fixtures::Attribute;
use crate::joystick;
use crate::model::{Focus, Kind, Show, attr_setting, fixture_of};
use crate::state::{Setting, Value};

/// A stick pushed fully turns at this part of the slowest selected motor.
pub const STICK_SHARE: f32 = 0.5;
/// A trigger pressed fully moves the intensity this much a second.
pub const INTENSITY_PER_SECOND: f32 = 0.8;
/// … and the zoom this much a second (modifier held).
pub const ZOOM_PER_SECOND: f32 = 0.5;

/// The selected heads turned by the sticks: `sticks` is each stick pushed
/// (`[across, up]`, past its dead zone) with whether it is the fine one,
/// for `seconds`. Returns whether anything moved.
pub fn turn(show: &mut Show, sticks: &[([f32; 2], bool)], seconds: f32) -> bool {
    if sticks.iter().all(|(s, _)| s == &[0.0, 0.0]) {
        return false;
    }
    let heads = joystick::heads(show, &show.selection_in_order());
    let speeds = joystick::slowest(&heads);
    let mut delta = [0.0, 0.0];
    for (stick, fine) in sticks {
        let share = if *fine { STICK_SHARE * joystick::FINE } else { STICK_SHARE };
        let [pan, tilt] = joystick::stick_step(*stick, speeds, share, seconds);
        delta = [delta[0] + pan, delta[1] + tilt];
    }
    let moves = joystick::relative(&heads, delta);
    joystick::set_from_controller(show, &moves);
    !moves.is_empty()
}

/// The selection's intensity (or zoom, `zoom`) moved by `amount` of a
/// full trigger (−1..1, down negative) for `seconds`.
pub fn nudge(show: &mut Show, amount: f32, zoom: bool, seconds: f32) {
    let (attribute, rate) = if zoom { (Attribute::Zoom, ZOOM_PER_SECOND) } else { (Attribute::Dimmer, INTENSITY_PER_SECOND) };
    let change = amount * rate * seconds;
    if !change.is_finite() || change == 0.0 {
        return;
    }
    for fixture in show.selection_in_order() {
        if !show.has_attribute(fixture, attribute) {
            continue;
        }
        let setting = attr_setting(fixture, attribute);
        let now = show.base_number(setting).unwrap_or_else(|| show.attr_default(fixture, attribute));
        let next = (now + change).clamp(0.0, 1.0);
        if (next - now).abs() > f32::EPSILON {
            show.set_from_controller(setting, Value::Number(next));
        }
    }
}

/// The selection's fixtures that have a dimmer: what a Flash lights.
#[must_use]
pub fn flash_target(show: &Show) -> Option<crate::midi::Drives> {
    let fixtures: Vec<usize> = show.selection_in_order().into_iter().filter(|i| show.has_attribute(*i, Attribute::Dimmer)).collect();
    (!fixtures.is_empty()).then_some(crate::midi::Drives::Attribute { attribute: Attribute::Dimmer, fixtures })
}

/// The next (`forward`) or previous group that has fixtures, or with
/// `one_by_one` the next fixture of the selection's group: selected, and
/// named for the status bar.
pub fn cycle(show: &mut Show, forward: bool, one_by_one: bool) -> Option<String> {
    if one_by_one {
        let list = fixtures_around(show);
        let current = match show.selection.iter().collect::<Vec<_>>().as_slice() {
            [only] => list.iter().position(|i| i == *only),
            _ => None,
        };
        let next = *list.get(step_in(current, list.len(), forward)?)?;
        show.selection = BTreeSet::from([next]);
        show.focus = Focus::Fixtures;
        return show.elements.get(next).map(|e| format!("Sélection : {}", e.name));
    }
    let groups: Vec<usize> = (0..show.groups.len()).filter(|g| show.group_members(*g).next().is_some()).collect();
    let current = groups.iter().position(|g| show.group_members(*g).collect::<BTreeSet<_>>() == show.selection);
    let next = *groups.get(step_in(current, groups.len(), forward)?)?;
    show.select_group(next);
    show.groups.get(next).map(|g| format!("Sélection : groupe « {} »", g.name))
}

/// The place after (or before) `current` among `count`, going round; the
/// first (or last) from nowhere.
const fn step_in(current: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (current, forward) {
        (Some(i), true) => (i + 1) % count,
        (Some(i), false) => (i + count - 1) % count,
        (None, true) => 0,
        (None, false) => count - 1,
    })
}

/// The fixtures L1 and R1 step through one by one: those of the group the
/// first selected fixture belongs to (its own group first), else every
/// moving head.
fn fixtures_around(show: &Show) -> Vec<usize> {
    let first = show.selection_in_order().first().copied();
    let own = first.and_then(|f| show.elements.get(f)?.group).filter(|g| first.is_some_and(|f| show.group_members(*g).any(|m| m == f)));
    let any = || first.and_then(|f| (0..show.groups.len()).find(|g| show.group_members(*g).any(|m| m == f)));
    match own.or_else(any) {
        Some(group) => show.group_members(group).collect(),
        None => show.kind_members(Kind::MovingHead).collect(),
    }
}

/// « Revenir à la scène » for the selected fixtures, as a controller does
/// it: what it changed is playing's, never a step of the undo history.
pub fn revert(show: &mut Show) {
    let selection = show.selection.clone();
    revert_these(show, &selection);
}

/// The same for `fixtures` (the phone remote's own choice): the selection
/// on screen stays as it is.
pub fn revert_these(show: &mut Show, fixtures: &BTreeSet<usize>) {
    // Nothing selected means every fixture to `revert_selection`.
    if fixtures.is_empty() {
        return;
    }
    let concerned = |s: &Setting| fixture_of(*s).is_some_and(|f| fixtures.contains(&f));
    let mut touched: BTreeSet<Setting> = show.live.iter().map(|(s, _)| *s).filter(concerned).collect();
    touched.extend(show.held().iter().copied().filter(concerned));
    let focus = std::mem::replace(&mut show.focus, Focus::Fixtures);
    let selection = std::mem::replace(&mut show.selection, fixtures.clone());
    show.revert_selection();
    (show.focus, show.selection) = (focus, selection);
    touched.extend(show.live.iter().map(|(s, _)| *s).filter(concerned));
    for setting in touched {
        show.note_from_controller(setting);
    }
}

#[cfg(test)]
mod tests;
