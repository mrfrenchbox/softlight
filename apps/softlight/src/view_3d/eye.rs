//! From where the 3D view is looked at, and where a point of the room lands
//! on the screen: a perspective, nothing more. The room is the one of the
//! 3D export (`sl_gdtf::mvr::Place`): metres, X towards the right seen from
//! the audience, Y upstage, Z up, counted from the middle of the front edge.
//!
//! Pure functions, tested without a window; used by `view_3d.rs` and
//! `view_3d/paint.rs` on the window's thread.

use egui::{Pos2, Rect, Vec2};

/// A point or a direction of the room.
pub type P3 = [f32; 3];

/// Nothing nearer than this, in metres, is drawn.
const NEAR: f32 = 0.2;
/// The height of the view over the distance it is seen from: about 48° up
/// and down.
const LENS: f32 = 1.1;
/// Radians turned by one point of a drag.
const TURN: f32 = 0.006;
/// Never quite from straight above nor from under the floor, in radians.
const PITCH: (f32, f32) = (-0.05, 1.55);
/// How much of the view the whole stage fills, and by how much one steps
/// back to find it.
const FILLED: f32 = 0.9;
const BACK: f32 = 1.05;
/// How near and how far one may go, in metres.
const DISTANCE: (f32, f32) = (1.0, 3000.0);

pub fn add(a: P3, b: P3, times: f32) -> P3 {
    [a[0] + b[0] * times, a[1] + b[1] * times, a[2] + b[2] * times]
}

pub fn sub(a: P3, b: P3) -> P3 {
    add(a, b, -1.0)
}

pub fn dot(a: P3, b: P3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The same direction, one metre long (nothing stays nothing).
pub fn unit(a: P3) -> P3 {
    let long = dot(a, a).sqrt();
    if long > f32::EPSILON { a.map(|v| v / long) } else { a }
}

/// The places one looks from with a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seat {
    Audience,
    Side,
    Above,
}

/// Where one looks from: around a point, at a distance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eye {
    target: P3,
    /// Radians around the vertical; 0 looks upstage, from the audience.
    yaw: f32,
    /// Radians down.
    pitch: f32,
    distance: f32,
}

impl Eye {
    /// The whole stage (its size in metres, its highest fixture) seen from
    /// one of the usual places, in a view of `size` points.
    pub fn on(stage: Vec2, highest: f32, from: Seat, size: Vec2) -> Self {
        let (yaw, pitch) = match from {
            Seat::Audience => (0.0, 0.16),
            Seat::Side => (0.9, 0.35),
            Seat::Above => (0.0, PITCH.1),
        };
        let mut eye = Self { target: [0.0, stage.y / 2.0, highest * 0.45], yaw, pitch, distance: DISTANCE.0 };
        // Backwards until every corner is in the view.
        let view = Rect::from_center_size(Pos2::ZERO, size.max(Vec2::splat(1.0)));
        let inside = view.scale_from_center(FILLED);
        let corners = [0.0, highest].into_iter().flat_map(|z| [[-0.5, 0.0], [0.5, 0.0], [-0.5, 1.0], [0.5, 1.0]].map(|[x, y]| [x * stage.x, y * stage.y, z]));
        while eye.distance < DISTANCE.1 && !corners.clone().all(|corner| eye.view(view).point(corner).is_some_and(|p| inside.contains(p))) {
            eye.distance *= BACK;
        }
        eye
    }

    /// Turned around what it looks at by a drag, in screen points.
    pub fn turned(self, drag: Vec2) -> Self {
        Self { yaw: (self.yaw + drag.x * TURN).rem_euclid(std::f32::consts::TAU), pitch: (self.pitch + drag.y * TURN).clamp(PITCH.0, PITCH.1), ..self }
    }

    /// Moved sideways and up by a drag, so what is looked at follows the
    /// pointer in a view `tall` points high.
    pub fn moved(self, drag: Vec2, tall: f32) -> Self {
        let [_, right, up] = self.axes();
        let metres = self.distance / (tall.max(1.0) * LENS);
        Self { target: add(add(self.target, right, -drag.x * metres), up, drag.y * metres), ..self }
    }

    /// Nearer (`times` above 1) or further.
    pub fn nearer(self, times: f32) -> Self {
        Self { distance: (self.distance / times.max(0.01)).clamp(DISTANCE.0, DISTANCE.1), ..self }
    }

    /// Ahead, to the right, up.
    fn axes(self) -> [P3; 3] {
        let (yaw, pitch) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        let ahead = [yaw.0 * pitch.1, yaw.1 * pitch.1, -pitch.0];
        let right = [yaw.1, -yaw.0, 0.0];
        [ahead, right, cross(right, ahead)]
    }

