//! The ground a big timeline is drawn on: which part of it is seen
//! (`Sight`), the marks of its ruler, how an instant is written, and the
//! grid that catches what is moved. Pure, but for the ruler's drawing.
//!
//! Used every frame by `timelines_ui.rs`, on the window's thread.

use egui::{Align2, Pos2, Rect, Stroke, Ui};

use crate::curve_editor::Scale;
use crate::show_timeline::{BAR, Unit};
use crate::theme;

/// The closest and the furthest one can look from, in points per beat or
/// second.
const NEAREST: f32 = 400.0;
const FURTHEST: f32 = 0.02;
/// Room a number of the ruler needs.
const LABEL_ROOM: f32 = 52.0;
/// Room between two small marks.
const MARK_ROOM: f32 = 7.0;
/// An edge or a marker this close on the screen catches what is moved.
const CATCH: f32 = 7.0;
/// The steps between marks, from the finest: beats (4: a bar), seconds.
const BEAT_STEPS: [f64; 9] = [0.25, 1.0, 4.0, 16.0, 32.0, 64.0, 128.0, 512.0, 2048.0];
const SECOND_STEPS: [f64; 12] = [0.1, 0.5, 1.0, 5.0, 10.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1800.0, 3600.0];

/// The part of a timeline on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sight {
    /// The instant at the left.
    pub from: f64,
    /// Points per beat or second; `None`: all of it, as wide as there is
    /// room.
    pub per_unit: Option<f32>,
}

impl Sight {
    /// Where instants are, on a track that starts at `left` and is `width`
    /// wide, for a timeline of `length`.
    #[must_use]
    pub fn scale(&self, left: f32, width: f32, length: f64) -> Scale {
        match self.per_unit {
            Some(per_unit) => Scale { left, from: self.from, per_unit },
            None => Scale { left, from: 0.0, per_unit: whole(width, length) },
        }
    }

    /// Looks closer (`by` over 1) or further, the instant at `x` staying
    /// there.
    pub fn zoom(&mut self, by: f32, x: f32, (left, width, length): (f32, f32, f64)) {
        let before = self.scale(left, width, length);
        let per_unit = (before.per_unit * by).clamp(FURTHEST, NEAREST);
        if per_unit <= whole(width, length) {
            *self = Self::default();
            return;
        }
        let under = before.at(x);
        self.per_unit = Some(per_unit);
        self.from = under - f64::from((x - left) / per_unit);
        self.settle(width, length);
    }

    /// Moves along by `points`.
    pub fn slide(&mut self, points: f32, width: f32, length: f64) {
        if let Some(per_unit) = self.per_unit {
            self.from += f64::from(points / per_unit);
            self.settle(width, length);
        }
    }

    /// Turns the page when what plays goes out at the right.
    pub fn follow(&mut self, at: f64, before: f64, width: f32, length: f64) {
        let Some(per_unit) = self.per_unit else { return };
        let end = self.from + f64::from(width / per_unit);
        if before <= end && at > end {
            self.from = at;
            self.settle(width, length);
        }
    }

    /// Never before the start, nor further than the end.
    fn settle(&mut self, width: f32, length: f64) {
        if let Some(per_unit) = self.per_unit {
            self.from = self.from.min(length - f64::from(width / per_unit)).max(0.0);
        }
    }
}

/// Points per unit when all of a timeline is seen.
#[allow(clippy::cast_possible_truncation)] // a length of a few hours
fn whole(width: f32, length: f64) -> f32 {
    (width / (length as f32).max(0.01)).max(1e-4)
}

/// The finest step whose marks have `room` points between them.
fn step(unit: Unit, per_unit: f32, room: f32) -> f64 {
    let steps: &[f64] = if unit == Unit::Beats { &BEAT_STEPS } else { &SECOND_STEPS };
    let last = steps.last().copied().unwrap_or(1.0);
    steps.iter().copied().find(|s| s * f64::from(per_unit) >= f64::from(room)).unwrap_or(last)
}

/// An instant as the user reads it: « 12.3 » (bar, beat) on the tempo,
/// « 1:02.5 » in seconds.
#[must_use]
pub fn moment(unit: Unit, at: f64) -> String {
    match unit {
        Unit::Beats => {
            // Just under a beat is that beat.
            let at = at.max(0.0) + 1e-6;
            let bar = (at / BAR).floor();
            format!("{:.0}.{:.0}", bar + 1.0, (at - bar * BAR).floor() + 1.0)
        }
        Unit::Seconds => {
            let tenths = (at.max(0.0) * 10.0 + 1e-6).floor();
            let minutes = (tenths / 600.0).floor();
            format!("{minutes:.0}:{:04.1}", (tenths - minutes * 600.0) / 10.0)
        }
    }
}

