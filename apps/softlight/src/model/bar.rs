//! How a fixed fixture (a LED bar, a tube, a PAR: `Kind::LedBar`) lies on
//! the plan: its angle, its length and thickness, and which end its pixel 1
//! is at. Everything that places a bar reads it here: the plan's drawing
//! (`canvas_bar.rs`), the points its pixels take from the picture
//! (`Element::pixel_line`, `pixel_map::cell_point`, so the DMX follows the
//! bar's real place), the room it takes (`canvas_draw::element_body`), the
//! handles that turn and stretch it (`canvas/bar_handles.rs`) and the
//! inspector's « Sur le plan » section.
//!
//! Plan coordinates are metres with y towards the audience (down on the
//! screen), so a positive angle turns a bar clockwise as seen on the plan.
//! A canvas saved before bars could turn has none: every bar is then the
//! default, horizontal, 1.10 m × 0.22 m, pixel 1 on the left. The default
//! is not written either, so a show whose bars never moved keeps the very
//! same file. A value a file edited by hand or damaged makes impossible is
//! put right when the show opens (`repair_bars`), with one warning.
//!
//! Pure functions on plain numbers, called on the window's thread (plan,
//! inspector, opening a show) and on the playback thread (the DMX of its
//! ticks, through `pixel_line`), under the application's lock.

use egui::{Pos2, Rect, Vec2};

use super::{Element, Kind};

/// How a fixed fixture lies on the plan.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Bar {
    /// Degrees, clockwise on the plan; 0: horizontal. Kept in -180..=180.
    pub angle: f32,
    /// Metres from one end to the other.
    pub length: f32,
    /// Metres across.
    pub width: f32,
    /// Pixel 1 at the other end: on the right before the bar is turned.
    pub reversed: bool,
}

impl Default for Bar {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Bar {
    /// Every bar of a show saved before bars could turn, and every new one.
    pub const DEFAULT: Self = Self { angle: 0.0, length: 1.1, width: 0.22, reversed: false };
    /// The shortest side a bar may have, in metres: still a dot to click.
    pub const MIN_SIDE: f32 = 0.05;
    /// The longest, in metres: far beyond any stage.
    pub const MAX_SIDE: f32 = 100.0;

    /// Whether it is the default (then not written in the show file).
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::DEFAULT
    }

    /// Length and thickness, in metres, before it is turned.
    #[must_use]
    pub const fn size(self) -> Vec2 {
        Vec2::new(self.length, self.width)
    }

    /// The direction of its length, from its left end (before turning) to
    /// its right end: a unit vector.
    #[must_use]
    pub fn axis(self) -> Vec2 {
        Vec2::angled(self.angle.to_radians())
    }

    /// The direction across it, a quarter turn clockwise from `axis`
    /// (down on the plan for a horizontal bar).
    #[must_use]
    pub fn across(self) -> Vec2 {
        let axis = self.axis();
        Vec2::new(-axis.y, axis.x)
    }

    /// Its four corners around `center`, clockwise on the plan from the one
    /// that is top left before turning (as `Rect` corners go). Corner `k`
    /// is at `side_signs(k)` along `axis` and `across`.
    #[must_use]
    pub fn corners(self, center: Pos2) -> [Pos2; 4] {
        let half = self.size() / 2.0;
        [0, 1, 2, 3].map(|k| {
            let (along, across) = side_signs(k);
            center + self.axis() * (along * half.x) + self.across() * (across * half.y)
        })
    }

    /// The upright rectangle around it once turned.
    #[must_use]
    pub fn bounds(self, center: Pos2) -> Rect {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (sin, cos) = (sin.abs(), cos.abs());
        let size = Vec2::new(self.length * cos + self.width * sin, self.length * sin + self.width * cos);
        Rect::from_center_size(center, size)
    }

    /// Its two ends around `center`, pixel 1's first.
    #[must_use]
    pub fn ends(self, center: Pos2) -> [Pos2; 2] {
        let half = self.axis() * (self.length / 2.0);
        let (left, right) = (center - half, center + half);
        if self.reversed { [right, left] } else { [left, right] }
    }

