//! An LED wall as it is built: a grid of cabinets (columns × rows, the
//! same number of pixels in each), its pixel pitch, and where its pixels
//! sit in the picture its processor receives (the processor's input: the
//! screen softlight sends to).
//!
//! The wall's size in pixels is the output's picture size; with a pitch,
//! its real size in metres is the zone's size on the plan. Placed « pixel
//! pour pixel », the wall's pixels are sent one for one at a position of
//! the processor's input, with black around; otherwise (shows saved before
//! 24 November 2026) the picture is scaled to fit the input, as before.
//!
//! Used by `outputs` (zone size), `output_view` (placement, cabinet test
//! pattern) and the output inspector, on the window's thread, once per
//! frame and view at most.

use egui::{Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

/// Most cabinets across or down.
pub const MAX_CABINETS: u32 = 64;
/// Fewest and most pixels on a cabinet's side.
pub const CABINET_PIXELS: std::ops::RangeInclusive<u32> = 16..=1024;
/// Largest wall or processor input side, in pixels.
pub const MAX_SIDE: u32 = 16_384;
/// Finest and coarsest pixel pitch offered, in millimetres (0: not given).
pub const PITCHES: std::ops::RangeInclusive<f32> = 0.0..=50.0;
/// Millimetres in a metre.
const MM_PER_M: f32 = 1000.0;

/// One cabinet of the wall, for the cabinet test pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cabinet {
    /// Its number, from 1, row by row from the top left.
    pub number: u32,
    /// Its column, from 1.
    pub column: u32,
    /// Its row, from 1.
    pub row: u32,
    /// Its pixels in the wall (unturned), from the wall's top left.
    pub pixels: Rect,
}

/// The cabinets, pitch and placement of an LED wall.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LedWall {
    /// Cabinets across.
    pub columns: u32,
    /// Cabinets down.
    pub rows: u32,
    /// Pixels of one cabinet, across and down.
    pub cabinet: (u32, u32),
    /// Distance between two pixels, in millimetres; 0: not given, the
    /// zone is sized freely on the plan.
    #[serde(default)]
    pub pitch_mm: f32,
    /// Size of the picture the processor receives, in pixels: its screen.
    pub input: (u32, u32),
    /// Where the wall's top-left pixel sits in that picture.
    #[serde(default)]
    pub position: (u32, u32),
    /// Sent pixel for pixel at `position`, with black around; otherwise
    /// scaled to fit the processor's picture.
    pub pixel_exact: bool,
}

impl LedWall {
    /// A new wall: 12 × 6 cabinets of 128 × 128 pixels at 3.9 mm (a
    /// 6 × 3 m wall of 50 cm cabinets), top left of a Full HD processor.
    #[must_use]
    pub const fn new_default() -> Self {
        Self { columns: 12, rows: 6, cabinet: (128, 128), pitch_mm: 3.9, input: (1920, 1080), position: (0, 0), pixel_exact: true }
    }

    /// The wall of an output that had none yet: one cabinet the size of
    /// its picture, no pitch, scaled to fit the processor's picture as
    /// before.
    #[must_use]
    pub fn from_picture(size: (u32, u32)) -> Self {
        let size = (size.0.clamp(1, MAX_SIDE), size.1.clamp(1, MAX_SIDE));
        Self { columns: 1, rows: 1, cabinet: size, pitch_mm: 0.0, input: size, position: (0, 0), pixel_exact: false }
    }

    /// The same wall with every value within what softlight can draw (a
    /// show file may hold anything).
    #[must_use]
    pub fn repaired(self) -> Self {
        let cabinet = (self.cabinet.0.clamp(1, MAX_SIDE), self.cabinet.1.clamp(1, MAX_SIDE));
        let columns = self.columns.clamp(1, (MAX_SIDE / cabinet.0).clamp(1, MAX_CABINETS));
        let rows = self.rows.clamp(1, (MAX_SIDE / cabinet.1).clamp(1, MAX_CABINETS));
        let pitch_mm = if self.pitch_mm.is_finite() { self.pitch_mm.clamp(*PITCHES.start(), *PITCHES.end()) } else { 0.0 };
        let input = (self.input.0.clamp(1, MAX_SIDE), self.input.1.clamp(1, MAX_SIDE));
        let position = (self.position.0.min(input.0 - 1), self.position.1.min(input.1 - 1));
        Self { columns, rows, cabinet, pitch_mm, input, position, pixel_exact: self.pixel_exact }
    }

    /// The wall's size in pixels (unturned).
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        (self.columns.saturating_mul(self.cabinet.0), self.rows.saturating_mul(self.cabinet.1))
    }

    /// The wall's real size in metres (unturned), when its pitch is given.
    #[must_use]
    pub fn real_size(&self) -> Option<Vec2> {
        let (w, h) = self.size();
        #[allow(clippy::cast_precision_loss)] // wall sizes, at most 16384
        let size = Vec2::new(w as f32, h as f32) * self.pitch_mm / MM_PER_M;
        (self.pitch_mm > 0.0 && size.x.is_finite() && size.y.is_finite()).then_some(size)
    }

    /// Whether the wall, as sent (`sent`: its size, turned as the output),
    /// fits in the processor's picture at its position.
    #[must_use]
    pub const fn fits_input(&self, sent: (u32, u32)) -> bool {
        self.position.0.saturating_add(sent.0) <= self.input.0 && self.position.1.saturating_add(sent.1) <= self.input.1
    }

    /// Every cabinet, row by row from the top left.
    #[must_use]
    pub fn cabinets(&self) -> Vec<Cabinet> {
        let (cw, ch) = self.cabinet;
        (0..self.rows)
            .flat_map(|row| (0..self.columns).map(move |column| (column, row)))
            .map(|(column, row)| {
                #[allow(clippy::cast_precision_loss)] // wall sizes, at most 16384
                let pixels = Rect::from_min_size(Pos2::new(column.saturating_mul(cw) as f32, row.saturating_mul(ch) as f32), Vec2::new(cw as f32, ch as f32));
                Cabinet { number: row.saturating_mul(self.columns).saturating_add(column + 1), column: column + 1, row: row + 1, pixels }
            })
            .collect()
    }
}

