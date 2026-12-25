//! A fixture's light in DMX: its intensity and its colour, or, with pixel
//! mapping on, the colour of the canvas picture under it, for the whole
//! fixture and for each of its cells (the pixels of an LED bar).
//!
//! The rules, for one cell whose channels are `Emitters`:
//! - the intensity is counted once, where `sl_show::dimmers` says (as the
//!   master is, in `render`): on the whole fixture's dimmer, else on each
//!   cell's, else in the colours (or the white). The channels it does not
//!   act on are open;
//! - red, green and blue take the colour; the white the three share goes
//!   to the white emitter (all of it when there are no colours); with red,
//!   green and blue, an amber emitter takes the warm part of what is left
//!   beyond that white (`AMBER_GREEN`), so a white stays on red, green and
//!   blue as before;
//! - cyan, magenta and yellow flags, without red, green and blue, filter
//!   a white light: they take the colour's hue (white: all open), and its
//!   brightness, its strongest channel, goes with the intensity to the
//!   dimmer (`filtered`);
//! - with pixel mapping, a fixture that only has a dimmer or a white
//!   emitter takes the picture's luminance instead of its colour; one with
//!   a colour wheel alone follows neither yet (it keeps its own colour, as
//!   without pixel mapping).
//!
//! A fixture with cells: each takes the colour at its own point
//! (`pixel_map::cell_point`); cells that only dim the one colour of the
//! whole fixture leave it the colour at its centre. Without pixel mapping,
//! every cell takes the fixture's colour.
//!
//! What a mode has (`Layout`) is worked out once per type, in the mirror of
//! the patch (`real_types`). `light_values` runs under the application's
//! lock, for each fixture of the canvas, at every tick: the window's
//! frames and the playback thread's. It allocates nothing but the values
//! (and, for a CMY fixture, the names of its three flags).

use egui::Color32;
use sl_show::dimmers::Dimmers;
use sl_show::{Attribute as Real, CellLight, CellLights, FixtureId, Mode, Values};

use super::Emitters;
use crate::model::Element;
use crate::pixel_map::{self, PixelMap};
use crate::real_types::channels::{self, Mixing};
use crate::state::Setting;

/// What pixel mapping gives a fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follows {
    /// Its colour channels take the picture's colour.
    Color,
    /// A dimmer alone, or a white emitter: the picture's luminance.
    Luminance,
    /// A colour wheel alone: neither, for now.
    Nothing,
}

/// Where a mode's light goes, kept per type (`real_types::RealType::light`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The whole fixture's channels (cell 0).
    pub whole: Emitters,
    /// Each of its cells' channels, cell 1 first; none: no pixels.
    pub cells: Vec<Emitters>,
    /// Which of them the intensity dims, as the master does in `render`.
    pub dimmers: Dimmers,
    /// What pixel mapping gives it.
    pub follows: Follows,
}

impl Layout {
    /// A mode's layout.
    #[must_use]
    pub fn of(mode: &Mode) -> Self {
        let color = channels::color_system(mode);
        let follows = match color.mixing {
            Mixing::Rgb { .. } | Mixing::Cmy => Follows::Color,
            Mixing::White | Mixing::None if color.wheel => Follows::Nothing,
            Mixing::White | Mixing::None => Follows::Luminance,
        };
        Self { whole: Emitters::of_cells(mode, |cell| cell == 0), cells: Emitters::per_cell(mode), dimmers: Dimmers::of(mode), follows }
    }

    /// How many cells (pixels) the mode has.
    #[must_use]
    pub fn pixels(&self) -> u16 {
        u16::try_from(self.cells.len()).unwrap_or(u16::MAX)
    }

    /// How many pixels show a colour or a brightness of their own: all of
    /// them, or 0 when the cells only dim the one colour of the whole.
    #[must_use]
    pub fn distinct(&self) -> u16 {
        let of_its_own = |cell: &Emitters| if self.follows == Follows::Color { cell.rgb || cell.white || cell.cmy } else { cell.any() };
        if self.cells.iter().any(of_its_own) { self.pixels() } else { 0 }
    }
}

