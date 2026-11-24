//! The stage (« plateau »): the playing area drawn on the plan, its size
//! for each show, and changing that size around a fixed point chosen on a
//! 3 × 3 grid (« axe + nez de scène » by default), like the canvas size of
//! a picture editor.
//!
//! Plan coordinates are metres from the stage's lointain-jardin corner (top
//! left, audience at the bottom), so the stage is always (0, 0)–(W, D). A
//! resize around another point therefore moves everything placed by one
//! vector: fixtures, surface shapes, output zones, the outline being drawn
//! with the pen, locked or not, so the outputs keep showing the same
//! picture. Warp offsets, cut-outs and picture framing are relative to their
//! surface and stay as they are. Retyping the old size with the same point
//! puts everything back (within f32 rounding).
//!
//! Called on the window's thread: the inspector's « Plateau » section
//! (`inspector_stage.rs`) on « Appliquer », the canvas file (`document.rs`)
//! when a show opens, and whoever places a new item (`new_item_center`).

use egui::{Pos2, Rect, Vec2};

use super::Show;

/// A new show's stage width, in metres.
const DEFAULT_WIDTH: f32 = 20.0;
/// A new show's stage depth, in metres.
const DEFAULT_DEPTH: f32 = 12.0;
/// Why a resize is refused during a show.
pub const LIVE_REFUSAL: &str = "taille du plateau verrouillée en Live";

/// The size of a show's stage, in metres: 20 × 12 for a new show and for
/// shows saved before the size was kept. Each side stays within
/// `Stage::MIN_SIDE..=Stage::MAX_SIDE`: it is only built through
/// `Stage::new`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Stage {
    /// Across the plan, jardin to cour.
    width: f32,
    /// Up the plan, nez de scène to lointain.
    depth: f32,
}

impl Default for Stage {
    fn default() -> Self {
        Self { width: DEFAULT_WIDTH, depth: DEFAULT_DEPTH }
    }
}

/// One side kept within the limits; a value that is not a number gives
/// that side's default.
fn side(value: f32, default: f32) -> f32 {
    if value.is_finite() { value.clamp(Stage::MIN_SIDE, Stage::MAX_SIDE) } else { default }
}

impl Stage {
    /// The smallest side of a stage, in metres.
    pub const MIN_SIDE: f32 = 1.0;
    /// The largest side of a stage, in metres.
    pub const MAX_SIDE: f32 = 1000.0;

    /// A stage of this size, each side kept within 1..=1000 m; a side that
    /// is not a number (typed « nan », read as infinite) takes the default.
    #[must_use]
    pub fn new(width: f32, depth: f32) -> Self {
        Self { width: side(width, DEFAULT_WIDTH), depth: side(depth, DEFAULT_DEPTH) }
    }

    /// The size read from a show file, put right if it is impossible (a file
    /// edited by hand or damaged), with the warning to show then.
    #[must_use]
    pub fn repaired(width: f32, depth: f32) -> (Self, Option<String>) {
        let stage = Self::new(width, depth);
        let changed = stage.width.to_bits() != width.to_bits() || stage.depth.to_bits() != depth.to_bits();
        let warning = changed.then(|| format!("taille du plateau impossible : remise à {} × {} m", stage.width, stage.depth));
        (stage, warning)
    }

    /// Width, in metres.
    #[must_use]
    pub const fn width(self) -> f32 {
        self.width
    }

    /// Depth, in metres.
    #[must_use]
    pub const fn depth(self) -> f32 {
        self.depth
    }

    /// Width and depth, in metres.
    #[must_use]
    pub const fn size(self) -> Vec2 {
        Vec2::new(self.width, self.depth)
    }

    /// The stage on the plan: (0, 0)–(W, D).
    #[must_use]
    pub fn rect(self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.size())
    }

    /// Its middle: where new items land when the plan has not been seen.
    #[must_use]
    pub fn center(self) -> Pos2 {
        self.rect().center()
    }
}

