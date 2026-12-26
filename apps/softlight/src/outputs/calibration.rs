//! Calibration of one output, and its maths: turns and flips, level, soft
//! edges on four sides, black level, keystone corners, test pattern.
//!
//! Everything here is in the picture as it is sent: after the quarter
//! turns and flips, before the keystone, which then bends the whole
//! picture (soft edges and black level included) so they follow the
//! content on the wall.
//!
//! How the drawing reaches the screen, and why it is exact: egui blends
//! every shape over what is drawn with premultiplied colours, in the
//! sent (gamma) values: `out = src + dst × (1 − src_alpha)` (egui-wgpu's
//! blend state; output windows use a non-sRGB surface, so this is done
//! on the values the projector receives).
//! - A soft edge is black with alpha `1 − m`: `out = dst × m`.
//! - The level ("Luminosité") is black with alpha `1 − level`.
//! - The black level is white at alpha `L`, premultiplied `(L, L, L, L)`:
//!   `out = L + dst × (1 − L)`. Black becomes `L`, white stays exactly
//!   white, and the order of the values is kept. So "over" blending can
//!   add light, without a pipeline of its own (`overlay`, tested below).
//!
//! The ramp of a soft edge is Paul Bourke's: a share of light `f(t)` that
//! rises from 0 at the picture's edge to 1 at the inner end of the zone,
//! with `f(t) + f(1 − t) = 1`, so two overlapping projectors always add
//! up to one; the curve sets how gently it starts and ends (1: straight,
//! as softlight did before; 2: gentle at both ends). The value sent is
//! `f(t)^(1/γ)`, since a projector turns a value `v` into light `v^γ`.
//!
//! Used by `output_view` (drawing, once per frame and view), the output
//! inspector and `ops` (« Calculer depuis le recouvrement »), on the
//! window's thread. `ramp_stops` costs at most `MAX_STOPS` evaluations.

use egui::{Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

use super::Pattern;
use crate::warp::Homography;

/// Widest soft edge, as a part of the picture's width or height.
pub const MAX_EDGE: f32 = 0.5;
/// Softest and steepest ramp curve.
pub const CURVES: std::ops::RangeInclusive<f32> = 1.0..=4.0;
/// Curve of a new soft edge: gentle at both ends.
pub const DEFAULT_CURVE: f32 = 2.0;
/// Curve of soft edges saved before each side had its own: a straight
/// ramp, the picture softlight drew then.
const SAVED_CURVE: f32 = 1.0;
/// Highest black level, as a part of full white.
pub const MAX_BLACK_LEVEL: f32 = 0.25;
/// Projector gammas offered.
pub const GAMMAS: std::ops::RangeInclusive<f32> = 1.0..=3.0;
/// Farthest a keystone corner may move, as a part of the picture's size.
pub const KEYSTONE_REACH: f32 = 1.0;
/// Largest gap allowed between the straight pieces of a drawn ramp and
/// the true curve, in sent values (below what an 8-bit output shows).
const RAMP_TOLERANCE: f32 = 0.4 / 255.0;
/// Narrowest piece of a drawn ramp, in pixels.
const RAMP_MIN_STEP: f32 = 0.25;
/// Most pieces in one drawn ramp.
const MAX_STOPS: usize = 4096;

/// A side of the picture as it is sent (after turns and flips).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The left side.
    Left,
    /// The right side.
    Right,
    /// The top side.
    Top,
    /// The bottom side.
    Bottom,
}

