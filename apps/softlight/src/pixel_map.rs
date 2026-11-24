//! Pixel mapping: the colour of the canvas picture under a point of the
//! stage. `layers.rs` reads each surface's picture back small from the
//! graphics card; the latest of each is kept here (`Sampled`), and
//! `color_at` is the one function that looks a point up in them. The plan
//! (`canvas_draw`) draws with it and the DMX (`patch_bridge/light.rs`)
//! sends with it, at the same points (`cell_point`): what is drawn is what
//! is sent.
//!
//! `Layers::update` publishes the colours once per frame, on the window's
//! thread (a copy only when a new one came back). They are read on the
//! window's thread (the plan, the DMX of its frame) and on the playback
//! thread (the DMX of its ticks), always under the application's lock:
//! plain memory, never the graphics card. While the window is not drawn
//! (minimised), nothing new comes: the colours stay those of the last
//! picture, and the light goes on with them.

use egui::{Color32, Pos2, Rect};

use crate::layers::surface_visible;
use crate::model::Show;
use crate::render;
use crate::state::Setting;

/// Size of the copy of a surface's picture read back for pixel mapping.
///
/// A smooth picture needs few columns: `sample` interpolates between them,
/// so 64 already gave a 32-pixel bar its 32 different steps. Detail is what
/// asks for more: 256 columns put 35 of them under a 1.1 m bar over an 8 m
/// wide picture, about one per pixel. « Bandes » at its finest there (a band
/// every 20 cm) reaches the bar as it is; at 64 or 128 columns it does not
/// (`layers/sample_tests.rs`, tried at each size). 512 would only add detail
/// finer than the pixels of such a bar, for four times the bytes.
///
/// Cost at this size, per surface that moves and per frame, measured off
/// screen on an RTX 3070: 3 to 5 µs to take the 147 456 bytes out of the
/// mapped buffer, 1 µs to publish them, plus one pass of as many pixels on
/// the graphics card. 16:9, as pictures are drawn, and a row of 1024 bytes,
/// a multiple of the 256 the card's copies need.
pub const SAMPLE_W: u32 = 256;
/// Rows of the copy (`SAMPLE_W`).
pub const SAMPLE_H: u32 = 144;

/// The latest picture of one surface as read back, small.
#[derive(Debug, Default)]
struct Picture {
    /// Whether the surface had a picture in the last frame drawn.
    shown: bool,
    /// The frame the copy in `colors` was made in (0: none yet).
    serial: u64,
    /// Columns and rows of `colors`.
    size: (usize, usize),
    /// RGBA, top row first.
    colors: Vec<[u8; 4]>,
}

/// The latest picture of every surface, small: what pixel mapping reads.
#[derive(Debug, Default)]
pub struct Sampled {
    /// In the show's order of surfaces.
    surfaces: Vec<Picture>,
}

/// One surface's picture as read back, to publish.
#[derive(Debug, Clone, Copy)]
pub struct ReadBack<'a> {
    /// Whether the surface has a picture in this frame.
    pub shown: bool,
    /// The frame `colors` was made in: copied only when it changed.
    pub serial: u64,
    /// Columns and rows of `colors`.
    pub size: (u32, u32),
    /// RGBA, top row first.
    pub colors: &'a [[u8; 4]],
}

impl Sampled {
    /// Takes every surface's latest picture. A picture that has not
    /// changed is not copied again; copies reuse their memory.
    pub fn publish<'a>(&mut self, surfaces: impl ExactSizeIterator<Item = ReadBack<'a>>) {
        self.surfaces.resize_with(surfaces.len(), Picture::default);
        for (picture, read) in self.surfaces.iter_mut().zip(surfaces) {
            picture.shown = read.shown;
            if picture.serial == read.serial && picture.colors.len() == read.colors.len() {
                continue;
            }
            picture.serial = read.serial;
            picture.size = (read.size.0 as usize, read.size.1 as usize);
            picture.colors.clear();
            picture.colors.extend_from_slice(read.colors);
        }
    }

    /// Forgets every picture (another show is put in place).
    pub fn clear(&mut self) {
        self.surfaces.clear();
    }
}

