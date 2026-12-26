//! The top bar's two lengths of labels (`bars::top_bar`): the full ones
//! when the window is wide enough, the short ones (« Vidéo », « DMX »,
//! « Laser », no « Master » nor the program's name…) when the full ones
//! would run into the views' tabs; and, when even the short ones do not
//! fit (a laptop's window, the narrowest one softlight allows), two rows.
//! What the bar holds changes (the Laser switch only with a laser, the
//! guest mode, the tempo source's device), so its width is measured at
//! each frame and the choice is made for the next one, the way egui's own
//! grids keep their columns. Two rows measure what one row would take,
//! from their parts.
//!
//! Kept in egui's memory, never saved. A short label keeps its icon and
//! its colour, which say the state; the full words stay in its hover.

use egui::{Context, Id};

/// Room the full labels must leave before they come back, so the bar
/// does not switch at every point of a resize.
const MARGIN: f32 = 12.0;

/// Which labels the top bar uses, and what was measured to choose them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Fit {
    /// The short labels, this frame.
    pub short: bool,
    /// Two rows, this frame (always with the short labels): the panel
    /// is taller (`bars::top_bar_height`).
    pub two_rows: bool,
    /// The width the full labels took, on the last frame drawn with them.
    wide: f32,
    /// What the short labels save, measured on the first frame drawn with
    /// them; `None` while the full labels are shown.
    saving: Option<f32>,
}

impl Fit {
    /// The choice for the next frame, from this one's: `needed`, the width
    /// the bar took on one row (on two rows: what one row would take);
    /// `room`, the width it had.
    #[must_use]
    pub fn next(self, needed: f32, room: f32) -> Self {
        if self.two_rows {
            // Back to one row only with room to spare: no flicker.
            return Self { two_rows: needed + MARGIN > room, ..self };
        }
        if !self.short {
            return Self { short: needed > room, two_rows: false, wide: needed, saving: None };
        }
        // The first short frame learns what the short labels save; the
        // next ones guess the full width from their own, so a bar that
        // holds less (guest mode off) gets its full labels back. A guess
        // too low costs one frame drawn full, then the saving is learnt
        // again.
        let saving = self.saving.unwrap_or(self.wide - needed).max(0.0);
        if needed > room {
            return Self { short: true, two_rows: true, wide: self.wide, saving: Some(saving) };
        }
        Self { short: needed + saving + MARGIN > room, two_rows: false, wide: self.wide, saving: Some(saving) }
    }
}

/// This frame's choice, kept under `id`.
#[must_use]
pub fn read(ctx: &Context, id: Id) -> Fit {
    ctx.data(|d| d.get_temp(id)).unwrap_or_default()
}

    /// Keeps the next frame's choice under `id`. A change asks for a new
/// frame, so it shows at once and not at the next move of the mouse.
pub fn keep(ctx: &Context, id: Id, fit: Fit, needed: f32, room: f32) {
    let next = fit.next(needed, room);
    if (next.short, next.two_rows) != (fit.short, fit.two_rows) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, next));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames drawn one after the other in a bar of `room` points; each
    /// takes `wide` with the full labels, `short` with the short ones.
    fn settle(mut fit: Fit, room: f32, (wide, short): (f32, f32)) -> Fit {
        for _ in 0..4 {
            fit = fit.next(if fit.short { short } else { wide }, room);
        }
        fit
    }

    #[test]
    fn the_full_labels_stay_while_they_fit() {
        let fit = settle(Fit::default(), 1900.0, (1800.0, 1450.0));
        assert!(!fit.short);
    }

    #[test]
    fn a_narrow_window_takes_the_short_labels_at_the_next_frame() {
        let first = Fit::default().next(1800.0, 1680.0);
        assert!(first.short, "one frame too wide, then short");
        assert!(settle(first, 1680.0, (1800.0, 1450.0)).short, "and it stays short");
    }

    #[test]
    fn the_full_labels_come_back_once_the_window_is_wide_enough() {
        let short = settle(Fit::default(), 1680.0, (1800.0, 1450.0));
        assert!(settle(short, 1805.0, (1800.0, 1450.0)).short, "just enough is not enough: no flicker");
        assert!(!settle(short, 1820.0, (1800.0, 1450.0)).short);
    }

    #[test]
    fn a_bar_that_holds_less_gets_its_full_labels_back() {
        // Guest mode on: 1900 full, 1550 short, in 1800 points.
        let short = settle(Fit::default(), 1800.0, (1900.0, 1550.0));
        assert!(short.short);
        // Guest mode off: 1450 short, so about 1800 full; it fits again.
        let back = settle(short, 1830.0, (1800.0, 1450.0));
        assert!(!back.short);
    }

    #[test]
    fn a_bar_that_holds_more_tries_its_full_labels_once_then_stays_short() {
        let short = settle(Fit::default(), 1700.0, (1800.0, 1450.0));
        // The window widens while a longer device name appears, in the
        // full labels only: 2000 full, still 1450 short. The old guess
        // (1800) says it fits: one frame full, then short for good.
        let mut fit = short;
        let mut changes = 0;
        for _ in 0..12 {
            let next = fit.next(if fit.short { 1450.0 } else { 2000.0 }, 1830.0);
            changes += usize::from(next.short != fit.short);
            fit = next;
        }
        assert!(fit.short);
        assert_eq!(changes, 2, "one try, then no flicker");
    }

    #[test]
    fn short_labels_that_still_do_not_fit_go_on_two_rows() {
        let fit = settle(Fit::default(), 1100.0, (1800.0, 1450.0));
        assert!(fit.short && fit.two_rows, "{fit:?}");
        assert!(!settle(Fit::default(), 1460.0, (1800.0, 1450.0)).two_rows, "the short labels fit: one row");
    }

    #[test]
    fn two_rows_come_back_to_one_once_the_short_labels_fit() {
        let two = settle(Fit::default(), 1100.0, (1800.0, 1450.0));
        assert!(settle(two, 1455.0, (1800.0, 1450.0)).two_rows, "just enough is not enough: no flicker");
        let one = settle(two, 1470.0, (1800.0, 1450.0));
        assert!(one.short && !one.two_rows, "{one:?}");
        let full = settle(two, 1900.0, (1800.0, 1450.0));
        assert!(!full.short && !full.two_rows, "a window made wide at once gets the full labels back: {full:?}");
    }

    #[test]
    fn a_window_resized_across_the_limit_changes_once() {
        let mut fit = Fit::default();
        let mut changes = 0;
        for room in [1300.0, 1300.0, 1452.0, 1452.0, 1452.0, 1452.0] {
            let next = fit.next(if fit.short { 1450.0 } else { 1800.0 }, room);
            changes += usize::from(next.two_rows != fit.two_rows);
            fit = next;
        }
        assert!(fit.two_rows);
        assert_eq!(changes, 1, "into two rows once, and they stay within the margin");
    }
}
