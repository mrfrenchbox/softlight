//! Surfaces and fixed fixtures that a big timeline moves, stretches and
//! turns. Their place on the plan stays what it is for the whole show (a
//! correction on site goes for every scene): a curve only says how far from
//! there they are now, and they are back when the timeline is taken out.
//!
//! Such a curve exists in the big timelines only: neither the scenes, nor
//! the cues, nor the hand hold a place.
//!
//! What is seen and what is sent both ask here: the picture of a surface
//! (`surface_draw`, so the plan and the outputs), the colours the pixels
//! take from it (`pixel_map`), where those pixels are (`patch_bridge::light`
//! and the plan, `Show::element_out`), and the pointer. The points a hand
//! drags stay at the place of the plan.
//!
//! Plain numbers, read on the window's and the playback threads, under the
//! application's lock.

use std::borrow::Cow;

use egui::{Pos2, Vec2};

use crate::model::{Bar, Element, Kind, Show};
use crate::state::{Setting, State};

/// Smaller than this part of its size, it is not there any more.
const VANISHED: f32 = 1e-3;
const TURN: f32 = 360.0;

/// What of a place a curve moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Place {
    /// Metres to the right of its place on the plan.
    Right,
    /// Metres above it, as the plan is seen.
    Up,
    /// Times its size.
    Size,
    /// Degrees clockwise, as many turns as wanted.
    Turn,
}

impl Place {
    pub const ALL: [Self; 4] = [Self::Right, Self::Up, Self::Size, Self::Turn];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Right => "Gauche-droite",
            Self::Up => "Haut-bas",
            Self::Size => "Taille",
            Self::Turn => "Angle",
        }
    }

    /// Where it is when nothing moves it.
    #[must_use]
    pub const fn rest(self) -> f32 {
        match self {
            Self::Size => 1.0,
            _ => 0.0,
        }
    }

    /// The rest nearest to `from`: turned twice round is straight already.
    #[must_use]
    pub fn rest_near(self, from: f32) -> f32 {
        if self == Self::Turn { (from / TURN).round() * TURN } else { self.rest() }
    }

    /// What a curve shows from its bottom to its top, on a stage of this
    /// size; a key beyond makes it larger.
    #[must_use]
    pub fn usual(self, stage: Vec2) -> (f32, f32) {
        match self {
            Self::Right => (-stage.x / 2.0, stage.x / 2.0),
            Self::Up => (-stage.y / 2.0, stage.y / 2.0),
            Self::Size => (0.0, 2.0),
            Self::Turn => (-TURN, TURN),
        }
    }

    /// The furthest a key may go.
    #[must_use]
    pub const fn limits(self) -> (f32, f32) {
        match self {
            Self::Right | Self::Up => (-1000.0, 1000.0),
            Self::Size => (0.0, 20.0),
            Self::Turn => (-36_000.0, 36_000.0),
        }
    }

    /// What a typed value means.
    #[must_use]
    pub const fn help(self) -> Option<&'static str> {
        match self {
            Self::Right => Some("Depuis sa place sur le plan ; négatif : vers la gauche."),
            Self::Up => Some("Depuis sa place sur le plan ; négatif : vers le bas."),
            Self::Size => None,
            Self::Turn => Some("360° : un tour ; négatif : dans l'autre sens."),
        }
    }

    /// `v` for the user.
    #[must_use]
    pub fn text(self, v: f32) -> String {
        match self {
            Self::Right if v < 0.0 => format!("{:.2} m à gauche", -v),
            Self::Right => format!("{v:.2} m à droite"),
            Self::Up if v < 0.0 => format!("{:.2} m plus bas", -v),
            Self::Up => format!("{v:.2} m plus haut"),
            Self::Size => format!("{:.0} %", v * 100.0),
            Self::Turn => format!("{v:.0}°"),
        }
    }
}

/// How far something is from its place on the plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    /// Its middle on the plan: it grows and turns around it.
    center: Pos2,
    offset: Vec2,
    size: f32,
    turn: f32,
    /// The direction of the plan's right, once turned.
    right: Vec2,
}

