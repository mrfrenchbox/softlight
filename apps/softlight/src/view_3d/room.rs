//! What the 3D view shows of the show at this moment: each fixture's body,
//! the light it gives and where it goes. The same values as the plan's
//! drawing (`canvas_draw.rs`): the level with the blackout and the master,
//! the strobe, the motors' real place, the picture under each pixel, the
//! lasers only while they may light up.
//!
//! Pan, tilt and zoom are read in degrees from the fixture's own file when
//! it says them (GDTF), as BlenderDMX does with the exported plan
//! (`export_3d.rs`), whose places are used too: both views agree.
//!
//! Pure functions, called by `view_3d.rs` each frame while the view is
//! open, on the window's thread, under the application's lock.

use egui::Color32;

use super::eye::{P3, add, cross, unit};
use crate::canvas_bar::bar_pixels;
use crate::canvas_draw::{beam_parts, strobe_gate};
use crate::fixtures::Attribute;
use crate::model::{Element, Kind, Show};
use crate::motion::limits::Limits;
use crate::pixel_map::{self, PixelMap};
use crate::real_types::Look;
use crate::real_types::courses::raw;
use crate::state::Setting;
use crate::theme;

/// Below this level, no light is drawn.
const DARK: f32 = 0.01;
/// Half a moving head's body, in metres.
const HEAD: P3 = [0.16, 0.16, 0.2];
/// Half the height of a fixed fixture, in metres.
const BAR_HALF_HEIGHT: f32 = 0.05;
/// The opening of a beam in degrees, at zoom 0 and 1, when the file does
/// not say.
const SPOT_OPENING: (f32, f32) = (4.0, 35.0);
const WASH_OPENING: (f32, f32) = (10.0, 60.0);
/// The openings a zoom may have, in degrees.
const OPENINGS: std::ops::RangeInclusive<f32> = 0.5..=150.0;
/// The opening of a PAR and of a LED bar, in degrees.
const PAR_OPENING: f32 = 25.0;
const BAR_OPENING: f32 = 40.0;
/// Frost adds up to this many degrees.
const FROST_OPENING: f32 = 20.0;
/// The three beams of a prism are this far apart, in radians.
const PRISM_SPREAD: f32 = 0.12;
/// A fixed fixture shorter than this many times its width is a PAR.
const PAR_SHAPE: f32 = 2.5;
/// Pixels drawn at most on a bar, and beams leaving it.
const MOST_CELLS: u16 = 64;
const MOST_BEAMS: u16 = 12;
/// Rays of a laser, and half its fan at « Taille » 0 and 1, in radians (as
/// on the plan: `canvas_laser.rs`).
const RAYS: u16 = 7;
const FAN: (f32, f32) = (0.12, 0.6);
/// How far a beam, the short one of a LED bar and a laser's ray go, in
/// metres, when the floor does not stop them.
const BEAM: f32 = 12.0;
const BAR_BEAM: f32 = 3.5;
const RAY: f32 = 20.0;

/// A fixture's box.
#[derive(Debug, Clone, Copy)]
pub struct Body {
    pub center: P3,
    /// Its own axes: along it, across it, away from its light.
    pub axes: [P3; 3],
    pub half: P3,
    pub selected: bool,
}

/// A beam: from an oval, widening, to the floor or its end.
#[derive(Debug, Clone, Copy)]
pub struct Beam {
    pub from: P3,
    pub aim: P3,
    /// Two directions across it, and half the oval it starts from.
    pub across: [P3; 2],
    pub half: [f32; 2],
    /// Metres it widens on each side, per metre.
    pub widens: f32,
    pub length: f32,
    /// Whether the floor stops it: it then lights it.
    pub floor: bool,
    /// Its colour, dimmed.
    pub color: Color32,
    /// Its share of the light, 1 for a whole fixture.
    pub share: f32,
}

/// Everything there is to draw.
#[derive(Debug, Default)]
pub struct Room {
    pub bodies: Vec<Body>,
    /// The lit faces, clockwise or not.
    pub cells: Vec<([P3; 4], Color32)>,
    pub beams: Vec<Beam>,
    /// The lasers' rays.
    pub rays: Vec<(P3, P3, Color32)>,
}

/// One fixture as it stands.
struct Standing<'a> {
    show: &'a Show,
    index: usize,
    element: &'a Element,
    at: P3,
    axes: [P3; 3],
    /// Its light, 0..1: level, blackout, master and strobe.
    level: f32,
}