/// The point of the stage that stays in place when its size changes: one
/// of a 3 × 3 grid, as seen on the plan (audience at the bottom).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    /// 0 jardin (left), 1 axe, 2 cour (right).
    column: u8,
    /// 0 lointain (top), 1 middle, 2 nez de scène (bottom).
    row: u8,
}

impl Default for Anchor {
    /// « Axe + nez de scène »: how technicians measure a stage.
    fn default() -> Self {
        Self::FRONT_CENTRE
    }
}

impl Anchor {
    /// « Axe + nez de scène », the bottom middle of the plan.
    pub const FRONT_CENTRE: Self = Self { column: 1, row: 2 };

    /// The point in `column` (0 jardin, 1 axe, 2 cour) and `row` (0
    /// lointain, 1 middle, 2 nez de scène); larger values count as 2.
    #[must_use]
    pub fn new(column: u8, row: u8) -> Self {
        Self { column: column.min(2), row: row.min(2) }
    }

    /// Where it lies across the stage: 0, ½ or 1 of the width and depth.
    #[must_use]
    pub fn factors(self) -> Vec2 {
        Vec2::new(f32::from(self.column), f32::from(self.row)) / 2.0
    }

    /// Its name, for the grid's tooltips.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match (self.row, self.column) {
            (0, 0) => "lointain jardin",
            (0, 1) => "axe + lointain",
            (0, _) => "lointain cour",
            (1, 0) => "milieu jardin",
            (1, 1) => "centre du plateau",
            (1, _) => "milieu cour",
            (_, 0) => "nez de scène jardin",
            (_, 1) => "axe + nez de scène",
            _ => "nez de scène cour",
        }
    }
}

/// What the inspector's « Plateau » section holds before « Appliquer »:
/// the size typed and the fixed point. Never saved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageEdit {
    /// Typed width, in metres (bounded when applied).
    pub width: f32,
    /// Typed depth, in metres (bounded when applied).
    pub depth: f32,
    /// The point that stays in place.
    pub anchor: Anchor,
}

impl StageEdit {
    /// Starts from the stage as it is, with the default fixed point.
    #[must_use]
    pub fn of(stage: Stage) -> Self {
        Self { width: stage.width, depth: stage.depth, anchor: Anchor::default() }
    }

    /// The size typed, bounded.
    #[must_use]
    pub fn size(self) -> Stage {
        Stage::new(self.width, self.depth)
    }

    /// Where the typed stage would lie on today's plan (stage `from`),
    /// for the dashed outline drawn before « Appliquer ».
    #[must_use]
    pub fn preview(self, from: Stage) -> Rect {
        preview(from, self.size(), self.anchor)
    }
}

/// How far everything placed moves when the stage goes from `from` to `to`
/// around `anchor`: (ΔW·ax, ΔD·ay), in metres.
#[must_use]
pub fn shift(from: Stage, to: Stage, anchor: Anchor) -> Vec2 {
    (to.size() - from.size()) * anchor.factors()
}

/// Where the new stage would lie on today's plan, for the dashed preview.
#[must_use]
pub fn preview(from: Stage, to: Stage, anchor: Anchor) -> Rect {
    Rect::from_min_size(Pos2::ZERO - shift(from, to, anchor), to.size())
}

