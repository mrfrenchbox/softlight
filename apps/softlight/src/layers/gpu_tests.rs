//! Tests of `Layers::update` on a real graphics card, without any window:
//! the device is made off screen. They check what the rules of `still.rs`
//! cannot say alone: that a kept surface records nothing and still has its
//! texture and its read-back colours, and that it is drawn again each time
//! something it is made from changes.
//!
//! The card is lent by `gpu_bench`, one test at a time, every wait bounded.
//! A test that cannot run (no graphics card, or, for the tests that play a
//! video, no `ffmpeg` or no demonstration video) says so and passes; with
//! `SOFTLIGHT_REQUIRE_GPU=1` it fails.

use std::path::Path;

use egui::{Color32, Pos2};

use super::*;
use crate::gpu_bench::{self, Lent};
use crate::render::Quality;
use crate::state::ParamKey;
use crate::surfaces::{Shape, Surface};

/// The middle of the test surface, on the stage.
const MIDDLE: Pos2 = Pos2::new(2.0, 1.5);
/// Frames waited for a read-back copy before giving up.
pub(super) const PATIENCE: usize = 20;

/// A show, its pictures and a graphics card reached without a window.
pub(super) struct Bench {
    pub(super) rs: RenderState,
    pub(super) layers: Layers,
    pub(super) assets: Assets,
    pub(super) show: Show,
    now: f64,
    /// Seconds of the show's clock between two frames.
    step: f64,
    /// The library entries on screen: their thumbnails are asked for at
    /// each frame, as the views do.
    pub(super) on_screen: Vec<usize>,
    /// The card, until the test ends.
    _card: Lent,
}

/// A test cannot run, for the reason `why`.
fn skip(why: &str) {
    gpu_bench::skip("layers::gpu_tests", why);
}

/// The graphics card, reached without a window, and what eframe would give
/// on it; `None` when there is none.
pub(super) fn off_screen() -> Option<(Lent, RenderState)> {
    let card = gpu_bench::card("layers::gpu_tests")?;
    let rs = card.render_state();
    Some((card, rs))
}

impl Bench {
    /// An empty show with one 4 × 3 m surface that plays library entry
    /// `media` (found by `pick`), or `None` without a graphics card.
    pub(super) fn playing(pick: impl FnOnce(&mut Show) -> usize) -> Option<Self> {
        let (card, rs) = off_screen()?;
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let quad = Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(4.0, 0.0), Pos2::new(4.0, 3.0), Pos2::new(0.0, 3.0)]);
        show.add_surface(Surface::new("Écran", quad));
        let media = pick(&mut show);
        show.set_surface_media(0, media);
        Some(Self { rs, layers: Layers::default(), assets: Assets::default(), show, now: 0.0, step: 1.0 / 60.0, on_screen: Vec::new(), _card: card })
    }

    /// One frame: the show's output, then its pictures, with no complaint
    /// from the graphics card. Returns what the frame did with the surface.
    /// The graphics card first finishes the frame before (the program never
    /// waits for it; here it makes the tests say the same at every run): a
    /// read-back copy is then taken by the frame after the one that made it.
    pub(super) fn frame(&mut self) -> Work {
        gpu_bench::finished(&self.rs.device);
        self.now += self.step;
        self.show.update(self.now);
        let scope = self.rs.device.push_error_scope(wgpu::ErrorFilter::Validation);
        self.layers.update(&self.rs, &self.show, &mut self.assets, self.now);
        let error = pollster::block_on(scope.pop());
        assert!(error.is_none(), "{error:?}");
        for entry in &self.on_screen {
            let _ = self.layers.thumbnail(*entry);
        }
        self.layers.work()
    }

    /// Runs frames, a little real time apart, until `done`.
    fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let give_up = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !done(self) {
            assert!(std::time::Instant::now() < give_up, "never: {what}");
            self.frame();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Waits until the image file at `path` is read.
    pub(super) fn read_image(&mut self, path: &Path) {
        let started = std::time::Instant::now();
        while self.assets.image(path).is_none() {
            assert!(started.elapsed().as_secs() < 20, "never read: {path:?}");
            std::thread::sleep(std::time::Duration::from_millis(2));
            self.assets.retire_idle(self.now);
        }
    }

    /// Runs frames until the colour read back under the surface's middle
    /// is `wanted` (a copy comes back a few frames late); every one of
    /// those frames must keep the picture.
    fn kept_until_colour(&mut self, wanted: [u8; 3]) {
        let near = |c: Color32| c.to_array().iter().zip(wanted).all(|(got, want)| got.abs_diff(want) <= 3);
        for _ in 0..PATIENCE {
            assert_eq!(self.frame(), KEPT, "the still picture stays kept while its copy comes back");
            if self.middle().is_some_and(near) {
                return;
            }
        }
        panic!("colour {wanted:?} never read back, last: {:?}", self.middle());
    }

    /// The colour read back under the surface's middle.
    pub(super) fn middle(&self) -> Option<Color32> {
        pixel_map::color_at(&self.show, self.layers.sampled(), MIDDLE)
    }

    /// Sets `setting` in the live state.
    pub(super) fn set(&mut self, setting: Setting, value: Value) {
        self.show.live.set(setting, value);
    }

    /// The pixels of an RGBA texture drawn on this bench's card.
    pub(super) fn read_back(&self, texture: &wgpu::Texture) -> Vec<[u8; 4]> {
        self._card.read_back(texture)
    }

    /// What the plan's surfaces show, one metre drawn as `zoom` points.
    fn surfaces_drawn(&self, size: egui::Vec2, zoom: f32) -> crate::off_screen::Drawn {
        let t = crate::canvas_draw::Transform { origin: Pos2::ZERO, zoom };
        crate::off_screen::drawn(&self._card, &self.rs, size, &[], |ui| {
            let scene = crate::canvas_draw::Scene { show: &self.show, layers: &self.layers, t, time: self.now };
            crate::surface_draw::draw_surfaces(ui.painter(), &scene, None, false);
        })
    }
}