/// `at` as the ruler numbers it: the bar alone, or without the tenths.
fn mark(unit: Unit, at: f64, step: f64) -> String {
    match unit {
        Unit::Beats if step >= BAR => format!("{:.0}", (at / BAR).round() + 1.0),
        Unit::Seconds if step >= 1.0 => {
            let seconds = at.round();
            let minutes = (seconds / 60.0).floor();
            format!("{minutes:.0}:{:02.0}", seconds - minutes * 60.0)
        }
        _ => moment(unit, at),
    }
}

/// `at` caught by the nearest of `targets` (edges, markers, the playhead)
/// if it is close on the screen, by the grid otherwise.
#[must_use]
pub fn caught(at: f64, targets: &[f64], unit: Unit, per_unit: f32) -> f64 {
    let near = f64::from(CATCH / per_unit);
    let nearest = targets.iter().copied().filter(|t| (t - at).abs() <= near).min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()));
    let grid = step(unit, per_unit, MARK_ROOM);
    nearest.unwrap_or_else(|| (at / grid).round() * grid)
}

/// The ruler: a line at each step, a number where there is room. Lines
/// go down to `bottom` over the tracks.
pub fn ruler(ui: &Ui, rect: Rect, scale: Scale, unit: Unit, length: f64) {
    let painter = ui.painter_at(rect);
    let (small, large) = (step(unit, scale.per_unit, MARK_ROOM), step(unit, scale.per_unit, LABEL_ROOM));
    let last = scale.at(rect.right()).min(length);
    let mut at = (scale.at(rect.left()) / small).floor().max(0.0) * small;
    while at <= last + 1e-6 {
        let x = scale.x(at);
        let numbered = (at / large - (at / large).round()).abs() < 1e-6;
        let top = if numbered { rect.top() } else { rect.bottom() - 5.0 };
        painter.line_segment([Pos2::new(x, top), Pos2::new(x, rect.bottom())], Stroke::new(1.0, theme::BORDER));
        if numbered {
            painter.text(Pos2::new(x + 3.0, rect.top()), Align2::LEFT_TOP, mark(unit, at, large), theme::small_font(), theme::TEXT_FAINT);
        }
        at += small;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instant_is_written_in_bars_or_in_minutes() {
        assert_eq!([0.0, 3.0, 4.0, 46.5].map(|b| moment(Unit::Beats, b)), ["1.1", "1.4", "2.1", "12.3"]);
        assert_eq!([0.0, 9.5, 62.5, 3600.0].map(|s| moment(Unit::Seconds, s)), ["0:00.0", "0:09.5", "1:02.5", "60:00.0"]);
        assert_eq!((mark(Unit::Beats, 16.0, 16.0), mark(Unit::Seconds, 90.0, 30.0)), ("5".to_owned(), "1:30".to_owned()));
    }

    #[test]
    fn looking_closer_keeps_the_instant_under_the_pointer() {
        let around = (100.0, 800.0, 128.0);
        let mut sight = Sight::default();
        let x = 420.0;
        let under = sight.scale(100.0, 800.0, 128.0).at(x);
        sight.zoom(4.0, x, around);
        assert!((sight.scale(100.0, 800.0, 128.0).at(x) - under).abs() < 1e-3);
        sight.zoom(0.1, x, around);
        assert_eq!(sight, Sight::default(), "never further than all of it");
        sight.zoom(4.0, x, around);
        sight.slide(1e9, 800.0, 128.0);
        assert!((sight.scale(100.0, 800.0, 128.0).at(900.0) - 128.0).abs() < 1e-3, "its end at the right");
        sight.slide(-1e9, 800.0, 128.0);
        assert_eq!(sight.from, 0.0);
    }

    #[test]
    fn the_page_turns_only_when_the_playhead_goes_out_of_it() {
        let mut sight = Sight { from: 0.0, per_unit: Some(10.0) };
        sight.follow(50.0, 49.9, 800.0, 400.0);
        assert_eq!(sight.from, 0.0);
        sight.follow(80.1, 79.9, 800.0, 400.0);
        assert_eq!(sight.from, 80.1);
        sight.from = 0.0;
        sight.follow(200.0, 199.9, 800.0, 400.0);
        assert_eq!(sight.from, 0.0, "the user looks elsewhere");
    }

    #[test]
    fn what_is_moved_is_caught_by_an_edge_then_by_the_grid() {
        // 10 points per beat: the grid is the beat.
        assert_eq!(caught(4.4, &[], Unit::Beats, 10.0), 4.0);
        assert_eq!(caught(4.4, &[4.7], Unit::Beats, 10.0), 4.7);
        assert_eq!(caught(4.4, &[6.0], Unit::Beats, 10.0), 4.0);
        // 1 point per second: five seconds would be too tight.
        assert_eq!(caught(62.0, &[], Unit::Seconds, 1.0), 60.0);
    }
}
