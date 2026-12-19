//! Where fixtures added from the patch land on the plan: rows across the
//! stage, from 10 % to 90 % of its width, moving heads at 9.5/12 of its
//! depth and fixed fixtures at 7.2/12 (today's places on a 20 × 12 m
//! stage), the next rows further towards the audience. Fixtures of one row
//! never touch: they are at least their body's length plus 15 cm apart (a
//! LED bar every 1.25 m). A new batch goes on after the fixtures of its
//! kind already in the rows, patched or not, and skips any row crossed by
//! another fixture. Rows are never clamped: a big batch may pass the
//! stage's edge.
//!
//! `place` is called by `patch_bridge::add`, on the window's thread, when
//! the add dialog confirms. It walks the fixtures already on the plan once
//! per row it tries.

use egui::{Pos2, Rect, Vec2};

use crate::model::{Kind, Show};

/// Depth of a kind's first row, as a part of the stage's depth.
const FIRST_ROW: [(Kind, f32); 2] = [(Kind::MovingHead, 9.5 / 12.0), (Kind::LedBar, 7.2 / 12.0)];
/// Where rows start and end across the stage, as parts of its width.
const ROW_SPAN: (f32, f32) = (0.1, 0.9);
/// The pitch of a row and the step between rows are never under these
/// (today's 1 m and 0.8 m), in metres.
const MIN_PITCH: f32 = 1.0;
const MIN_ROW_STEP: f32 = 0.8;
/// Room left between two fixtures, in metres.
const CLEARANCE: f32 = 0.15;
/// The largest body of a moving head (the wash look), in metres.
const HEAD_BODY: Vec2 = Vec2::splat(0.8);
/// A new LED bar's body, in metres: the default bar, horizontal.
const BAR_BODY: Vec2 = crate::model::Bar::DEFAULT.size();
/// Rows tried before giving up on finding free ones (only a plan crowded
/// by a damaged file gets there): the rest go on without checking.
const MAX_ROWS: usize = 10_000;

/// The rows of one kind on one stage.
#[derive(Debug, Clone, Copy)]
struct Rows {
    /// The body a slot must hold, in metres.
    body: Vec2,
    /// Metres between two fixtures of a row.
    pitch: f32,
    /// Metres between two rows.
    step: f32,
    /// First slot's x and first row's y, in stage metres.
    start: Pos2,
    /// Fixtures per row.
    per_row: usize,
}

impl Rows {
    /// The rows of `kind` on a stage of `stage` metres.
    fn of(kind: Kind, stage: Vec2) -> Self {
        let body = match kind {
            Kind::MovingHead => HEAD_BODY,
            Kind::LedBar => BAR_BODY,
        };
        let pitch = (body.x + CLEARANCE).max(MIN_PITCH);
        let step = (body.y + CLEARANCE).max(MIN_ROW_STEP);
        let depth = FIRST_ROW.iter().find(|(k, _)| *k == kind).map_or(0.5, |(_, d)| *d);
        let (from, to) = (stage.x * ROW_SPAN.0, stage.x * ROW_SPAN.1);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // at most 1000 m / 1 m
        let per_row = ((to - from) / pitch).floor().max(0.0) as usize + 1;
        Self { body, pitch, step, start: Pos2::new(from, stage.y * depth), per_row }
    }

    /// The centre of row `row`, slot `column`.
    fn at(self, row: usize, column: usize) -> Pos2 {
        #[allow(clippy::cast_precision_loss)] // small counts
        let (row, column) = (row as f32, column as f32);
        self.start + Vec2::new(column * self.pitch, row * self.step)
    }

    /// The band a row covers, every slot with its clearance.
    fn band(self, row: usize) -> Rect {
        let first = self.at(row, 0);
        #[allow(clippy::cast_precision_loss)] // small counts
        let length = (self.per_row - 1) as f32 * self.pitch;
        Rect::from_min_max(first, first + Vec2::new(length, 0.0)).expand2((self.body + Vec2::splat(CLEARANCE)) / 2.0)
    }

    /// The last row a body overlaps; `None` when it lies in none (above
    /// the first row, or too far to count).
    fn last_row_under(self, body: Rect) -> Option<usize> {
        let reach = (self.body.y + CLEARANCE) / 2.0;
        let first = ((body.min.y - reach - self.start.y) / self.step).ceil().max(0.0);
        let last = ((body.max.y + reach - self.start.y) / self.step).floor();
        #[allow(clippy::cast_precision_loss)] // a small bound
        let reachable = first.is_finite() && last.is_finite() && last >= first && first <= MAX_ROWS as f32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked finite and at least 0
        reachable.then(|| (last as usize).min(MAX_ROWS))
    }
}

