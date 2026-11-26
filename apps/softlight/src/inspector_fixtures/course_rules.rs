//! What a click on a named button does to a (mixed) selection, as pure
//! functions tested without a window: each fixture of the row takes the
//! value of its own channel that matches what was clicked (the same named
//! range, the same function, the same flashes per second, the same way of
//! turning), worked out from its own GDTF course. A fixture whose channel
//! has no such thing is left alone; one whose type has no course at all
//! too. So « Gobo 3 » on a mixed selection gives each model its own
//! « Gobo 3 », and « Strobe 10 Hz » each model its own 10 Hz, brought to
//! what it can do.
//!
//! Called by the inspector's named rows (`course.rs`) on the user's
//! actions, and by the palettes, on the window's thread. Each returns the
//! values to give, by fixture; `rules::set_values` gives them by hand.

use sl_show::functions::Function;

use super::rules::Row;
use crate::fixtures::Attribute;
use crate::model::Show;
use crate::real_types::courses::{Course, Way, unit};

/// Values to give, by fixture (index into `Show::elements`), 0..1.
pub type Values = Vec<(usize, f32)>;

/// A fixture's course for an attribute, when its type describes one.
#[must_use]
pub fn course_of(show: &Show, index: usize, attribute: Attribute) -> Option<&Course> {
    show.real_types.of(index)?.courses.get(attribute)
}

/// For each fixture of the row with a course, `pick`'s value from it.
fn each(show: &Show, row: &Row, pick: impl Fn(&Course) -> Option<f32>) -> Values {
    row.having.iter().filter_map(|i| Some((*i, pick(course_of(show, *i, row.attribute)?)?))).collect()
}

/// The function of a course named `name`.
fn function_named<'a>(course: &'a Course, name: &str) -> Option<&'a Function> {
    course.functions.all().iter().find(|f| f.name == name)
}

/// The function of a course that matches `like` (another model's): the
/// one of the same name, else the first doing the same thing (same GDTF
/// attribute and unit), so « Zoom » and « Zoom 1 » move together.
fn matching<'a>(course: &'a Course, like: &Function) -> Option<&'a Function> {
    function_named(course, &like.name).or_else(|| course.functions.all().iter().find(|f| f.attribute == like.attribute && f.unit == like.unit))
}

/// How many fixtures of the row a move within `like` reaches: those with a
/// matching function, and those whose channel is not described (they
/// follow the first). For the count shown on the line.
#[must_use]
pub fn reach(show: &Show, row: &Row, like: &Function) -> usize {
    row.having.iter().filter(|i| course_of(show, **i, row.attribute).is_none_or(|c| matching(c, like).is_some())).count()
}

/// A click on the named range `set` of the function `function`: each
/// fixture goes to the middle of its own range of that name, in its
/// function of that name if it has one, else in any function.
#[must_use]
pub fn named_range(show: &Show, row: &Row, function: &str, set: &str) -> Values {
    each(show, row, |course| {
        let in_named = function_named(course, function).and_then(|f| f.sets.iter().find(|s| s.name == set));
        let anywhere = || course.functions.all().iter().flat_map(|f| &f.sets).find(|s| s.name == set);
        in_named.or_else(anywhere).map(|s| unit(s.range.middle()))
    })
}

/// A function chosen in the row's menu: each fixture goes to its own
/// matching function (`matching`), at the function's default value when it lies
/// in it, else at its middle.
#[must_use]
pub fn function(show: &Show, row: &Row, like: &Function) -> Values {
    each(show, row, |course| {
        let f = matching(course, like)?;
        Some(unit(if f.range.contains(f.default) { f.default } else { f.range.middle() }))
    })
}

/// Where a value goes within a function.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Within {
    /// A physical value in the function's unit (degrees, flashes per
    /// second…): each fixture converts it with its own course.
    Physical(f32),
    /// A part of the function's range, 0 at its start, 1 at its end.
    Fraction(f32),
}

/// A move within the function `like` (the first fixture's): each fixture's
/// own matching function (`matching`), at the same physical value (or the
/// same part of its range when it has no physical course).
/// A fixture whose type does not describe the channel (a built-in type, a
/// type saved before named ranges) takes the first fixture's value, as a
/// plain slider gives it.
#[must_use]
pub fn within(show: &Show, row: &Row, like: &Function, at: Within) -> Values {
    let mut values = each(show, row, |course| {
        let f = matching(course, like)?;
        let raw = match at {
            Within::Physical(value) => f.raw_for(value).unwrap_or_else(|| f.range.middle()),
            Within::Fraction(fraction) => f.range.at(fraction),
        };
        Some(unit(raw))
    });
    if let Some(&(_, first)) = values.first() {
        values.extend(row.having.iter().filter(|i| course_of(show, **i, row.attribute).is_none()).map(|i| (*i, first)));
    }
    values
}

/// What the shutter buttons ask.
#[derive(Debug, Clone, PartialEq)]
pub enum ShutterChoice {
    /// « Fermé ».
    Closed,
    /// « Ouvert ».
    Open,
    /// « Strobe » at this many flashes per second.
    Strobe(f32),
    /// Another mode of the fixture (pulse, random…), by its function's
    /// name.
    Other(String),
}

/// A shutter choice: each fixture's own closed or open value, or its own
/// strobe at the flashes per second asked (brought to what it can do).
#[must_use]
pub fn shutter(show: &Show, row: &Row, choice: &ShutterChoice) -> Values {
    each(show, row, |course| {
        let parts = course.shutter.as_ref()?;
        match choice {
            ShutterChoice::Closed => parts.closed_value(),
            ShutterChoice::Open => parts.open_value(),
            ShutterChoice::Strobe(hz) => parts.strobe_value(course, *hz),
            ShutterChoice::Other(name) => function_named(course, name).map(|f| unit(f.range.middle())),
        }
    })
}

/// A rotation choice: each fixture's own stop, or its own way of turning
/// at the speed asked (0 slow, 1 fast).
#[must_use]
pub fn rotation(show: &Show, row: &Row, way: Way, speed: f32) -> Values {
    each(show, row, |course| course.rotation?.value(way, speed))
}

#[cfg(test)]
mod tests;