/// The green in an amber emitter's light, its red being 1: an orange
/// (#FF8000), so an orange lights the amber alone and a yellow, the amber
/// and half the green.
const AMBER_GREEN: f32 = 0.5;

/// The light of one cell whose channels are `emitters`, its dimmer at the
/// first level and its colours at the second: its `color`, or that colour's
/// luminance when it has no colour (`luminance`, pixel mapping on a dimmer
/// or white fixture).
fn cell_light(emitters: Emitters, (dimmer, scale): (f32, f32), color: Color32, luminance: bool) -> CellLight {
    let channels = [color.r(), color.g(), color.b()].map(|c| f32::from(c) / 255.0);
    if luminance {
        let brightness = pixel_map::luminance(channels);
        return if emitters.white {
            CellLight { dimmer: emitters.dimmer.then_some(dimmer), white: Some(brightness * scale), ..CellLight::default() }
        } else {
            CellLight { dimmer: emitters.dimmer.then_some(dimmer * brightness), ..CellLight::default() }
        };
    }
    if emitters.cmy && !emitters.rgb {
        return filtered(emitters, (dimmer, scale), channels);
    }
    let dimmer = emitters.dimmer.then_some(dimmer);
    let [mut r, mut g, mut b] = channels.map(|c| c * scale);
    // The white the three colours share goes to the white LED (all of it
    // on a fixture that only has white).
    let white = emitters.white.then(|| r.min(g).min(b));
    if let (Some(w), true) = (white, emitters.rgb) {
        [r, g, b] = [r - w, g - w, b - w];
    }
    // The amber takes the warm part beyond the white still in the colours
    // (none once a white LED took it): as much amber as the red and the
    // green left can make together.
    let left = r.min(g).min(b);
    let amber = (emitters.amber && emitters.rgb).then(|| (r - left).min((g - left) / AMBER_GREEN));
    if let Some(a) = amber {
        [r, g] = [r - a, g - a * AMBER_GREEN];
    }
    CellLight { dimmer, white, rgb: emitters.rgb.then_some([r, g, b]), amber, cmy: None }
}

/// The light of a cell that filters a white light through cyan, magenta
/// and yellow flags, its dimmer at the first level and its colours at the
/// second: the colour's hue goes to the flags (0 open), its brightness,
/// its strongest channel, with the intensity to the dimmer; without one,
/// to the white emitter if there is one. A black leaves the flags open.
fn filtered(emitters: Emitters, (dimmer, scale): (f32, f32), channels: [f32; 3]) -> CellLight {
    let peak = channels[0].max(channels[1]).max(channels[2]);
    let flags = if peak > 0.0 { channels.map(|c| 1.0 - c / peak) } else { [0.0; 3] };
    let (dimmer, white) = if emitters.dimmer { (Some(dimmer * peak), emitters.white.then_some(scale)) } else { (None, emitters.white.then_some(scale * peak)) };
    CellLight { dimmer, white, cmy: Some(flags), ..CellLight::default() }
}

/// Gives the whole fixture its light.
fn give_whole(values: &mut Values, id: FixtureId, light: CellLight) {
    let mut set = |attribute: Real, value: f32| values.set(id, attribute, Some(value));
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
    if let Some(level) = light.amber {
        set(Real::Amber, level);
    }
    // The flags are named (`Other`): three short names made at every tick
    // for a CMY fixture, as for its other channels (`live_values`).
    for (name, level) in sl_show::CMY_FLAGS.iter().zip(light.cmy.into_iter().flatten()) {
        set(Real::Other((*name).to_owned()), level);
    }
}

