//! A small CPU renderer for the mock-up: draws materials, images, video
//! frames and simulated live inputs into RGB buffers, then applies effects.
//! The real software does the same on the GPU with shaders; the maths of
//! each material is the same idea.

use std::f32::consts::{PI, TAU};

use crate::media::{Effect, Generator, Live, Params};

/// Size of a preview buffer (16:9), for the inspector.
pub const LAYER_W: usize = 192;
pub const LAYER_H: usize = 108;
/// Buffers with at least this many pixels are computed on several cores.
const PARALLEL_FROM: usize = 40_000;

/// How finely surface pictures are computed in the mock-up. The final
/// software computes everything on the graphics card at full resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Draft,
    Sharp,
    High,
}

impl Quality {
    pub const ALL: [Self; 3] = [Self::Draft, Self::Sharp, Self::High];

    #[must_use]
    pub const fn size(self) -> (usize, usize) {
        match self {
            Self::Draft => (192, 108),
            Self::Sharp => (480, 270),
            Self::High => (960, 540),
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Draft => "Brouillon",
            Self::Sharp => "Nette",
            Self::High => "Haute",
        }
    }
}
/// Size of a library thumbnail.
pub const THUMB_W: usize = 48;
pub const THUMB_H: usize = 27;

/// An RGB image with components in 0..1.
#[derive(Debug, Clone, PartialEq)]
pub struct Buffer {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 3]>,
}

impl Buffer {
    #[must_use]
    pub fn black(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![[0.0; 3]; w * h],
        }
    }

    /// Builds a buffer by evaluating `f(u, v)` at every pixel centre (u, v
    /// in 0..1). Large buffers are shared out by rows over the CPU cores.
    pub fn from_fn(w: usize, h: usize, f: impl Fn(f32, f32) -> [f32; 3] + Sync) -> Self {
        let mut px = vec![[0.0; 3]; w * h];
        let fill = |rows: &mut [[f32; 3]], first_row: usize| {
            for (i, p) in rows.iter_mut().enumerate() {
                let (x, y) = (i % w, first_row + i / w);
                *p = f(unit(x, w), unit(y, h));
            }
        };
        let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        if w * h < PARALLEL_FROM || threads < 2 || w == 0 {
            fill(&mut px, 0);
        } else {
            let rows_per_part = h.div_ceil(threads);
            std::thread::scope(|scope| {
                for (part, rows) in px.chunks_mut(rows_per_part * w).enumerate() {
                    let fill = &fill;
                    scope.spawn(move || fill(rows, part * rows_per_part));
                }
            });
        }
        Self { w, h, px }
    }

    /// Colour at (u, v) in 0..1, nearest pixel, clamped at the edges.
    #[must_use]
    pub fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        if self.px.is_empty() {
            return [0.0; 3];
        }
        let x = index(u, self.w);
        let y = index(v, self.h);
        self.px[y * self.w + x]
    }

    /// The same image at another size (nearest neighbour).
    #[must_use]
    pub fn resized(&self, w: usize, h: usize) -> Self {
        Self::from_fn(w, h, |u, v| self.sample(u, v))
    }

    /// Converts to an egui image for display.
    #[must_use]
    pub fn to_color_image(&self) -> egui::ColorImage {
        let pixels = self
            .px
            .iter()
            .map(|p| egui::Color32::from_rgb(byte(p[0]), byte(p[1]), byte(p[2])))
            .collect();
        egui::ColorImage::new([self.w, self.h], pixels)
    }

    /// Builds a buffer from RGBA8 bytes of the given size.
    #[must_use]
    pub fn from_rgba(w: usize, h: usize, bytes: &[u8]) -> Self {
        let px = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .take(w * h)
            .map(|c| [c[0], c[1], c[2]].map(|b| f32::from(b) / 255.0))
            .collect();
        Self { w, h, px }
    }
}

/// Converts a 0..1 component to a byte.
#[must_use]
pub fn byte(c: f32) -> u8 {
    // Clamped to 0..=255 before the cast.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let b = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    b
}

fn unit(i: usize, n: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)] // image sizes are small
    let v = (i as f32 + 0.5) / n.max(1) as f32;
    v
}

