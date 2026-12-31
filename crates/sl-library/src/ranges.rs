//! Changing what a channel does along its course, as the fixture editor
//! does it: a course is cut in ranges, each doing one thing (`Function`),
//! and a range in notches, each with its name (`NamedRange`: « Gobo 3 »).
//! As in a manual, one only says where a range begins: it goes on until
//! the next one, so nothing overlaps and nothing is left out by mistake.
//!
//! Values are those of the channel's first byte, 0 to 255, as manuals
//! write them, on 8 or 16 bits. Every function gives a new course; a place
//! that does not exist changes nothing.
//!
//! Pure functions, called by `draft.rs` and by the application's editor on
//! the window's thread.

use sl_show::fixture_type::Resolution;
use sl_show::functions::{Function, Functions, NamedRange, Range, Unit};

use crate::course::{MAX_FUNCTIONS, MAX_SETS};

/// The value of the first byte for a value of the 16-bit scale.
#[must_use]
pub const fn shown(raw: u16) -> u8 {
    raw.to_be_bytes()[0]
}

/// Where a range beginning at `value` begins on the 16-bit scale.
#[must_use]
pub fn begins(value: u8, resolution: Resolution) -> u16 {
    let value = u16::from(value);
    if resolution == Resolution::Coarse { value * 257 } else { value * 256 }
}

/// Where a range ending at `value`, this one included, ends.
#[must_use]
pub fn ends(value: u8, resolution: Resolution) -> u16 {
    let value = u16::from(value);
    if resolution == Resolution::Coarse { value * 257 } else { value * 256 + 255 }
}

/// Whether the course can be changed here: its ranges follow each other.
/// One whose ranges depend on another channel can only be read.
#[must_use]
pub fn editable(functions: &Functions) -> bool {
    let all = functions.all();
    all.iter().all(|f| f.depends_on.is_none()) && all.windows(2).all(|two| matches!(two, [a, b] if shown(a.range.to) < shown(b.range.from)))
}

/// A course of one range, from end to end.
#[must_use]
pub fn whole(attribute: &str, name: &str) -> Functions {
    Functions::new(vec![Function { name: name.to_owned(), attribute: attribute.to_owned(), range: Range::new(0, u16::MAX), default: 0, physical: None, unit: Unit::None, wheel: None, depends_on: None, sets: Vec::new() }])
}

/// Changes one range's words (its name, what it does, its speeds…), not
/// its place.
#[must_use]
pub fn with(functions: &Functions, at: usize, change: impl FnOnce(&mut Function)) -> Functions {
    let mut all = functions.all().to_vec();
    if let Some(function) = all.get_mut(at) {
        let place = function.range;
        change(function);
        function.range = place;
        function.default = place.from.max(function.default.min(place.to));
    }
    Functions::new(all)
}

/// Moves where range `at` begins; the one before it ends there. The first
/// always begins at 0.
#[must_use]
pub fn begin_at(functions: &Functions, at: usize, value: u8, resolution: Resolution) -> Functions {
    let mut all = functions.all().to_vec();
    let bounds = at.checked_sub(1).and_then(|before| Some((shown(all.get(before)?.range.from).checked_add(1)?, shown(all.get(at)?.range.to))));
    let Some((least, most)) = bounds.filter(|(least, most)| least <= most) else { return functions.clone() };
    let value = value.clamp(least, most);
    if let Some(function) = all.get_mut(at) {
        resize(function, Range::new(begins(value, resolution), function.range.to));
    }
    if let Some(before) = all.get_mut(at - 1) {
        resize(before, Range::new(before.range.from, ends(value - 1, resolution)));
    }
    Functions::new(all)
}

/// Gives a range another place, its notches cut or stretched to it.
fn resize(function: &mut Function, range: Range) {
    let old = std::mem::replace(&mut function.range, range);
    function.sets.retain(|s| s.range.to >= range.from && s.range.from <= range.to);
    for set in &mut function.sets {
        let from = if set.range.from == old.from { range.from } else { set.range.from.max(range.from) };
        let to = if set.range.to == old.to { range.to } else { set.range.to.min(range.to) };
        set.range = Range::new(from, to);
    }
    function.default = function.default.clamp(range.from, range.to);
}

