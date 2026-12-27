//! What pixel mapping needs of each surface, worked out once for all the
//! points it then looks up: the visible surfaces, topmost first, with the
//! area each can cover, its perspective, the area its picture is spread
//! over, its opacity, its fusion and its picture. Without it, every point (each pixel of
//! each LED bar, several thousand in a big show) would read the state again,
//! solve the perspective of every surface again, and build the area of the
//! group a picture is spread over again.
//!
//! Read again before each use (`PixelMap::new`): once per tick for the DMX,
//! on the window's and playback threads, and once per frame for the plan.
//! The memory is kept between two reads.

use egui::{Pos2, Rect, Vec2};

use super::Sampled;
use crate::blend_draw::Blend;
use crate::layers::surface_visible;
use crate::model::Show;
use crate::moved::Move;
use crate::state::Setting;
use crate::warp::Homography;

/// The surfaces seen (visible, and playing or masking) as pixel mapping
/// reads them, topmost first.
#[derive(Debug, Default)]
pub struct Placements {
    surfaces: Vec<Placed>,
}

/// One visible surface.
#[derive(Debug)]
pub(super) struct Placed {
    /// Its index in the show.
    index: usize,
    /// It is a mask: black for everything below.
    pub mask: bool,
    /// Where it can cover a point, at most.
    area: Rect,
    /// For a quad without a fine warp: from the stage to its own
    /// coordinates. `None` for the others, searched for (`covered_at`).
    inverse: Option<Homography>,
    /// The area its picture is spread over, when it is its group's.
    spread: Option<Rect>,
    /// How a big timeline moves it: its area, its perspective and the area
    /// of its group are those of its place on the plan.
    moved: Option<Move>,
    /// 0 to 1.
    pub opacity: f32,
    /// How it is laid over the surfaces below it.
    pub blend: Blend,
    /// Its picture in `Sampled`; `None` for a mask without one.
    pub picture: Option<usize>,
}

impl Placements {
    /// Reads the surfaces of `show` (and the pictures they have) again.
    pub(super) fn read(&mut self, show: &Show, sampled: &Sampled) {
        self.surfaces.clear();
        for (index, surface) in show.surfaces.iter().enumerate().rev().filter(|(i, _)| surface_visible(show, *i)) {
            let picture = sampled.picture_index(surface.id);
            // Nothing to play: it hides nothing, as where it is drawn
            // (`surface_draw::surface_mesh`).
            if picture.is_none() && !surface.mask {
                continue;
            }
            self.surfaces.push(Placed {
                index,
                mask: surface.mask,
                area: surface.reach_bounds(),
                inverse: surface.flat_corners().and_then(Homography::square_to_quad).and_then(|h| h.inverse()),
                moved: show.surface_move(index),
                spread: show.output.index(Setting::SurfaceSpan(index)).map(|_| show.picture_bounds(index)),
                opacity: show.output.number(Setting::SurfaceOpacity(index), 1.0).clamp(0.0, 1.0),
                blend: Blend::from_index(show.output.index(Setting::SurfaceBlend(index))),
                picture,
            });
        }
    }

    /// The surfaces that cover a stage point, topmost first, each with
    /// where that is in its own coordinates (0..1). Lazy: the mix stops at
    /// the first that hides what is below it.
    pub(super) fn covering<'a>(&'a self, show: &'a Show, pos: Pos2) -> impl Iterator<Item = (&'a Placed, Pos2)> + 'a {
        self.surfaces.iter().filter_map(move |placed| placed.covered_at(show, pos).map(|uv| (placed, uv)))
    }

    /// The topmost surface that covers a stage point.
    #[cfg(test)]
    fn find<'a>(&'a self, show: &'a Show, pos: Pos2) -> Option<(&'a Placed, Pos2)> {
        self.covering(show, pos).next()
    }
}

impl Placed {
    /// Whether nothing below it shows through: « Normal » at full opacity.
    pub fn hides_below(&self) -> bool {
        self.blend == Blend::Normal && self.opacity >= 1.0
    }

    /// As `Surface::covered_at`, with the area and the perspective known.
    fn covered_at(&self, show: &Show, pos: Pos2) -> Option<Pos2> {
        let pos = self.at_its_place(pos)?;
        if !self.area.contains(pos) {
            return None;
        }
        let surface = show.surfaces.get(self.index)?;
        let Some(inverse) = &self.inverse else { return surface.covered_at(pos) };
        if !surface.shape.contains(pos) {
            return None;
        }
        let uv = inverse.apply(pos);
        if !(uv.x.is_finite() && uv.y.is_finite()) {
            return surface.covered_at(pos);
        }
        (!surface.cutouts.iter().any(|c| c.contains(uv))).then_some(uv)
    }

    /// The point of its place on the plan that is now at `pos`.
    fn at_its_place(&self, pos: Pos2) -> Option<Pos2> {
        self.moved.map_or(Some(pos), |moved| moved.back(pos))
    }