fn index(u: f32, n: usize) -> usize {
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let i = (u.clamp(0.0, 1.0) * n as f32) as usize; // clamped, non-negative
    i.min(n.saturating_sub(1))
}

/// A saturated colour from a hue (wrapping) and a brightness.
#[must_use]
pub fn hue_rgb(hue: f32, value: f32) -> [f32; 3] {
    let h = hue.rem_euclid(1.0) * 6.0;
    let channel = |offset: f32| {
        let k = (offset + h).rem_euclid(6.0);
        (1.0 - k.min(4.0 - k).clamp(0.0, 1.0)) * value.clamp(0.0, 1.0)
    };
    [channel(5.0), channel(3.0), channel(1.0)]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// A cheap repeatable pseudo-random value in 0..1 for integer coordinates.
fn hash(x: i32, y: i32, seed: i32) -> f32 {
    let mut n = x.wrapping_mul(374_761_393)
        ^ y.wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(1_274_126_177);
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    #[allow(clippy::cast_precision_loss)] // only the low 16 bits are used
    let v = (n & 0xFFFF) as f32 / 65_535.0;
    v
}

/// Smooth value noise in 0..1.
fn noise(x: f32, y: f32, seed: i32) -> f32 {
    #[allow(clippy::cast_possible_truncation)] // grid cell index of a small coordinate
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let a = hash(xi, yi, seed) + (hash(xi + 1, yi, seed) - hash(xi, yi, seed)) * s(fx);
    let b = hash(xi, yi + 1, seed) + (hash(xi + 1, yi + 1, seed) - hash(xi, yi + 1, seed)) * s(fx);
    a + (b - a) * s(fy)
}

/// Musical time for a material: beats elapsed, scaled by its speed.
fn beats(t: f64, bpm: f32, speed: f32) -> f32 {
    #[allow(clippy::cast_possible_truncation)] // animation phase only
    let b = (t * f64::from(bpm) / 60.0) as f32;
    b * (0.25 + speed * 1.5)
}

/// Draws a material.
#[must_use]
pub fn generate(g: Generator, p: &Params, t: f64, bpm: f32, w: usize, h: usize) -> Buffer {
    let b = beats(t, bpm, p.speed);
    let zoom = 1.0 + p.scale * 9.0;
    Buffer::from_fn(w, h, |u, v| generator_pixel(g, p, b, zoom, u, v))
}

#[allow(clippy::too_many_lines)] // one short formula per material, kept side by side
fn generator_pixel(g: Generator, p: &Params, b: f32, zoom: f32, u: f32, v: f32) -> [f32; 3] {
    let (x, y) = ((u - 0.5) * 16.0 / 9.0, v - 0.5);
    match g {
        Generator::Solid => mix([1.0; 3], hue_rgb(p.hue, 1.0), p.amount),
        Generator::Gradient => mix(
            hue_rgb(p.hue, 1.0),
            hue_rgb(p.hue2, 1.0),
            0.5 + 0.5 * ((u + b * 0.05) * TAU).sin(),
        ),
        Generator::Rainbow => hue_rgb(u * zoom * 0.2 - b * 0.1 + p.hue, 1.0),
        Generator::Waves => {
            let w = 0.5 + 0.5 * (u * zoom * 3.0 - b * 1.5 + (v * 4.0).sin()).sin();
            mix(hue_rgb(p.hue2, 0.15), hue_rgb(p.hue, 1.0), w * w)
        }
        Generator::Plasma => {
            let s = zoom * 1.5;
            let k = (x * s + b * 0.3).sin()
                + (y * s * 1.3 - b * 0.4).sin()
                + ((x + y) * s * 0.7 + b * 0.2).sin()
                + ((x * x + y * y).sqrt() * s * 2.0 - b * 0.5).sin();
            hue_rgb(p.hue + k * 0.12, 0.6 + 0.4 * (k * PI * 0.5).sin().abs())
        }
        Generator::Stripes => {
            let on = ((u * zoom * 2.0 - b * 0.5).fract() < 0.5) as u8 as f32;
            mix(hue_rgb(p.hue2, 0.0), hue_rgb(p.hue, 1.0), on)
        }
        Generator::Checker => {
            let n = (2.0 + p.scale * 14.0).round();
            #[allow(clippy::cast_possible_truncation)] // small cell indices
            let cell =
                ((u * n * 16.0 / 9.0).floor() as i32 + (v * n).floor() as i32 + b.floor() as i32)
                    % 2;
            if cell == 0 {
                hue_rgb(p.hue, 1.0)
            } else {
                [0.02; 3]
            }
        }
        Generator::Rings => {
            let r = (x * x + y * y).sqrt() * zoom * 4.0 - b * 1.0;
            let w = (0.5 + 0.5 * (r * TAU).sin()).powf(4.0);
            hue_rgb(p.hue, w)
        }
        Generator::Scanner => {
            let pos = 0.5 + 0.5 * (b * PI * 0.5).sin();
            let width = 0.02 + p.amount * 0.2;
            let w = (1.0 - ((u - pos).abs() / width)).clamp(0.0, 1.0);
            hue_rgb(p.hue, w * w)
        }
        Generator::Noise => {
            let n = noise(u * zoom * 3.0 + b * 0.2, v * zoom * 2.0 - b * 0.1, 3);
            let c = ((n - 0.5) * (1.0 + p.amount * 3.0) + 0.5).clamp(0.0, 1.0);
            hue_rgb(p.hue + n * 0.1, c)
        }
        Generator::Stars => {
            #[allow(clippy::cast_possible_truncation)] // pixel-grid coordinates
            let (cx, cy) = ((u * 96.0) as i32, (v * 54.0) as i32);
            let is_star = hash(cx, cy, 1) > 1.0 - (0.02 + p.amount * 0.15);
            let twinkle = 0.5 + 0.5 * (b * 3.0 + hash(cx, cy, 2) * TAU).sin();
            if is_star {
                mix([1.0; 3], hue_rgb(p.hue, 1.0), 0.4).map(|c| c * twinkle)
            } else {
                [0.0; 3]
            }
        }
        Generator::Fire => {
            let n = noise(u * 8.0, (1.0 - v) * 6.0 - b * 1.5, 9);
            let heat = ((1.0 - v) * (0.6 + p.amount) + n * 0.6 - 0.6).clamp(0.0, 1.0);
            [heat.powf(0.8), heat.powf(1.8), heat.powf(4.0)]
        }
        Generator::Strobe => {
            let division = 1.0 + (p.speed * 3.0).round();
            let on = (b / (0.25 + p.speed * 1.5) * division).fract() < 0.05 + p.amount * 0.4;
            if on {
                mix([1.0; 3], hue_rgb(p.hue, 1.0), 0.3)
            } else {
                [0.0; 3]
            }
        }
        Generator::Tunnel => {
            let r = (x * x + y * y).sqrt().max(0.01);
            let a = y.atan2(x) / TAU;
            let depth = 0.3 / r + b * 0.4;
            let bands = 0.5 + 0.5 * ((depth * zoom * 0.5).fract() * TAU).sin();
            hue_rgb(p.hue + a + depth * 0.05, bands * (r * 3.0).min(1.0))
        }
        Generator::Pulse => {
            let beat = b / (0.25 + p.speed * 1.5);
            let level = (1.0 - beat.fract()).powf(3.0);
            let r = (x * x + y * y).sqrt();
            hue_rgb(p.hue, level * (1.0 - r * (0.5 + p.scale)).clamp(0.0, 1.0))
        }
        Generator::Grid => {
            let n = (3.0 + p.scale * 9.0).round();
            #[allow(clippy::cast_possible_truncation)] // small cell indices
            let (cx, cy) = ((u * n * 16.0 / 9.0) as i32, (v * n) as i32);
            #[allow(clippy::cast_possible_truncation)] // beat counter
            let step = b.floor() as i32;
            let lit = hash(cx, cy, step) > 0.7;
            let inside = ((u * n * 16.0 / 9.0).fract() - 0.5).abs() < 0.42
                && ((v * n).fract() - 0.5).abs() < 0.42;
            if lit && inside {
                hue_rgb(p.hue, 1.0)
            } else {
                [0.03; 3]
            }
        }
    }
}

/// Simulated live input: a moving figure on a noisy background.
#[must_use]
pub fn live(l: Live, p: &Params, t: f64, w: usize, h: usize) -> Buffer {
    #[allow(clippy::cast_possible_truncation)] // animation phase only
    let s = t as f32;
    let figure_x = 0.5 + 0.3 * (s * 0.6).sin();
    Buffer::from_fn(w, h, |u, v| {
        let body = (((u - figure_x) * 3.5).powi(2) + ((v - 0.62) * 1.6).powi(2)).sqrt() < 0.35;
        let head = (((u - figure_x) * 3.5).powi(2) + ((v - 0.25) * 3.5).powi(2)).sqrt() < 0.3;
        let figure = body || head;
        let grain = noise(u * 40.0 + s * 9.0, v * 30.0, 5) * 0.15 * (1.0 - p.amount);
        match l {
            Live::Silhouette => {
                if figure {
                    [1.0; 3]
                } else {
                    [0.0; 3]
                }
            }
            Live::Spout => hue_rgb(u + s * 0.1, if figure { 1.0 } else { 0.25 }),
            Live::UsbCamera | Live::NdiCamera => {
                let base = if figure {
                    [0.75, 0.6, 0.5]
                } else {
                    [0.12, 0.13, 0.16]
                };
                base.map(|c| c + grain)
            }
        }
    })
}

/// Applies one effect and returns the new image.
#[must_use]
pub fn apply(effect: Effect, amount: f32, src: &Buffer, t: f64, bpm: f32) -> Buffer {
    let (w, h) = (src.w, src.h);
    match effect {
        Effect::Hue => map(src, |c| rotate_hue(c, amount)),
        Effect::Brightness => map(src, |c| c.map(|v| v * amount * 2.0)),
        Effect::Invert => map(src, |c| mix(c, c.map(|v| 1.0 - v), amount)),
        Effect::Mirror => Buffer::from_fn(w, h, |u, v| {
            mix(
                src.sample(u, v),
                src.sample(0.5 - (u - 0.5).abs(), v),
                amount,
            )
        }),
        Effect::Kaleidoscope => kaleidoscope(src, amount, t),
        Effect::Pixelate => {
            let cells = 4.0 + (1.0 - amount) * 60.0;
            Buffer::from_fn(w, h, |u, v| {
                src.sample(
                    ((u * cells).floor() + 0.5) / cells,
                    ((v * cells * 9.0 / 16.0).floor() + 0.5) / (cells * 9.0 / 16.0),
                )
            })
        }
        Effect::Ripple => {
            #[allow(clippy::cast_possible_truncation)] // animation phase only
            let s = t as f32;
            Buffer::from_fn(w, h, |u, v| {
                src.sample(
                    u + (v * 20.0 + s * 3.0).sin() * amount * 0.04,
                    v + (u * 16.0 + s * 2.0).cos() * amount * 0.03,
                )
            })
        }
        Effect::Posterize => {
            let levels = 2.0 + (1.0 - amount) * 8.0;
            map(src, |c| c.map(|v| (v * levels).round() / levels))
        }
        Effect::BeatStrobe => {
            let beat = beats(t, bpm, 0.5) / 1.0;
            if beat.fract() < 0.1 + amount * 0.5 {
                src.clone()
            } else {
                Buffer::black(w, h)
            }
        }
        Effect::Vignette => Buffer::from_fn(w, h, |u, v| {
            let d = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt() * 1.6;
            src.sample(u, v)
                .map(|c| c * (1.0 - d * amount).clamp(0.0, 1.0))
        }),
        Effect::Scroll => {
            #[allow(clippy::cast_possible_truncation)] // animation phase only
            let shift = (t as f32 * amount * 0.5).fract();
            Buffer::from_fn(w, h, |u, v| src.sample((u + shift).fract(), v))
        }
        Effect::Colorize => map(src, |c| {
            let l = (c[0] + c[1] + c[2]) / 3.0;
            hue_rgb(amount, 1.0).map(|v| v * l * 1.5)
        }),
    }
}

/// Colour correction of a surface: 0.5 is neutral for brightness, contrast
/// and saturation; hue turns the colours (0 = unchanged).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Correction {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub hue: f32,
}

