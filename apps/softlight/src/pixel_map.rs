//! Pixel mapping: the colour of the canvas picture under a point of the
//! stage. `layers.rs` reads each surface's picture back small from the
//! graphics card; the latest of each is kept here (`Sampled`), and
//! `PixelMap::color_at` is the one function that looks a point up in them.
//! Where surfaces overlap, it mixes their colours as the outputs lay them
//! (opacity and fusion, `blend_draw::Blend::over`), from the topmost down
//! to the first that hides what is below.
//! The plan (`canvas_draw`) draws with it and the DMX
//! (`patch_bridge/light.rs`) sends with it, at the same points
//! (`cell_point`): what is drawn is what is sent.
//!
//! `Layers::update` publishes the colours once per frame, on the window's
//! thread (a copy only when a new one came back). They are read on the
//! window's thread (the plan, the DMX of its frame) and on the playback
//! thread (the DMX of its ticks), always under the application's lock:
//! plain memory, never the graphics card. Before its points are looked up,
//! what each use needs of the surfaces is worked out once (`Placements`). While
//! the window is not drawn (minimised), nothing new comes: the colours stay
//! those of the last picture, and the light goes on with them.

use egui::{Color32, Pos2};

use crate::model::Show;
use crate::render;
use crate::state::Setting;

/// What it needs of each surface, worked out once.
mod placed;
/// The small pictures read back, by surface.
mod sampled;

pub use placed::Placements;
pub use sampled::{CopyRead, ReadBack, SAMPLE_H, SAMPLE_W, Sampled};

/// The colours under the points of the canvas: a show, the pictures it
/// shows, and what it takes to look points up quickly.
#[derive(Debug, Clone, Copy)]
pub struct PixelMap<'a> {
    show: &'a Show,
    sampled: &'a Sampled,
    placed: &'a Placements,
}

impl<'a> PixelMap<'a> {
    /// Reads `show`'s surfaces and pictures again into `placed` (kept by the
    /// caller, so its memory is reused), for the points looked up next.
    pub fn new(show: &'a Show, sampled: &'a Sampled, placed: &'a mut Placements) -> Self {
        placed.read(show, sampled);
        Self { show, sampled, placed }
    }

    /// The show.
    #[must_use]
    pub const fn show(&self) -> &'a Show {
        self.show
    }

    /// Colour of the canvas at a stage point: the topmost visible surface
    /// there (its opacity applied), black under a mask, `None` where no
    /// surface plays. The one function the plan and the DMX ask, for every
    /// pixel-mapped fixture (each pixel of an LED bar), every frame and tick.
    #[must_use]
    pub fn color_at(&self, pos: Pos2) -> Option<Color32> {
        let [r, g, b] = self.mixed(&mut self.placed.covering(self.show, pos), pos)?;
        Some(Color32::from_rgb(render::byte(r), render::byte(g), render::byte(b)))
    }

    /// The colours of the surfaces `covering` gives (topmost first) at
    /// `pos`, mixed down to the first that hides what is below it; black
    /// under the lowest. `None` where no surface plays.
    fn mixed<'p, I: Iterator<Item = (&'p placed::Placed, Pos2)>>(&self, covering: &mut I, pos: Pos2) -> Option<[f32; 3]> {
        let (surface, uv) = covering.next()?;
        if surface.mask {
            return Some([0.0; 3]);
        }
        let own = surface.picture.and_then(|i| self.sampled.picture(i)).and_then(|picture| picture.sample(surface.in_picture(pos, uv)));
        // A picture not read back yet hides nothing.
        let Some([r, g, b, _]) = own else { return self.mixed(covering, pos) };
        let own = [r, g, b].map(|c| f32::from(c) / 255.0);
        if surface.hides_below() {
            return Some(own);
        }
        let below = self.mixed(covering, pos).unwrap_or([0.0; 3]);
        Some(surface.blend.over(own, below, surface.opacity))
    }

    /// Colour of fixture `index` at a stage point: the canvas picture there
    /// if its pixel mapping is on (black where no surface plays), otherwise
    /// its own colour.
    #[must_use]
    pub fn fixture_color(&self, index: usize, pos: Pos2) -> Color32 {
        if mapped(self.show, index) { self.color_at(pos).unwrap_or(Color32::BLACK) } else { self.show.fixture_color(index) }
    }
}

/// Whether fixture `index` takes the canvas picture under it: its pixel
/// mapping is on.
#[must_use]
pub fn mapped(show: &Show, index: usize) -> bool {
    show.output.flag(Setting::FixturePixelMap(index))
}

/// `PixelMap::color_at` of one point, for tests.
#[cfg(test)]
pub fn color_at(show: &Show, sampled: &Sampled, pos: Pos2) -> Option<Color32> {
    PixelMap::new(show, sampled, &mut Placements::default()).color_at(pos)
}

/// `PixelMap::fixture_color` of one point, for tests.
#[cfg(test)]
pub fn fixture_color(show: &Show, sampled: &Sampled, index: usize, pos: Pos2) -> Color32 {
    PixelMap::new(show, sampled, &mut Placements::default()).fixture_color(index, pos)
}