/// Where a wall lands in `target`, the view of the processor's picture
/// (`input` pixels, fitted whole and centred): at `position`, `sent`
/// pixels in size, without scaling. When the target is the processor's
/// screen itself, one wall pixel is one screen pixel.
#[must_use]
pub fn placed(target: Rect, input: (u32, u32), position: (u32, u32), sent: (u32, u32)) -> Rect {
    let frame = input_frame(target, input);
    #[allow(clippy::cast_precision_loss)] // picture sizes, at most 16384
    let (scale, at, size) = (frame.width() / input.0.max(1) as f32, Vec2::new(position.0 as f32, position.1 as f32), Vec2::new(sent.0 as f32, sent.1 as f32));
    Rect::from_min_size(frame.min + at * scale, size * scale)
}

/// The processor's picture fitted whole and centred in `target`.
#[must_use]
pub fn input_frame(target: Rect, input: (u32, u32)) -> Rect {
    #[allow(clippy::cast_precision_loss)] // picture sizes, at most 16384
    let size = Vec2::new(input.0.max(1) as f32, input.1.max(1) as f32);
    let zoom = (target.width() / size.x).min(target.height() / size.y);
    Rect::from_center_size(target.center(), size * zoom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cabinets_give_the_wall_its_size_and_the_pitch_its_real_size() {
        let wall = LedWall::new_default();
        assert_eq!(wall.size(), (1536, 768));
        let real = wall.real_size().unwrap();
        assert!((real.x - 5.9904).abs() < 1e-3 && (real.y - 2.9952).abs() < 1e-3);
        let free = LedWall { pitch_mm: 0.0, ..wall };
        assert_eq!(free.real_size(), None, "no pitch: the zone is sized on the plan");
    }

    #[test]
    fn on_its_processor_s_screen_one_wall_pixel_is_one_screen_pixel() {
        // The output window fills a 1920 × 1080 screen at one point per pixel.
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let rect = placed(screen, (1920, 1080), (100, 50), (1536, 768));
        assert_eq!(rect, Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(1536.0, 768.0)));
        // At two points per pixel (a Retina Mac), still one pixel each.
        let retina = Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 540.0));
        let rect = placed(retina, (1920, 1080), (100, 50), (1536, 768));
        assert_eq!(rect, Rect::from_min_size(Pos2::new(50.0, 25.0), Vec2::new(768.0, 384.0)));
    }

    #[test]
    fn a_preview_shows_the_processor_s_picture_scaled_with_the_wall_in_place() {
        let preview = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(480.0, 400.0));
        let frame = input_frame(preview, (1920, 1080));
        assert!((frame.width() - 480.0).abs() < 1e-3 && (frame.height() - 270.0).abs() < 1e-3);
        let rect = placed(preview, (1920, 1080), (960, 0), (960, 540));
        assert!((rect.left() - frame.center().x).abs() < 1e-3 && (rect.top() - frame.top()).abs() < 1e-3);
        assert!((rect.width() - 240.0).abs() < 1e-3);
    }

    #[test]
    fn a_wall_too_big_for_its_processor_is_noticed() {
        let wall = LedWall { position: (500, 0), ..LedWall::new_default() };
        assert!(!wall.fits_input(wall.size()), "1536 px from x = 500 passes 1920");
        assert!(LedWall::new_default().fits_input((1536, 768)));
    }

    #[test]
    fn cabinets_are_numbered_row_by_row_from_the_top_left() {
        let wall = LedWall { columns: 3, rows: 2, cabinet: (100, 50), ..LedWall::new_default() };
        let cabinets = wall.cabinets();
        assert_eq!(cabinets.len(), 6);
        assert_eq!((cabinets[0].number, cabinets[0].column, cabinets[0].row), (1, 1, 1));
        assert_eq!((cabinets[4].number, cabinets[4].column, cabinets[4].row), (5, 2, 2));
        assert_eq!(cabinets[4].pixels, Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(100.0, 50.0)));
    }

    #[test]
    fn values_from_a_file_are_brought_within_bounds() {
        let wild = LedWall { columns: 0, rows: 900, cabinet: (0, 4096), pitch_mm: f32::NAN, input: (0, 99_999), position: (7, 99_999), pixel_exact: true };
        let wall = wild.repaired();
        assert_eq!((wall.columns, wall.rows), (1, 4));
        assert_eq!(wall.cabinet, (1, 4096));
        assert_eq!(wall.pitch_mm, 0.0);
        assert_eq!(wall.input, (1, MAX_SIDE));
        assert_eq!(wall.position, (0, MAX_SIDE - 1));
    }

    #[test]
    fn an_output_without_a_wall_keeps_its_picture_scaled() {
        let wall = LedWall::from_picture((2304, 800));
        assert_eq!(wall.size(), (2304, 800));
        assert!(!wall.pixel_exact);
        assert_eq!(wall.real_size(), None);
    }
}