impl Move {
    /// What the output says of a place, `setting` naming each part of it;
    /// `None` when nothing moves it.
    fn read(output: &State, center: Pos2, setting: impl Fn(Place) -> Setting) -> Option<Self> {
        if !output.moves_places() {
            return None;
        }
        let [right, up, size, turn] = Place::ALL.map(|place| {
            let (low, high) = place.limits();
            let value = output.number(setting(place), place.rest());
            if value.is_finite() { value.clamp(low, high) } else { place.rest() }
        });
        let moved = [right, up, size - 1.0, turn].iter().any(|v| v.abs() > 1e-5);
        moved.then(|| Self { center, offset: Vec2::new(right, -up), size, turn, right: Vec2::angled((turn % TURN).to_radians()) })
    }

    /// Where a point of its place on the plan is now.
    #[must_use]
    pub fn there(&self, p: Pos2) -> Pos2 {
        let d = (p - self.center) * self.size;
        self.center + self.offset + self.right * d.x + self.down() * d.y
    }

    /// The point of its place on the plan that is now at `p`; none once it
    /// has shrunk to nothing.
    #[must_use]
    pub fn back(&self, p: Pos2) -> Option<Pos2> {
        let d = (p - self.center - self.offset) / self.size;
        self.seen().then(|| self.center + Vec2::new(d.dot(self.right), d.dot(self.down())))
    }

    /// Whether it still has a size.
    #[must_use]
    pub fn seen(&self) -> bool {
        self.size > VANISHED
    }

    fn down(&self) -> Vec2 {
        Vec2::new(-self.right.y, self.right.x)
    }

    /// « 1,20 m à droite · 150 % », for the inspector.
    #[must_use]
    pub fn text(&self) -> String {
        let parts = [(Place::Right, self.offset.x), (Place::Up, -self.offset.y), (Place::Size, self.size), (Place::Turn, self.turn)];
        parts.into_iter().filter(|(place, v)| (v - place.rest()).abs() > 1e-5).map(|(place, v)| place.text(v)).collect::<Vec<_>>().join(" · ")
    }
}

impl Show {
    /// How surface `index` is moved now, if it is.
    #[must_use]
    pub fn surface_move(&self, index: usize) -> Option<Move> {
        let center = self.surfaces.get(index)?.shape.bounds().center();
        Move::read(&self.output, center, |place| Setting::SurfacePlace(index, place))
    }

    /// How fixed fixture `index` is moved now, if it is.
    #[must_use]
    pub fn element_move(&self, index: usize) -> Option<Move> {
        let element = self.elements.get(index).filter(|e| e.kind == Kind::LedBar)?;
        Move::read(&self.output, element.pos, |place| Setting::FixturePlace(index, place))
    }

    /// Fixture `index` where it is now: as on the plan, or moved.
    #[must_use]
    pub fn element_out(&self, index: usize) -> Option<Cow<'_, Element>> {
        let element = self.elements.get(index)?;
        let Some(moved) = self.element_move(index) else { return Some(Cow::Borrowed(element)) };
        let side = |v: f32| (v * moved.size).clamp(Bar::MIN_SIDE, Bar::MAX_SIDE);
        let bar = Bar { length: side(element.bar.length), width: side(element.bar.width), ..element.bar }.turned_to(element.bar.angle + moved.turn % TURN);
        Some(Cow::Owned(Element { pos: moved.there(element.pos), bar, ..element.clone() }))
    }

    /// The settings of the place of what is chosen, for a big timeline.
    #[must_use]
    pub fn place_settings(&self) -> Vec<Setting> {
        use crate::model::{ANIMATABLE_FIXTURES, Focus};
        match self.focus {
            Focus::Surface(i) if i < self.surfaces.len() => Place::ALL.map(|place| Setting::SurfacePlace(i, place)).to_vec(),
            Focus::Fixtures => {
                let fixed = self.selection.iter().filter(|i| self.elements.get(**i).is_some_and(|e| e.kind == Kind::LedBar));
                fixed.take(ANIMATABLE_FIXTURES).flat_map(|i| Place::ALL.map(|place| Setting::FixturePlace(*i, place))).collect()
            }
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