impl Side {
    /// Every side, in the inspector's order.
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Top, Self::Bottom];

    /// Name shown to the user.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "Gauche",
            Self::Right => "Droite",
            Self::Top => "Haut",
            Self::Bottom => "Bas",
        }
    }

    /// The outward direction of the side, y down.
    const fn outward(self) -> Vec2 {
        match self {
            Self::Left => Vec2::new(-1.0, 0.0),
            Self::Right => Vec2::new(1.0, 0.0),
            Self::Top => Vec2::new(0.0, -1.0),
            Self::Bottom => Vec2::new(0.0, 1.0),
        }
    }

    /// The side whose outward direction is `v` (the closest one).
    fn facing(v: Vec2) -> Self {
        if v.x.abs() >= v.y.abs() {
            if v.x < 0.0 { Self::Left } else { Self::Right }
        } else if v.y < 0.0 {
            Self::Top
        } else {
            Self::Bottom
        }
    }

    /// Whether the side runs up and down (its soft edge is a part of the
    /// picture's width).
    #[must_use]
    pub const fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// The side of the sent picture that shows side `stage` of the zone on the
/// plan, once the picture is turned `quarter_turns` times clockwise, then
/// mirrored (`flip_h`, `flip_v`), as `output_view` does.
#[must_use]
pub fn sent_side(stage: Side, quarter_turns: u8, flip_h: bool, flip_v: bool) -> Side {
    let mut d = stage.outward();
    for _ in 0..quarter_turns % 4 {
        d = Vec2::new(-d.y, d.x);
    }
    if flip_h {
        d.x = -d.x;
    }
    if flip_v {
        d.y = -d.y;
    }
    Side::facing(d)
}

/// The soft edge of one side: how wide, and the shape of its ramp.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    /// Part of the picture's width (left, right) or height (top, bottom)
    /// that fades out, 0..=`MAX_EDGE`.
    pub width: f32,
    /// Shape of the ramp (`CURVES`): 1 straight, 2 gentle at both ends.
    pub curve: f32,
}

impl Default for Edge {
    fn default() -> Self {
        Self { width: 0.0, curve: DEFAULT_CURVE }
    }
}

impl Edge {
    /// The width that is actually drawn: within 0..=`MAX_EDGE`, 0 for a
    /// value that is not a number.
    #[must_use]
    pub fn drawn_width(self) -> f32 {
        if self.width.is_finite() { self.width.clamp(0.0, MAX_EDGE) } else { 0.0 }
    }

    /// The curve that is actually used, within `CURVES`.
    #[must_use]
    pub fn drawn_curve(self) -> f32 {
        if self.curve.is_finite() { self.curve.clamp(*CURVES.start(), *CURVES.end()) } else { DEFAULT_CURVE }
    }
}

/// The soft edges of the four sides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Edges {
    /// Left side.
    pub left: Edge,
    /// Right side.
    pub right: Edge,
    /// Top side.
    pub top: Edge,
    /// Bottom side.
    pub bottom: Edge,
}

impl Edges {
    /// The edge of one side.
    #[must_use]
    pub const fn get(&self, side: Side) -> Edge {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
            Side::Top => self.top,
            Side::Bottom => self.bottom,
        }
    }

    /// The edge of one side, to change it.
    pub const fn get_mut(&mut self, side: Side) -> &mut Edge {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
            Side::Top => &mut self.top,
            Side::Bottom => &mut self.bottom,
        }
    }

    /// Whether some side fades.
    #[must_use]
    pub fn any(&self) -> bool {
        Side::ALL.iter().any(|s| self.get(*s).drawn_width() > 0.0)
    }

    /// The part of `picture` outside every soft edge, where the black
    /// level is raised; `None` when the edges leave nothing.
    #[must_use]
    pub fn inner(&self, picture: Rect) -> Option<Rect> {
        let (w, h) = (picture.width(), picture.height());
        let min = Pos2::new(picture.left() + w * self.left.drawn_width(), picture.top() + h * self.top.drawn_width());
        let max = Pos2::new(picture.right() - w * self.right.drawn_width(), picture.bottom() - h * self.bottom.drawn_width());
        let inner = Rect::from_min_max(min, max);
        inner.is_positive().then_some(inner)
    }
}

/// Keystone: how far each corner of the picture moves, in the output's
/// pixels, so a projector at an angle draws a straight rectangle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Keystone {
    /// Top-left, top-right, bottom-right, bottom-left (as sent).
    pub corners: [Vec2; 4],
}