    /// Where a point covered by it, at `uv` of the surface, is in its
    /// picture (0..1): in the same place unless it is spread over a group.
    pub fn in_picture(&self, pos: Pos2, uv: Pos2) -> Pos2 {
        // Same order as the drawn mesh: spread over the group, then the frame.
        let Some((bounds, pos)) = self.spread.zip(self.at_its_place(pos)) else { return uv };
        let size = bounds.size().max(Vec2::splat(1e-3));
        Pos2::new((pos.x - bounds.left()) / size.x, (pos.y - bounds.top()) / size.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Value;
    use crate::surfaces::{Cutout, Shape, Surface};
    use crate::warp::WarpGrid;
    use std::path::Path;

    fn quad(corners: [(f32, f32); 4]) -> Shape {
        Shape::Quad(corners.map(|(x, y)| Pos2::new(x, y)))
    }

    /// A show of every kind of surface, some over others.
    fn varied() -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut add = |shape: Shape| {
            show.add_surface(Surface::new("S", shape));
            show.surfaces.len() - 1
        };
        add(quad([(0.0, 0.0), (6.0, 0.3), (5.0, 4.0), (0.5, 3.5)])); // seen at an angle
        add(quad([(2.0, 2.0), (7.0, 2.0), (2.0, 7.0), (7.0, 7.0)])); // twisted
        add(quad([(8.0, 0.0), (10.0, 0.0), (8.5, 0.5), (8.0, 3.0)])); // concave
        add(Shape::Triangle([Pos2::new(0.0, 5.0), Pos2::new(3.0, 5.0), Pos2::new(1.5, 8.0)]));
        add(Shape::Ellipse { center: Pos2::new(9.0, 6.0), radius: Vec2::new(2.0, 1.0), turn: 0.0 });
        let turned = [
            add(Shape::Triangle([Pos2::new(0.0, 6.0), Pos2::new(4.0, 6.0), Pos2::new(1.0, 8.5)])),
            add(Shape::Ellipse { center: Pos2::new(9.5, 3.0), radius: Vec2::new(2.0, 0.6), turn: 0.0 }),
            add(quad([(5.0, 7.0), (7.0, 7.0), (7.0, 8.0), (5.0, 8.0)])),
        ];
        let warped = add(quad([(4.0, 3.0), (8.0, 3.4), (8.2, 6.0), (3.8, 5.5)]));
        let cut = add(quad([(1.0, 1.0), (4.0, 1.0), (4.0, 3.0), (1.0, 3.0)]));
        let mask = add(quad([(5.0, 5.0), (6.0, 5.0), (6.0, 6.0), (5.0, 6.0)]));
        let hidden = add(quad([(0.0, 0.0), (12.0, 0.0), (12.0, 9.0), (0.0, 9.0)]));
        let mut grid = WarpGrid::new(4, 3);
        for (offset, (x, y)) in grid.offsets.iter_mut().zip([(-0.3, 0.1), (0.4, -0.1), (0.0, 0.25), (0.15, 0.0)].into_iter().cycle()) {
            *offset = Vec2::new(x, y);
        }
        show.surfaces[turned[0]].warp = Some(grid.clone());
        show.surfaces[warped].warp = Some(grid);
        for index in [cut, turned[1], turned[2]] {
            show.surfaces[index].cutouts.push(Cutout::centered());
        }
        for (index, degrees) in turned.into_iter().zip([40.0, -110.0, 15.0]) {
            show.surfaces[index] = show.surfaces[index].turned_to(degrees);
        }
        show.surfaces[mask].mask = true;
        show.output.set(Setting::SurfaceVisible(hidden), Value::Flag(false));
        show
    }

    /// Every surface of `show` plays something.
    fn all_play(show: &Show) -> Sampled {
        let mut sampled = Sampled::default();
        sampled.publish(show.surfaces.iter().map(|s| crate::pixel_map::ReadBack::shown(s.id, 1, (1, 1), &[[9; 4]])));
        sampled
    }

    #[test]
    fn the_surface_found_is_the_one_the_plain_search_finds() {
        let show = varied();
        let mut placed_all = Placements::default();
        placed_all.read(&show, &all_play(&show));
        let mut found = 0;
        for (col, row) in (0..140u8).flat_map(|col| (0..100u8).map(move |row| (col, row))) {
            let pos = Pos2::new(f32::from(col) * 0.1 - 1.0, f32::from(row) * 0.1 - 1.0);
            let plain = show.surfaces.iter().enumerate().rev().filter(|(i, _)| surface_visible(&show, *i)).find_map(|(i, s)| s.covered_at(pos).map(|uv| (i, uv)));
            let quick = placed_all.find(&show, pos).map(|(placed, uv)| (placed.index, uv));
            assert_eq!(quick, plain, "{pos:?}");
            found += usize::from(plain.is_some());
        }
        assert!(found > 3000, "{found} points on surfaces");
        let mask = placed_all.find(&show, Pos2::new(5.5, 5.5)).map(|(placed, _)| placed.mask);
        assert_eq!(mask, Some(true));
    }

    #[test]
    fn it_is_read_again_in_the_same_memory() {
        let mut show = varied();
        let mut placed_all = Placements::default();
        placed_all.read(&show, &all_play(&show));
        let count = placed_all.surfaces.len();
        assert_eq!(count, show.surfaces.len() - 1, "the hidden one is left out");
        // Deleted, hidden: the next read no longer has them. (The state of
        // the output is made again by the next tick: here, by hand.)
        show.delete_surface(0);
        show.output = crate::state::State::default();
        for hidden in [0, show.surfaces.len() - 1] {
            show.output.set(Setting::SurfaceVisible(hidden), Value::Flag(false));
        }
        placed_all.read(&show, &all_play(&show));
        assert_eq!(placed_all.surfaces.len(), count - 2);
        assert!(placed_all.surfaces.iter().all(|p| p.index < show.surfaces.len()));
    }

    #[test]
    fn overlapping_surfaces_are_mixed_as_the_outputs_lay_them() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let square = |x: f32| quad([(x, 0.0), (x + 4.0, 0.0), (x + 4.0, 4.0), (x, 4.0)]);
        show.add_surface(Surface::new("Dessous", square(0.0)));
        show.add_surface(Surface::new("Dessus", square(2.0)));
        let colours = [[255, 140, 38, 255], [128, 70, 19, 255]];
        let mut sampled = Sampled::default();
        sampled.publish(show.surfaces.iter().zip(&colours).map(|(s, c)| crate::pixel_map::ReadBack::shown(s.id, 1, (1, 1), std::slice::from_ref(c))));
        let at = |show: &Show, x: f32| crate::pixel_map::color_at(show, &sampled, Pos2::new(x, 2.0)).map(|c| [c.r(), c.g(), c.b()]);
        let (below_alone, both, above_alone) = (1.0, 3.0, 5.0);
        assert_eq!(at(&show, below_alone), Some([255, 140, 38]));
        // As `blend_draw` lays them on the outputs: Normal, Addition, Produit, Écran.
        for (mode, wanted) in [(0, [128, 70, 19]), (1, [255, 210, 57]), (2, [128, 38, 3]), (3, [255, 172, 54])] {
            show.output.set(Setting::SurfaceBlend(1), Value::Index(Some(mode)));
            assert_eq!(at(&show, both), Some(wanted), "{}", crate::state::BLEND_MODES[mode]);
        }
        // Over nothing, a product is black and a screen is itself.
        show.output.set(Setting::SurfaceBlend(1), Value::Index(Some(2)));
        assert_eq!(at(&show, above_alone), Some([0, 0, 0]));
        show.output.set(Setting::SurfaceBlend(1), Value::Index(Some(3)));
        assert_eq!(at(&show, above_alone), Some([128, 70, 19]));
        // Partly transparent in « Normal »: what is below shows through, as
        // on the outputs (it was only dimmed before).
        show.output.set(Setting::SurfaceBlend(1), Value::Index(Some(0)));
        show.output.set(Setting::SurfaceOpacity(1), Value::Number(0.4));
        assert_eq!(at(&show, both), Some([204, 112, 30]));
        // A mask over them hides both.
        show.add_surface(Surface::new("Masque", square(2.5)));
        show.surfaces[2].mask = true;
        assert_eq!(at(&show, both), Some([0, 0, 0]));
    }