/// The show now. `map`: the picture each pixel takes its colour from;
/// `time`: egui's clock, for the strobe.
pub fn room(show: &Show, map: &PixelMap<'_>, time: f64) -> Room {
    let mut room = Room::default();
    for index in 0..show.elements.len() {
        let Some(element) = show.element_out(index) else { continue };
        let place = crate::export_3d::place(&element, show.stage.size());
        let level = show.fixture_level(index) * strobe_gate(show, time, index);
        let one = Standing { show, index, element: element.as_ref(), at: [place.x, place.y, place.height], axes: place.axes(), level };
        let half = match element.kind {
            Kind::LedBar => [element.bar.length / 2.0, element.bar.width / 2.0, BAR_HALF_HEIGHT],
            Kind::MovingHead => HEAD,
        };
        room.bodies.push(Body { center: one.at, axes: one.axes, half, selected: show.is_selected(index) });
        match element.kind {
            _ if show.is_laser(index) => one.laser(map, &mut room),
            Kind::LedBar => one.bar(map, &mut room),
            Kind::MovingHead => one.head(map, &mut room),
        }
    }
    room
}

/// How far light from `from` goes along `aim`: to the floor, or `most`.
fn reach(from: P3, aim: P3, most: f32) -> (f32, bool) {
    let floor = if aim[2] < -1e-3 { from[2].max(0.0) / -aim[2] } else { f32::INFINITY };
    if floor < most { (floor, true) } else { (most, false) }
}

/// The tangent of half an opening in degrees.
fn widening(opening: f32) -> f32 {
    (opening.clamp(0.1, 160.0).to_radians() / 2.0).tan()
}