    /// What it sees in `rect`.
    pub fn view(self, rect: Rect) -> View {
        let [ahead, right, up] = self.axes();
        View { eye: add(self.target, ahead, -self.distance), ahead, right, up, center: rect.center(), focal: rect.height() * LENS }
    }
}

/// An eye and the rectangle it is drawn in.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub eye: P3,
    ahead: P3,
    right: P3,
    up: P3,
    center: Pos2,
    focal: f32,
}

impl View {
    /// How far ahead a point is, in metres; negative behind.
    pub fn depth(&self, p: P3) -> f32 {
        dot(sub(p, self.eye), self.ahead)
    }

    /// Where a point lands on the screen; `None` behind the eye.
    pub fn point(&self, p: P3) -> Option<Pos2> {
        let depth = self.depth(p);
        (depth > NEAR).then(|| {
            let from = sub(p, self.eye);
            self.center + Vec2::new(dot(from, self.right), -dot(from, self.up)) * (self.focal / depth)
        })
    }

    /// The part of a line that is ahead of the eye.
    pub fn line(&self, a: P3, b: P3) -> Option<[Pos2; 2]> {
        let cut = |p: P3, other: P3| {
            let (here, there) = (self.depth(p), self.depth(other));
            if here > NEAR { p } else { add(p, sub(other, p), (NEAR * 1.01 - here) / (there - here)) }
        };
        if self.depth(a) <= NEAR && self.depth(b) <= NEAR {
            return None;
        }
        Some([self.point(cut(a, b))?, self.point(cut(b, a))?])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: Vec2 = Vec2::new(12.0, 8.0);

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(800.0, 400.0))
    }

    #[test]
    fn from_the_audience_the_right_is_at_the_right_and_up_is_up() {
        let view = Eye::on(STAGE, 4.0, Seat::Audience, rect().size()).view(rect());
        let at = |p| view.point(p).unwrap();
        assert!(at([3.0, 4.0, 2.0]).x > at([-3.0, 4.0, 2.0]).x);
        assert!(at([0.0, 4.0, 4.0]).y < at([0.0, 4.0, 0.0]).y);
        assert!(view.depth([0.0, 8.0, 0.0]) > view.depth([0.0, 0.0, 0.0]), "the back is further");
        // The whole stage is in the view, from each place.
        for from in [Seat::Audience, Seat::Side, Seat::Above] {
            let view = Eye::on(STAGE, 4.0, from, rect().size()).view(rect());
            for corner in [[-6.0, 0.0, 0.0], [6.0, 0.0, 0.0], [-6.0, 8.0, 4.0], [6.0, 8.0, 4.0]] {
                assert!(view.point(corner).is_some_and(|p| rect().contains(p)), "{from:?} {corner:?} {:?}", view.point(corner));
            }
        }
        // From above, upstage is up, as on the plan.
        let above = Eye::on(STAGE, 4.0, Seat::Above, rect().size()).view(rect());
        assert!(above.point([0.0, 8.0, 0.0]).unwrap().y < above.point([0.0, 0.0, 0.0]).unwrap().y);
    }

    #[test]
    fn dragging_turns_moves_and_the_wheel_comes_nearer() {
        let eye = Eye::on(STAGE, 4.0, Seat::Audience, rect().size());
        let target = eye.target;
        for turned in [eye.turned(Vec2::new(300.0, 40.0)), eye.turned(Vec2::new(0.0, 9000.0)), eye.nearer(3.0)] {
            assert!(turned.view(rect()).point(target).unwrap().distance(rect().center()) < 0.1, "still around the same point");
        }
        let moved = eye.moved(Vec2::new(30.0, -20.0), rect().height()).view(rect());
        assert!(moved.point(target).unwrap().distance(rect().center() + Vec2::new(30.0, -20.0)) < 0.5, "it follows the pointer");
        assert!(eye.nearer(1e9).distance >= DISTANCE.0 && eye.nearer(0.0).distance <= DISTANCE.1);
    }

    #[test]
    fn nothing_behind_the_eye_is_drawn() {
        let view = Eye::on(STAGE, 4.0, Seat::Audience, rect().size()).view(rect());
        let behind = [0.0, -500.0, 1.0];
        assert_eq!(view.point(behind), None);
        assert_eq!(view.line(behind, [1.0, -500.0, 1.0]), None);
        let [a, b] = view.line(behind, [0.0, 4.0, 1.0]).unwrap();
        assert!(a.x.is_finite() && a.y.is_finite() && b.distance(view.point([0.0, 4.0, 1.0]).unwrap()) < 0.01);
    }
}