/// Applies a colour correction; neutral settings return the same image.
#[must_use]
pub fn correct(src: &Buffer, c: Correction) -> Buffer {
    let neutral = (c.brightness - 0.5).abs() < 1e-3 && (c.contrast - 0.5).abs() < 1e-3 && (c.saturation - 0.5).abs() < 1e-3 && c.hue.abs() < 1e-3;
    if neutral {
        return src.clone();
    }
    let gain = c.brightness * 2.0;
    let contrast = c.contrast * 2.0;
    let saturation = c.saturation * 2.0;
    map(src, |px| {
        let px = rotate_hue(px, c.hue);
        let luma = 0.299 * px[0] + 0.587 * px[1] + 0.114 * px[2];
        px.map(|v| ((luma + (v - luma) * saturation - 0.5) * contrast + 0.5) * gain)
    })
}

fn map(src: &Buffer, f: impl Fn([f32; 3]) -> [f32; 3]) -> Buffer {
    Buffer {
        w: src.w,
        h: src.h,
        px: src.px.iter().map(|c| f(*c)).collect(),
    }
}

fn rotate_hue(c: [f32; 3], amount: f32) -> [f32; 3] {
    let angle = amount * TAU;
    let (s, k) = (angle.sin(), angle.cos());
    let w = (1.0 - k) / 3.0;
    let r = 3.0_f32.sqrt().recip() * s;
    [
        c[0] * (k + w) + c[1] * (w - r) + c[2] * (w + r),
        c[0] * (w + r) + c[1] * (k + w) + c[2] * (w - r),
        c[0] * (w - r) + c[1] * (w + r) + c[2] * (k + w),
    ]
}