impl Keystone {
    /// Corner names, in the order of `corners`.
    pub const LABELS: [&'static str; 4] = ["Haut gauche", "Haut droite", "Bas droite", "Bas gauche"];

    /// Whether no corner moved.
    #[must_use]
    pub fn is_flat(&self) -> bool {
        self.corners.iter().all(|c| c.length_sq() < 1e-6)
    }

    /// Where the corners of `picture` land, `scale` points per output
    /// pixel. Corners in the order of `corners`.
    #[must_use]
    pub fn quad(&self, picture: Rect, scale: Vec2) -> [Pos2; 4] {
        let at = [picture.left_top(), picture.right_top(), picture.right_bottom(), picture.left_bottom()];
        std::array::from_fn(|i| at[i] + self.corners[i] * scale)
    }

    /// Whether these corners make a picture that can be drawn for an
    /// output of `size` pixels: every value a number, no corner farther
    /// than `KEYSTONE_REACH` of the picture, and a quad with a true
    /// perspective (convex, not flat).
    #[must_use]
    pub fn fits(&self, size: Vec2) -> bool {
        let reach = size * KEYSTONE_REACH;
        let near = self.corners.iter().all(|c| c.x.is_finite() && c.y.is_finite() && c.x.abs() <= reach.x && c.y.abs() <= reach.y);
        let picture = Rect::from_min_size(Pos2::ZERO, size);
        near && Homography::square_to_quad(&self.quad(picture, Vec2::splat(1.0))).is_some()
    }
}

/// Calibration of one output, shared by every scene like the geometry.
/// Shows saved before soft edges had four sides are read by `Saved`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "Saved")]
pub struct OutputSettings {
    /// Overall level (0..1), to match projectors of different power.
    pub brightness: f32,
    /// Quarter turns clockwise (0..=3), for a projector hung on its side.
    pub quarter_turns: u8,
    /// Mirrored left to right.
    pub flip_h: bool,
    /// Mirrored top to bottom.
    pub flip_v: bool,
    /// Test pattern shown instead of the content.
    pub pattern: Pattern,
    /// Soft edges where projectors overlap, one per side.
    pub edges: Edges,
    /// Gamma of the projector, which shapes every soft edge (`GAMMAS`).
    pub blend_gamma: f32,
    /// Black raised outside the soft edges (0..=`MAX_BLACK_LEVEL`), so
    /// the overlap does not show on a dark picture.
    pub black_level: f32,
    /// Corners moved to straighten a projector at an angle.
    pub keystone: Keystone,
    /// Delay of this output's window, in ms, to line it up with slower
    /// outputs: applied by `output_delay` (500 ms at most), never to the
    /// blackout.
    pub latency_ms: u32,
}

impl Default for OutputSettings {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            quarter_turns: 0,
            flip_h: false,
            flip_v: false,
            pattern: Pattern::Off,
            edges: Edges::default(),
            blend_gamma: 2.2,
            black_level: 0.0,
            keystone: Keystone::default(),
            latency_ms: 0,
        }
    }
}

impl OutputSettings {
    /// Whether a projector's own calibration is set: keystone, soft edges
    /// or black level (kept, and still drawn, on an LED screen).
    #[must_use]
    pub fn has_projector_calibration(&self) -> bool {
        !self.keystone.is_flat() || self.edges.any() || self.black_level > 0.0
    }

    /// Takes the projector's own calibration away.
    pub fn clear_projector_calibration(&mut self) {
        self.keystone = Keystone::default();
        self.edges = Edges::default();
        self.black_level = 0.0;
    }

    /// The black level that is drawn, within 0..=`MAX_BLACK_LEVEL`.
    #[must_use]
    pub fn drawn_black_level(&self) -> f32 {
        if self.black_level.is_finite() { self.black_level.clamp(0.0, MAX_BLACK_LEVEL) } else { 0.0 }
    }

