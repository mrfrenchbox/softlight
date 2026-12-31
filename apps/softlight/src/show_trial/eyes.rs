//! What a show looks like, drawn on the graphics card without any window:
//! the pictures of its surfaces, then what each output sends, by the
//! application's own drawing (`Layers::update`, `output_view::draw`).

use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui_wgpu::RenderState;
use egui::{Pos2, Rect, Vec2};
use sl_video::LiveStatus;

use super::Bench;
use crate::assets::Assets;
use crate::assets::cameras::tests as cameras;
use crate::canvas_draw::{Scene, Transform};
use crate::gpu_bench::{self, Lent};
use crate::layers::{Layers, surface_visible};
use crate::media::Source;
use crate::model::Show;
use crate::off_screen::{self, Drawn};
use crate::output_view;
use crate::outputs::OutputKind;
use crate::state::Setting;

/// Width of the outputs' pictures, in points: enough to tell light from
/// dark, quick to draw.
const WIDTH: f32 = 240.0;
/// The margin `off_screen` leaves around what it draws, in points.
const MARGIN: f32 = 10.0;
/// A pixel brighter than this is lit.
const LIT: u8 = 10;
/// An opacity under this shows nothing.
const FAINT: f32 = 0.02;
/// Longest wait for a picture: a video starts its player, a strobe is
/// between two flashes.
pub const PATIENCE: Duration = Duration::from_secs(8);
/// Ticks between two looks while waiting.
const LOOK_EVERY: usize = 6;
/// The colour the made-up cameras film.
const CAMERA: [u8; 3] = [210, 130, 60];
/// Real time given to the video players at each tick while waiting.
const REAL_STEP: Duration = Duration::from_millis(16);

/// The graphics card and what the window would keep for its pictures.
pub struct Eyes {
    pub card: Lent,
    pub rs: RenderState,
    pub layers: Layers,
    pub assets: Assets,
}

impl Eyes {
    /// `None` without a graphics card (`gpu_bench::card`).
    pub fn open(who: &str) -> Option<Self> {
        let card = gpu_bench::card(who)?;
        let rs = card.render_state();
        let mut assets = Assets::default();
        assets.cameras = cameras::made_up();
        Some(Self { rs, layers: Layers::default(), assets, card })
    }

    /// Every camera of the show gives a plain picture. The real ones are
    /// never opened: a trial must not light up the camera of the room.
    pub fn plug_cameras(show: &Show) {
        for media in &show.library {
            if let Source::Camera(input) = &media.source {
                cameras::set(&input.device.name, LiveStatus::Playing, Some(cameras::plain((64, 48), CAMERA)));
            }
        }
    }

    /// One frame of the window: a tick, then the pictures.
    pub fn frame(&mut self, bench: &mut Bench) {
        bench.tick(self.layers.sampled());
        self.layers.update(&self.rs, &bench.show, &mut self.assets, bench.now);
    }

    /// What every output sends now, one below the other, and how many
    /// pixels of each are lit.
    pub fn outputs(&self, bench: &Bench) -> (Drawn, Vec<usize>) {
        let places = places(&bench.show);
        let bottom = places.last().map_or(0.0, |r| r.bottom());
        let size = Vec2::new(WIDTH, bottom) + Vec2::splat(2.0 * MARGIN);
        let drawn = off_screen::drawn(&self.card, &self.rs, size, &[], |ui| {
            let corner = ui.available_rect_before_wrap().min.to_vec2();
            let scene = Scene { show: &bench.show, layers: &self.layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: bench.now };
            for (output, place) in bench.show.outputs.iter().zip(&places) {
                output_view::draw(ui.painter(), &scene, output, place.translate(corner));
            }
        });
        let lit = places.iter().map(|place| lit_pixels(&drawn, place.translate(Vec2::splat(MARGIN)))).collect();
        (drawn, lit)
    }

    /// Plays on, in real time for the videos, until every output in
    /// `wanted` was seen lit once, `patience` at most; gives those never
    /// lit.
    pub fn never_lit(&mut self, bench: &mut Bench, mut wanted: Vec<usize>, patience: Duration) -> Vec<usize> {
        let asked = Instant::now();
        while !wanted.is_empty() && asked.elapsed() < patience {
            for _ in 0..LOOK_EVERY {
                self.frame(bench);
                std::thread::sleep(REAL_STEP);
            }
            gpu_bench::finished(&self.rs.device);
            let (_, lit) = self.outputs(bench);
            wanted.retain(|output| lit[*output] == 0);
        }
        wanted
    }
}

/// Where each output is drawn: one below the other, from the corner.
fn places(show: &Show) -> Vec<Rect> {
    let mut top = 0.0;
    let place = |output: &crate::outputs::Output| {
        let place = Rect::from_min_size(Pos2::new(0.0, top), Vec2::new(WIDTH, (WIDTH / output.preview_aspect()).ceil()));
        top = place.bottom() + MARGIN;
        place
    };
    show.outputs.iter().map(place).collect()
}