pub(super) const DRAWN: Work = Work { drawn: 1, kept: 0 };
pub(super) const KEPT: Work = Work { drawn: 0, kept: 1 };
pub(super) const NOTHING: Work = Work { drawn: 0, kept: 0 };

/// The library index of the built-in `name`.
pub(super) fn built_in(name: &'static str) -> impl FnOnce(&mut Show) -> usize {
    move |show| show.find_media(name).unwrap()
}

#[test]
fn a_still_surface_is_drawn_once_then_kept_with_its_colours() {
    let Some(mut bench) = Bench::playing(built_in("Couleur unie")) else { return };
    assert_eq!(bench.frame(), DRAWN);
    let texture = bench.layers.surface_texture(0);
    assert!(texture.is_some());
    // Kept from the second frame on; its colours still come back.
    bench.kept_until_colour([255, 140, 38]);
    assert_eq!(bench.layers.surface_texture(0), texture, "the same texture is shown");
    // A setting changes: drawn once more, then kept with the new colours.
    bench.set(Setting::SurfaceParam(0, ParamKey::of(1)), Value::Number(0.5));
    assert_eq!(bench.frame(), DRAWN);
    bench.kept_until_colour([128, 70, 19]);
    // The clock alone changes nothing.
    bench.now += 30.0;
    assert_eq!(bench.frame(), KEPT);
}