    #[test]
    fn a_picture_spread_over_a_group_uses_its_area() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.add_surface(Surface::new("Gauche", quad([(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)])));
        show.add_surface(Surface::new("Droite", quad([(6.0, 0.0), (8.0, 0.0), (8.0, 2.0), (6.0, 2.0)])));
        show.groups.push(crate::model::Group { name: "G".to_owned(), kind: None, members: vec![crate::model::Member::Surface(0), crate::model::Member::Surface(1)], locked: false });
        show.output.set(Setting::SurfaceSpan(0), Value::Index(Some(0)));
        let mut placed_all = Placements::default();
        placed_all.read(&show, &all_play(&show));
        let (placed, uv) = placed_all.find(&show, Pos2::new(1.0, 1.0)).unwrap();
        let in_picture = placed.in_picture(Pos2::new(1.0, 1.0), uv);
        assert!((in_picture.x - 0.125).abs() < 1e-5 && (in_picture.y - 0.5).abs() < 1e-5, "{in_picture:?}");
        let (alone, uv) = placed_all.find(&show, Pos2::new(7.0, 1.0)).unwrap();
        assert!((alone.in_picture(Pos2::new(7.0, 1.0), uv) - Pos2::new(0.5, 0.5)).length() < 1e-5);
    }
}