    /// The same bar turned to `angle` degrees (kept in -180..=180).
    #[must_use]
    pub fn turned_to(self, angle: f32) -> Self {
        Self { angle: normalized(angle), ..self }
    }

    /// The bar around `center` with its corner `corner` (as in `corners`)
    /// dragged to `to`, the opposite corner staying in place: its new
    /// centre and its new size, each side kept between `MIN_SIDE` and
    /// `MAX_SIDE`. Its angle and its pixel order stay.
    #[must_use]
    pub fn with_corner_at(self, center: Pos2, corner: usize, to: Pos2) -> (Pos2, Self) {
        let (along, across) = side_signs(corner);
        let (axis, side) = (self.axis(), self.across());
        let fixed = self.corners(center)[(corner + 2) % 4];
        let reach = to - fixed;
        let bounded = |v: f32| if v.is_finite() { v.clamp(Self::MIN_SIDE, Self::MAX_SIDE) } else { Self::MIN_SIDE };
        let length = bounded(reach.dot(axis) * along);
        let width = bounded(reach.dot(side) * across);
        let center = fixed + axis * (along * length / 2.0) + side * (across * width / 2.0);
        (center, Self { length, width, ..self })
    }

    /// The bar with anything a file could make impossible put right: an
    /// angle that is not a number becomes 0 (any other is brought into
    /// -180..=180), a side that is not a number becomes the default's, the
    /// others are kept between `MIN_SIDE` and `MAX_SIDE`.
    #[must_use]
    pub fn repaired(self) -> Self {
        let side = |v: f32, default: f32| if v.is_finite() { v.clamp(Self::MIN_SIDE, Self::MAX_SIDE) } else { default };
        Self {
            angle: if self.angle.is_finite() { normalized(self.angle) } else { 0.0 },
            length: side(self.length, Self::DEFAULT.length),
            width: side(self.width, Self::DEFAULT.width),
            reversed: self.reversed,
        }
    }
}

/// Where corner `k` lies along a bar (-1: its left end before turning) and
/// across it (-1: its top side), clockwise from top left.
#[must_use]
pub const fn side_signs(k: usize) -> (f32, f32) {
    match k % 4 {
        0 => (-1.0, -1.0),
        1 => (1.0, -1.0),
        2 => (1.0, 1.0),
        _ => (-1.0, 1.0),
    }
}

/// An angle in degrees brought into -180..=180 (180 rather than -180).
#[must_use]
pub fn normalized(angle: f32) -> f32 {
    let turned = angle.rem_euclid(360.0);
    if turned > 180.0 { turned - 360.0 } else { turned }
}

/// An angle in degrees rounded to the nearest multiple of `step`.
#[must_use]
pub fn snapped(angle: f32, step: f32) -> f32 {
    normalized((angle / step).round() * step)
}

impl Element {
    /// The line its pixels are spread along, pixel 1's end first: a bar's
    /// two ends, or its own position twice for a moving head (every point
    /// is then its centre).
    #[must_use]
    pub fn pixel_line(&self) -> [Pos2; 2] {
        match self.kind {
            Kind::LedBar => self.bar.ends(self.pos),
            Kind::MovingHead => [self.pos; 2],
        }
    }
}

/// Puts right the bars and the mounts a file made impossible
/// (`Bar::repaired`, `Mount::repaired`), when a show opens. One warning for all of them.
pub fn repair_bars(elements: &mut [Element]) -> Vec<String> {
    let mut repaired: Vec<String> = Vec::new();
    for element in elements.iter_mut() {
        let right = (element.bar.repaired(), element.mount.repaired());
        // A value that is not a number never equals itself: put right too.
        if right != (element.bar, element.mount) {
            (element.bar, element.mount) = right;
            repaired.push(element.name.clone());
        }
    }
    match repaired.as_slice() {
        [] => Vec::new(),
        [one] => vec![format!("« {one} » avait un angle, une taille ou une hauteur impossible : remis d'aplomb")],
        [first, rest @ ..] => vec![format!("« {first} » et {} autre(s) projecteur(s) avaient un angle, une taille ou une hauteur impossible : remis d'aplomb", rest.len())],
    }
}

#[cfg(test)]
mod tests;