impl Standing<'_> {
    fn has(&self, attribute: Attribute) -> bool {
        self.show.has_attribute(self.index, attribute)
    }

    /// What `attribute` at `value` makes in the unit of the fixture's file.
    fn physical(&self, attribute: Attribute, value: f32) -> Option<f32> {
        let raw = raw(value);
        self.show.real_types.of(self.index)?.courses.get(attribute)?.functions.at(raw)?.1.physical_at(raw)
    }

    /// The degrees pan or tilt is turned by now; 0 without one.
    fn turned(&self, attribute: Attribute, limits: Limits) -> f32 {
        if !self.has(attribute) {
            return 0.0;
        }
        let value = self.show.drawn_attr(self.index, attribute);
        let travel = limits.axis(attribute).map_or(0.0, |axis| axis.degrees);
        self.physical(attribute, value).unwrap_or((value - 0.5) * travel)
    }

    /// Its axes once pan and tilt have turned them, the light still going
    /// away from the third.
    fn head_axes(&self) -> [P3; 3] {
        let limits = self.show.tick_limits(self.index);
        let (pan, tilt) = (self.turned(Attribute::Pan, limits).to_radians().sin_cos(), self.turned(Attribute::Tilt, limits).to_radians().sin_cos());
        let [x, y, z] = self.axes;
        let mix = |a: P3, by_a: f32, b: P3, by_b: f32| add(a.map(|v| v * by_a), b, by_b);
        // Pan around its vertical, then tilt around the yoke.
        let (x, y) = (mix(x, pan.1, y, pan.0), mix(y, pan.1, x, -pan.0));
        [x, mix(y, tilt.1, z, tilt.0), mix(z, tilt.1, y, -tilt.0)]
    }

    /// The opening of a moving head's beam, in degrees.
    fn opening(&self) -> f32 {
        let zoom = self.show.attr(self.index, Attribute::Zoom);
        let (narrow, wide) = if self.show.fixture_look(self.index) == Look::Spot { SPOT_OPENING } else { WASH_OPENING };
        let usual = narrow + (wide - narrow) * zoom;
        self.physical(Attribute::Zoom, zoom).filter(|degrees| OPENINGS.contains(degrees)).unwrap_or(usual)
    }

    fn head(&self, map: &PixelMap<'_>, room: &mut Room) {
        let color = map.fixture_color(self.index, self.element.pos);
        let [x, y, z] = self.head_axes();
        let aim = z.map(|v| -v);
        let face = add(self.at, aim, HEAD[2] + 0.01);
        let lens = |a: f32, b: f32| add(add(face, x, a * 0.12), y, b * 0.12);
        room.cells.push(([lens(-1.0, -1.0), lens(1.0, -1.0), lens(1.0, 1.0), lens(-1.0, 1.0)], theme::dim(color, self.level.max(0.08))));
        if self.level <= DARK {
            return;
        }
        let parts = beam_parts(self.show, self.index);
        let widens = widening((self.opening() + parts.frost * FROST_OPENING) * (0.3 + 0.7 * parts.iris));
        let spread: &[(f32, f32)] = if parts.prism { &[(0.0, 1.0), (0.87, -0.5), (-0.87, -0.5)] } else { &[(0.0, 0.0)] };
        #[allow(clippy::cast_precision_loss)] // one or three
        let share = 1.0 / spread.len() as f32;
        for (a, b) in spread {
            let aim = unit(add(add(aim, x, a * PRISM_SPREAD), y, b * PRISM_SPREAD));
            let (length, floor) = reach(face, aim, BEAM);
            let side = unit(cross(aim, y));
            room.beams.push(Beam { from: face, aim, across: [side, cross(aim, side)], half: [0.08; 2], widens, length, floor, color: theme::dim(color, self.level), share });
        }
    }

    fn bar(&self, map: &PixelMap<'_>, room: &mut Room) {
        let (size, line) = (self.element.bar.size(), self.element.pixel_line());
        let pixels = bar_pixels(self.show, self.index).clamp(1, MOST_CELLS);
        let [along, across, up] = self.axes;
        let aim = up.map(|v| -v);
        let face = add(self.at, aim, BAR_HALF_HEIGHT + 0.005);
        let mapped = pixel_map::mapped(self.show, self.index);
        let one = self.show.fixture_color(self.index);
        let color = |cell: u16| {
            let cell = if pixels == 1 { 0 } else { cell };
            if mapped { map.fixture_color(self.index, pixel_map::cell_point(line, pixels, cell)) } else { one }
        };
        let colors: Vec<Color32> = (1..=pixels).map(color).collect();
        let step = size.x / f32::from(pixels);
        for (rank, color) in (0u16..).zip(&colors) {
            let start = add(face, along, step * f32::from(rank) - size.x / 2.0);
            let corner = |a: f32, b: f32| add(add(start, along, a * step), across, b * size.y * 0.4);
            room.cells.push(([corner(0.06, -1.0), corner(0.94, -1.0), corner(0.94, 1.0), corner(0.06, 1.0)], theme::dim(*color, self.level.max(0.05))));
        }
        if self.level <= DARK {
            return;
        }
        let round = pixels == 1 && size.x < size.y * PAR_SHAPE;
        let (opening, most) = if round { (PAR_OPENING, BEAM) } else { (BAR_OPENING, BAR_BEAM) };
        let (length, floor) = reach(face, aim, most);
        let groups = usize::from(pixels.min(MOST_BEAMS));
        let each = colors.len().div_ceil(groups);
        for (rank, group) in colors.chunks(each).enumerate() {
            #[allow(clippy::cast_precision_loss)] // a few dozen pixels
            let (first, count) = ((rank * each) as f32, group.len() as f32);
            let from = add(face, along, step * (first + count / 2.0) - size.x / 2.0);
            let half = [step * count / 2.0, size.y / 2.0];
            let share = if round { 1.0 } else { 0.7 * step * count / size.x.max(f32::EPSILON) * f32::from(pixels.min(MOST_BEAMS)).sqrt() };
            room.beams.push(Beam { from, aim, across: [along, across], half, widens: widening(opening), length, floor, color: theme::dim(average(group), self.level), share: share.min(1.0) });
        }
    }

    /// A laser: a fan of thin rays, only while the show may light it.
    fn laser(&self, map: &PixelMap<'_>, room: &mut Room) {
        if !self.show.lasers_armed() || self.level <= DARK {
            return;
        }
        let color = theme::dim(map.fixture_color(self.index, self.element.pos), self.level);
        let [x, _, z] = self.head_axes();
        let size = if self.has(Attribute::Zoom) { self.show.attr(self.index, Attribute::Zoom) } else { 0.5 };
        let half = FAN.0 + (FAN.1 - FAN.0) * size;
        for k in 0..RAYS {
            let (sin, cos) = ((f32::from(k) / f32::from(RAYS - 1) * 2.0 - 1.0) * half).sin_cos();
            let aim = add(z.map(|v| -v * cos), x, sin);
            room.rays.push((self.at, add(self.at, aim, reach(self.at, aim, RAY).0), color));
        }
    }
}

/// The colour of several pixels seen together.
fn average(colors: &[Color32]) -> Color32 {
    let mean = |part: fn(&Color32) -> u8| {
        let sum: usize = colors.iter().map(|c| usize::from(part(c))).sum();
        u8::try_from(sum / colors.len().max(1)).unwrap_or(u8::MAX)
    };
    Color32::from_rgb(mean(Color32::r), mean(Color32::g), mean(Color32::b))
}

/// The intensity the show asks of a laser that may not light up: none is
/// drawn, and the view says why.
pub fn lasers_held(show: &Show) -> bool {
    !show.lasers_armed() && (0..show.elements.len()).any(|i| show.is_laser(i) && show.output.number(Setting::FixtureIntensity(i), 0.0) > 0.0)
}

#[cfg(test)]
mod tests;