#[test]
fn a_surface_that_comes_back_or_is_rebuilt_is_drawn_again() {
    let Some(mut bench) = Bench::playing(built_in("Couleur unie")) else { return };
    assert_eq!(bench.frame(), DRAWN);
    assert_eq!(bench.frame(), KEPT);
    // Hidden: no picture, as before; drawn again when it comes back.
    bench.set(Setting::SurfaceVisible(0), Value::Flag(false));
    assert_eq!(bench.frame(), NOTHING);
    assert_eq!(bench.layers.surface_texture(0), None);
    bench.set(Setting::SurfaceVisible(0), Value::Flag(true));
    assert_eq!(bench.frame(), DRAWN);
    assert_eq!(bench.frame(), KEPT);
    // A mask has no picture either.
    bench.show.surfaces[0].mask = true;
    assert_eq!(bench.frame(), NOTHING);
    bench.show.surfaces[0].mask = false;
    assert_eq!(bench.frame(), DRAWN);
    assert_eq!(bench.frame(), KEPT);
    // Another picture size: the textures are made again.
    bench.show.render_quality = Quality::Draft;
    assert_eq!(bench.frame(), DRAWN);
    assert_eq!(bench.frame(), KEPT);
    // Another show put in place: everything is freed, then drawn.
    bench.layers.forget_show();
    assert_eq!(bench.layers.surface_texture(0), None);
    assert_eq!(bench.frame(), DRAWN);
    assert_eq!(bench.frame(), KEPT);
    // A second surface: the first one's picture is still kept.
    bench.show.add_surface(Surface::new("Autre", Shape::Quad([Pos2::new(5.0, 0.0), Pos2::new(9.0, 0.0), Pos2::new(9.0, 3.0), Pos2::new(5.0, 3.0)])));
    let plasma = bench.show.find_media("Plasma").unwrap();
    bench.show.set_surface_media(1, plasma);
    assert_eq!(bench.frame(), Work { drawn: 1, kept: 1 });
    // The first surface deleted: the moving one takes its place and is
    // drawn, never shown as the still picture that was there.
    bench.show.delete_surface(0);
    assert_eq!(bench.frame(), DRAWN);
    assert_eq!(bench.frame(), DRAWN);
}

#[test]
fn a_surface_that_moves_is_drawn_every_frame() {
    let Some(mut bench) = Bench::playing(built_in("Plasma")) else { return };
    for _ in 0..4 {
        assert_eq!(bench.frame(), DRAWN);
    }
    // A still media under an effect that follows the beat moves too.
    let solid = bench.show.find_media("Couleur unie").unwrap();
    let hue = bench.show.find_media("Teinte").unwrap();
    bench.show.set_surface_media(0, solid);
    bench.show.set_surface_media(0, hue);
    for _ in 0..3 {
        assert_eq!(bench.frame(), DRAWN);
    }
    // With a clock-free effect instead, it is still.
    let invert = bench.show.find_media("Inverser").unwrap();
    bench.set(Setting::SurfaceEffects(0), Value::Effects(vec![crate::state::EffectSlot { media: invert, amount: 1.0 }]));
    assert_eq!(bench.frame(), DRAWN);
    bench.kept_until_colour([0, 115, 217]);
}

#[test]
fn a_clock_free_effect_whose_setting_moves_is_drawn_every_frame() {
    // « Luminosité » reads no clock (« Teinte », above, does): the surface
    // is still until a tempo effect sweeps the effect's gain.
    let Some(mut bench) = Bench::playing(built_in("Couleur unie")) else { return };
    let gain = bench.show.find_media("Luminosité").unwrap();
    bench.set(Setting::SurfaceEffects(0), Value::Effects(vec![crate::state::EffectSlot { media: gain, amount: 1.0 }]));
    assert_eq!(bench.frame(), DRAWN);
    assert_eq!(bench.frame(), KEPT, "nothing moves yet");
    // From the middle of its ramp, so the gain is not held at an end.
    let sweep = crate::fixtures::AttributeEffect { wave: crate::fixtures::Wave::Ramp, bars: 4.0, size: 1.0, phase: 0.5, adapt: true };
    bench.set(Setting::MediaParamFx(gain, ParamKey::of(1)), Value::Effect(sweep));
    for _ in 0..4 {
        assert_eq!(bench.frame(), DRAWN, "its setting moved: another picture");
    }
}

/// Whether the thumbnail of library entry `media` holds a kept picture.
fn thumbnail_kept(bench: &Bench, media: usize) -> bool {
    bench.layers.gpu.as_ref().and_then(|gpu| gpu.thumbs.get(&media)).is_some_and(|thumb| thumb.kept.is_some())
}

/// A bench whose library ends with the video file `clip`, on screen, and
/// that video's index. `None` (`skip`) without `ffmpeg`, that file or a
/// graphics card; `ffmpeg` runs without a window.
fn bench_with(clip: &Path) -> Option<(Bench, usize)> {
    if crate::assets::ffmpeg_missing() || !clip.is_file() {
        skip("pas de ffmpeg ou pas de vidéo de démo");
        return None;
    }
    let mut bench = Bench::playing(built_in("Couleur unie"))?;
    bench.show.library.push(crate::media::from_file(clip).unwrap());
    let video = bench.show.library.len() - 1;
    bench.on_screen = vec![video];
    Some((bench, video))
}