    /// The projector gamma that is used, within `GAMMAS`.
    #[must_use]
    pub fn drawn_gamma(&self) -> f32 {
        if self.blend_gamma.is_finite() { self.blend_gamma.clamp(*GAMMAS.start(), *GAMMAS.end()) } else { 2.2 }
    }
}

/// The calibration as read from a show file: also the two soft edges
/// (left and right, one gamma) that shows saved before 24 November 2026
/// hold instead of `edges`.
#[derive(Deserialize)]
struct Saved {
    brightness: f32,
    quarter_turns: u8,
    flip_h: bool,
    flip_v: bool,
    pattern: Pattern,
    #[serde(default)]
    edges: Option<Edges>,
    /// Before `edges`: the left soft edge's width.
    #[serde(default)]
    blend_left: f32,
    /// Before `edges`: the right soft edge's width.
    #[serde(default)]
    blend_right: f32,
    blend_gamma: f32,
    #[serde(default)]
    black_level: f32,
    #[serde(default)]
    keystone: Keystone,
    latency_ms: u32,
}

impl From<Saved> for OutputSettings {
    fn from(s: Saved) -> Self {
        // An older show keeps the straight ramps it was drawn with.
        let edges = s.edges.unwrap_or(Edges {
            left: Edge { width: s.blend_left, curve: SAVED_CURVE },
            right: Edge { width: s.blend_right, curve: SAVED_CURVE },
            top: Edge { width: 0.0, curve: SAVED_CURVE },
            bottom: Edge { width: 0.0, curve: SAVED_CURVE },
        });
        Self {
            brightness: s.brightness,
            quarter_turns: s.quarter_turns,
            flip_h: s.flip_h,
            flip_v: s.flip_v,
            pattern: s.pattern,
            edges,
            blend_gamma: s.blend_gamma,
            black_level: s.black_level,
            keystone: s.keystone,
            latency_ms: s.latency_ms,
        }
    }
}

/// Share of light a projector gives at `t` across its soft edge (0 at the
/// picture's edge, 1 where the soft edge ends), for a ramp of `curve`:
/// Paul Bourke's blend, so that `share(t) + share(1 − t) = 1`.
#[must_use]
pub fn share(t: f32, curve: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 0.5 * (2.0 * t).powf(curve) } else { 1.0 - 0.5 * (2.0 * (1.0 - t)).powf(curve) }
}

/// The value a soft edge multiplies the picture by at `t`, for a projector
/// of gamma `gamma`: its light is then `share(t)`.
#[must_use]
pub fn multiplier(t: f32, edge: Edge, gamma: f32) -> f32 {
    share(t, edge.drawn_curve()).powf(1.0 / gamma.max(0.1))
}

/// Where a soft edge `width_px` pixels wide is cut into straight pieces,
/// and the multiplier at each cut: pieces are added where the curve bends
/// until each is within `RAMP_TOLERANCE` of it, down to `RAMP_MIN_STEP`
/// pixels. From the picture's edge (`t` = 0) to the inner end (1).
#[must_use]
pub fn ramp_stops(width_px: f32, edge: Edge, gamma: f32) -> Vec<(f32, f32)> {
    let at = |t: f32| (t, multiplier(t, edge, gamma));
    let min_step = if width_px > 0.0 { RAMP_MIN_STEP / width_px } else { 1.0 };
    let mut stops = vec![at(0.0)];
    // Intervals still to look at, the leftmost on top.
    let mut pending = vec![(at(0.0), at(1.0))];
    while let Some((a, b)) = pending.pop() {
        let mid = at(f32::midpoint(a.0, b.0));
        let bends = (mid.1 - f32::midpoint(a.1, b.1)).abs() > RAMP_TOLERANCE;
        if bends && b.0 - a.0 > min_step && stops.len() + pending.len() < MAX_STOPS {
            pending.push((mid, b));
            pending.push((a, mid));
        } else {
            stops.push(b);
        }
    }
    stops
}

