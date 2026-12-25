//! From the closed lines of one SVG path to shapes with their holes: which
//! lines go around something drawn, which ones cut a hole in it, by the
//! path's own fill rule. A frame, the letter « O », a wall and its door are
//! one path with two lines: one surface with a cut-out, not two surfaces.
//!
//! Pure; called by `svg::collect` for every path of a document being read,
//! without the application's lock.

use egui::{Pos2, Rect};

use crate::surfaces::point_in_polygon;

/// Points of a line looked at to say whether it is inside another one: the
/// lines may touch, so one point alone could be on the edge.
const LOOKED_AT: usize = 16;
/// Most lines of one path compared with each other (the time grows with
/// their square); the ones after are left out.
pub const MAX_RINGS: usize = 512;

/// What a path's fill rule says of a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Inside when an odd number of lines go around it.
    EvenOdd,
    /// Inside unless the lines around it turn as often one way as the other.
    NonZero,
}

/// One shape of a drawing: its outline, and the holes in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outline {
    pub outer: Vec<Pos2>,
    pub holes: Vec<Vec<Pos2>>,
}

/// One closed line, and what its place is found from.
struct Ring {
    points: Vec<Pos2>,
    bounds: Rect,
    /// Its area, signed by the way it turns.
    area: f32,
}

impl Ring {
    fn new(points: Vec<Pos2>) -> Self {
        let bounds = Rect::from_points(&points);
        let area = signed_area(&points);
        Self { points, bounds, area }
    }

    /// Whether `other` is inside this line: most of its points are.
    fn goes_around(&self, other: &Self) -> bool {
        if !self.bounds.expand(1e-3).contains_rect(other.bounds) || self.area.abs() <= other.area.abs() {
            return false;
        }
        let step = other.points.len().div_ceil(LOOKED_AT).max(1);
        let looked: Vec<bool> = other.points.iter().step_by(step).map(|p| point_in_polygon(&self.points, *p)).collect();
        looked.iter().filter(|inside| **inside).count() * 2 > looked.len()
    }

    /// Its turn for the non-zero rule.
    fn turn(&self) -> i32 {
        if self.area < 0.0 { -1 } else { 1 }
    }
}

/// The shapes drawn by the closed lines of one path, in the path's order,
/// and how many lines were left out beyond `MAX_RINGS`. A line that bounds
/// nothing (inside a filled part, turning the same way) is dropped: it is
/// not seen in the drawing either.
pub fn shapes(mut lines: Vec<Vec<Pos2>>, rule: Rule) -> (Vec<Outline>, usize) {
    let left_out = lines.len().saturating_sub(MAX_RINGS);
    lines.truncate(MAX_RINGS);
    let rings: Vec<Ring> = lines.into_iter().map(Ring::new).collect();
    let around: Vec<Vec<usize>> = rings.iter().enumerate().map(|(i, ring)| (0..rings.len()).filter(|j| *j != i && rings[*j].goes_around(ring)).collect()).collect();
    let filled = |lines: &mut dyn Iterator<Item = usize>| match rule {
        Rule::EvenOdd => lines.count() % 2 == 1,
        Rule::NonZero => lines.map(|i| rings[i].turn()).sum::<i32>() != 0,
    };
    let sides = |i: usize| (filled(&mut around[i].iter().copied()), filled(&mut around[i].iter().copied().chain([i])));
    let is_outer: Vec<bool> = (0..rings.len()).map(|i| sides(i) == (false, true)).collect();
    let mut place: Vec<Option<usize>> = vec![None; rings.len()];
    let mut found: Vec<Outline> = Vec::new();
    for (i, ring) in rings.iter().enumerate().filter(|(i, _)| is_outer[*i]) {
        place[i] = Some(found.len());
        found.push(Outline { outer: ring.points.clone(), holes: Vec::new() });
    }
    for (i, ring) in rings.iter().enumerate().filter(|(i, _)| sides(*i) == (true, false)) {
        // The shape it is cut in: the smallest one around it.
        let owner = around[i].iter().copied().filter(|j| is_outer[*j]).min_by(|a, b| rings[*a].area.abs().total_cmp(&rings[*b].area.abs()));
        if let Some(outline) = owner.and_then(|j| place[j]).and_then(|at| found.get_mut(at)) {
            outline.holes.push(ring.points.clone());
        }
    }
    (found, left_out)
}

/// The area inside a closed line, its sign the way the line turns.
fn signed_area(points: &[Pos2]) -> f32 {
    let Some(&last) = points.last() else { return 0.0 };
    let mut sum = 0.0;
    let mut before = last;
    for &p in points {
        sum += before.x * p.y - p.x * before.y;
        before = p;
    }
    sum / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of side `size` from (`at`, `at`), turning one way or the
    /// other.
    fn square(at: f32, size: f32, reversed: bool) -> Vec<Pos2> {
        let mut points = vec![Pos2::new(at, at), Pos2::new(at + size, at), Pos2::new(at + size, at + size), Pos2::new(at, at + size)];
        if reversed {
            points.reverse();
        }
        points
    }

    /// (outlines, holes of each)
    fn holes(lines: Vec<Vec<Pos2>>, rule: Rule) -> Vec<usize> {
        shapes(lines, rule).0.iter().map(|o| o.holes.len()).collect()
    }

    #[test]
    fn a_line_inside_another_is_a_hole() {
        assert_eq!(holes(vec![square(0.0, 10.0, false), square(2.0, 3.0, false)], Rule::EvenOdd), [1]);
        assert_eq!(holes(vec![square(2.0, 3.0, true), square(0.0, 10.0, false)], Rule::NonZero), [1], "whatever their order");
        assert_eq!(holes(vec![square(0.0, 10.0, false), square(20.0, 3.0, false)], Rule::EvenOdd), [0, 0], "side by side");
    }

    #[test]
    fn a_line_turning_the_same_way_is_no_hole_for_the_non_zero_rule() {
        let (found, _) = shapes(vec![square(0.0, 10.0, false), square(2.0, 3.0, false)], Rule::NonZero);
        assert_eq!(found.len(), 1);
        assert!(found[0].holes.is_empty() && found[0].outer == square(0.0, 10.0, false));
    }

    #[test]
    fn an_island_in_a_hole_is_a_shape_of_its_own() {
        let target = vec![square(0.0, 20.0, false), square(2.0, 16.0, false), square(5.0, 8.0, false), square(7.0, 2.0, false)];
        let (found, _) = shapes(target, Rule::EvenOdd);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].holes, [square(2.0, 16.0, false)]);
        assert_eq!(found[1].holes, [square(7.0, 2.0, false)], "the hole goes to the smallest shape around it");
    }

    #[test]
    fn a_path_with_too_many_lines_is_cut_short_and_says_so() {
        let many = (0..u16::try_from(MAX_RINGS).unwrap() + 5).map(|i| square(f32::from(i) * 3.0, 1.0, false)).collect();
        let (found, left_out) = shapes(many, Rule::EvenOdd);
        assert_eq!((found.len(), left_out), (MAX_RINGS, 5));
        assert!(shapes(Vec::new(), Rule::NonZero).0.is_empty());
    }
}
