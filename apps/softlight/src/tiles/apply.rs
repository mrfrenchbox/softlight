//! What a tile gives each fixture it reaches, as pure rules tested without
//! a window: only fixtures that can do it, each in its own way, read from
//! its own type (`course_rules`: the same named range, the same way of
//! turning, the same flashes per second brought to what it can do).
//! A fixture « hors patch » takes plain values (it only colours and moves
//! the plan). And whether a tile is active: the live state already holds
//! what it gives.
//!
//! Called by the Palettes panel on a click and to draw each tile's badge,
//! on the window's thread.

use std::collections::HashSet;

use sl_show::Attribute as Real;
use sl_show::functions::Function;

use super::aim::{self, Head, Rig};
use super::moves;
use super::{Action, Change, Choices, PrismRole, ZoomRole, colors, sets};
use crate::fixtures::Attribute;
use crate::inspector_fixtures::course_rules::{self, ShutterChoice};
use crate::inspector_fixtures::rules::Row;
use crate::model::{Show, attr_setting};
use crate::real_types::courses::{Course, unit};
use crate::state::{Setting, Value};

/// Two values closer than this are the same (half a DMX step).
const SAME: f32 = 0.5 / 255.0;
/// The axes a head turns.
const AXES: [Attribute; 2] = [Attribute::Pan, Attribute::Tilt];

/// The changes a tile makes on `targets` (in group order).
#[must_use]
pub fn changes(show: &Show, targets: &[usize], action: &Action, choices: Choices) -> Vec<Change> {
    let set = |values: Vec<(Setting, Value)>| values.into_iter().map(|(s, v)| (s, Some(v))).collect();
    match action {
        Action::Mix(rgb) => set(targets.iter().filter(|i| colors::takes_color(show, **i)).flat_map(|i| colors::color_on(show, *i, *rgb)).collect()),
        Action::Named { attribute, function, range, color, source } => set(named(show, targets, *attribute, (function, range), *color, *source)),
        Action::Rotate(attribute, way, speed) => numbers(*attribute, course_rules::rotation(show, &row(show, targets, *attribute), *way, *speed)),
        Action::Shutter(choice) => numbers(Attribute::Strobe, shutter(show, targets, choice)),
        Action::Prism(role) => set(prism(show, targets, *role)),
        Action::Frost(on) => numbers(Attribute::Frost, each(show, targets, Attribute::Frost, |c| Some(frost(c, *on)), if *on { 1.0 } else { 0.0 })),
        Action::Zoom(role) => numbers(Attribute::Zoom, each(show, targets, Attribute::Zoom, |c| zoom(c, *role).or(Some(zoom_plain(*role))), zoom_plain(*role))),
        Action::Program { channel, function, range, source } => set(program(show, targets, channel, (function, range), *source)),
        Action::Intensity(level) => targets.iter().filter(|i| show.has_attribute(**i, Attribute::Dimmer)).map(|i| (Setting::FixtureIntensity(*i), Some(Value::Number(*level)))).collect(),
        Action::Position(look) => numbers_by_setting(position(show, targets, *look, choices)),
        Action::Move(pattern) => movement(show, targets, *pattern, choices.shape()),
        Action::Palette(j) => show.palettes.get(*j).map_or_else(Vec::new, |p| set(crate::fixture_palettes::apply(show, targets, p))),
    }
}

/// Whether the live state already holds every change (`None`: no effect
/// there). A movement counts by its waves alone, whatever its size or
/// speed.
#[must_use]
pub fn is_active(show: &Show, changes: &[Change]) -> bool {
    !changes.is_empty()
        && changes.iter().all(|(setting, value)| match value {
            Some(value) => show.live.get(*setting).is_some_and(|live| same(live, value)),
            None => show.live.effect(*setting).is_none_or(|fx| fx.size <= 0.0),
        })
}

/// Stopping every movement of pan and tilt on `targets`, whether the
/// live state or a running cue plays it.
#[must_use]
pub fn stop_moves(show: &Show, targets: &[usize]) -> Vec<Change> {
    targets.iter().flat_map(|i| AXES.map(|a| Setting::AttrFx(*i, a))).filter(|s| show.live.effect(*s).or_else(|| show.output.effect(*s)).is_some_and(|fx| fx.size > 0.0)).map(|s| (s, None)).collect()
}