/// Cuts range `at` in two: the second half is a new range doing the same
/// thing, `name`, to be described.
#[must_use]
pub fn split(functions: &Functions, at: usize, name: &str, resolution: Resolution) -> Functions {
    let mut all = functions.all().to_vec();
    if all.len() >= MAX_FUNCTIONS {
        return functions.clone();
    }
    let Some(function) = all.get_mut(at) else { return functions.clone() };
    let (from, to) = (shown(function.range.from), shown(function.range.to));
    if from >= to {
        return functions.clone();
    }
    let middle = from + (to - from) / 2 + 1;
    let whole = function.range;
    resize(function, Range::new(whole.from, ends(middle - 1, resolution)));
    let range = Range::new(begins(middle, resolution), whole.to);
    let second = Function { name: name.to_owned(), range, default: range.from, physical: None, sets: Vec::new(), ..function.clone() };
    all.insert(at + 1, second);
    Functions::new(all)
}

/// Takes range `at` away; the one before takes its place (the next, for
/// the first). The last one left takes the whole description away.
#[must_use]
pub fn remove(functions: &Functions, at: usize) -> Functions {
    let mut all = functions.all().to_vec();
    if at >= all.len() {
        return functions.clone();
    }
    let gone = all.remove(at);
    let heir = if at == 0 { all.first_mut() } else { all.get_mut(at - 1) };
    if let Some(heir) = heir {
        resize(heir, Range::new(heir.range.from.min(gone.range.from), heir.range.to.max(gone.range.to)));
    }
    Functions::new(all)
}

/// Changes a range's notches alone.
fn with_sets(functions: &Functions, at: usize, change: impl FnOnce(Range, &mut Vec<NamedRange>)) -> Functions {
    with(functions, at, |function| {
        change(function.range, &mut function.sets);
        function.sets.truncate(MAX_SETS);
    })
}

/// Adds a notch, `name`, at the end of range `at`: the whole range if it
/// has none, what is left after the last one, or half of the last one.
#[must_use]
pub fn add_notch(functions: &Functions, at: usize, name: &str, resolution: Resolution) -> Functions {
    let named = |range| NamedRange { name: name.to_owned(), range, physical: None, slot: None };
    with_sets(functions, at, |whole, sets| {
        let Some(last) = sets.last_mut() else {
            sets.push(named(whole));
            return;
        };
        let (from, to, end) = (shown(last.range.from), shown(last.range.to), shown(whole.to));
        let start = if to < end { to + 1 } else { from + (to - from) / 2 + 1 };
        if start > end || start <= from {
            return;
        }
        last.range = Range::new(last.range.from, last.range.to.min(ends(start - 1, resolution)));
        sets.push(named(Range::new(begins(start, resolution), whole.to)));
    })
}

/// Cuts range `at` in `count` equal notches, named by `name` from their
/// number (1, 2…): how most wheels are made.
#[must_use]
pub fn even_notches(functions: &Functions, at: usize, count: u8, name: impl Fn(u8) -> String, resolution: Resolution) -> Functions {
    with_sets(functions, at, |whole, sets| {
        let (from, to) = (u16::from(shown(whole.from)), u16::from(shown(whole.to)));
        let width = to - from + 1;
        let count = count.max(1).min(u8::try_from(width).unwrap_or(u8::MAX));
        let start = |n: u8| u8::try_from(from + width * u16::from(n) / u16::from(count)).unwrap_or(u8::MAX);
        *sets = (0..count)
            .map(|n| {
                let end = if n + 1 == count { whole.to } else { ends(start(n + 1) - 1, resolution) };
                NamedRange { name: name(n + 1), range: Range::new(begins(start(n), resolution).max(whole.from), end), physical: None, slot: None }
            })
            .collect();
    })
}