/// One shape blended over a value as egui blends it: `src` is a
/// premultiplied grey (value, alpha). For the tests and the proof above.
#[cfg(test)]
fn overlay(dst: f32, src: (f32, f32)) -> f32 {
    src.0 + dst * (1.0 - src.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURVES_TRIED: [f32; 4] = [1.0, 1.5, 2.0, 4.0];

    #[test]
    fn two_overlapping_ramps_always_add_up_to_one() {
        for curve in CURVES_TRIED {
            for i in 0..=100 {
                #[allow(clippy::cast_precision_loss)] // 100 steps
                let t = i as f32 / 100.0;
                let sum = share(t, curve) + share(1.0 - t, curve);
                assert!((sum - 1.0).abs() < 1e-5, "curve {curve} at {t}: {sum}");
            }
            assert!(share(0.0, curve).abs() < 1e-6 && (share(1.0, curve) - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn four_projectors_in_a_square_add_up_to_one_in_the_corner() {
        // Left and top edges multiply: the corner shared by four
        // projectors still adds up to one.
        let (s, u) = (0.3, 0.8);
        let corner = |a: f32, b: f32| share(a, 2.0) * share(b, 2.0);
        let sum = corner(s, u) + corner(1.0 - s, u) + corner(s, 1.0 - u) + corner(1.0 - s, 1.0 - u);
        assert!((sum - 1.0).abs() < 1e-5);
    }

    #[test]
    fn the_light_follows_the_share_through_the_projector_gamma() {
        let edge = Edge { width: 0.2, curve: 2.0 };
        for t in [0.1, 0.5, 0.9] {
            let light = multiplier(t, edge, 2.4).powf(2.4);
            assert!((light - share(t, 2.0)).abs() < 1e-5);
        }
    }

    #[test]
    fn a_straight_ramp_is_the_picture_older_shows_had() {
        // Before: the value was multiplied by t^(1/γ).
        let edge = Edge { width: 0.2, curve: 1.0 };
        for t in [0.05, 0.3, 0.77] {
            assert!((multiplier(t, edge, 2.2) - t.powf(1.0 / 2.2)).abs() < 1e-5);
        }
    }

    /// The drawn ramp at `t`: straight between its stops, each multiplier
    /// sent as an 8-bit alpha, as `output_view` draws it.
    fn drawn(stops: &[(f32, f32)], t: f32) -> f32 {
        let byte = |m: f32| f32::from(crate::render::byte(1.0 - m)) / 255.0;
        let after = stops.iter().position(|s| s.0 >= t).unwrap_or(stops.len() - 1).max(1);
        let (a, b) = (stops[after - 1], stops[after]);
        let f = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 0.0 };
        1.0 - (byte(a.1) + (byte(b.1) - byte(a.1)) * f)
    }

    #[test]
    fn a_drawn_ramp_stays_within_one_step_of_eight_bits_and_never_goes_back() {
        for (width, curve, gamma) in [(400.0, 2.0, 2.2), (60.0, 1.0, 2.2), (900.0, 4.0, 1.8), (1200.0, 1.0, 3.0)] {
            let edge = Edge { width: 0.2, curve };
            let stops = ramp_stops(width, edge, gamma);
            assert!(stops.windows(2).all(|w| w[1].0 > w[0].0 && w[1].1 >= w[0].1), "in order, never darker inwards");
            assert_eq!(stops.first().map(|s| s.0), Some(0.0));
            assert_eq!(stops.last().map(|s| s.0), Some(1.0));
            // Every pixel but the outermost one, where the curve is steepest.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hundred pixels
            for pixel in 1..width as usize {
                #[allow(clippy::cast_precision_loss)] // a few hundred pixels
                let t = (pixel as f32 + 0.5) / width;
                let error = (drawn(&stops, t) - multiplier(t, edge, gamma)).abs();
                assert!(error <= 1.0 / 255.0, "{width} px, curve {curve}: {error} at pixel {pixel}");
            }
        }
    }

    #[test]
    fn the_black_level_raises_black_and_leaves_white_alone() {
        let level = 0.08;
        let lift = (level, level);
        assert!((overlay(0.0, lift) - level).abs() < 1e-6, "black rises to the level");
        assert!((overlay(1.0, lift) - 1.0).abs() < 1e-6, "white is not dimmed at all");
        let values: Vec<f32> = (0..=10u8).map(|i| overlay(f32::from(i) / 10.0, lift)).collect();
        assert!(values.windows(2).all(|w| w[1] > w[0]), "the order of values is kept");
    }

    #[test]
    fn a_soft_edge_and_the_level_only_multiply() {
        let m = 0.37;
        assert!((overlay(0.8, (0.0, 1.0 - m)) - 0.8 * m).abs() < 1e-6);
    }

    #[test]
    fn the_black_level_stays_out_of_the_soft_edges() {
        let mut edges = Edges::default();
        edges.left.width = 0.25;
        edges.top.width = 0.1;
        let picture = Rect::from_min_size(Pos2::new(10.0, 0.0), Vec2::new(400.0, 200.0));
        assert_eq!(edges.inner(picture), Some(Rect::from_min_max(Pos2::new(110.0, 20.0), Pos2::new(410.0, 200.0))));
        edges.right.width = 0.5;
        edges.left.width = 0.5;
        assert_eq!(edges.inner(picture), None, "nothing left outside the edges");
    }

    #[test]
    fn sides_follow_the_turns_and_mirrors() {
        assert_eq!(sent_side(Side::Left, 0, false, false), Side::Left);
        // A quarter turn puts the top-left corner top right: left becomes top.
        assert_eq!(sent_side(Side::Left, 1, false, false), Side::Top);
        assert_eq!(sent_side(Side::Right, 2, false, false), Side::Left, "hung upside down");
        assert_eq!(sent_side(Side::Right, 0, true, false), Side::Left);
        assert_eq!(sent_side(Side::Top, 0, false, true), Side::Bottom);
        assert_eq!(sent_side(Side::Bottom, 3, false, false), Side::Right);
    }

    #[test]
    fn a_keystone_must_keep_a_true_perspective() {
        let size = Vec2::new(1920.0, 1080.0);
        let mut k = Keystone::default();
        assert!(k.is_flat() && k.fits(size));
        k.corners[0] = Vec2::new(120.0, 40.0);
        assert!(!k.is_flat() && k.fits(size));
        k.corners[0] = Vec2::new(2000.0, 1100.0);
        assert!(!k.fits(size), "the top-left corner past the bottom-right one");
        k.corners[0] = Vec2::new(f32::NAN, 0.0);
        assert!(!k.fits(size));
    }

    #[test]
    fn an_older_show_keeps_its_two_soft_edges_and_their_straight_ramps() {
        let old = r#"{"brightness":0.9,"quarter_turns":2,"flip_h":false,"flip_v":true,"pattern":"Grid","blend_left":0.12,"blend_right":0.2,"blend_gamma":2.4,"latency_ms":40}"#;
        let s: OutputSettings = serde_json::from_str(old).unwrap();
        assert_eq!(s.edges.left, Edge { width: 0.12, curve: 1.0 });
        assert_eq!(s.edges.right, Edge { width: 0.2, curve: 1.0 });
        assert_eq!(s.edges.top.width, 0.0);
        assert_eq!((s.blend_gamma, s.brightness, s.quarter_turns, s.latency_ms), (2.4, 0.9, 2, 40));
        assert!(s.keystone.is_flat() && s.black_level == 0.0 && s.flip_v);
        assert_eq!(s.pattern, Pattern::Grid);
    }

    #[test]
    fn new_settings_read_back_the_same() {
        let mut s = OutputSettings::default();
        s.edges.top = Edge { width: 0.1, curve: 3.0 };
        s.black_level = 0.05;
        s.keystone.corners[2] = Vec2::new(-14.0, 6.0);
        let back: OutputSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