impl Show {
    /// Gives the stage a new size around `anchor`: everything placed moves
    /// by `shift`, locked items too (otherwise the rig would tear apart),
    /// and the view is asked to follow (`EditAids::view_shift`). Nothing is
    /// cut or clamped. Refused in Live. Returns the move, in metres.
    ///
    /// # Errors
    /// `LIVE_REFUSAL` in Live mode: the layout is locked during a show.
    pub fn resize_stage(&mut self, size: Stage, anchor: Anchor) -> Result<Vec2, &'static str> {
        if !self.layout_editable() {
            return Err(LIVE_REFUSAL);
        }
        let delta = shift(self.stage, size, anchor);
        self.stage = size;
        if delta != Vec2::ZERO {
            self.translate_everything(delta);
        }
        Ok(delta)
    }

    /// Moves every stored stage position by `delta`: fixtures, surface
    /// shapes, output zones, the pen's outline in progress, and the drawing
    /// aids that are stage points. Relative data (warps, cut-outs, picture
    /// framing) follows its surface by itself.
    fn translate_everything(&mut self, delta: Vec2) {
        for element in &mut self.elements {
            element.pos += delta;
        }
        for surface in &mut self.surfaces {
            surface.shape.translate(delta);
        }
        for output in &mut self.outputs {
            output.region = output.region.translate(delta);
        }
        let aids = &mut self.aids;
        aids.draft.iter_mut().for_each(|p| *p += delta);
        aids.pointer = aids.pointer.map(|p| p + delta);
        aids.view_center = aids.view_center.map(|p| p + delta);
        aids.view_shift += delta;
    }

    /// Where a new surface, output or SVG drawing lands: the middle of the
    /// plan's view (`EditAids::view_center`), or the stage's middle before
    /// the plan was shown.
    #[must_use]
    pub fn new_item_center(&self) -> Pos2 {
        self.aids
            .view_center
            .filter(|p| p.x.is_finite() && p.y.is_finite())
            .unwrap_or_else(|| self.stage.center())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Mode;
    use crate::surfaces::Cutout;
    use std::path::Path;

    fn demo() -> Show {
        Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"))
    }

    #[test]
    fn a_stage_size_stays_between_1_and_1000_metres() {
        assert_eq!(Stage::default().size(), Vec2::new(20.0, 12.0));
        assert_eq!(Stage::new(0.0, 5000.0).size(), Vec2::new(1.0, 1000.0));
        assert_eq!(Stage::new(-3.0, 37.5).size(), Vec2::new(1.0, 37.5));
        assert_eq!(Stage::new(f32::NAN, f32::INFINITY).size(), Vec2::new(20.0, 12.0), "not a number: the default");
        assert_eq!(Stage::new(f32::NEG_INFINITY, 18.0).size(), Vec2::new(20.0, 18.0));
        assert_eq!(Stage::new(60.0, 40.0).center(), Pos2::new(30.0, 20.0));
    }

    #[test]
    fn an_impossible_size_from_a_file_is_put_right_with_one_warning() {
        assert_eq!(Stage::repaired(60.0, 40.0), (Stage::new(60.0, 40.0), None));
        for (w, d) in [(0.0, 12.0), (-3.0, 12.0), (5000.0, 12.0), (f32::INFINITY, 12.0), (20.0, f32::NAN)] {
            let (stage, warning) = Stage::repaired(w, d);
            let limits = Stage::MIN_SIDE..=Stage::MAX_SIDE;
            assert!(limits.contains(&stage.width()) && limits.contains(&stage.depth()));
            assert!(warning.is_some_and(|w| w.starts_with("taille du plateau impossible")), "{w} × {d}");
        }
        assert_eq!(Stage::repaired(f32::INFINITY, 12.0).0, Stage::default());
    }

    #[test]
    fn the_fixed_point_grid_gives_halves() {
        assert_eq!(Anchor::default(), Anchor::FRONT_CENTRE);
        assert_eq!(Anchor::FRONT_CENTRE.factors(), Vec2::new(0.5, 1.0));
        assert_eq!(Anchor::new(9, 9), Anchor::new(2, 2));
        assert_eq!(Anchor::FRONT_CENTRE.label(), "axe + nez de scène");
        let (from, to) = (Stage::default(), Stage::new(60.0, 40.0));
        assert_eq!(shift(from, to, Anchor::FRONT_CENTRE), Vec2::new(20.0, 28.0));
        assert_eq!(preview(from, to, Anchor::FRONT_CENTRE), Rect::from_min_max(Pos2::new(-20.0, -28.0), Pos2::new(40.0, 12.0)), "same axe, same nez de scène");
    }

    /// Every stored stage position of a show, to compare before and after.
    fn positions(show: &Show) -> Vec<Pos2> {
        let mut all: Vec<Pos2> = show.elements.iter().map(|e| e.pos).collect();
        all.extend(show.surfaces.iter().flat_map(|s| s.shape.handles()));
        all.extend(show.outputs.iter().flat_map(|o| [o.region.min, o.region.max]));
        all.extend(show.aids.draft.iter().copied());
        all
    }

    #[test]
    fn a_resize_around_axe_and_nez_de_scene_moves_everything_by_one_vector() {
        let mut show = demo();
        show.elements[0].locked = true;
        show.surfaces[1].locked = true;
        show.outputs[0].locked = true;
        show.surfaces[1].warp = Some(crate::warp::WarpGrid::new(3, 3));
        show.surfaces[0].cutouts.push(Cutout::centered());
        show.aids.start_pen(crate::model::PenTarget::Shape);
        show.aids.draft = vec![Pos2::new(1.0, 1.0), Pos2::new(3.0, 1.5)];
        let (before, warps, cutouts, frames) = (positions(&show), show.surfaces[1].warp.clone(), show.surfaces[0].cutouts.clone(), show.surfaces[0].frame);
        let moved = show.resize_stage(Stage::new(60.0, 40.0), Anchor::FRONT_CENTRE);
        assert_eq!(moved, Ok(Vec2::new(20.0, 28.0)));
        assert_eq!(show.stage, Stage::new(60.0, 40.0));
        for (old, new) in before.iter().zip(positions(&show)) {
            assert!((new - (*old + Vec2::new(20.0, 28.0))).length() < 1e-4, "{old:?} went to {new:?}");
        }
        assert_eq!(show.surfaces[1].warp, warps, "warp offsets are relative");
        assert_eq!(show.surfaces[0].cutouts, cutouts, "cut-outs are in the surface's own frame");
        assert_eq!(show.surfaces[0].frame, frames);
        assert_eq!(show.aids.view_shift, Vec2::new(20.0, 28.0), "the view is asked to follow");
        // « Spot 1 », locked, 3 m from the jardin edge: now 23 m from it.
        assert!((show.elements[0].pos.x - (3.0 + 20.0)).abs() < 1e-4);
    }

    #[test]
    fn the_lointain_jardin_corner_moves_nothing() {
        let mut show = demo();
        let before = positions(&show);
        assert_eq!(show.resize_stage(Stage::new(60.0, 40.0), Anchor::new(0, 0)), Ok(Vec2::ZERO));
        assert_eq!(positions(&show), before);
        assert_eq!(show.aids.view_shift, Vec2::ZERO);
    }

    #[test]
    fn retyping_the_old_size_with_the_same_point_puts_everything_back() {
        let mut show = demo();
        let before = positions(&show);
        for anchor in [Anchor::FRONT_CENTRE, Anchor::new(2, 1), Anchor::new(1, 1)] {
            show.resize_stage(Stage::new(60.0, 40.0), anchor).unwrap();
            show.resize_stage(Stage::default(), anchor).unwrap();
            for (old, new) in before.iter().zip(positions(&show)) {
                assert!(old.distance(new) < 1e-4, "{anchor:?}: {old:?} came back as {new:?}");
            }
        }
        assert_eq!(show.stage, Stage::default());
    }

    #[test]
    fn live_refuses_a_resize() {
        let mut show = demo();
        show.mode = Mode::Live;
        let before = positions(&show);
        assert_eq!(show.resize_stage(Stage::new(60.0, 40.0), Anchor::FRONT_CENTRE), Err(LIVE_REFUSAL));
        assert_eq!(show.stage, Stage::default());
        assert_eq!(positions(&show), before);
    }

    #[test]
    fn new_items_land_in_the_middle_of_the_view_or_of_the_stage() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.stage = Stage::new(40.0, 20.0);
        assert_eq!(show.new_item_center(), Pos2::new(20.0, 10.0), "the plan not seen yet");
        show.aids.view_center = Some(Pos2::new(31.0, 7.5));
        assert_eq!(show.new_item_center(), Pos2::new(31.0, 7.5));
        show.aids.view_center = Some(Pos2::new(f32::NAN, 2.0));
        assert_eq!(show.new_item_center(), Pos2::new(20.0, 10.0));
    }
}