/// Moves where notch `notch` of range `at` begins; the one before it ends
/// there.
#[must_use]
pub fn begin_notch_at(functions: &Functions, at: usize, notch: usize, value: u8, resolution: Resolution) -> Functions {
    with_sets(functions, at, |whole, sets| {
        let before = notch.checked_sub(1).and_then(|b| sets.get(b)).map(|s| s.range);
        let Some(set) = sets.get_mut(notch) else { return };
        let least = before.map_or(Some(shown(whole.from)), |b| shown(b.from).checked_add(1));
        let most = shown(set.range.to);
        let Some(least) = least.filter(|least| *least <= most) else { return };
        let value = value.clamp(least, most);
        set.range = Range::new(begins(value, resolution).max(whole.from), set.range.to);
        if let (Some(range), Some(set)) = (before, notch.checked_sub(1).and_then(|b| sets.get_mut(b))) {
            set.range = Range::new(range.from, ends(value.saturating_sub(1), resolution));
        }
    })
}

/// Takes a notch away; the one before takes its place (the next, for the
/// first).
#[must_use]
pub fn remove_notch(functions: &Functions, at: usize, notch: usize) -> Functions {
    with_sets(functions, at, |_, sets| {
        if notch >= sets.len() {
            return;
        }
        let gone = sets.remove(notch);
        if let Some(heir) = sets.get_mut(notch.saturating_sub(1)) {
            heir.range = Range::new(heir.range.from.min(gone.range.from), heir.range.to.max(gone.range.to));
        }
    })
}

/// Changes a notch's words, not its place.
#[must_use]
pub fn with_notch(functions: &Functions, at: usize, notch: usize, change: impl FnOnce(&mut NamedRange)) -> Functions {
    with_sets(functions, at, |_, sets| {
        if let Some(set) = sets.get_mut(notch) {
            let place = set.range;
            change(set);
            set.range = place;
        }
    })
}