/// `bench_with` a video of the demonstration.
fn bench_with_video() -> Option<(Bench, usize)> {
    bench_with(&Path::new(env!("CARGO_MANIFEST_DIR")).join("demo").join("Cellules.mp4"))
}

/// Runs frames until the thumbnail of library entry `media` has its
/// picture.
fn wait_for_thumbnail(bench: &mut Bench, media: usize) {
    bench.until("a thumbnail", |bench| thumbnail_kept(bench, media));
}

/// Image files of one colour each, in a new folder.
fn colours<const N: usize>(colours: [[u8; 3]; N]) -> (tempfile::TempDir, [std::path::PathBuf; N]) {
    let dir = tempfile::tempdir().unwrap();
    let paths = std::array::from_fn(|n| {
        let path = dir.path().join(format!("{n}.png"));
        let [r, g, b] = colours[n];
        image::RgbaImage::from_pixel(8, 6, image::Rgba([r, g, b, 255])).save(&path).unwrap();
        path
    });
    (dir, paths)
}

#[test]
fn a_slow_window_still_gets_its_video_thumbnails() {
    let Some((mut bench, video)) = bench_with_video() else { return };
    // About one frame per second, as on a computer without a graphics
    // card.
    bench.step = 0.9;
    wait_for_thumbnail(&mut bench, video);
}

#[test]
fn a_video_s_thumbnail_takes_one_picture_then_lets_the_video_stop() {
    let Some((mut bench, video)) = bench_with_video() else { return };
    wait_for_thumbnail(&mut bench, video);
    assert_eq!(bench.assets.players(), 0, "its player is stopped at once");
    // Still on screen, but its file is never read again.
    bench.now += 3.0;
    bench.frame();
    for _ in 0..9 {
        bench.frame();
        assert_eq!(bench.assets.players(), 0);
    }
    assert!(thumbnail_kept(&bench, video));
    // In the preview it plays as before, and the thumbnail stays.
    bench.show.focus = Focus::Media(video);
    bench.frame();
    assert_eq!(bench.assets.players(), 1, "the preview plays it");
    bench.now += 3.0;
    for _ in 0..4 {
        bench.frame();
    }
    assert_eq!(bench.assets.players(), 1, "the thumbnail does not stop a video the preview shows");
    assert!(thumbnail_kept(&bench, video));
}

#[test]
fn what_is_tried_has_its_own_picture_and_leaves_the_public_s_alone() {
    let Some(mut bench) = Bench::playing(built_in("Couleur unie")) else { return };
    bench.frame();
    bench.kept_until_colour([255, 140, 38]);
    let (public, surface) = (bench.layers.surface_texture(0), bench.show.surfaces[0].id);
    let plasma = built_in("Plasma")(&mut bench.show);
    bench.show.try_media(&[0], Some(plasma));
    assert_eq!(bench.frame(), KEPT, "what goes out is not even drawn again");
    let tried = bench.layers.trial_texture(surface);
    assert!(tried.is_some() && tried != public);
    assert_eq!(bench.layers.surface_texture(0), public);
    bench.kept_until_colour([255, 140, 38]);
    bench.show.cancel_trial();
    bench.frame();
    assert_eq!(bench.layers.trial_texture(surface), None);
}

