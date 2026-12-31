//! Lines turned into the points a laser follows.
//!
//! The mirrors have weight: a beam sent straight from one corner to the
//! next rounds the corner, and one sent too far at once trembles. So a line
//! is cut into short steps, a corner is held for a moment (longer when
//! sharper), and between two lines the beam goes off, waits for the mirrors
//! to stop, travels, and waits again. All of it takes points; the box plays
//! a fixed number each second, so the longer the drawing, the fewer times a
//! second it is drawn: under `FLICKER` the eye sees it.
//!
//! The points make a loop: they end where they begin.

use crate::path::{Color, Path, Vertex, XY, between, distance, parts_of, ratio};

/// Pictures per second under which a drawing visibly flickers.
pub const FLICKER: f32 = 20.0;
/// Pictures per second from which it looks still.
pub const STEADY: f32 = 30.0;
/// Most points in a picture: what the smallest box holds (Helios, 4 095).
pub const MOST_POINTS: usize = 4_000;

/// Longest step with the beam on, in the field (-1..1).
const LIT_STEP: f32 = 0.025;
/// Longest step with the beam off.
const DARK_STEP: f32 = 0.08;
/// Seconds the mirrors are given to stop: before the beam goes on…
const SETTLE: f32 = 130e-6;
/// … after it went off, …
const LEAVE: f32 = 70e-6;
/// … and in the sharpest corner (a turn back), beam on.
const CORNER: f32 = 200e-6;
/// Two places closer than this are the same.
const SAME: f32 = 1e-3;

/// One point: where the beam goes, and its colour on the way (black: off).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub at: XY,
    pub color: Color,
}

impl Point {
    #[must_use]
    pub fn is_lit(&self) -> bool {
        self.color.iter().any(|c| *c > 0.0)
    }
}

/// What the laser can follow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scan {
    /// Points per second.
    pub speed: f32,
}

impl Scan {
    /// How many points last `seconds`: one at least.
    fn points(self, seconds: f32) -> usize {
        parts_of(seconds * self.speed, 1.0)
    }
}

/// A picture ready for a laser.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Traced {
    pub points: Vec<Point>,
    /// Lines left out, each too long for the room left (`MOST_POINTS`).
    pub left_out: usize,
}

impl Traced {
    /// Times a second the picture is drawn at `speed` points per second;
    /// `None` when there is nothing to draw.
    #[must_use]
    pub fn rate(&self, speed: f32) -> Option<f32> {
        (!self.points.is_empty()).then(|| speed * ratio(1, self.points.len()))
    }
}

/// `paths`, in the field, as points: the nearest line next, whatever their
/// order, each from the end that is nearest.
#[must_use]
pub fn trace(paths: &[Path], scan: Scan) -> Traced {
    let mut waiting: Vec<Vec<Vertex>> = paths.iter().filter_map(drawable).collect();
    let mut out = Traced::default();
    let mut here: Option<XY> = None;
    while let Some(line) = nearest(&mut waiting, here) {
        let before = out.points.len();
        if let Some(from) = here {
            travel(&mut out.points, from, line[0].at, scan);
        }
        draw(&mut out.points, &line, scan);
        // Room is kept for the way back.
        if out.points.len() + parts_of(3.0, DARK_STEP) * 2 > MOST_POINTS {
            // A shorter one may still fit.
            out.points.truncate(before);
            out.left_out += 1;
            continue;
        }
        here = line.last().map(|v| v.at);
    }
    if let Some((last, first)) = here.zip(out.points.first().map(|p| p.at)) {
        travel(&mut out.points, last, first, scan);
    }
    out
}

/// The corners of a line, without repeats, the first again at the end of a
/// closed one. `None` when there is nothing to draw: no length, no light,
/// or a place that is no number.
fn drawable(path: &Path) -> Option<Vec<Vertex>> {
    let mut line: Vec<Vertex> = Vec::with_capacity(path.vertices.len() + 1);
    let end = path.vertices.first().filter(|_| path.closed);
    for v in path.vertices.iter().chain(end) {
        if !v.at.iter().chain(&v.color).all(|n| n.is_finite()) {
            return None;
        }
        if line.last().is_none_or(|last| distance(last.at, v.at) > SAME) {
            line.push(*v);
        }
    }
    let lit = line.iter().any(|v| v.color.iter().any(|c| *c > 0.0));
    (line.len() > 1 && lit).then_some(line)
}