/// The same course on another number of bits: the values of the first byte
/// stay.
#[must_use]
pub fn rescaled(functions: &Functions, resolution: Resolution) -> Functions {
    let range = |r: Range| Range::new(begins(shown(r.from), resolution), ends(shown(r.to), resolution));
    let change = |f: &Function| Function {
        range: range(f.range),
        default: begins(shown(f.default), resolution).clamp(range(f.range).from, range(f.range).to),
        sets: f.sets.iter().map(|s| NamedRange { range: range(s.range), ..s.clone() }).collect(),
        ..f.clone()
    };
    Functions::new(functions.all().iter().map(change).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Resolution::{Coarse, Fine};

    type Seen = (String, u8, u8, Vec<(String, u8, u8)>);

    /// « 0-9 A, 10-99 B… », with the notches of each range.
    fn seen(functions: &Functions) -> Vec<Seen> {
        let sets = |f: &Function| f.sets.iter().map(|s| (s.name.clone(), shown(s.range.from), shown(s.range.to))).collect();
        functions.all().iter().map(|f| (f.name.clone(), shown(f.range.from), shown(f.range.to), sets(f))).collect()
    }

    fn cut() -> Functions {
        let one = whole("Shutter1", "Fermé");
        let two = begin_at(&split(&one, 0, "Strobe", Coarse), 1, 10, Coarse);
        begin_at(&split(&two, 1, "Ouvert", Coarse), 2, 200, Coarse)
    }

    #[test]
    fn a_range_goes_on_until_the_next_one() {
        let made = cut();
        let places: Vec<_> = seen(&made).into_iter().map(|(name, from, to, _)| (name, from, to)).collect();
        assert_eq!(places, [("Fermé".to_owned(), 0, 9), ("Strobe".to_owned(), 10, 199), ("Ouvert".to_owned(), 200, 255)]);
        assert_eq!((made.all()[1].range, made.all()[2].range.to), (Range::new(10 * 257, 199 * 257), u16::MAX));
        assert!(editable(&made));
        // Never past its neighbours, never empty.
        assert_eq!(seen(&begin_at(&made, 1, 0, Coarse))[1].1, 1);
        assert_eq!(seen(&begin_at(&made, 1, 250, Coarse))[1].1, 199);
        assert_eq!(begin_at(&made, 0, 50, Coarse), made, "the first begins at 0");
        assert_eq!(begin_at(&made, 9, 50, Coarse), made);
    }

    #[test]
    fn a_range_taken_away_leaves_no_hole() {
        let made = cut();
        assert_eq!(seen(&remove(&made, 1)).iter().map(|(_, a, b, _)| (*a, *b)).collect::<Vec<_>>(), [(0, 199), (200, 255)]);
        assert_eq!(seen(&remove(&made, 0)).iter().map(|(_, a, b, _)| (*a, *b)).collect::<Vec<_>>(), [(0, 199), (200, 255)]);
        assert!(remove(&whole("Dimmer", ""), 0).is_empty());
    }

    #[test]
    fn notches_stay_in_their_range() {
        let made = even_notches(&cut(), 1, 4, |n| format!("Vitesse {n}"), Coarse);
        let notches = |f: &Functions| seen(f)[1].3.iter().map(|(_, a, b)| (*a, *b)).collect::<Vec<_>>();
        assert_eq!(notches(&made), [(10, 56), (57, 104), (105, 151), (152, 199)]);
        assert_eq!(notches(&begin_at(&made, 1, 60, Coarse)), [(60, 104), (105, 151), (152, 199)], "one is gone");
        assert_eq!(notches(&begin_at(&made, 2, 180, Coarse)).last(), Some(&(152, 179)));
        assert_eq!(notches(&begin_at(&made, 2, 220, Coarse)).last(), Some(&(152, 219)), "the last notch goes with its range");
        assert_eq!(notches(&begin_notch_at(&made, 1, 1, 80, Coarse))[..2], [(10, 79), (80, 104)]);
        assert_eq!(notches(&remove_notch(&made, 1, 0))[0], (10, 104));
        assert_eq!(notches(&add_notch(&made, 1, "Fin", Coarse))[3..], [(152, 175), (176, 199)]);
        assert_eq!(seen(&add_notch(&cut(), 0, "Noir", Coarse))[0].3, [("Noir".to_owned(), 0, 9)]);
        assert_eq!(seen(&with_notch(&made, 1, 2, |s| s.name = "Vite".to_owned()))[1].3[2], ("Vite".to_owned(), 105, 151));
    }

    #[test]
    fn a_narrow_range_is_not_cut_further() {
        let narrow = begin_at(&split(&whole("Dimmer", "A"), 0, "B", Coarse), 1, 1, Coarse);
        assert_eq!(split(&narrow, 0, "C", Coarse), narrow);
        let one = add_notch(&narrow, 0, "seul", Coarse);
        assert_eq!(add_notch(&one, 0, "de trop", Coarse), one);
        assert_eq!(seen(&even_notches(&narrow, 0, 9, |n| n.to_string(), Coarse))[0].3.len(), 1);
    }

    #[test]
    fn sixteen_bits_keep_the_manual_s_values() {
        let fine = rescaled(&cut(), Fine);
        assert_eq!(seen(&fine), seen(&cut()));
        assert_eq!(fine.all()[1].range, Range::new(10 * 256, 199 * 256 + 255));
        assert_eq!((fine.all()[0].range.from, fine.all()[2].range.to), (0, u16::MAX));
        assert_eq!(rescaled(&fine, Coarse), cut());
        assert!(editable(&fine));
    }

    #[test]
    fn a_course_that_depends_on_another_channel_is_only_read() {
        let mut all = cut().all().to_vec();
        all[1].range = Range::new(5 * 257, 199 * 257);
        assert!(!editable(&Functions::new(all)), "two ranges overlap");
        let tied = with(&cut(), 0, |f| f.depends_on = Some("Head_Gobo1".to_owned()));
        assert!(!editable(&tied));
    }
}