#[test]
fn the_video_under_the_grid_s_pointer_moves_then_stops_with_it() {
    let Some((mut bench, video)) = bench_with_video() else { return };
    wait_for_thumbnail(&mut bench, video);
    let still = bench.layers.thumbnail(video);
    let mut grid = crate::media_grid::MediaGrid::default();
    grid.hover(Some(video), bench.now);
    bench.show.media_grid = Some(grid.clone());
    bench.frame();
    assert_eq!((bench.layers.thumbnail(video), bench.assets.players()), (still, 0), "the pointer only crosses it");
    let give_up = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while bench.layers.thumbnail(video) == still {
        assert!(std::time::Instant::now() < give_up, "it never moved");
        bench.frame();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(bench.assets.players(), 1);
    grid.hover(None, bench.now);
    bench.show.media_grid = Some(grid);
    bench.frame();
    assert_eq!((bench.layers.thumbnail(video), bench.assets.players()), (still, 0), "stopped at once");
}

#[test]
fn only_the_videos_on_screen_get_a_thumbnail_a_few_at_once() {
    let Some((mut bench, first)) = bench_with_video() else { return };
    let clip = Path::new(env!("CARGO_MANIFEST_DIR")).join("demo").join("Cellules.mp4");
    let dir = tempfile::tempdir().unwrap();
    for n in 0..6 {
        let copy = dir.path().join(format!("{n}.mp4"));
        std::fs::copy(&clip, &copy).unwrap();
        bench.show.library.push(crate::media::from_file(&copy).unwrap());
    }
    let last = bench.show.library.len() - 1;
    bench.on_screen = (first..last).collect();
    let most = std::cell::Cell::new(0);
    bench.until("every video on screen ends up with its picture", |bench| {
        most.set(most.get().max(bench.assets.players()));
        (first..last).all(|video| thumbnail_kept(bench, video))
    });
    assert!((1..=4).contains(&most.get()), "{} at once", most.get());
    assert_eq!(bench.layers.thumbnail(last), None, "nobody sees it: never read");
    // Its tile comes on screen, then leaves it at once: the picture begun is
    // drawn all the same.
    bench.on_screen = vec![last];
    bench.until("begun", |bench| bench.assets.players() == 1);
    bench.on_screen = vec![first];
    wait_for_thumbnail(&mut bench, last);
}

#[test]
fn a_thumbnail_never_shows_the_entry_that_had_its_place() {
    let Some(mut bench) = Bench::playing(built_in("Couleur unie")) else { return };
    let (dir, [green, red]) = colours([[20, 200, 60], [200, 20, 60]]);
    let first = bench.show.library.len();
    bench.show.library.extend([&green, &red].map(|path| crate::media::from_file(path).unwrap()));
    bench.on_screen = vec![first, first + 1];
    wait_for_thumbnail(&mut bench, first);
    wait_for_thumbnail(&mut bench, first + 1);
    // The addition is undone, another file takes the first place: its icon
    // shows, not the picture of the one before.
    bench.show.library.truncate(first);
    bench.show.library.push(crate::media::from_file(&dir.path().join("absente.png")).unwrap());
    for _ in 0..thumbs::EVERY {
        bench.frame();
    }
    assert_eq!(bench.layers.thumbnail(first), None);
    assert_eq!(bench.layers.gpu.as_ref().unwrap().thumbs.len(), 0, "and nothing is kept for the entry that is gone");
}

#[test]
fn a_video_that_cannot_be_read_keeps_its_icon_and_is_tried_again_now_and_then() {
    // A file that is no video: `ffmpeg` starts, then gives up.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cassée.mp4");
    std::fs::write(&path, b"pas une video").unwrap();
    let Some((mut bench, video)) = bench_with(&path) else { return };
    bench.until("tried", |bench| bench.assets.players() == 1);
    // The clock stands still meanwhile: it is not time to try again.
    bench.step = 0.0;
    bench.until("ffmpeg gives up", |bench| bench.assets.players() == 0);
    for _ in 0..9 {
        bench.frame();
        assert_eq!(bench.assets.players(), 0, "left alone");
    }
    assert_eq!(bench.layers.thumbnail(video), None);
    bench.now += 6.0;
    bench.until("tried again", |bench| bench.assets.players() == 1);
}

#[test]
fn an_image_file_is_drawn_once_and_its_thumbnail_and_preview_too() {
    let (_dir, [path]) = colours([[20, 200, 60]]);
    let pick = |show: &mut Show| {
        show.library.push(crate::media::from_file(&path).unwrap());
        show.library.len() - 1
    };
    let Some(mut bench) = Bench::playing(pick) else { return };
    let image = bench.show.library.len() - 1;
    let (solid, plasma, invert) = (built_in("Couleur unie")(&mut bench.show), built_in("Plasma")(&mut bench.show), built_in("Inverser")(&mut bench.show));
    bench.on_screen = vec![image, solid, plasma, invert];
    bench.show.focus = Focus::Media(image);
    assert_eq!(bench.frame(), NOTHING, "its file is being read: nothing waits for it");
    bench.read_image(&path);
    assert_eq!(bench.frame(), DRAWN);
    bench.kept_until_colour([20, 200, 60]);
    wait_for_thumbnail(&mut bench, image);
    let gpu = bench.layers.gpu.as_ref().unwrap();
    assert!(gpu.thumbs[&image].kept.is_some(), "an image's thumbnail is drawn once");
    assert!(gpu.thumbs[&solid].kept.is_some(), "a clock-free material's too");
    assert!(gpu.thumbs[&plasma].kept.is_none(), "a material on the beat is drawn each time");
    assert!(gpu.thumbs[&invert].kept.is_none(), "an effect is shown on the moving rainbow");
    assert!(gpu.preview.as_ref().unwrap().kept.is_some(), "the image's preview is kept");
    assert!((bench.layers.media_aspect(&bench.show.library[image]) - 8.0 / 6.0).abs() < 1e-6, "its shape is still known");
    // A moving media in focus: its preview is drawn every frame.
    bench.show.focus = Focus::Media(plasma);
    bench.frame();
    assert!(bench.layers.gpu.as_ref().unwrap().preview.as_ref().unwrap().kept.is_none());
}

#[test]
fn an_image_nobody_plays_leaves_only_its_small_thumbnail() {
    let Some(mut bench) = Bench::playing(built_in("Couleur unie")) else { return };
    let (_dir, [photo]) = colours([[20, 200, 60]]);
    let image = bench.show.library.len();
    bench.show.library.push(crate::media::from_file(&photo).unwrap());
    bench.on_screen = vec![image];
    wait_for_thumbnail(&mut bench, image);
    let gpu = bench.layers.gpu.as_ref().unwrap();
    assert!(gpu.sources.images.is_empty(), "the whole file is on the card for a surface or the preview only");
    let thumb = &gpu.thumbs[&image];
    let pixels = bench.read_back(thumb.picture());
    let at = |x: usize| pixels[54 * 192 + x];
    assert_eq!((at(96), at(2)), ([20, 200, 60, 255], [0, 0, 0, 255]), "whole, with black bars");
    assert!((bench.layers.media_aspect(&bench.show.library[image]) - 8.0 / 6.0).abs() < 1e-6, "its shape is known");
}

#[test]
fn a_transparent_image_lets_what_is_below_show() {
    // Most logos are saved white where they are transparent.
    for (pixel, shown) in [([255, 255, 255, 0], [0, 0, 0, 0]), ([200, 100, 50, 128], [100, 50, 25, 128])] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logo.png");
        image::RgbaImage::from_pixel(16, 9, image::Rgba(pixel)).save(&path).unwrap();
        let pick = |show: &mut Show| {
            show.library.push(crate::media::from_file(&path).unwrap());
            show.library.len() - 1
        };
        let Some(mut bench) = Bench::playing(pick) else { return };
        bench.read_image(&path);
        assert_eq!(bench.frame(), DRAWN);
        let picture = &bench.layers.gpu.as_ref().unwrap().chains[0].picture;
        let middle = bench.read_back(&picture.texture)[(picture.size.0 * (picture.size.1 / 2) + picture.size.0 / 2) as usize];
        assert!(middle.iter().zip(shown).all(|(got, want)| got.abs_diff(want) <= 1), "{pixel:?} shown as {middle:?}");
    }
}