/// Takes the line whose start is nearest to `here` out of those waiting:
/// turned round when its end is nearer, a closed one begun at its nearest
/// corner. The first of the list to begin with.
fn nearest(waiting: &mut Vec<Vec<Vertex>>, here: Option<XY>) -> Option<Vec<Vertex>> {
    if waiting.is_empty() {
        return None;
    }
    let Some(here) = here else { return Some(waiting.remove(0)) };
    let mut best = (f32::MAX, 0, 0);
    for (i, line) in waiting.iter().enumerate() {
        let last = line.len() - 1;
        let starts = if is_loop(line) { 0..=last } else { 0..=1 };
        for start in starts {
            let corner = if is_loop(line) { start } else { start * last };
            let away = distance(here, line[corner].at);
            if away < best.0 {
                best = (away, i, corner);
            }
        }
    }
    let mut line = waiting.swap_remove(best.1);
    if is_loop(&line) {
        line.pop();
        let start = best.2 % line.len();
        line.rotate_left(start);
        line.push(line[0]);
    } else if best.2 > 0 {
        line.reverse();
    }
    Some(line)
}

fn is_loop(line: &[Vertex]) -> bool {
    line.len() > 3 && line.first().zip(line.last()).is_some_and(|(a, b)| distance(a.at, b.at) <= SAME)
}

/// A line, beam on: its steps, and its corners held.
fn draw(points: &mut Vec<Point>, line: &[Vertex], scan: Scan) {
    let hold = |points: &mut Vec<Point>, v: Vertex, seconds: f32| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few points
        let times = (seconds * scan.speed).round().clamp(0.0, 64.0) as usize;
        points.extend(std::iter::repeat_n(Point { at: v.at, color: v.color }, times));
    };
    // The beam comes on where the mirrors wait for it.
    points.push(Point { at: line[0].at, color: line[0].color });
    for (i, pair) in line.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let steps = parts_of(distance(a.at, b.at), LIT_STEP);
        points.extend((1..=steps).map(|s| between(a, b, ratio(s, steps))).map(|v| Point { at: v.at, color: v.color }));
        let next = line.get(i + 2).map_or(1.0, |c| turn(a.at, b.at, c.at));
        hold(points, b, CORNER * next);
    }
}

/// How sharp the corner at `b` is: 0 straight on, 1 back the way it came.
fn turn(a: XY, b: XY, c: XY) -> f32 {
    let (d, e) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
    let along = (d[0] * e[0] + d[1] * e[1]) / (d[0].hypot(d[1]) * e[0].hypot(e[1])).max(f32::MIN_POSITIVE);
    (1.0 - along.clamp(-1.0, 1.0)) / 2.0
}