/// Whether two values are the same for a badge.
fn same(live: &Value, given: &Value) -> bool {
    match (live, given) {
        (Value::Number(a), Value::Number(b)) => (a - b).abs() < SAME,
        (Value::Effect(a), Value::Effect(b)) => a.wave == b.wave && a.size > 0.0,
        (a, b) => a == b,
    }
}

/// The targets that have `attribute`, as an inspector row.
fn row(show: &Show, targets: &[usize], attribute: Attribute) -> Row {
    Row { attribute, having: targets.iter().copied().filter(|i| show.has_attribute(*i, attribute)).collect() }
}

/// Values of one attribute as changes.
fn numbers(attribute: Attribute, values: course_rules::Values) -> Vec<Change> {
    values.into_iter().map(|(i, v)| (attr_setting(i, attribute), Some(Value::Number(v)))).collect()
}

/// Values by setting as changes.
fn numbers_by_setting(values: Vec<(Setting, f32)>) -> Vec<Change> {
    values.into_iter().map(|(s, v)| (s, Some(Value::Number(v)))).collect()
}

/// For each target with `attribute`: `pick` from its course, or `plain`
/// when its type does not describe the channel (or it is « hors patch »).
fn each(show: &Show, targets: &[usize], attribute: Attribute, pick: impl Fn(&Course) -> Option<f32>, plain: f32) -> course_rules::Values {
    row(show, targets, attribute)
        .having
        .into_iter()
        .filter_map(|i| match show.real_types.of(i).and_then(|real| real.courses.get(attribute)) {
            Some(course) => Some((i, pick(course)?)),
            None => Some((i, plain)),
        })
        .collect()
}

/// A named range: each fixture's own of that name; for a colour slot,
/// fixtures without it show its colour their own way.
fn named(show: &Show, targets: &[usize], attribute: Attribute, names: (&str, &str), color: Option<[u8; 3]>, source: (usize, f32)) -> Vec<(Setting, Value)> {
    let mut settings: Vec<(Setting, Value)> = Vec::new();
    let mut reached: HashSet<usize> = HashSet::new();
    for &i in targets {
        let Some(value) = range_value(show, i, attribute, names, source) else { continue };
        reached.insert(i);
        settings.push((attr_setting(i, attribute), Value::Number(value)));
        if attribute == Attribute::ColorWheel
            && let Some(rgb) = own_slot_color(show, i, value)
        {
            settings.push((Setting::FixtureColor(i), Value::Color(egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]))));
        }
    }
    if let Some(rgb) = color.filter(|_| attribute == Attribute::ColorWheel) {
        let others = targets.iter().filter(|i| !reached.contains(*i) && colors::takes_color(show, **i));
        settings.extend(others.flat_map(|i| colors::color_on(show, *i, rgb)));
    }
    settings
}

/// The value of a named range on fixture `index`'s channel for
/// `attribute`: on the tile's own type, its value there; on another, its
/// own range of that name (in its function of that name if it has one,
/// else in the first function holding it), only when the name is unique
/// in that function — two « Arrêt » in one function cannot be told apart.
fn range_value(show: &Show, index: usize, attribute: Attribute, (function, range): (&str, &str), (slot, value): (usize, f32)) -> Option<f32> {
    let course = show.real_types.of(index)?.courses.get(attribute)?;
    if show.real_types.slot(index) == Some(slot) {
        return Some(value);
    }
    let functions = course.functions.all();
    let set = functions.iter().find(|f| f.name == function).and_then(|f| unique_set(f, range)).or_else(|| functions.iter().find_map(|f| unique_set(f, range)))?;
    Some(unit(set.range.middle()))
}

/// The named range `name` of a function, when no other has that name.
fn unique_set<'a>(function: &'a Function, name: &str) -> Option<&'a sl_show::functions::NamedRange> {
    let mut same = function.sets.iter().filter(|s| s.name == name);
    let first = same.next()?;
    same.next().is_none().then_some(first)
}

/// The colour of the wheel slot a fixture's colour wheel is on at `value`:
/// an open slot is white.
fn own_slot_color(show: &Show, index: usize, value: f32) -> Option<[u8; 3]> {
    let course = show.real_types.of(index)?.courses.get(Attribute::ColorWheel)?;
    let raw = crate::real_types::courses::raw(value);
    let (_, function) = course.functions.at(raw)?;
    let set = function.set_at(raw)?;
    let slot = course.wheel(function)?.slots.get(usize::from(set.slot?))?;
    slot.color.or_else(|| super::catalog::says_open(&set.name).then_some([255, 255, 255]))
}