impl Picture {
    /// The colour at `uv` (0..1, top row first), between the four nearest
    /// texels; at the edges, the edge's own.
    fn sample(&self, uv: Pos2) -> Option<[u8; 4]> {
        let (width, height) = self.size;
        if width == 0 || height == 0 || self.colors.len() < width * height {
            return None;
        }
        // Texel centres are at half a texel: position 0.5 is texel 0.
        let at = |t: f32, count: usize| {
            #[allow(clippy::cast_precision_loss)] // a few hundred texels
            let position = (t.clamp(0.0, 1.0) * count as f32 - 0.5).clamp(0.0, (count - 1) as f32);
            let low = position.floor();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // within the texels
            let low_index = low as usize;
            (low_index, (low_index + 1).min(count - 1), position - low)
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (at(uv.x, width), at(uv.y, height));
        let texel = |x: usize, y: usize| self.colors.get(y * width + x).copied().unwrap_or_default();
        let (top, bottom) = ((texel(x0, y0), texel(x1, y0)), (texel(x0, y1), texel(x1, y1)));
        Some(std::array::from_fn(|c| {
            let row = |(a, b): ([u8; 4], [u8; 4])| f32::from(a[c]) + (f32::from(b[c]) - f32::from(a[c])) * fx;
            let value = row(top) + (row(bottom) - row(top)) * fy;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // between two bytes
            let byte = value.round() as u8;
            byte
        }))
    }
}

/// Colour of the canvas at a stage point: the topmost visible surface
/// there (its opacity applied), black under a mask, `None` where no
/// surface plays. The one function the plan and the DMX ask, for every
/// pixel-mapped fixture (each pixel of an LED bar), every frame and tick.
#[must_use]
pub fn color_at(show: &Show, sampled: &Sampled, pos: Pos2) -> Option<Color32> {
    let visible = show.surfaces.iter().enumerate().rev().filter(|(i, _)| surface_visible(show, *i));
    let (index, surface, uv) = visible.filter_map(|(i, s)| s.covered_at(pos).map(|uv| (i, s, uv))).next()?;
    if surface.mask {
        return Some(Color32::BLACK);
    }
    let picture = sampled.surfaces.get(index).filter(|p| p.shown)?;
    // Same order as the drawn mesh: spread over the group, then the frame.
    let uv = if show.output.index(Setting::SurfaceSpan(index)).is_some() {
        let bounds = show.picture_bounds(index);
        let size = bounds.size().max(egui::Vec2::splat(1e-3));
        Pos2::new((pos.x - bounds.left()) / size.x, (pos.y - bounds.top()) / size.y)
    } else {
        uv
    };
    let [r, g, b, _] = picture.sample(uv)?;
    let opacity = show.output.number(Setting::SurfaceOpacity(index), 1.0).clamp(0.0, 1.0);
    let dim = |c: u8| render::byte(f32::from(c) / 255.0 * opacity);
    Some(Color32::from_rgb(dim(r), dim(g), dim(b)))
}

/// Whether fixture `index` takes the canvas picture under it: its pixel
/// mapping is on.
#[must_use]
pub fn mapped(show: &Show, index: usize) -> bool {
    show.output.flag(Setting::FixturePixelMap(index))
}

/// Colour of fixture `index` at a stage point: the canvas picture there if
/// its pixel mapping is on (black where no surface plays), otherwise its
/// own colour.
#[must_use]
pub fn fixture_color(show: &Show, sampled: &Sampled, index: usize, pos: Pos2) -> Color32 {
    if mapped(show, index) { color_at(show, sampled, pos).unwrap_or(Color32::BLACK) } else { show.fixture_color(index) }
}

/// The point where cell `cell` of a fixture of `cells` takes its colour:
/// for an LED bar (`along`), its pixels one after the other from the left
/// end of its body; otherwise, and for the whole fixture (cell 0), the
/// body's centre.
#[must_use]
pub fn cell_point(body: Rect, along: bool, cells: u16, cell: u16) -> Pos2 {
    if !along || cell == 0 || cells == 0 {
        return body.center();
    }
    let part = (f32::from(cell) - 0.5) / f32::from(cells);
    Pos2::new(body.left() + body.width() * part, body.center().y)
}

/// How bright a colour looks, 0..=1: the Rec. 709 weights of its red,
/// green and blue (as video levels, without undoing their gamma, so a grey
/// picture gives its own value).
#[must_use]
pub fn luminance([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Value;
    use crate::surfaces::{Shape, Surface};
    use std::path::Path;

    /// A show with one 4 × 2 m surface from the origin, and the pictures it
    /// shows: `colors`, a `width` × `height` picture.
    fn show_and_picture(size: (u32, u32), colors: &[[u8; 4]]) -> (Show, Sampled) {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.add_surface(Surface::new("Écran", Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(4.0, 0.0), Pos2::new(4.0, 2.0), Pos2::new(0.0, 2.0)])));
        let mut sampled = Sampled::default();
        sampled.publish([ReadBack { shown: true, serial: 1, size, colors }].into_iter());
        (show, sampled)
    }

    fn red(value: u8) -> [u8; 4] {
        [value, 0, 0, 255]
    }