#[test]
fn what_is_below_shows_around_a_picture_shown_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bandeau.png");
    image::RgbaImage::from_pixel(64, 4, image::Rgba([200, 100, 50, 255])).save(&path).unwrap();
    let pick = |show: &mut Show| {
        show.library.push(crate::media::from_file(&path).unwrap());
        show.library.len() - 1
    };
    let Some(mut bench) = Bench::playing(pick) else { return };
    bench.show.surfaces[0].frame.fit = crate::surfaces::Fit::Contain;
    bench.read_image(&path);
    assert_eq!(bench.frame(), DRAWN);
    let picture = &bench.layers.gpu.as_ref().unwrap().chains[0].picture;
    let (width, height) = picture.size;
    let pixels = bench.read_back(&picture.texture);
    assert_eq!(pixels[(width * (height / 2) + width / 2) as usize][3], 255, "the picture itself");
    assert_eq!(pixels[(width / 2) as usize], [0, 0, 0, 0], "above it");
}

#[test]
fn the_picture_played_turns_with_a_surface_of_any_shape() {
    const COLOURS: [[u8; 3]; 4] = [[220, 30, 30], [30, 200, 60], [40, 60, 220], [230, 230, 230]];
    // Red and green above, blue and white below.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("quatre.png");
    image::RgbImage::from_fn(80, 60, |x, y| image::Rgb(COLOURS[usize::from(x >= 40) + 2 * usize::from(y >= 30)])).save(&path).unwrap();
    let pick = |show: &mut Show| {
        show.library.push(crate::media::from_file(&path).unwrap());
        show.library.len() - 1
    };
    let Some(mut bench) = Bench::playing(pick) else { return };
    bench.read_image(&path);
    let at = |x: f32, y: f32| MIDDLE + egui::Vec2::new(x, y);
    let shapes = [
        Shape::Quad([at(-1.2, -0.9), at(1.2, -0.9), at(1.2, 0.9), at(-1.2, 0.9)]),
        Shape::Triangle([at(0.0, -1.2), at(1.4, 1.2), at(-1.4, 1.2)]),
        Shape::Ellipse { center: MIDDLE, radius: egui::Vec2::new(1.4, 1.0), turn: 0.0 },
        Shape::Polygon(vec![at(-1.0, -1.0), at(1.0, -1.0), at(1.3, 0.0), at(1.0, 1.0), at(-1.0, 1.0)]),
    ];
    let (size, zoom) = (egui::Vec2::new(400.0, 300.0), 100.0);
    for shape in shapes {
        for degrees in [0.0, 90.0, 180.0, -90.0, 33.0] {
            bench.show.surfaces[0] = Surface { id: bench.show.surfaces[0].id, ..Surface::new("S", shape.clone()).turned_to(degrees) };
            bench.frame();
            let drawn = bench.surfaces_drawn(size, zoom);
            let (surface, middle) = (&bench.show.surfaces[0], bench.show.surfaces[0].around().middle());
            for (corner, wanted) in [(-0.3, -0.3), (0.3, -0.3), (-0.3, 0.3), (0.3, 0.3)].into_iter().zip(COLOURS) {
                let place = middle + egui::Vec2::angled(degrees.to_radians()) * corner.0 + egui::Vec2::angled((degrees + 90.0).to_radians()) * corner.1;
                let shown = drawn.at((place.to_vec2() * zoom).to_pos2());
                assert!(shown.iter().zip(wanted).all(|(got, want)| got.abs_diff(want) <= 3), "{} at {degrees}°, {corner:?}: {shown:?} instead of {wanted:?}", surface.shape.kind_label());
            }
        }
    }
}

#[test]
fn a_surface_keeps_its_picture_while_the_next_image_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vert.png");
    image::RgbaImage::from_pixel(8, 6, image::Rgba([20, 200, 60, 255])).save(&path).unwrap();
    let Some(mut bench) = Bench::playing(built_in("Couleur unie")) else { return };
    assert_eq!(bench.frame(), DRAWN);
    bench.show.library.push(crate::media::from_file(&path).unwrap());
    let image = bench.show.library.len() - 1;
    bench.show.set_surface_media(0, image);
    assert_eq!(bench.frame(), KEPT, "no black between the two");
    assert!(bench.layers.surface_texture(0).is_some());
    bench.read_image(&path);
    assert_eq!(bench.frame(), DRAWN);
    bench.kept_until_colour([20, 200, 60]);
    // A file that cannot be read leaves no picture of another media.
    bench.show.library.push(crate::media::from_file(&dir.path().join("absente.png")).unwrap());
    bench.show.set_surface_media(0, image + 1);
    let gone = (0..1000).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(2));
        bench.frame() == NOTHING
    });
    assert!(gone && bench.layers.surface_texture(0).is_none());
}