/// Gives fixture `index` of the canvas its light, `layout` telling where it
/// goes (see the module doc): the whole fixture's to `values`, its cells' to
/// `cells`.
pub(super) fn light_values(map: &PixelMap<'_>, (index, element): (usize, &Element), (id, layout): (FixtureId, &Layout), (values, cells): (&mut Values, &mut CellLights)) {
    let show = map.show();
    let level = show.output.number(Setting::FixtureIntensity(index), 0.0);
    // The intensity is counted once: on the channels `Dimmers` tells, the
    // others open.
    let levels = |cell: u16| {
        let carried = |by_it: bool| if by_it { level } else { 1.0 };
        (carried(layout.dimmers.dims_dimmer(cell)), carried(layout.dimmers.dims_colors(cell)))
    };
    // Whether it takes the canvas picture: pixel mapping on, and a fixture
    // that can follow it. Its points are then looked up.
    let follows = layout.follows != Follows::Nothing && pixel_map::mapped(show, index);
    let luminance = follows && layout.follows == Follows::Luminance;
    let own = show.fixture_color(index);
    // Where a big timeline has it now, if one moves it.
    let line = show.element_out(index).map_or_else(|| element.pixel_line(), |e| e.pixel_line());
    let color = |cell: u16| {
        let point = || pixel_map::cell_point(line, layout.pixels(), cell);
        if follows { map.color_at(point()).unwrap_or(Color32::BLACK) } else { own }
    };
    // The brightness of the picture goes to the cells when they light up;
    // the whole fixture is then open behind them.
    let in_cells = luminance && layout.cells.iter().any(|cell| cell.any());
    let whole = if in_cells { Color32::WHITE } else { color(0) };
    give_whole(values, id, cell_light(layout.whole, levels(0), whole, luminance && !in_cells));
    if !layout.cells.is_empty() {
        cells.give(id, (1u16..).zip(&layout.cells).map(|(cell, emitters)| cell_light(*emitters, levels(cell), color(cell), luminance)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Show};
    use crate::patch_bridge::{Buffers, GroupChoice, add, frames};
    use crate::pixel_map::{ReadBack, Sampled};
    use crate::state::Value;
    use crate::surfaces::{Shape, Surface};
    use egui::Pos2;
    use sl_show::builtin;
    use sl_show::{Address, Fixture, Position};
    use std::path::Path;

    const NONE: Emitters = Emitters { dimmer: false, white: false, rgb: false, amber: false, cmy: false };
    const RGB: Emitters = Emitters { rgb: true, ..NONE };
    const DIMMER: Emitters = Emitters { dimmer: true, ..NONE };
    const WHITE: Emitters = Emitters { white: true, ..NONE };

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
        assert_eq!(light(RGB, (1.0, 0.5)), (None, None, Some([500, 251, 0])), "no dimmer: the colour carries the intensity");
        assert_eq!(light(Emitters { dimmer: true, ..RGB }, (0.5, 1.0)), (Some(500), None, Some([1000, 502, 0])), "with one, the colour stays full");
        let grey = Color32::from_rgb(128, 128, 255);
        let rgbw = thousandths(cell_light(Emitters { white: true, ..RGB }, (1.0, 1.0), grey, false));
        assert_eq!(rgbw, (None, Some(502), Some([0, 0, 498])), "the shared white goes to the white LED");
        // The picture's luminance instead of its colour.
        let luminance = |e, l| thousandths(cell_light(e, l, grey, true));
        assert_eq!(luminance(DIMMER, (0.5, 1.0)), (Some(269), None, None), "0.5 × 0.538");
        assert_eq!(luminance(WHITE, (1.0, 0.5)), (None, Some(269), None));
        assert_eq!(luminance(Emitters { dimmer: true, ..WHITE }, (0.5, 1.0)), (Some(500), Some(538), None), "the dimmer keeps the intensity");
    }

    /// A cell's red, green, blue, amber and flags as thousandths.
    fn mixed(light: CellLight) -> (Option<[u16; 3]>, Option<u16>, Option<[u16; 3]>) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=1000
        let round = |v: f32| (v * 1000.0).round() as u16;
        (light.rgb.map(|c| c.map(round)), light.amber.map(round), light.cmy.map(|c| c.map(round)))
    }

    #[test]
    fn amber_takes_the_warm_part_beyond_the_white() {
        let rgba = Emitters { amber: true, ..RGB };
        let light = |e, (r, g, b)| mixed(cell_light(e, (1.0, 1.0), Color32::from_rgb(r, g, b), false));
        assert_eq!(light(rgba, (255, 255, 255)), (Some([1000, 1000, 1000]), Some(0), None), "a white stays on red, green and blue");
        assert_eq!(light(rgba, (255, 0, 0)), (Some([1000, 0, 0]), Some(0), None), "a red has no warm part");
        assert_eq!(light(rgba, (255, 128, 0)), (Some([0, 2, 0]), Some(1000), None), "an orange: the amber alone");
        assert_eq!(light(rgba, (255, 255, 0)), (Some([0, 500, 0]), Some(1000), None), "a yellow: the amber and half the green");
        assert_eq!(light(rgba, (255, 200, 130)), (Some([510, 539, 510]), Some(490), None), "a warm white: the white on the colours, the warmth on the amber");
        // With a white LED, the amber takes what the white leaves.
        let rgbwa = cell_light(Emitters { white: true, ..rgba }, (1.0, 1.0), Color32::from_rgb(255, 200, 130), false);
        assert_eq!((thousandths(rgbwa).1, mixed(rgbwa)), (Some(510), (Some([0, 29, 0]), Some(490), None)));
        // The intensity in the colours: in the amber too.
        let dimmed = |e| mixed(cell_light(e, (1.0, 0.5), Color32::from_rgb(255, 128, 0), false));
        assert_eq!(dimmed(rgba), (Some([0, 1, 0]), Some(500), None));
        assert_eq!(dimmed(Emitters { amber: true, ..NONE }), (None, None, None), "an amber without colours stays at rest");
    }

    #[test]
    fn cmy_flags_take_the_hue_and_the_dimmer_the_brightness() {
        let cmy = Emitters { dimmer: true, cmy: true, ..NONE };
        let light = |e, levels, (r, g, b)| {
            let light = cell_light(e, levels, Color32::from_rgb(r, g, b), false);
            (thousandths(light), mixed(light).2)
        };
        assert_eq!(light(cmy, (0.5, 1.0), (255, 255, 255)), ((Some(500), None, None), Some([0, 0, 0])), "a white: all open");
        assert_eq!(light(cmy, (0.5, 1.0), (255, 128, 0)), ((Some(500), None, None), Some([0, 498, 1000])));
        assert_eq!(light(cmy, (0.5, 1.0), (128, 0, 0)), ((Some(251), None, None), Some([0, 1000, 1000])), "a dark red: a red, dimmed");
        assert_eq!(light(cmy, (0.5, 1.0), (0, 0, 0)), ((Some(0), None, None), Some([0, 0, 0])), "a black: closed, the flags open");
        // Without a dimmer, the white behind the flags takes the brightness.
        let white = Emitters { white: true, cmy: true, ..NONE };
        assert_eq!(light(white, (0.5, 0.5), (128, 0, 0)), ((None, Some(251), None), Some([0, 1000, 1000])));
        // Red, green and blue mix the colour: flags beside them stay at rest.
        assert_eq!(mixed(cell_light(Emitters { cmy: true, ..RGB }, (1.0, 1.0), Color32::RED, false)).2, None);
    }

    #[test]
    fn pixel_mapping_follows_the_colour_system() {
        let follows = |ty: usize| Layout::of(&builtin::types()[ty].modes[0]).follows;
        assert_eq!(follows(builtin::RGB), Follows::Color);
        assert_eq!(follows(builtin::DIMMER), Follows::Luminance);
        assert_eq!(follows(builtin::MOVING_HEAD), Follows::Nothing, "a colour wheel");
        let bar = Layout::of(&builtin::types()[builtin::LED_BAR_RGBW_16].modes[1]);
        assert_eq!((bar.pixels(), bar.whole, bar.follows), (16, DIMMER, Follows::Color));
        assert!(bar.cells.iter().all(|cell| *cell == Emitters { white: true, rgb: true, ..NONE }));
        assert_eq!(bar.distinct(), 16);
        assert_eq!(Layout::of(&builtin::types()[builtin::LED_BAR_RGB_8].modes[2]).distinct(), 0, "« Une couleur »");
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
        sampled.publish(std::iter::once(ReadBack::shown(show.surfaces[0].id, 1, (256, 1), &colors)));
        (show, patch, sampled)
    }

    fn map(show: &mut Show, on: bool) {
        show.output.set(Setting::FixturePixelMap(0), Value::Flag(on));
    }

    /// The bytes sent for channels `first..=last` of universe 1.
    fn sent(show: &Show, patch: &sl_show::Show, sampled: &Sampled, (first, last): (u16, u16)) -> Vec<u8> {
        let frames = frames(show, patch, sampled, &mut Buffers::default());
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
        let line = show.elements[0].pixel_line();
        for (cell, red) in (1u16..).zip(&reds) {
            let drawn = pixel_map::fixture_color(&show, &sampled, 0, pixel_map::cell_point(line, 8, cell));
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
    fn a_reversed_or_turned_bar_takes_the_picture_where_its_pixels_lie() {
        let (mut show, patch, sampled) = rig(builtin::LED_BAR_RGB_8, 0, Kind::LedBar);
        map(&mut show, true);
        let reds = |show: &Show| -> Vec<u8> { sent(show, &patch, &sampled, (1, 24)).into_iter().step_by(3).collect() };
        let straight = reds(&show);
        // Pixel 1 at the right end: the same gradient, the other way.
        show.elements[0].bar.reversed = true;
        let reversed = reds(&show);
        assert_eq!(reversed.iter().rev().copied().collect::<Vec<u8>>(), straight, "{reversed:?}");
        // Upright over a gradient that only changes across: every pixel
        // sees the column of the bar's centre.
        show.elements[0].bar = crate::model::Bar::DEFAULT.turned_to(90.0);
        let upright = reds(&show);
        assert!(upright.iter().all(|r| r.abs_diff(upright[0]) <= 1), "{upright:?}");
        assert!(upright[0].abs_diff(128) <= 2, "the middle of the picture: {upright:?}");
        // Half turned: half the spread of the straight bar.
        show.elements[0].bar = crate::model::Bar::DEFAULT.turned_to(60.0);
        let slanted = reds(&show);
        let spread = |r: &[u8]| f32::from(r[7]) - f32::from(r[0]);
        assert!((spread(&slanted) - spread(&straight) / 2.0).abs() <= 2.0, "{slanted:?} against {straight:?}");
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
        patch.apply(sl_show::Command::AddType(sl_show::FixtureType { manufacturer: "Test".to_owned(), name: "T".to_owned(), modes: vec![mode], wheels: Vec::new() })).unwrap();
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
    fn one_colour_seen_through_the_cells_dimmers_is_dimmed_once() {
        // Red, green and blue for the whole fixture, a dimmer per cell.
        let (patch, ty) = patch_with(&[Real::Red, Real::Green, Real::Blue], &[Real::Dimmer], 2);
        let (mut show, patch, sampled) = rig_in(patch, ty, 0, Kind::LedBar);
        show.output.set(Setting::FixtureIntensity(0), Value::Number(0.5));
        assert_eq!(sent(&show, &patch, &sampled, (1, 5)), [0, 0, 255, 128, 128], "the colour open, the dimmers at half");
        map(&mut show, true);
        assert_eq!(sent(&show, &patch, &sampled, (1, 5)), [128, 0, 0, 128, 128], "the picture's colour at its centre, dimmed once");
        assert_eq!(show.real_types.of(0).map(|t| (t.light.pixels(), t.light.distinct())), Some((2, 0)), "drawn in one colour");
        // The master too is counted once.
        show.master = 0.5;
        assert_eq!(sent(&show, &patch, &sampled, (1, 5)), [128, 0, 0, 64, 64]);
        // The same with a white: the brightness under each cell, once.
        let (patch, ty) = patch_with(&[Real::White], &[Real::Dimmer], 2);
        let (mut show, patch, sampled) = rig_in(patch, ty, 0, Kind::LedBar);
        show.output.set(Setting::FixtureIntensity(0), Value::Number(0.5));
        map(&mut show, true);
        let mapped = sent(&show, &patch, &sampled, (1, 3));
        assert_eq!(mapped[0], 255, "open");
        assert!(mapped[1] < mapped[2] && mapped[2] < 28, "0.5 × 0.2126 × 255 at most: {mapped:?}");
    }

    #[test]
    fn cells_that_differ_each_follow_their_own_dimmer() {
        use sl_show::fixture_type::{Channel, Home, Mode, Resolution};
        // Cell 1: a dimmer and a red, green, blue; cell 2: colours alone.
        let layout = [(1, Real::Dimmer), (1, Real::Red), (1, Real::Green), (1, Real::Blue), (2, Real::Red), (2, Real::Green), (2, Real::Blue)];
        let channels = (0u16..).zip(layout).map(|(offset, (cell, attribute))| Channel::plain(attribute, offset, Resolution::Coarse, Home::ZERO, cell)).collect();
        let mut patch = sl_show::Show::new();
        patch.apply(sl_show::Command::AddType(sl_show::FixtureType { manufacturer: "Test".to_owned(), name: "T".to_owned(), modes: vec![Mode { name: "M".to_owned(), channels }], wheels: Vec::new() })).unwrap();
        let ty = patch.patch().types.len() - 1;
        let (mut show, patch, sampled) = rig_in(patch, ty, 0, Kind::LedBar);
        show.output.set(Setting::FixtureIntensity(0), Value::Number(0.5));
        assert_eq!(sent(&show, &patch, &sampled, (1, 7)), [128, 0, 0, 255, 0, 0, 128], "each dimmed once");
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
    fn a_cmy_head_takes_the_colour_and_the_picture_and_a_flag_set_by_hand_wins() {
        let [c, m, y] = sl_show::CMY_FLAGS.map(|name| Real::Other(name.to_owned()));
        let (patch, ty) = patch_with(&[Real::Dimmer, c, m, y, Real::ColorWheel], &[], 0);
        let (mut show, patch, sampled) = rig_in(patch, ty, 0, Kind::MovingHead);
        assert_eq!(show.real_types.of(0).map(|t| (t.color.label(), t.color.takes_swatches(), t.light.follows)), Some(("CMY + roue".to_owned(), true, Follows::Color)));
        assert!(show.real_types.of(0).is_some_and(|t| t.others.is_empty()), "the flags are not « Autres canaux »");
        // Blue: cyan and magenta in, the wheel left open.
        assert_eq!(sent(&show, &patch, &sampled, (1, 5)), [255, 255, 255, 0, 0]);
        show.output.set(Setting::FixtureIntensity(0), Value::Number(0.5));
        show.master = 0.5;
        assert_eq!(sent(&show, &patch, &sampled, (1, 5)), [64, 255, 255, 0, 0], "the intensity and the master on the dimmer alone");
        let frames = frames(&show, &patch, &sampled, &mut Buffers::default());
        let u = frames.universe(1).unwrap();
        assert!(u.intensities.contains(1) && !(2..=4).any(|c| u.intensities.contains(c)), "the blackout closes the dimmer, not the flags");
        // Pixel mapping: red 128 at its centre, a dark red.
        show.master = 1.0;
        map(&mut show, true);
        assert_eq!(sent(&show, &patch, &sampled, (1, 4)), [64, 0, 255, 255]);
        // A flag set by hand (« Valeurs manuelles ») wins over the colour.
        show.output.set(Setting::Attr(0, crate::fixtures::Attribute::Extra1), Value::Number(0.25));
        assert_eq!(sent(&show, &patch, &sampled, (2, 2)), [64]);
    }

    #[test]
    fn an_rgba_fixture_keeps_its_white_on_the_colours_and_an_orange_on_the_amber() {
        let (patch, ty) = patch_with(&[Real::Red, Real::Green, Real::Blue, Real::Amber], &[], 0);
        let (mut show, patch, sampled) = rig_in(patch, ty, 0, Kind::LedBar);
        assert!(show.real_types.of(0).is_some_and(|t| t.others.is_empty()), "the amber is not « Autres canaux »");
        let mut colour = |c: Color32| {
            show.output.set(Setting::FixtureColor(0), Value::Color(c));
            sent(&show, &patch, &sampled, (1, 4))
        };
        assert_eq!(colour(Color32::WHITE), [255, 255, 255, 0], "as before the amber took part");
        assert_eq!(colour(Color32::from_rgb(254, 127, 0)), [0, 0, 0, 254]);
        assert_eq!(colour(Color32::from_rgb(255, 255, 0)), [0, 128, 0, 255]);
        assert_eq!(colour(Color32::from_rgb(0, 0, 255)), [0, 0, 255, 0]);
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
