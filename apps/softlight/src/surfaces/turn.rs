//! A surface turned by hand: by the round handle above it on the plan
//! (`canvas/turn_handle.rs`), or by « Tourner » in the inspector
//! (`surface_fit_ui::turn_row`).
//!
//! Its points are turned around its middle, and `Surface::turn` keeps the
//! angle: its picture, its holes and its fine warp are laid along two
//! directions of its own, which the points alone do not give. A quad's are
//! those of its corners; a triangle's, a circle's and a free shape's are
//! those of the rectangle around it (`Around`), upright until it is turned.
//!
//! Stage coordinates are metres with y towards the audience (down on the
//! plan): a positive angle turns clockwise, as for a bar (`model/bar.rs`).
//! A surface never turned writes no angle in the show file, and a show
//! saved before surfaces could turn has none: it is drawn as it was.
//!
//! Pure functions on plain numbers, called on the window's thread (plan,
//! inspector, meshes, opening a show) and on the playback thread (the
//! colours the pixels take from a surface, `pixel_map`), under the
//! application's lock.

use egui::{Pos2, Rect, Vec2};

use super::{Shape, Surface};
use crate::model::normalized;
use crate::warp::WarpGrid;

/// The least a side of `Around` counts for, in metres: a flat shape still
/// has coordinates of its own.
const THIN: f32 = 1e-3;

/// Two directions at right angles on the stage: its own, or turned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axes {
    /// The first one, to the right before turning: a unit vector.
    right: Vec2,
}

impl Axes {
    /// The stage's own, turned by `degrees` clockwise on the plan.
    #[must_use]
    pub fn turned(degrees: f32) -> Self {
        // Exactly the stage's when nothing turns, and no sine to work out.
        Self { right: if degrees == 0.0 { Vec2::X } else { Vec2::angled(degrees.to_radians()) } }
    }

    /// The second one, a quarter turn clockwise from the first.
    fn down(self) -> Vec2 {
        Vec2::new(-self.right.y, self.right.x)
    }

    /// A step on the stage, measured along them.
    #[must_use]
    pub fn along(self, step: Vec2) -> Vec2 {
        Vec2::new(step.dot(self.right), step.dot(self.down()))
    }

    /// The step on the stage that measures `step` along them.
    #[must_use]
    pub fn on_stage(self, step: Vec2) -> Vec2 {
        self.right * step.x + self.down() * step.y
    }
}

/// The rectangle around a shape, turned as the shape was: what its picture
/// covers and its holes are placed in, but for a quad (its corners say it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Around {
    axes: Axes,
    /// Measured along `axes`.
    pub(super) area: Rect,
}

impl Around {
    /// Its width and height, in metres.
    #[must_use]
    pub fn size(self) -> Vec2 {
        self.area.size().max(Vec2::splat(THIN))
    }

    /// Its middle on stage: what a surface turns around. The same point of
    /// the shape whatever the angle, so turning back brings it back.
    #[must_use]
    pub fn middle(self) -> Pos2 {
        self.axes.on_stage(self.area.center().to_vec2()).to_pos2()
    }

    /// The way up from its middle on stage: a unit vector.
    #[must_use]
    pub fn up(self) -> Vec2 {
        -self.axes.down()
    }

    /// How far a point of the stage is from its middle, along its sides.
    #[must_use]
    pub fn offset(self, p: Pos2) -> Vec2 {
        self.axes.along(p - self.middle())
    }

    /// The point of the stage at `uv`, 0..1 across it.
    #[must_use]
    pub fn at(self, uv: Pos2) -> Pos2 {
        let along = self.area.min + uv.to_vec2() * self.size();
        self.axes.on_stage(along.to_vec2()).to_pos2()
    }

    /// Where a point of the stage is across it, 0..1 inside.
    #[must_use]
    pub fn uv(self, p: Pos2) -> Pos2 {
        ((self.axes.along(p.to_vec2()).to_pos2() - self.area.min) / self.size()).to_pos2()
    }
}

impl Shape {
    /// The rectangle around the shape (its fine warp aside), turned by
    /// `turn` degrees. Allocates nothing: asked for each pixel of each LED
    /// bar (`Surface::covered_at`).
    #[must_use]
    pub fn around(&self, turn: f32) -> Around {
        let axes = Axes::turned(turn);
        let along = |p: Pos2| axes.along(p.to_vec2()).to_pos2();
        let of = |points: &[Pos2]| points.iter().map(|p| along(*p)).fold(Rect::NOTHING, |area, p| area.union(Rect::from_min_max(p, p)));
        let area = match self {
            Self::Quad(p) => of(p),
            Self::Triangle(p) => of(p),
            Self::Polygon(p) => of(p),
            Self::Ellipse { center, radius, turn } => {
                let own = Axes::turned(*turn);
                let reach = |way: Vec2| (own.along(way) * *radius).length();
                Rect::from_center_size(along(*center), Vec2::new(reach(axes.right), reach(axes.down())) * 2.0)
            }
        };
        Around { axes, area }
    }
}

impl Surface {
    /// The rectangle around its shape (its fine warp aside), turned as it is.
    #[must_use]
    pub fn around(&self) -> Around {
        self.shape.around(self.turn)
    }

    /// The same surface turned to `degrees` (clockwise on the plan, kept in
    /// -180..=180) around its middle, with its picture, its holes and its
    /// fine warp. As it is for an angle that is not a number.
    #[must_use]
    pub fn turned_to(&self, degrees: f32) -> Self {
        let turn = normalized(degrees);
        let (by, middle) = (turn - self.turn, self.around().middle());
        if by == 0.0 || !by.is_finite() || !middle.is_finite() {
            return self.clone();
        }
        let axes = Axes::turned(by);
        let place = |p: Pos2| middle + axes.on_stage(p - middle);
        let shape = match &self.shape {
            Shape::Quad(p) => Shape::Quad(p.map(place)),
            Shape::Triangle(p) => Shape::Triangle(p.map(place)),
            Shape::Polygon(p) => Shape::Polygon(p.iter().map(|p| place(*p)).collect()),
            Shape::Ellipse { center, radius, .. } => Shape::Ellipse { center: place(*center), radius: *radius, turn },
        };
        // Its points are kept as steps on the stage: they turn too.
        let warp = self.warp.as_ref().map(|grid| WarpGrid { offsets: grid.offsets.iter().map(|step| axes.on_stage(*step)).collect(), ..*grid });
        Self { shape, warp, turn, ..self.clone() }
    }

    /// Puts right an angle that a file edited by hand made impossible, when
    /// a show opens; what to tell the user, if anything.
    pub fn repair_turn(&mut self) -> Option<String> {
        let own = match &mut self.shape {
            Shape::Ellipse { turn, .. } => Some(turn),
            _ => None,
        };
        let mut impossible = false;
        for turn in own.into_iter().chain([&mut self.turn]) {
            impossible |= !turn.is_finite();
            *turn = if turn.is_finite() { normalized(*turn) } else { 0.0 };
        }
        impossible.then(|| format!("« {} » avait un angle impossible : remis à 0°", self.name))
    }
}

/// Whether an angle is the one of a surface never turned: not written in
/// the show file.
#[allow(clippy::trivially_copy_pass_by_ref)] // what serde calls
pub(super) fn is_straight(turn: &f32) -> bool {
    *turn == 0.0
}

#[cfg(test)]
mod tests;