    #[test]
    fn the_colour_under_a_point_is_the_picture_s_there() {
        // Left half red, right half blue.
        let (mut show, sampled) = show_and_picture((2, 1), &[[255, 0, 0, 255], [0, 0, 255, 255]]);
        let at = |show: &Show, x: f32, y: f32| color_at(show, &sampled, Pos2::new(x, y));
        assert_eq!(at(&show, 0.5, 1.0), Some(Color32::from_rgb(255, 0, 0)));
        assert_eq!(at(&show, 3.8, 1.0), Some(Color32::from_rgb(0, 0, 255)));
        assert_eq!(at(&show, 2.0, 1.0), Some(Color32::from_rgb(128, 0, 128)), "in between");
        assert_eq!(at(&show, 5.0, 1.0), None, "no surface there");
        show.output.set(Setting::SurfaceOpacity(0), Value::Number(0.5));
        assert_eq!(at(&show, 0.5, 1.0), Some(Color32::from_rgb(128, 0, 0)));
        show.surfaces[0].mask = true;
        assert_eq!(at(&show, 0.5, 1.0), Some(Color32::BLACK), "a mask hides what is under it");
    }

    #[test]
    fn a_gradient_is_interpolated_between_columns() {
        let (show, sampled) = show_and_picture((4, 1), &[red(0), red(80), red(160), red(240)]);
        let level = |x: f32| color_at(&show, &sampled, Pos2::new(x, 1.0)).unwrap().r();
        assert_eq!(level(0.5), 0, "a texel's own colour at its centre");
        assert_eq!(level(1.5), 80);
        assert_eq!(level(2.0), 120, "half way between two");
        assert_eq!((level(0.01), level(3.99)), (0, 240), "the edges keep the edge's colour");
        let levels: Vec<u8> = (0..32).map(|i| level(0.5 + (i as f32) * 3.0 / 32.0)).collect();
        assert!(levels.windows(2).all(|w| w[0] < w[1]), "32 points, 32 steps: {levels:?}");
    }

    #[test]
    fn only_a_picture_shown_now_colours_a_fixture() {
        let (mut show, mut sampled) = show_and_picture((1, 1), &[red(200)]);
        let pos = Pos2::new(2.0, 1.0);
        show.elements.push(crate::model::Element { name: "Barre".to_owned(), kind: crate::model::Kind::LedBar, profile: crate::fixtures::BAR, group: None, pos, address: "—".to_owned(), locked: false, fixture: None });
        show.output.set(Setting::FixtureColor(0), Value::Color(Color32::from_rgb(10, 20, 30)));
        assert_eq!(fixture_color(&show, &sampled, 0, pos), Color32::from_rgb(10, 20, 30), "pixel mapping off: its own colour");
        show.output.set(Setting::FixturePixelMap(0), Value::Flag(true));
        assert_eq!(fixture_color(&show, &sampled, 0, pos), Color32::from_rgb(200, 0, 0));
        // The surface has no picture this frame: black, as where none is.
        sampled.publish([ReadBack { shown: false, serial: 1, size: (1, 1), colors: &[red(200)] }].into_iter());
        assert_eq!(fixture_color(&show, &sampled, 0, pos), Color32::BLACK);
        sampled.publish([ReadBack { shown: true, serial: 2, size: (1, 1), colors: &[red(90)] }].into_iter());
        assert_eq!(fixture_color(&show, &sampled, 0, pos), Color32::from_rgb(90, 0, 0), "a new picture came");
        sampled.clear();
        assert_eq!(fixture_color(&show, &sampled, 0, pos), Color32::BLACK, "another show");
    }

    #[test]
    fn a_bar_s_cells_go_along_it_from_the_left() {
        let body = Rect::from_min_size(Pos2::new(2.0, 1.0), egui::Vec2::new(1.0, 0.2));
        assert_eq!(cell_point(body, true, 4, 1), Pos2::new(2.125, 1.1));
        assert_eq!(cell_point(body, true, 4, 4), Pos2::new(2.875, 1.1));
        assert_eq!(cell_point(body, true, 4, 0), body.center(), "the whole bar: its centre");
        assert_eq!(cell_point(body, true, 0, 1), body.center());
        assert_eq!(cell_point(body, false, 4, 2), body.center(), "not a bar: one point");
    }

    #[test]
    fn luminance_weighs_the_colours_and_keeps_greys() {
        assert!((luminance([0.5, 0.5, 0.5]) - 0.5).abs() < 1e-6);
        assert!((luminance([1.0, 1.0, 1.0]) - 1.0).abs() < 1e-6);
        assert!(luminance([0.0, 1.0, 0.0]) > luminance([1.0, 0.0, 0.0]), "green looks brighter than red");
    }
}