fn kaleidoscope(src: &Buffer, amount: f32, t: f64) -> Buffer {
    let facets = 3.0 + (amount * 9.0).round();
    #[allow(clippy::cast_possible_truncation)] // animation phase only
    let spin = t as f32 * 0.2;
    Buffer::from_fn(src.w, src.h, |u, v| {
        let (x, y) = ((u - 0.5) * 16.0 / 9.0, v - 0.5);
        let r = (x * x + y * y).sqrt();
        let sector = TAU / facets;
        let a = (y.atan2(x) + spin).rem_euclid(sector);
        let a = if a > sector / 2.0 { sector - a } else { a };
        src.sample(0.5 + r * a.cos() * 9.0 / 16.0, 0.5 + r * a.sin())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_material_draws_something_visible() {
        let all = [
            Generator::Solid,
            Generator::Gradient,
            Generator::Rainbow,
            Generator::Waves,
            Generator::Plasma,
            Generator::Stripes,
            Generator::Checker,
            Generator::Rings,
            Generator::Scanner,
            Generator::Noise,
            Generator::Stars,
            Generator::Fire,
            Generator::Tunnel,
            Generator::Pulse,
            Generator::Grid,
        ];
        for g in all {
            let buf = generate(g, &Params::default(), 1.23, 120.0, 32, 18);
            let lit = buf.px.iter().filter(|c| c.iter().any(|v| *v > 0.1)).count();
            assert!(lit > 0, "{g:?} drew a black image");
            assert!(
                buf.px.iter().flatten().all(|v| v.is_finite()),
                "{g:?} produced NaN"
            );
        }
    }

    #[test]
    fn effects_keep_the_image_size_and_stay_finite() {
        let src = generate(Generator::Rainbow, &Params::default(), 0.5, 120.0, 40, 22);
        for e in [
            Effect::Hue,
            Effect::Mirror,
            Effect::Kaleidoscope,
            Effect::Pixelate,
            Effect::Ripple,
            Effect::Colorize,
        ] {
            let out = apply(e, 0.6, &src, 0.5, 120.0);
            assert_eq!((out.w, out.h), (40, 22));
            assert!(out.px.iter().flatten().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn sampling_clamps_at_the_edges() {
        let buf = Buffer::from_fn(4, 2, |u, _| [u, 0.0, 0.0]);
        assert!((buf.sample(-1.0, 0.5)[0] - 0.125).abs() < 1e-6);
        assert!((buf.sample(2.0, 0.5)[0] - 0.875).abs() < 1e-6);
    }

    #[test]
    fn hue_rotation_by_a_full_turn_changes_nothing() {
        let c = [0.2, 0.5, 0.9];
        let back = rotate_hue(c, 1.0);
        for (a, b) in c.iter().zip(back) {
            assert!((a - b).abs() < 1e-4);
        }
    }
}
