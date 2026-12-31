//! The last word before a laser, whatever the drawing: nothing lit in a
//! forbidden zone nor out of the field, and no beam standing still at full
//! power. A beam spread along a line is weak at any one place; one that
//! stays in place is what burns.
//!
//! None of this replaces the laser's key, its emergency stop, nor the
//! rules on beams over an audience.

use std::collections::HashMap;

use crate::path::XY;
use crate::trace::Point;

/// The most of a picture's time the beam may spend lit in one place at
/// full power: beyond, it is dimmed in proportion. For a stroke smaller
/// than a place, less and less, down to nothing at `STILL`: the smaller
/// it is, the closer to a beam that stands still.
const MOST_SHARE: f32 = 0.2;
/// The side of « one place », in the field (-1..1).
const PLACE: f32 = 0.08;
/// A lit stroke smaller than this is a standing beam: never drawn.
const STILL: f32 = 0.006;

/// A forbidden zone, a rectangle of the field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zone {
    pub low: XY,
    pub high: XY,
}

impl Zone {
    #[must_use]
    pub fn holds(&self, at: XY) -> bool {
        (self.low[0]..=self.high[0]).contains(&at[0]) && (self.low[1]..=self.high[1]).contains(&at[1])
    }

    /// Whether all of `other` is in it.
    #[must_use]
    pub fn covers(&self, other: &Self) -> bool {
        self.holds(other.low) && self.holds(other.high)
    }

    /// Its outline, to cut lines with (`clip`).
    #[must_use]
    pub fn outline(&self) -> Vec<XY> {
        vec![self.low, [self.high[0], self.low[1]], self.high, [self.low[0], self.high[1]]]
    }
}

/// Whether the beam may be lit at `at`: a place in the field, in no zone.
#[must_use]
pub fn allowed(at: XY, zones: &[Zone]) -> bool {
    at.iter().all(|c| (-1.0..=1.0).contains(c)) && !zones.iter().any(|z| z.holds(at))
}

/// Makes a picture safe to send, in place: `points` as a loop.
pub fn guard(points: &mut [Point], zones: &[Zone]) {
    for p in points.iter_mut() {
        if !allowed(p.at, zones) {
            p.color = [0.0; 3];
        }
        p.at = p.at.map(|c| if c.is_finite() { c.clamp(-1.0, 1.0) } else { 0.0 });
        p.color = p.color.map(|c| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 });
    }
    put_out_still(points);
    soften(points);
}

/// The side of the area a stroke covers.
fn extent(stroke: &[Point]) -> f32 {
    let spread = |axis: usize| {
        let (low, high) = stroke.iter().fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(p.at[axis]), high.max(p.at[axis])));
        high - low
    };
    spread(0).max(spread(1))
}

/// The strokes, beam on, of a picture.
fn strokes(points: &mut [Point]) -> impl Iterator<Item = &mut [Point]> {
    points.chunk_by_mut(|a, b| a.is_lit() == b.is_lit()).filter(|s| s[0].is_lit())
}

/// Strokes that stay in place go off.
fn put_out_still(points: &mut [Point]) {
    for stroke in strokes(points) {
        if extent(stroke) < STILL {
            for p in stroke {
                p.color = [0.0; 3];
            }
        }
    }
}

