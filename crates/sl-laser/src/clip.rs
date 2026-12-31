//! A drawing cut by outlines: kept inside a surface, or taken out of its
//! holes, of a mask, of a forbidden zone.

use crate::path::{Path, Vertex, XY, between};

/// The parts of `paths` inside at least one of `outlines` (`inside`), or
/// outside all of them. An outline is closed by itself; one of less than
/// three corners holds nothing.
#[must_use]
pub fn clip(paths: &[Path], outlines: &[Vec<XY>], inside: bool) -> Vec<Path> {
    paths.iter().flat_map(|path| clip_one(path, outlines, inside)).collect()
}

fn clip_one(path: &Path, outlines: &[Vec<XY>], inside: bool) -> Vec<Path> {
    let kept = |at: XY| outlines.iter().any(|o| holds(o, at)) == inside;
    let mut runs: Vec<Vec<Vertex>> = Vec::new();
    // Whether the last run goes on where the next piece starts.
    let mut open = false;
    let mut whole = true;
    for (a, b) in path.segments() {
        let cuts = crossings(a.at, b.at, outlines);
        for pair in cuts.windows(2) {
            let (start, end) = (between(a, b, pair[0]), between(a, b, pair[1]));
            if !kept(between(a, b, f32::midpoint(pair[0], pair[1])).at) {
                (open, whole) = (false, false);
                continue;
            }
            match runs.last_mut().filter(|_| open) {
                Some(run) => run.push(end),
                None => runs.push(vec![start, end]),
            }
            open = true;
        }
    }
    if whole {
        return if runs.is_empty() { Vec::new() } else { vec![path.clone()] };
    }
    // A closed line cut elsewhere goes on through its first corner.
    if path.closed && open && runs.len() > 1 && runs[0].first().is_some_and(|v| Some(v.at) == path.vertices.first().map(|v| v.at)) {
        let first = runs.remove(0);
        if let Some(last) = runs.last_mut() {
            last.extend(first.into_iter().skip(1));
        }
    }
    runs.into_iter().map(|vertices| Path { vertices, closed: false }).collect()
}

/// Where the segment `a`-`b` meets the outlines, from 0 to 1, both
/// included, in order.
fn crossings(a: XY, b: XY, outlines: &[Vec<XY>]) -> Vec<f32> {
    let mut at = vec![0.0, 1.0];
    for outline in outlines {
        for (p, q) in edges(outline) {
            let (d, e) = ([b[0] - a[0], b[1] - a[1]], [q[0] - p[0], q[1] - p[1]]);
            let cross = d[0] * e[1] - d[1] * e[0];
            let to = [p[0] - a[0], p[1] - a[1]];
            let (t, u) = ((to[0] * e[1] - to[1] * e[0]) / cross, (to[0] * d[1] - to[1] * d[0]) / cross);
            // Side by side: no crossing (the division gives no number).
            if t > 0.0 && t < 1.0 && (0.0..=1.0).contains(&u) {
                at.push(t);
            }
        }
    }
    at.sort_by(f32::total_cmp);
    at
}

fn edges(outline: &[XY]) -> impl Iterator<Item = (XY, XY)> + '_ {
    outline.iter().copied().zip(outline.iter().copied().cycle().skip(1))
}

/// Whether `p` is inside the outline.
#[must_use]
pub fn holds(outline: &[XY], p: XY) -> bool {
    let crossed = |(a, b): &(XY, XY)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0];
    outline.len() > 2 && edges(outline).filter(crossed).count() % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(from: f32, to: f32) -> Vec<XY> {
        vec![[from, from], [to, from], [to, to], [from, to]]
    }

    fn ends(path: &Path) -> (XY, XY) {
        (path.vertices[0].at, path.vertices[path.vertices.len() - 1].at)
    }

    #[test]
    fn a_line_through_a_hole_becomes_two() {
        let line = Path::plain(&[[-1.0, 0.0], [1.0, 0.0]], [1.0; 3], false);
        let line = [line];
        let cut = clip(&line, &[square(-0.5, 0.5)], false);
        assert_eq!(cut.iter().map(ends).collect::<Vec<_>>(), [([-1.0, 0.0], [-0.5, 0.0]), ([0.5, 0.0], [1.0, 0.0])]);
        let kept = clip(&line, &[square(-0.5, 0.5)], true);
        assert_eq!(kept.iter().map(ends).collect::<Vec<_>>(), [([-0.5, 0.0], [0.5, 0.0])]);
    }

    #[test]
    fn a_line_untouched_stays_as_it_is_and_one_covered_goes() {
        let ring = [Path::plain(&square(-0.2, 0.2), [0.0, 1.0, 0.0], true)];
        assert_eq!(clip(&ring, &[square(0.5, 0.9)], false), ring);
        assert_eq!(clip(&ring, &[], false), ring);
        assert!(clip(&ring, &[square(-0.5, 0.5)], false).is_empty());
    }

    #[test]
    fn a_ring_cut_on_one_side_stays_one_line() {
        let ring = Path::plain(&square(-0.5, 0.5), [1.0; 3], true);
        // The hole takes the middle of the right side.
        let hole = vec![[0.3, -0.1], [0.9, -0.1], [0.9, 0.1], [0.3, 0.1]];
        let cut = clip(&[ring], &[hole], false);
        assert_eq!(cut.len(), 1);
        let (from, to) = ends(&cut[0]);
        assert!((from[1] - 0.1).abs() < 1e-5 && (to[1] + 0.1).abs() < 1e-5, "{from:?} {to:?}");
        assert!(!cut[0].closed);
    }

    #[test]
    fn a_colour_fading_along_the_line_is_cut_where_it_is() {
        let mut line = Path::plain(&[[0.0, 0.0], [1.0, 0.0]], [1.0, 0.0, 0.0], false);
        line.vertices[1].color = [0.0, 0.0, 0.0];
        let cut = clip(&[line], &[vec![[-1.0, -1.0], [0.5, -1.0], [0.5, 1.0], [-1.0, 1.0]]], true);
        assert!((cut[0].vertices[1].color[0] - 0.5).abs() < 1e-5);
    }
}