/// How many points of `place` are lit in a picture. Its edge is left out:
/// it blends with what is around.
fn lit_pixels(drawn: &Drawn, place: Rect) -> usize {
    let inside = place.shrink(2.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a picture's size
    let (across, down) = (inside.width() as u16, inside.height() as u16);
    let points = (0..down).flat_map(|y| (0..across).map(move |x| inside.min + Vec2::new(f32::from(x), f32::from(y))));
    points.filter(|at| drawn.at(*at).into_iter().any(|c| c > LIT)).count()
}

/// The outputs that should show something now: one with a surface in its
/// zone that is visible, not faint, and plays a media it can show: a laser
/// draws the laser drawings, the others all but those.
pub fn expected_lit(show: &Show) -> Vec<usize> {
    let laser = |o: usize| show.outputs[o].kind == OutputKind::Laser;
    let plays = |i: usize, laser: bool| {
        let media = show.output.media(Setting::SurfaceMedia(i)).and_then(|m| show.library.get(m));
        surface_visible(show, i) && show.output.number(Setting::SurfaceOpacity(i), 1.0) > FAINT && media.is_some_and(|m| m.laser().is_some() == laser)
    };
    let in_zone = |i: usize, zone: Rect| show.surfaces[i].reach_bounds().intersect(zone).is_positive();
    if show.blackout || show.master <= 0.0 {
        return Vec::new();
    }
    (0..show.outputs.len()).filter(|o| (0..show.surfaces.len()).any(|i| plays(i, laser(*o)) && in_zone(i, show.outputs[*o].region))).collect()
}

/// Writes a picture as a PNG file.
pub fn write(drawn: &Drawn, to: &Path) {
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    image::save_buffer(to, &drawn.pixels.concat(), drawn.size.0, drawn.size.1, image::ColorType::Rgba8).unwrap();
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sl_video::{LiveWay, WantedDevice};

    use super::*;
    use crate::camera::{CameraInput, WhenCut};
    use crate::outputs::Output;
    use crate::state::Value;
    use crate::surfaces::{Shape, Surface};

    /// A wall seen by its own output, and a bare output beside it.
    fn wall() -> Bench {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.add_surface(Surface::new("Mur", Shape::Quad([(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)].map(|(x, y)| Pos2::new(x, y)))));
        let zone = |x: f32| Rect::from_min_size(Pos2::new(x, 0.0), Vec2::new(4.0, 2.25));
        show.outputs = crate::outputs::with_own_ids(vec![Output::new("Mur", OutputKind::Projector, zone(0.0), (1920, 1080)), Output::new("À côté", OutputKind::Projector, zone(20.0), (1920, 1080))]);
        Bench::new(show, sl_show::Show::new())
    }

    #[test]
    fn an_output_is_seen_lit_dark_in_a_blackout_and_dark_when_its_media_fails() {
        let Some(mut eyes) = Eyes::open("show_trial") else { return };
        let mut bench = wall();
        assert_eq!(expected_lit(&bench.show), Vec::<usize>::new(), "nothing plays");
        let material = bench.show.library.iter().position(|m| m.category == crate::media::Category::Material).unwrap();
        bench.show.live.set(Setting::SurfaceMedia(0), Value::Media(Some(material)));
        eyes.frame(&mut bench);
        assert_eq!(expected_lit(&bench.show), [0]);
        assert_eq!(eyes.never_lit(&mut bench, vec![0, 1], Duration::from_millis(400)), [1], "the wall is seen, the bare output is not");
        bench.show.blackout = true;
        eyes.frame(&mut bench);
        assert_eq!(eyes.outputs(&bench).1, [0, 0]);
        bench.show.blackout = false;
        // A camera shows what it films, a missing one shows nothing.
        let filmed = |name: &str| Source::Camera(CameraInput { device: Arc::new(WantedDevice { way: LiveWay::Plugged, name: name.into(), place: String::new(), size: None }), when_cut: WhenCut::Nothing });
        bench.show.library[material].source = filmed("Caméra");
        Eyes::plug_cameras(&bench.show);
        assert_eq!(eyes.never_lit(&mut bench, vec![0], Duration::from_millis(400)), Vec::<usize>::new());
        bench.show.library[material].source = filmed("Absente");
        assert_eq!(eyes.never_lit(&mut bench, vec![0], Duration::from_millis(400)), [0]);
        // Its file is gone.
        bench.show.library[material].source = Source::File("disparu.png".into());
        eyes.frame(&mut bench);
        assert_eq!(expected_lit(&bench.show), [0]);
        assert_eq!(eyes.never_lit(&mut bench, vec![0], Duration::from_millis(400)), [0]);
    }
}