/// The shutter: each fixture's own, from its course; « hors patch », the
/// plan's strobe (0 steady, else 2 to 20 flashes per second).
fn shutter(show: &Show, targets: &[usize], choice: &ShutterChoice) -> course_rules::Values {
    let row = row(show, targets, Attribute::Strobe);
    let mut values = course_rules::shutter(show, &row, choice);
    let plain = match choice {
        ShutterChoice::Open => Some(0.0),
        ShutterChoice::Strobe(hz) => Some(((hz - 2.0) / 18.0).clamp(0.05, 1.0)),
        ShutterChoice::Closed | ShutterChoice::Other(_) => None,
    };
    if let Some(plain) = plain {
        values.extend(row.having.iter().filter(|i| show.real_types.of(**i).is_none()).map(|i| (*i, plain)));
    }
    values
}

/// Whether a name says « no », « open », « off » (no prism, no frost).
fn says_off(name: &str) -> bool {
    let name = name.to_lowercase();
    ["sans", "no ", "off", "open", "ouvert", "aucun", "none"].iter().any(|w| name.contains(w)) || name == "no"
}

/// Whether a function turns (by its GDTF attribute or its unit).
fn turns(function: &Function) -> bool {
    function.attribute.contains("Rot") || function.unit == sl_show::functions::Unit::AngularSpeed
}

/// The prism: each fixture its own « off », « in » or « turning »
/// function; a fixture whose prism channel does not turn but has a prism
/// rotation turns that one.
fn prism(show: &Show, targets: &[usize], role: PrismRole) -> Vec<(Setting, Value)> {
    let plain = match role {
        PrismRole::Off => 0.0,
        PrismRole::On => 0.5,
        PrismRole::Turning => 1.0,
    };
    let mut settings = Vec::new();
    for (i, value) in each(show, targets, Attribute::Prism, |c| prism_value(c, role), plain) {
        settings.push((attr_setting(i, Attribute::Prism), Value::Number(value)));
        let rotation = show.real_types.of(i).and_then(|r| r.courses.get(Attribute::PrismRotation)?.rotation);
        let turning = show.real_types.of(i).and_then(|r| r.courses.get(Attribute::Prism)).is_some_and(|c| c.functions.all().iter().any(turns));
        if let Some(rotation) = rotation.filter(|_| !turning) {
            let (way, speed) = if role == PrismRole::Turning { (crate::real_types::courses::Way::Right, 0.5) } else { (crate::real_types::courses::Way::Stop, 0.0) };
            if let Some(v) = rotation.value(way, speed) {
                settings.push((attr_setting(i, Attribute::PrismRotation), Value::Number(v)));
            }
        }
    }
    settings
}

/// A prism course's value for `role`.
fn prism_value(course: &Course, role: PrismRole) -> Option<f32> {
    let functions = course.functions.all();
    let off = functions.iter().find(|f| says_off(&f.name)).map_or(course.home, |f| f.range.middle());
    let off_function = course.functions.at(off).map(|(k, _)| k);
    let on = functions.iter().enumerate().find(|(k, f)| Some(*k) != off_function && !turns(f)).map(|(_, f)| f);
    let raw = match role {
        PrismRole::Off => off,
        PrismRole::On => on.map(|f| f.sets.first().map_or_else(|| f.range.middle(), |s| s.range.middle()))?,
        PrismRole::Turning => functions.iter().find(|f| turns(f)).or(on).map(|f| f.range.middle())?,
    };
    Some(unit(raw))
}

/// The frost: its « off » (named so, else its resting value), or in.
fn frost(course: &Course, on: bool) -> f32 {
    let functions = course.functions.all();
    let off = functions.iter().find(|f| says_off(&f.name)).map_or(course.home, |f| f.range.middle());
    if !on {
        return unit(off);
    }
    let off_function = course.functions.at(off).map(|(k, _)| k);
    let in_beam = functions.iter().enumerate().rev().find(|(k, _)| Some(*k) != off_function).map(|(_, f)| f.range.middle());
    unit(in_beam.unwrap_or(u16::MAX))
}

/// The zoom from its course's angles; `None` when the file gives none.
fn zoom(course: &Course, role: ZoomRole) -> Option<f32> {
    let function = course.functions.all().iter().find(|f| f.physical.is_some_and(|s| !s.flat()))?;
    let span = function.physical?;
    let (narrow, wide) = (span.from.min(span.to), span.from.max(span.to));
    let angle = match role {
        ZoomRole::Narrow => narrow,
        ZoomRole::Middle => (narrow + wide) * 0.5,
        ZoomRole::Wide => wide,
    };
    function.raw_for(angle).map(unit)
}