/// A fixture already on the plan: its body and its kind.
type Placed = (Rect, Kind);

/// The bodies of every fixture on the plan whose position is a number.
fn placed(show: &Show) -> Vec<Placed> {
    show.elements
        .iter()
        .enumerate()
        .filter(|(_, e)| e.pos.x.is_finite() && e.pos.y.is_finite())
        .map(|(i, e)| (crate::canvas_draw::element_body(e, show.fixture_look(i)), e.kind))
        .collect()
}

/// Whether a body leaves `CLEARANCE` around another (a millimetre less,
/// so neighbours exactly one pitch apart count as apart).
fn apart(a: Rect, b: Rect) -> bool {
    let half = CLEARANCE / 2.0 - 1e-3;
    !a.expand(half).intersects(b.expand(half))
}

/// Where `count` new fixtures of `kind` go on `show`'s plan, in order.
#[must_use]
pub fn place(show: &Show, kind: Kind, count: usize) -> Vec<Pos2> {
    let rows = Rows::of(kind, show.stage.size());
    let mut bodies = placed(show);
    // After the last row holding a fixture of this kind (patched or not):
    // its free slots after that fixture, then the rows beyond.
    let (mut row, mut column) = bodies
        .iter()
        .filter(|(_, k)| *k == kind)
        .filter_map(|(body, _)| rows.last_row_under(*body).map(|r| (r, last_column(rows, *body))))
        .max()
        .map_or((0, 0), |(r, c)| (r, c + 1));
    let mut slots = Vec::with_capacity(count);
    while slots.len() < count {
        if column >= rows.per_row {
            (row, column) = (row + 1, 0);
            continue;
        }
        let checked = row < MAX_ROWS;
        let crossed = checked && column == 0 && bodies.iter().any(|(body, k)| *k != kind && !apart(*body, rows.band(row)));
        if crossed {
            row += 1;
            continue;
        }
        let at = rows.at(row, column);
        let body = Rect::from_center_size(at, rows.body);
        if !checked || bodies.iter().all(|(other, _)| apart(body, *other)) {
            slots.push(at);
            bodies.push((body, kind));
        }
        column += 1;
    }
    slots
}

/// The last slot of its row a body covers.
fn last_column(rows: Rows, body: Rect) -> usize {
    let reach = (rows.body.x + CLEARANCE) / 2.0;
    let last = ((body.max.x + reach - rows.start.x) / rows.pitch).floor();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to the row
    if last.is_finite() && last >= 0.0 { (last as usize).min(rows.per_row) } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Stage;
    use std::path::Path;

    fn empty_on(stage: Stage) -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.stage = stage;
        show
    }

    #[test]
    fn on_the_default_stage_new_fixtures_land_where_they_did() {
        let show = empty_on(Stage::default());
        let heads = place(&show, Kind::MovingHead, 18);
        assert_eq!(heads[0], Pos2::new(2.0, 9.5));
        assert!(heads[16].distance(Pos2::new(18.0, 9.5)) < 1e-4, "17 a row, one per metre, 2 to 18 m");
        assert!((heads[17].x - 2.0).abs() < 1e-4 && heads[17].y > 9.5, "then the next row");
        let bars = place(&show, Kind::LedBar, 2);
        assert_eq!(bars[0], Pos2::new(2.0, 7.2));
        assert!((bars[1].x - 3.25).abs() < 1e-4, "bars no longer overlap: 1.25 m apart");
    }

    #[test]
    fn rows_run_across_a_bigger_stage() {
        let show = empty_on(Stage::new(60.0, 40.0));
        let bars = place(&show, Kind::LedBar, 200);
        assert!(bars.iter().all(|p| p.x >= 6.0 - 1e-3 && p.x <= 54.0 + 1e-3), "10 % to 90 % of the width");
        assert!((bars[0].y - 40.0 * 7.2 / 12.0).abs() < 1e-4);
        let heads = place(&show, Kind::MovingHead, 1);
        assert!((heads[0].y - 40.0 * 9.5 / 12.0).abs() < 1e-4);
    }

    #[test]
    fn a_tiny_stage_still_has_one_fixture_a_row() {
        let show = empty_on(Stage::new(1.0, 1.0));
        let heads = place(&show, Kind::MovingHead, 3);
        assert_eq!(heads.len(), 3);
        assert!(heads.windows(2).all(|w| w[1].y > w[0].y));
    }
}
