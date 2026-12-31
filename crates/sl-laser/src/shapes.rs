//! Plain shapes, in a drawing's own square (0..1, y down).

use std::f32::consts::TAU;

use crate::path::{XY, ratio};

/// The middle of the drawing.
const MIDDLE: f32 = 0.5;

/// The point at `turn` (0..1, clockwise from the top) and `radius` from
/// the middle.
#[must_use]
pub fn around(turn: f32, radius: f32) -> XY {
    let (sin, cos) = (turn * TAU).sin_cos();
    [MIDDLE + sin * radius, MIDDLE - cos * radius]
}

/// A circle as wide as the drawing.
#[must_use]
pub fn circle() -> Vec<XY> {
    /// Corners enough for the beam to round them.
    const CORNERS: usize = 72;
    polygon(CORNERS)
}

/// A regular shape of `sides` sides (3 at least), a corner at the top; a
/// square lies flat and fills the drawing.
#[must_use]
pub fn polygon(sides: usize) -> Vec<XY> {
    if sides == 4 {
        return vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    }
    let sides = sides.max(3);
    (0..sides).map(|i| around(ratio(i, sides), MIDDLE)).collect()
}

/// A star of `tips` tips (3 at least).
#[must_use]
pub fn star(tips: usize) -> Vec<XY> {
    /// How deep the star is cut between two tips.
    const INNER: f32 = 0.21;
    let corners = tips.max(3) * 2;
    (0..corners).map(|i| around(ratio(i, corners), if i % 2 == 0 { MIDDLE } else { INNER })).collect()
}

/// A wave across the drawing: `humps` of them, moved along by `phase`
/// (0..1).
#[must_use]
pub fn wave(humps: f32, phase: f32) -> Vec<XY> {
    /// Corners along the wave.
    const CORNERS: usize = 96;
    (0..=CORNERS).map(|i| ratio(i, CORNERS)).map(|x| [x, MIDDLE - MIDDLE * ((x * humps - phase) * TAU).sin()]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_fill_their_square_and_stay_in_it() {
        for shape in [circle(), polygon(3), polygon(4), polygon(6), star(5), wave(2.0, 0.3)] {
            assert!(shape.iter().flatten().all(|c| (-1e-4..=1.0001).contains(c)), "{shape:?}");
            let height = shape.iter().map(|p| p[1]).fold(0.0, f32::max) - shape.iter().map(|p| p[1]).fold(1.0, f32::min);
            assert!(height > 0.7, "{height}");
        }
        assert_eq!((polygon(0).len(), star(0).len()), (3, 6));
    }
}