/// Dims the places where the beam stays too long. A place is a square of
/// four cells, so one that sits across two cells counts whole.
fn soften(points: &mut [Point]) {
    #[allow(clippy::cast_possible_truncation)] // -25 to 25
    let cell = |at: XY| at.map(|c| (c / (PLACE / 2.0)).floor() as i32);
    let mut lit: HashMap<[i32; 2], usize> = HashMap::new();
    for p in points.iter().filter(|p| p.is_lit()) {
        *lit.entry(cell(p.at)).or_default() += 1;
    }
    let count = |x: i32, y: i32| lit.get(&[x, y]).copied().unwrap_or(0);
    let around = |[x, y]: [i32; 2]| [(0, 0), (-1, 0), (0, -1), (-1, -1)].map(|(dx, dy)| count(x + dx, y + dy) + count(x + dx + 1, y + dy) + count(x + dx, y + dy + 1) + count(x + dx + 1, y + dy + 1)).into_iter().max().unwrap_or(0);
    #[allow(clippy::cast_precision_loss)] // a few thousand points
    let most = points.len() as f32 * MOST_SHARE;
    for stroke in strokes(points) {
        let most = most * ((extent(stroke) - STILL) / (PLACE - STILL)).clamp(0.0, 1.0);
        for p in stroke {
            #[allow(clippy::cast_precision_loss)]
            let here = around(cell(p.at)) as f32;
            if here > most {
                p.color = p.color.map(|c| c * most / here);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::Path;
    use crate::trace::{Scan, trace};

    const WHITE: [f32; 3] = [1.0; 3];

    /// The share of the full power each place gets, at most.
    fn hottest(points: &[Point]) -> f32 {
        let near = |p: &Point| points.iter().filter(|q| (q.at[0] - p.at[0]).abs() < PLACE / 4.0 && (q.at[1] - p.at[1]).abs() < PLACE / 4.0).map(|q| q.color[0]).sum::<f32>();
        #[allow(clippy::cast_precision_loss)]
        let all = points.len() as f32;
        points.iter().map(near).fold(0.0, f32::max) / all
    }

    #[test]
    fn a_beam_that_does_not_move_is_put_out() {
        let mut still = vec![Point { at: [0.1, 0.2], color: WHITE }; 500];
        guard(&mut still, &[]);
        assert!(still.iter().all(|p| !p.is_lit()));
        let mut one = vec![Point { at: [0.0, 0.0], color: WHITE }];
        guard(&mut one, &[]);
        assert!(!one[0].is_lit());
    }

    #[test]
    fn the_smaller_the_drawing_the_dimmer_it_is() {
        for size in [0.01_f32, 0.05, 0.1, 0.3, 1.0] {
            let ring = [[-size, -size], [size, -size], [size, size], [-size, size]].map(|p| p.map(|c| c / 2.0));
            let mut points = trace(&[Path::plain(&ring, WHITE, true)], Scan { speed: 30_000.0 }).points;
            let before = points.clone();
            guard(&mut points, &[]);
            assert!(hottest(&points) <= MOST_SHARE + 0.01, "{size}: {}", hottest(&points));
            assert_eq!(points == before, size >= 0.3, "{size}: a large one is left alone");
        }
    }

    #[test]
    fn a_drawing_shrunk_to_a_point_fades_to_nothing() {
        let shrunk = |size: f32| {
            let ring = [[-size, -size], [size, -size], [size, size], [-size, size]].map(|p| p.map(|c| c / 2.0));
            let mut points = trace(&[Path::plain(&ring, WHITE, true)], Scan { speed: 30_000.0 }).points;
            guard(&mut points, &[]);
            hottest(&points)
        };
        let seen: Vec<f32> = [0.08, 0.04, 0.02, 0.01, 0.007, 0.006].map(shrunk).to_vec();
        assert!(seen.windows(2).all(|w| w[1] < w[0]), "{seen:?}");
        assert!(seen[3] < 0.015 && seen[4] < 0.004, "no step down at the end: {seen:?}");
        // A small sign in a large drawing (the dot of an i) stays whole.
        let large = Path::plain(&[[-0.8, -0.8], [0.8, -0.8], [0.8, 0.8], [-0.8, 0.8]], WHITE, true);
        let dot = Path::plain(&[[0.0, 0.0], [0.03, 0.0]], WHITE, false);
        let mut points = trace(&[large, dot], Scan { speed: 30_000.0 }).points;
        let before = points.clone();
        guard(&mut points, &[]);
        assert!(points == before);
    }

    #[test]
    fn nothing_is_lit_in_a_forbidden_zone_nor_out_of_the_field() {
        let zone = Zone { low: [-1.0, -1.0], high: [1.0, -0.2] };
        let mut points: Vec<Point> = (0..200_u8).map(|i| f32::from(i) / 100.0 - 1.0).map(|y| Point { at: [y * 1.5, y], color: WHITE }).collect();
        points.push(Point { at: [f32::NAN, 0.0], color: WHITE });
        points.push(Point { at: [0.0, 0.5], color: [f32::NAN, 7.0, -1.0] });
        guard(&mut points, &[zone]);
        assert!(points.iter().filter(|p| p.is_lit()).all(|p| p.at[1] > -0.2 && p.at[0].abs() <= 1.0));
        assert!(points.iter().any(Point::is_lit));
        assert!(points.iter().all(|p| p.at.iter().chain(&p.color).all(|c| (-1.0..=1.0).contains(c))));
    }

    #[test]
    fn a_zone_cuts_lines_where_it_begins() {
        let zone = Zone { low: [0.0, -1.0], high: [1.0, 1.0] };
        let cut = crate::clip::clip(&[Path::plain(&[[-0.5, 0.0], [0.5, 0.0]], WHITE, false)], &[zone.outline()], false);
        assert_eq!(cut[0].vertices[1].at, [0.0, 0.0]);
        assert!(zone.holds([0.0, 0.0]) && !zone.holds([-0.01, 0.0]));
    }
}
