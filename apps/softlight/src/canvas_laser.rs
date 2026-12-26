//! A laser on the plan: its body as its tab draws a fixture (a box in
//! Fixes, a round head in Lyres) and, while the show asks for its light, a
//! fan of thin rays: in its colour when it may light up, grey and dashed
//! while the « Laser » switch, the blackout or the master holds it back,
//! so the plan still says where the show would light it.
//!
//! The fan points where its pan says (a laser on a yoke), straight up the
//! plan otherwise; its « Taille » (zoom) opens it, its « Rotation » sways
//! it. A drawing, not a simulation of the pattern.
//!
//! `draw_laser` is called by `canvas_draw::draw_element` for every laser in
//! view, every frame the plan is drawn, on the window's thread.

use egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2};

use crate::canvas_draw::{BODY, OnScreen, Scene};
use crate::fixtures::Attribute;
use crate::model::{Element, Kind};
use crate::pixel_map::PixelMap;
use crate::state::Setting;
use crate::theme;

/// How far its rays reach, in metres (less than a moving head's beams, so
/// the plan's culling holds for both: `canvas_draw::BEAM_REACH`).
const RAY_LENGTH: f32 = 3.6;
/// How many rays the fan has.
const RAYS: u16 = 7;
/// The fan's half-opening at « Taille » 0 and 1, in radians.
const OPENING: (f32, f32) = (0.12, 0.6);

/// A laser, `index` in the show, at `body` on screen; `level`: its light as
/// the plan shows it (`Show::fixture_level`).
pub fn draw_laser(painter: &Painter, scene: &Scene<'_>, map: &PixelMap<'_>, (index, e): (usize, &Element), body: OnScreen, level: f32) {
    let show = scene.show;
    let color = map.fixture_color(index, e.pos);
    let asked = show.output.number(Setting::FixtureIntensity(index), 0.0) > 0.0;
    if show.lasers_armed() && level > 0.01 {
        rays(painter, scene, index, body.center, Stroke::new(1.2, theme::dim(color, level).gamma_multiply(0.85)), false);
    } else if asked {
        rays(painter, scene, index, body.center, Stroke::new(1.0, theme::TEXT_FAINT.gamma_multiply(0.7)), true);
    }
    let light = theme::dim(color, if show.lasers_armed() { level.max(0.08) } else { 0.08 });
    match e.kind {
        Kind::LedBar => {
            painter.add(Shape::convex_polygon(body.corners().to_vec(), BODY, Stroke::new(1.0, theme::TEXT_FAINT)));
            painter.circle_filled(body.center, body.half.y.clamp(1.5, 6.0), light);
        }
        Kind::MovingHead => {
            painter.circle_filled(body.center, body.half.x, BODY);
            painter.circle_filled(body.center, body.half.x * 0.5, light);
        }
    }
}

/// The fan of rays from `center`, dashed when it is only what the show
/// would light.
fn rays(painter: &Painter, scene: &Scene<'_>, index: usize, center: Pos2, stroke: Stroke, dashed: bool) {
    let show = scene.show;
    let has = |a: Attribute| show.has_attribute(index, a);
    let aim = -std::f32::consts::FRAC_PI_2 + if has(Attribute::Pan) { (show.drawn_attr(index, Attribute::Pan) - 0.5) * 2.6 } else { 0.0 };
    let size = if has(Attribute::Zoom) { show.attr(index, Attribute::Zoom) } else { 0.5 };
    let half = OPENING.0 + (OPENING.1 - OPENING.0) * size;
    #[allow(clippy::cast_possible_truncation)] // a phase only
    let sway = if has(Attribute::Gobo1Rotation) { ((scene.time as f32) * (show.attr(index, Attribute::Gobo1Rotation) - 0.5) * 2.0).sin() * 0.15 } else { 0.0 };
    let length = RAY_LENGTH * scene.t.zoom;
    for k in 0..RAYS {
        let across = f32::from(k) / f32::from(RAYS - 1) * 2.0 - 1.0;
        let tip = center + Vec2::angled(aim + sway + across * half) * length;
        if dashed {
            painter.extend(Shape::dashed_line(&[center, tip], stroke, 6.0, 5.0));
        } else {
            painter.line_segment([center, tip], stroke);
        }
    }
    // The light at the source, where the rays leave the laser.
    if !dashed {
        painter.circle_filled(center, 2.0, Color32::WHITE.gamma_multiply(0.6));
    }
}
