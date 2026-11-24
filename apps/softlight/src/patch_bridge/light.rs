//! A fixture's light in DMX: its intensity and its colour, or, with pixel
//! mapping on, the colour of the canvas picture under it, for the whole
//! fixture and for each of its cells (the pixels of an LED bar).
//!
//! The rules, for one cell whose channels are `Emitters`:
//! - a dimmer channel takes the intensity; without one, the colour (or the
//!   white) carries it;
//! - red, green and blue take the colour; the white the three share goes
//!   to the white emitter (all of it when there are no colours);
//! - with pixel mapping, a fixture that only has a dimmer or a white
//!   emitter takes the picture's luminance instead of its colour; one with
//!   a colour wheel or CMY flags follows neither yet (it keeps its own
//!   colour, as without pixel mapping).
//!
//! A fixture with cells: the channels of the whole (a master dimmer) take
//! the intensity; each cell takes the colour at its own point
//! (`pixel_map::cell_point`), its intensity being the master's when there
//! is one (1 then, the fixture's intensity otherwise). Without pixel
//! mapping, every cell takes the fixture's colour.
//!
//! What a mode has (`Layout`) is worked out once per type, in the mirror of
//! the patch (`real_types`). `light_values` runs under the application's
//! lock, for each fixture of the canvas, at every tick: the window's
//! frames and the playback thread's. It allocates nothing but the values.

use egui::Color32;
use sl_show::{Attribute as Real, FixtureId, Mode, Values};

use super::Emitters;
use crate::canvas_draw::element_body;
use crate::model::{Element, Kind, Show};
use crate::pixel_map::{self, Sampled};
use crate::real_types::channels::{self, Mixing};
use crate::state::Setting;

/// What pixel mapping gives a fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follows {
    /// Its colour channels take the picture's colour.
    Color,
    /// A dimmer alone, or a white emitter: the picture's luminance.
    Luminance,
    /// A colour wheel or CMY flags: neither, for now.
    Nothing,
}

/// Where a mode's light goes, kept per type (`real_types::RealType::light`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// The whole fixture's channels (cell 0).
    pub whole: Emitters,
    /// Its cells' channels, together.
    pub cell: Emitters,
    /// How many cells it has (`Mode::cells`); 0: none.
    pub pixels: u16,
    /// What pixel mapping gives it.
    pub follows: Follows,
}

impl Layout {
    /// A mode's layout.
    #[must_use]
    pub fn of(mode: &Mode) -> Self {
        let color = channels::color_system(mode);
        let follows = match color.mixing {
            Mixing::Rgb { .. } => Follows::Color,
            Mixing::Cmy => Follows::Nothing,
            Mixing::White | Mixing::None if color.wheel => Follows::Nothing,
            Mixing::White | Mixing::None => Follows::Luminance,
        };
        Self { whole: Emitters::of_cells(mode, |cell| cell == 0), cell: Emitters::of_cells(mode, |cell| cell > 0), pixels: mode.cells(), follows }
    }

    /// Whether the whole fixture and its cells have a kind of channel in
    /// common (a master dimmer over pixels with their own dimmer).
    const fn shares(&self) -> bool {
        let (whole, cell) = (self.whole, self.cell);
        (whole.dimmer && cell.dimmer) || (whole.white && cell.white) || (whole.rgb && cell.rgb)
    }
}

/// What one cell's channels are given, 0..=1; `None` where it has none.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct CellLight {
    dimmer: Option<f32>,
    white: Option<f32>,
    /// Red, green and blue.
    rgb: Option<[f32; 3]>,
}