/// The zoom of a fixture whose file says no angle: the channel's low end
/// is taken as narrow (the usual way).
const fn zoom_plain(role: ZoomRole) -> f32 {
    match role {
        ZoomRole::Narrow => 0.0,
        ZoomRole::Middle => 0.5,
        ZoomRole::Wide => 1.0,
    }
}

/// A programme: on each fixture whose type has that channel, its own range
/// of that name.
fn program(show: &Show, targets: &[usize], channel: &str, names: (&str, &str), source: (usize, f32)) -> Vec<(Setting, Value)> {
    let mut settings = Vec::new();
    for &i in targets {
        let Some(real) = show.real_types.of(i) else { continue };
        let Some(k) = real.extras.iter().position(|e| matches!(e, Real::Other(n) if n == channel)) else { continue };
        let Some(&attribute) = Attribute::EXTRAS.get(k) else { continue };
        if let Some(value) = range_value(show, i, attribute, names, source) {
            settings.push((attr_setting(i, attribute), Value::Number(value)));
        }
    }
    settings
}

/// The targets that turn (pan or tilt), split by group.
fn heads(show: &Show, targets: &[usize]) -> Vec<Vec<usize>> {
    let turning: Vec<usize> = targets.iter().copied().filter(|i| AXES.iter().any(|a| show.has_attribute(*i, *a))).collect();
    sets(show, &turning)
}

/// A ready position: each group aimed from where its heads are.
fn position(show: &Show, targets: &[usize], look: aim::Look, choices: Choices) -> Vec<(Setting, f32)> {
    aimed(show, targets, choices, |rig, heads| aim::aim(look, rig, heads))
}

/// Every target that turns, its beam on `point` of the stage's floor
/// (metres on the plan).
pub fn aim_at(show: &Show, targets: &[usize], point: egui::Pos2, choices: Choices) -> Vec<Change> {
    numbers_by_setting(aimed(show, targets, choices, |rig, heads| aim::aim_at(point, rig, heads)))
}

/// Pan and tilt of each group's heads, as `aim` gives them for its heads
/// where they are.
fn aimed(show: &Show, targets: &[usize], choices: Choices, aim: impl Fn(Rig, &[Head]) -> Vec<(f32, f32)>) -> Vec<(Setting, f32)> {
    let rig = Rig { width: show.stage.width(), depth: show.stage.depth(), floor: choices.floor, pan_reversed: choices.pan_reversed, tilt_reversed: choices.tilt_reversed };
    let mut values = Vec::new();
    for set in heads(show, targets) {
        let group: Vec<Head> = set
            .iter()
            .map(|i| {
                let limits = show.motion_limits(*i);
                // Where the head is now, as the live state sets it.
                let now = |a: Attribute| show.live.number(Setting::Attr(*i, a), show.attr_default(*i, a));
                Head { at: show.elements.get(*i).map_or(egui::Pos2::ZERO, |e| e.pos), pan_degrees: limits.pan.degrees, tilt_degrees: limits.tilt.degrees, now: (now(Attribute::Pan), now(Attribute::Tilt)) }
            })
            .collect();
        for (i, (pan, tilt)) in set.iter().zip(aim(rig, &group)) {
            values.extend(AXES.iter().zip([pan, tilt]).filter(|(a, _)| show.has_attribute(*i, **a)).map(|(a, v)| (Setting::Attr(*i, *a), v)));
        }
    }
    values
}

/// A movement: each group's heads, spread along its order; an axis the
/// movement leaves still has its movement stopped.
fn movement(show: &Show, targets: &[usize], pattern: moves::Pattern, shape: moves::Shape) -> Vec<Change> {
    let mut changes = Vec::new();
    for set in heads(show, targets) {
        for (k, i) in set.iter().enumerate() {
            let limits = show.motion_limits(*i);
            let effects = moves::effects(pattern, shape, (k, set.len()), [limits.pan.degrees, limits.tilt.degrees]);
            for (attribute, effect) in AXES.iter().zip(effects).filter(|(a, _)| show.has_attribute(*i, **a)) {
                let setting = Setting::AttrFx(*i, *attribute);
                match effect {
                    Some(fx) => changes.push((setting, Some(Value::Effect(fx)))),
                    None if show.live.effect(setting).is_some() => changes.push((setting, None)),
                    None => {}
                }
            }
        }
    }
    changes
}
