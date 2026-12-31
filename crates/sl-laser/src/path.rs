//! A drawing: lines through corners, each corner with its colour.

/// A place, x then y.
pub type XY = [f32; 2];
/// Red, green, blue, each 0..1.
pub type Color = [f32; 3];

/// A corner of a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub at: XY,
    pub color: Color,
}

/// A line drawn without the beam going off.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Path {
    pub vertices: Vec<Vertex>,
    /// The last corner is joined to the first.
    pub closed: bool,
}

impl Path {
    /// A line of one colour.
    #[must_use]
    pub fn plain(points: &[XY], color: Color, closed: bool) -> Self {
        Self { vertices: points.iter().map(|at| Vertex { at: *at, color }).collect(), closed }
    }

    /// Its segments, the closing one included.
    pub fn segments(&self) -> impl Iterator<Item = (Vertex, Vertex)> + '_ {
        let joined = self.closed && self.vertices.len() > 2;
        let last = self.vertices.last().copied().zip(self.vertices.first().copied()).filter(|_| joined);
        self.vertices.windows(2).map(|w| (w[0], w[1])).chain(last)
    }

    /// Every corner moved by `place`.
    #[must_use]
    pub fn moved(&self, place: impl Fn(XY) -> XY) -> Self {
        Self { vertices: self.vertices.iter().map(|v| Vertex { at: place(v.at), color: v.color }).collect(), closed: self.closed }
    }

    /// The same line with no segment longer than `step`, so it can be bent
    /// (a warp, a perspective).
    #[must_use]
    pub fn finer(&self, step: f32) -> Self {
        let mut vertices = Vec::with_capacity(self.vertices.len());
        for (a, b) in self.segments() {
            let parts = parts_of(distance(a.at, b.at), step);
            vertices.extend((0..parts).map(|i| between(a, b, ratio(i, parts))));
        }
        if !(self.closed && self.vertices.len() > 2) {
            vertices.extend(self.vertices.last());
        }
        Self { vertices, closed: self.closed }
    }
}

/// The part of a drawing from `from` to `to` (0..1 of its whole length, one
/// line after the other): to have it draw itself.
#[must_use]
pub fn part(paths: &[Path], from: f32, to: f32) -> Vec<Path> {
    let length: f32 = paths.iter().flat_map(Path::segments).map(|(a, b)| distance(a.at, b.at)).sum();
    let (from, to) = (from * length, to * length);
    let (mut out, mut done) = (Vec::new(), 0.0);
    for path in paths {
        let mut vertices: Vec<Vertex> = Vec::new();
        for (a, b) in path.segments() {
            let long = distance(a.at, b.at);
            let (start, end) = ((from - done).max(0.0), (to - done).min(long));
            done += long;
            if long <= 0.0 || start >= end {
                continue;
            }
            if vertices.is_empty() {
                vertices.push(between(a, b, start / long));
            }
            vertices.push(between(a, b, end / long));
        }
        if vertices.len() > 1 {
            out.push(Path { vertices, closed: false });
        }
    }
    out
}

/// How many pieces of `step` at most a length is cut into: one at least.
#[must_use]
pub(crate) fn parts_of(length: f32, step: f32) -> usize {
    /// Whatever the step asked, a segment is never cut finer.
    const MOST: f32 = 4096.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1 to 4096
    let parts = (length / step).ceil().clamp(1.0, MOST) as usize; // not a number: 1
    parts.max(1)
}

/// `i` over `n`.
#[must_use]
#[allow(clippy::cast_precision_loss)] // counts of a few thousands
pub(crate) fn ratio(i: usize, n: usize) -> f32 {
    i as f32 / n as f32
}

#[must_use]
pub(crate) fn distance(a: XY, b: XY) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The point `t` (0..1) of the way from `a` to `b`, its colour too.
#[must_use]
pub(crate) fn between(a: Vertex, b: Vertex, t: f32) -> Vertex {
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Vertex { at: [mix(a.at[0], b.at[0]), mix(a.at[1], b.at[1])], color: [mix(a.color[0], b.color[0]), mix(a.color[1], b.color[1]), mix(a.color[2], b.color[2])] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finer_line_goes_through_the_same_corners() {
        let square = Path::plain(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], [1.0; 3], true);
        let fine = square.finer(0.25);
        assert_eq!(fine.vertices.len(), 16);
        assert!(square.vertices.iter().all(|v| fine.vertices.contains(v)));
        let line = Path::plain(&[[0.0, 0.0], [1.0, 0.0]], [1.0; 3], false).finer(0.3);
        assert_eq!((line.vertices.len(), line.vertices[4].at), (5, [1.0, 0.0]));
    }

    #[test]
    fn a_drawing_can_be_drawn_little_by_little() {
        let two = [Path::plain(&[[0.0, 0.0], [1.0, 0.0]], [1.0; 3], false), Path::plain(&[[0.0, 1.0], [1.0, 1.0]], [1.0; 3], false)];
        let ends = |paths: &[Path]| paths.iter().map(|p| (p.vertices[0].at[0], p.vertices[p.vertices.len() - 1].at[0])).collect::<Vec<_>>();
        assert_eq!(ends(&part(&two, 0.0, 0.25)), [(0.0, 0.5)]);
        assert_eq!(ends(&part(&two, 0.25, 0.75)), [(0.5, 1.0), (0.0, 0.5)]);
        assert_eq!(ends(&part(&two, 0.0, 1.0)), [(0.0, 1.0), (0.0, 1.0)]);
        assert!(part(&two, 0.5, 0.5).is_empty() && part(&[], 0.0, 1.0).is_empty());
        let ring = [Path::plain(&crate::shapes::polygon(4), [1.0; 3], true)];
        assert_eq!(part(&ring, 0.75, 1.0)[0].vertices.last().unwrap().at, [0.0, 0.0], "the closing side too");
    }

    #[test]
    fn nothing_and_nonsense_are_drawn_as_nothing() {
        assert_eq!(Path::default().finer(0.1), Path::default());
        assert_eq!(parts_of(f32::NAN, 0.1), 1);
        assert_eq!(parts_of(1.0, 0.0), 4096);
    }
}