/// The light of one cell whose channels are `emitters`, at `level`: its
/// `color`, or that colour's luminance when it has no colour (`luminance`,
/// pixel mapping on a dimmer or white fixture).
fn cell_light(emitters: Emitters, level: f32, color: Color32, luminance: bool) -> CellLight {
    let dimmer = emitters.dimmer.then_some(level);
    // Without a dimmer channel, the colour carries the intensity.
    let scale = if emitters.dimmer { 1.0 } else { level };
    let channels = [color.r(), color.g(), color.b()].map(|c| f32::from(c) / 255.0);
    if luminance {
        let brightness = pixel_map::luminance(channels);
        return if emitters.white {
            CellLight { dimmer, white: Some(brightness * scale), rgb: None }
        } else {
            CellLight { dimmer: emitters.dimmer.then_some(level * brightness), white: None, rgb: None }
        };
    }
    let [mut r, mut g, mut b] = channels.map(|c| c * scale);
    // The white the three colours share goes to the white LED (all of it
    // on a fixture that only has white).
    let white = emitters.white.then(|| r.min(g).min(b));
    if let (Some(w), true) = (white, emitters.rgb) {
        [r, g, b] = [r - w, g - w, b - w];
    }
    CellLight { dimmer, white, rgb: emitters.rgb.then_some([r, g, b]) }
}

/// Sets one cell's light.
fn give(values: &mut Values, id: FixtureId, cell: u16, light: CellLight) {
    let mut set = |attribute: Real, value: f32| values.set_cell(id, cell, attribute, Some(value));
    if let Some(level) = light.dimmer {
        set(Real::Dimmer, level);
    }
    if let Some(level) = light.white {
        set(Real::White, level);
    }
    if let Some([r, g, b]) = light.rgb {
        set(Real::Red, r);
        set(Real::Green, g);
        set(Real::Blue, b);
    }
}

/// The colour a cell takes (`cell`, 0 the whole fixture) for fixture
/// `index` of the canvas, `element`, laid out as `layout`: the picture's
/// where it looks when its pixel mapping is on and it follows, otherwise
/// the fixture's own.
fn cell_color(show: &Show, sampled: &Sampled, (index, element): (usize, &Element), layout: &Layout, cell: u16) -> Color32 {
    if !follows_picture(show, index, layout) {
        return show.fixture_color(index);
    }
    let body = element_body(element, show.fixture_look(index));
    let point = pixel_map::cell_point(body, element.kind == Kind::LedBar, layout.pixels, cell);
    pixel_map::fixture_color(show, sampled, index, point)
}

/// Whether fixture `index` takes the canvas picture: pixel mapping on, and
/// a fixture that can follow it.
fn follows_picture(show: &Show, index: usize, layout: &Layout) -> bool {
    pixel_map::mapped(show, index) && layout.follows != Follows::Nothing
}