/// From `from` to `to`, beam off: it waits, goes gently off and gently
/// stops, waits again. Nothing between two lines that touch.
fn travel(points: &mut Vec<Point>, from: XY, to: XY, scan: Scan) {
    if distance(from, to) <= SAME {
        return;
    }
    let dark = |at: XY| Point { at, color: [0.0; 3] };
    points.extend(std::iter::repeat_n(dark(from), scan.points(LEAVE)));
    let steps = parts_of(distance(from, to), DARK_STEP);
    let gentle = |t: f32| t * t * (3.0 - 2.0 * t);
    points.extend((1..=steps).map(|s| gentle(ratio(s, steps))).map(|t| dark([from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t])));
    points.extend(std::iter::repeat_n(dark(to), scan.points(SETTLE)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes;

    const SCAN: Scan = Scan { speed: 30_000.0 };

    fn line(from: XY, to: XY) -> Path {
        Path::plain(&[from, to], [0.0, 1.0, 0.0], false)
    }

    /// The longest step with the beam on, and with it off.
    fn steps(points: &[Point]) -> (f32, f32) {
        points.iter().zip(points.iter().cycle().skip(1)).fold((0.0, 0.0), |(lit, dark), (a, b)| {
            let d = distance(a.at, b.at);
            if b.is_lit() { (d.max(lit), dark) } else { (lit, d.max(dark)) }
        })
    }

    #[test]
    fn a_line_too_long_is_said_and_does_not_take_the_others_with_it() {
        let white = [1.0; 3];
        let zigzag: Vec<XY> = (0..200_u8).map(|i| [if i % 2 == 0 { -0.9 } else { 0.9 }, f32::from(i) / 200.0]).collect();
        let short = Path::plain(&[[-0.5, -0.5], [0.5, -0.5]], white, false);
        let alone = trace(&[Path::plain(&zigzag, white, false)], Scan { speed: 30_000.0 });
        assert_eq!((alone.points.len(), alone.left_out), (0, 1));
        let both = trace(&[Path::plain(&zigzag, white, false), short.clone()], Scan { speed: 30_000.0 });
        assert_eq!(both.left_out, 1);
        assert_eq!(both.points, trace(&[short], Scan { speed: 30_000.0 }).points);
    }

    #[test]
    fn no_step_is_too_long_for_the_mirrors_and_the_picture_loops() {
        let paths = [line([-0.9, -0.9], [0.9, 0.9]), line([0.9, -0.9], [-0.9, 0.4]), Path::plain(&shapes::circle(), [1.0; 3], true)];
        let traced = trace(&paths, SCAN);
        let (lit, dark) = steps(&traced.points);
        assert!(lit <= LIT_STEP + 1e-5, "{lit}");
        assert!(dark <= DARK_STEP * 1.6, "{dark}");
        assert_eq!(traced.left_out, 0);
    }

    #[test]
    fn the_beam_is_off_and_still_before_and_after_each_travel() {
        let traced = trace(&[line([-0.5, 0.0], [-0.4, 0.0]), line([0.4, 0.0], [0.5, 0.0])], SCAN);
        let first_dark = traced.points.iter().position(|p| !p.is_lit()).unwrap();
        assert_eq!(traced.points[first_dark].at, traced.points[first_dark - 1].at, "off where it stopped");
        let on_again = first_dark + traced.points[first_dark..].iter().position(Point::is_lit).unwrap();
        let settled = traced.points[..on_again].iter().rev().take_while(|p| p.at == traced.points[on_again].at).count();
        assert!(settled >= SCAN.points(SETTLE), "{settled}");
    }

    #[test]
    fn the_nearest_line_comes_next_from_its_nearest_end() {
        // Given in a bad order, and the second one backwards.
        let traced = trace(&[line([-0.9, 0.0], [-0.5, 0.0]), line([0.9, 0.0], [0.5, 0.0]), line([0.1, 0.0], [-0.3, 0.0])], SCAN);
        let dark = traced.points.iter().filter(|p| !p.is_lit()).count();
        let lit: Vec<f32> = traced.points.iter().filter(|p| p.is_lit()).map(|p| p.at[0]).collect();
        assert!(lit.is_sorted(), "left to right: {lit:?}");
        assert!(dark < 80, "{dark}");
    }

    #[test]
    fn a_closed_line_begins_at_its_nearest_corner() {
        let square = Path::plain(&[[0.2, 0.2], [0.8, 0.2], [0.8, 0.8], [0.2, 0.8]], [1.0; 3], true);
        let traced = trace(&[line([0.0, 0.9], [0.1, 0.9]), square], SCAN);
        let dark = traced.points.iter().position(|p| !p.is_lit()).unwrap();
        let on = dark + traced.points[dark..].iter().position(Point::is_lit).unwrap();
        assert_eq!(traced.points[on].at, [0.2, 0.8]);
    }

    #[test]
    fn a_sharp_corner_is_held_longer_than_a_round_one() {
        let held = |points: &[XY]| {
            let traced = trace(&[Path::plain(points, [1.0; 3], false)], SCAN);
            traced.points.iter().filter(|p| p.at == points[1]).count()
        };
        let (straight, square, back) = (held(&[[-0.5, 0.0], [0.0, 0.0], [0.5, 0.0]]), held(&[[-0.5, 0.0], [0.0, 0.0], [0.0, 0.5]]), held(&[[-0.5, 0.0], [0.0, 0.0], [-0.4, 0.05]]));
        assert!(straight < square && square < back, "{straight} {square} {back}");
    }

    #[test]
    fn a_drawing_too_long_flickers_and_one_far_too_long_is_cut_short() {
        let hatching = |n: usize| (0..n).map(|i| ratio(i, n) * 1.8 - 0.9).map(|x| line([x, -0.9], [x, 0.9])).collect::<Vec<_>>();
        let rate = |n| trace(&hatching(n), SCAN).rate(SCAN.speed).unwrap();
        assert!(rate(2) > STEADY && rate(20) < FLICKER, "{} {}", rate(2), rate(20));
        let full = trace(&hatching(200), SCAN);
        assert!(full.left_out > 100 && full.points.len() <= MOST_POINTS, "{} {}", full.left_out, full.points.len());
    }

    #[test]
    fn nothing_to_draw_gives_no_point() {
        let nan = line([f32::NAN, 0.0], [0.5, 0.0]);
        let dark = Path::plain(&[[0.0, 0.0], [0.5, 0.0]], [0.0; 3], false);
        let dot = line([0.1, 0.1], [0.1, 0.1]);
        let traced = trace(&[Path::default(), nan, dark, dot], SCAN);
        assert_eq!((traced.points.len(), traced.rate(30_000.0)), (0, None));
    }
}