/// The point where cell `cell` of a fixture of `cells` takes its colour,
/// on the line its pixels are spread along (`Element::pixel_line`, pixel
/// 1's end first): for a LED bar, its pixels one after the other from
/// pixel 1's end, wherever the bar is turned; for the whole fixture (cell
/// 0), the line's middle. A moving head's line is its centre twice.
#[must_use]
pub fn cell_point([first, last]: [Pos2; 2], cells: u16, cell: u16) -> Pos2 {
    if cell == 0 || cells == 0 {
        return first.lerp(last, 0.5);
    }
    let part = (f32::from(cell) - 0.5) / f32::from(cells);
    first.lerp(last, part)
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
        sampled.publish(std::iter::once(ReadBack::shown(show.surfaces[0].id, 1, size, colors)));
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
        show.elements.push(crate::model::Element { name: "Barre".to_owned(), kind: crate::model::Kind::LedBar, profile: crate::fixtures::BAR, group: None, pos, address: "—".to_owned(), locked: false, fixture: None, bar: crate::model::Bar::DEFAULT, laser: None, mount: crate::model::Mount::DEFAULT });
        show.output.set(Setting::FixtureColor(0), Value::Color(Color32::from_rgb(10, 20, 30)));
        assert_eq!(fixture_color(&show, &sampled, 0, pos), Color32::from_rgb(10, 20, 30), "pixel mapping off: its own colour");
        show.output.set(Setting::FixturePixelMap(0), Value::Flag(true));
        assert_eq!(fixture_color(&show, &sampled, 0, pos), Color32::from_rgb(200, 0, 0));
        // The surface has no picture this frame: black, as where none is.
        let id = show.surfaces[0].id;
        sampled.publish(std::iter::once(ReadBack { surface: id, shown: false, copy: None }));
        assert_eq!(fixture_color(&show, &sampled, 0, pos), Color32::BLACK);
        sampled.publish(std::iter::once(ReadBack::shown(id, 2, (1, 1), &[red(90)])));
        assert_eq!(fixture_color(&show, &sampled, 0, pos), Color32::from_rgb(90, 0, 0), "a new picture came");
        sampled.clear();
        assert_eq!(fixture_color(&show, &sampled, 0, pos), Color32::BLACK, "another show");
    }

    #[test]
    fn a_surface_that_plays_nothing_hides_nothing() {
        let (mut show, mut sampled) = show_and_picture((1, 1), &[red(200)]);
        let below = show.surfaces[0].id;
        show.add_surface(Surface::new("Vide", show.surfaces[0].shape.clone()));
        let above = show.surfaces[1].id;
        let pos = Pos2::new(2.0, 1.0);
        let publish = |sampled: &mut Sampled, serial, above_plays: bool| {
            let over = if above_plays { ReadBack::shown(above, serial, (1, 1), &[[0, 0, 90, 255]]) } else { ReadBack { surface: above, shown: false, copy: None } };
            sampled.publish([ReadBack::shown(below, serial, (1, 1), &[red(200)]), over].into_iter());
        };
        publish(&mut sampled, 1, false);
        assert_eq!(color_at(&show, &sampled, pos), Some(Color32::from_rgb(200, 0, 0)), "what is below shows");
        publish(&mut sampled, 2, true);
        assert_eq!(color_at(&show, &sampled, pos), Some(Color32::from_rgb(0, 0, 90)), "it plays: it is on top");
        publish(&mut sampled, 3, false);
        show.surfaces[1].mask = true;
        assert_eq!(color_at(&show, &sampled, pos), Some(Color32::BLACK), "a mask still hides");
    }

    #[test]
    fn a_bar_s_cells_go_along_it_from_pixel_1() {
        let line = [Pos2::new(2.0, 1.1), Pos2::new(3.0, 1.1)];
        assert_eq!(cell_point(line, 4, 1), Pos2::new(2.125, 1.1));
        assert_eq!(cell_point(line, 4, 4), Pos2::new(2.875, 1.1));
        assert_eq!(cell_point(line, 4, 0), Pos2::new(2.5, 1.1), "the whole bar: its middle");
        assert_eq!(cell_point(line, 0, 1), Pos2::new(2.5, 1.1));
        // Reversed: pixel 1 at the right end.
        assert_eq!(cell_point([line[1], line[0]], 4, 1), Pos2::new(2.875, 1.1));
        // Upright: down the bar.
        assert_eq!(cell_point([Pos2::new(1.0, 0.0), Pos2::new(1.0, 2.0)], 2, 2), Pos2::new(1.0, 1.5));
        let head = Pos2::new(4.0, 4.0);
        assert_eq!(cell_point([head; 2], 4, 2), head, "a moving head: one point");
    }

    #[test]
    fn luminance_weighs_the_colours_and_keeps_greys() {
        assert!((luminance([0.5, 0.5, 0.5]) - 0.5).abs() < 1e-6);
        assert!((luminance([1.0, 1.0, 1.0]) - 1.0).abs() < 1e-6);
        assert!(luminance([0.0, 1.0, 0.0]) > luminance([1.0, 0.0, 0.0]), "green looks brighter than red");
    }
}