/// Gives a fixture's light, `layout` telling where it goes (see the module
/// doc).
pub(super) fn light_values(show: &Show, sampled: &Sampled, fixture: (usize, &Element), (id, layout): (FixtureId, &Layout), values: &mut Values) {
    let (index, _) = fixture;
    let level = show.output.number(Setting::FixtureIntensity(index), 0.0);
    let luminance = follows_picture(show, index, layout) && layout.follows == Follows::Luminance;
    let whole = cell_light(layout.whole, level, cell_color(show, sampled, fixture, layout, 0), luminance && layout.pixels == 0);
    give(values, id, 0, whole);
    let pixel_level = if layout.whole.dimmer { 1.0 } else { level };
    if layout.pixels > 0 && !follows_picture(show, index, layout) && !layout.shares() {
        // Every cell alike: given once, to the whole fixture, which is
        // where a cell without a value of its own takes it (`render`).
        give(values, id, 0, cell_light(layout.cell, pixel_level, show.fixture_color(index), false));
        return;
    }
    for cell in 1..=layout.pixels {
        let color = cell_color(show, sampled, fixture, layout, cell);
        give(values, id, cell, cell_light(layout.cell, pixel_level, color, luminance));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch_bridge::{GroupChoice, add, frames};
    use crate::pixel_map::ReadBack;
    use crate::state::Value;
    use crate::surfaces::{Shape, Surface};
    use egui::Pos2;
    use sl_show::builtin;
    use sl_show::{Address, Fixture, Position};
    use std::path::Path;

    const RGB: Emitters = Emitters { dimmer: false, white: false, rgb: true };
    const DIMMER: Emitters = Emitters { dimmer: true, white: false, rgb: false };
    const WHITE: Emitters = Emitters { dimmer: false, white: true, rgb: false };

    /// `CellLight` values as thousandths, for comparing.
    fn thousandths(light: CellLight) -> (Option<u16>, Option<u16>, Option<[u16; 3]>) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=1000
        let round = |v: f32| (v * 1000.0).round() as u16;
        (light.dimmer.map(round), light.white.map(round), light.rgb.map(|c| c.map(round)))
    }

    #[test]
    fn one_cell_s_channels_take_its_light() {
        let orange = Color32::from_rgb(255, 128, 0);
        let light = |e, l| thousandths(cell_light(e, l, orange, false));
        assert_eq!(light(RGB, 0.5), (None, None, Some([500, 251, 0])), "no dimmer: the colour carries the intensity");
        assert_eq!(light(Emitters { dimmer: true, ..RGB }, 0.5), (Some(500), None, Some([1000, 502, 0])), "with one, the colour stays full");
        let grey = Color32::from_rgb(128, 128, 255);
        let rgbw = thousandths(cell_light(Emitters { white: true, ..RGB }, 1.0, grey, false));
        assert_eq!(rgbw, (None, Some(502), Some([0, 0, 498])), "the shared white goes to the white LED");
        // The picture's luminance instead of its colour.
        let luminance = |e, l| thousandths(cell_light(e, l, grey, true));
        assert_eq!(luminance(DIMMER, 0.5), (Some(269), None, None), "0.5 × 0.538");
        assert_eq!(luminance(WHITE, 0.5), (None, Some(269), None));
        assert_eq!(luminance(Emitters { dimmer: true, ..WHITE }, 0.5), (Some(500), Some(538), None), "the dimmer keeps the intensity");
    }

    #[test]
    fn pixel_mapping_follows_the_colour_system() {
        let follows = |ty: usize| Layout::of(&builtin::types()[ty].modes[0]).follows;
        assert_eq!(follows(builtin::RGB), Follows::Color);
        assert_eq!(follows(builtin::DIMMER), Follows::Luminance);
        assert_eq!(follows(builtin::MOVING_HEAD), Follows::Nothing, "a colour wheel");
        let bar = Layout::of(&builtin::types()[builtin::LED_BAR_RGBW_16].modes[1]);
        assert_eq!((bar.pixels, bar.whole, bar.cell, bar.follows), (16, DIMMER, Emitters { dimmer: false, white: true, rgb: true }, Follows::Color));
    }

    /// A canvas with one fixture of `ty` (its `mode`) patched at channel 1,
    /// as a bar (or a moving head), a 4 × 2 m surface around it, and the
    /// surface's picture: a red gradient, from 0 on the left to 255 on the
    /// right.
    fn rig(ty: usize, mode: usize, kind: Kind) -> (Show, sl_show::Show, Sampled) {
        rig_in(sl_show::Show::new(), ty, mode, kind)
    }

    /// `rig`, in a patch that already has its types.
    fn rig_in(mut patch: sl_show::Show, ty: usize, mode: usize, kind: Kind) -> (Show, sl_show::Show, Sampled) {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.add_surface(Surface::new("Mur", Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(4.0, 0.0), Pos2::new(4.0, 2.0), Pos2::new(0.0, 2.0)])));
        let address = Some(Address { universe: 1, channel: 1 });
        let fixture = Fixture { id: FixtureId(1), name: "B".to_owned(), fixture_type: ty, mode, address, position: Position::default() };
        add(&mut show, &mut patch, vec![fixture], kind, &GroupChoice::Without).unwrap();
        show.elements[0].pos = Pos2::new(2.0, 1.0);
        show.output.set(Setting::FixtureIntensity(0), Value::Number(1.0));
        show.output.set(Setting::FixtureColor(0), Value::Color(Color32::from_rgb(0, 0, 255)));
        crate::real_types::sync(&mut show, &patch);
        let colors: Vec<[u8; 4]> = (0..256u16).map(|c| [u8::try_from(c).unwrap_or(255), 0, 0, 255]).collect();
        let mut sampled = Sampled::default();
        sampled.publish([ReadBack { shown: true, serial: 1, size: (256, 1), colors: &colors }].into_iter());
        (show, patch, sampled)
    }

    fn map(show: &mut Show, on: bool) {
        show.output.set(Setting::FixturePixelMap(0), Value::Flag(on));
    }

    /// The bytes sent for channels `first..=last` of universe 1.
    fn sent(show: &Show, patch: &sl_show::Show, sampled: &Sampled, (first, last): (u16, u16)) -> Vec<u8> {
        let frames = frames(show, patch, sampled);
        (first..=last).map(|c| frames.universe(1).unwrap().levels.get(c).unwrap()).collect()
    }

    #[test]
    fn a_bar_s_pixels_take_the_picture_under_each_of_them() {
        let (mut show, patch, sampled) = rig(builtin::LED_BAR_RGB_8, 0, Kind::LedBar);
        // Off: every pixel takes the fixture's colour.
        let sent_off = sent(&show, &patch, &sampled, (1, 24));
        assert!(sent_off.chunks(3).all(|p| p == [0, 0, 255]), "{sent_off:?}");
        map(&mut show, true);
        let reds: Vec<u8> = sent(&show, &patch, &sampled, (1, 24)).into_iter().step_by(3).collect();
        assert!(reds.windows(2).all(|w| w[0] < w[1]), "left to right: {reds:?}");
        // 1.1 m around x = 2: pixel 1's centre is at 1.51875 m, 0.38 of the
        // way across the 4 m picture.
        assert!(reds[0].abs_diff(97) <= 1, "{reds:?}");
        // Each as drawn on the plan, at the same points.
        let element = &show.elements[0];
        let body = element_body(element, show.fixture_look(0));
        for (cell, red) in (1u16..).zip(&reds) {
            let drawn = pixel_map::fixture_color(&show, &sampled, 0, pixel_map::cell_point(body, true, 8, cell));
            assert_eq!(drawn.r(), *red, "pixel {cell}: what is drawn is what is sent");
        }
        // Its intensity is its master: half of it, half the colour.
        show.output.set(Setting::FixtureIntensity(0), Value::Number(0.5));
        let halved: Vec<u8> = sent(&show, &patch, &sampled, (1, 24)).into_iter().step_by(3).collect();
        for (half, full) in halved.iter().zip(&reds) {
            assert!((f32::from(*full) / 2.0 - f32::from(*half)).abs() <= 1.0, "{half} for {full}");
        }
    }

    #[test]
    fn a_bar_behind_a_master_dimmer_dims_there_alone() {
        let (mut show, patch, sampled) = rig(builtin::LED_BAR_RGB_8, 1, Kind::LedBar);
        map(&mut show, true);
        show.output.set(Setting::FixtureIntensity(0), Value::Number(0.5));
        let sent = sent(&show, &patch, &sampled, (1, 25));
        assert_eq!(sent[0], 128, "the master dimmer carries the intensity");
        assert!(sent[1].abs_diff(97) <= 1, "pixel 1 its full colour: {sent:?}");
    }

    /// A type of `pixels` cells, each made of `pixel`, behind `whole`,
    /// added to a new patch; and its index there.
    fn patch_with(whole: &[Real], pixel: &[Real], pixels: u16) -> (sl_show::Show, usize) {
        use sl_show::fixture_type::{Home, Resolution, pixel_mode};
        let layout = |attributes: &[Real]| attributes.iter().map(|a| (a.clone(), Resolution::Coarse, Home::ZERO)).collect::<Vec<_>>();
        let mode = pixel_mode("M", &layout(whole), &layout(pixel), pixels);
        let mut patch = sl_show::Show::new();
        patch.apply(sl_show::Command::AddType(sl_show::FixtureType { manufacturer: "Test".to_owned(), name: "T".to_owned(), modes: vec![mode] })).unwrap();
        let ty = patch.patch().types.len() - 1;
        (patch, ty)
    }

    #[test]
    fn a_master_over_pixel_dimmers_counts_the_intensity_once() {
        let (patch, ty) = patch_with(&[Real::Dimmer], &[Real::Dimmer, Real::Red, Real::Green, Real::Blue], 2);
        let (mut show, patch, sampled) = rig_in(patch, ty, 0, Kind::LedBar);
        show.output.set(Setting::FixtureIntensity(0), Value::Number(0.5));
        // Pixel mapping off: the master at half, the pixels' own dimmers
        // open, the fixture's blue in each.
        assert_eq!(sent(&show, &patch, &sampled, (1, 9)), [128, 255, 0, 0, 255, 255, 0, 0, 255]);
        map(&mut show, true);
        let mapped = sent(&show, &patch, &sampled, (1, 9));
        assert_eq!((mapped[0], mapped[1], mapped[5]), (128, 255, 255));
        assert!(mapped[2] < mapped[6] && mapped[4] == 0 && mapped[8] == 0, "each pixel its own red: {mapped:?}");
    }

    #[test]
    fn pixels_that_only_dim_take_the_luminance_under_each() {
        let (patch, ty) = patch_with(&[], &[Real::Dimmer], 4);
        let (mut show, patch, sampled) = rig_in(patch, ty, 0, Kind::LedBar);
        show.output.set(Setting::FixtureIntensity(0), Value::Number(0.5));
        assert_eq!(sent(&show, &patch, &sampled, (1, 4)), [128; 4], "pixel mapping off: the intensity");
        map(&mut show, true);
        let mapped = sent(&show, &patch, &sampled, (1, 4));
        // Red 0.5 × 0.2126 × 255 at most.
        assert!(mapped.windows(2).all(|w| w[0] < w[1]) && mapped[3] < 28, "{mapped:?}");
        // Behind a master, the master keeps the intensity.
        let (patch, ty) = patch_with(&[Real::Dimmer], &[Real::White], 4);
        let (mut show, patch, sampled) = rig_in(patch, ty, 0, Kind::LedBar);
        show.output.set(Setting::FixtureIntensity(0), Value::Number(0.5));
        map(&mut show, true);
        let mapped = sent(&show, &patch, &sampled, (1, 5));
        assert_eq!(mapped[0], 128);
        assert!(mapped[1..].windows(2).all(|w| w[0] < w[1]), "{mapped:?}");
    }

    #[test]
    fn several_heads_all_take_the_picture_under_the_fixture() {
        let (patch, ty) = patch_with(&[], &[Real::Pan, Real::Red, Real::Green, Real::Blue], 2);
        let (mut show, patch, sampled) = rig_in(patch, ty, 0, Kind::MovingHead);
        map(&mut show, true);
        let mapped = sent(&show, &patch, &sampled, (1, 8));
        assert_eq!(mapped[1], mapped[5], "not laid along a bar: one point");
        assert_eq!(mapped[1], 128, "its centre");
    }

    #[test]
    fn a_one_colour_fixture_takes_the_picture_at_its_centre() {
        let (mut show, patch, sampled) = rig(builtin::RGB, 0, Kind::LedBar);
        map(&mut show, true);
        assert_eq!(sent(&show, &patch, &sampled, (1, 3)), [128, 0, 0], "halfway across");
    }

    #[test]
    fn a_dimmer_alone_takes_the_luminance_and_a_wheel_follows_nothing() {
        let (mut show, patch, sampled) = rig(builtin::DIMMER, 0, Kind::LedBar);
        map(&mut show, true);
        // Red 128 at the centre: 0.2126 × 128.
        assert_eq!(sent(&show, &patch, &sampled, (1, 1)), [27]);
        let (mut show, patch, sampled) = rig(builtin::MOVING_HEAD, 0, Kind::MovingHead);
        let off = sent(&show, &patch, &sampled, (1, 11));
        map(&mut show, true);
        assert_eq!(sent(&show, &patch, &sampled, (1, 11)), off, "a wheel head keeps its own look");
    }
}
