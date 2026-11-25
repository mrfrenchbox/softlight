//! The soft edges of an output's picture: black ramps on the sides that
//! overlap another projector, shaped by each side's curve and the
//! projector's gamma so that the sum of two projectors looks even
//! (`outputs::calibration`).
//!
//! Drawn by `output_view` once per frame and view, on the window's thread.
//! A ramp is a few thousand triangles once a keystone bends it, and it
//! changes only while the calibration is being set: the meshes are kept
//! from one frame to the next for each of the last few views
//! (`RampCache`, in egui's memory) and drawn again as they are. They have
//! triangles of their own (`output_warp::EDGE_BUDGET`): however much the
//! surfaces take, the ramps stay as fine.

use std::sync::Arc;

use egui::epaint::Vertex;
use egui::{Color32, Mesh, Pos2, Rect};

use crate::output_warp::{EDGE_BUDGET, Keystoned, Sink, bend_mesh};
use crate::outputs::{Edges, OutputSettings, Side, ramp_stops};

/// Longest piece of a soft edge along its side once bent, in points: short
/// enough that most keystones need no further cut.
const RAMP_ROW: f32 = 16.0;
/// Most pieces along a bent soft edge.
const MAX_RAMP_ROWS: f32 = 128.0;
/// Views whose ramps are kept: every output's window and its preview, and
/// some to spare.
const KEPT_VIEWS: usize = 16;

/// Everything the ramps of one view depend on.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RampKey {
    edges: Edges,
    gamma: f32,
    picture: Rect,
    keystone: Option<Keystoned>,
}

/// The ramps of one view, ready to draw: one mesh per side that fades.
type Ramps = Arc<[Arc<Mesh>]>;

/// The ramps of the last `KEPT_VIEWS` views drawn, the latest at the end.
#[derive(Debug, Clone, Default)]
struct RampCache {
    kept: Vec<(RampKey, Ramps)>,
}

impl RampCache {
    /// The ramps of `key`: the ones kept, or built now and kept.
    fn get(&mut self, key: RampKey, build: impl FnOnce(&RampKey) -> Vec<Arc<Mesh>>) -> Ramps {
        let found = self.kept.iter().position(|(kept, _)| *kept == key).map(|at| self.kept.remove(at).1);
        let ramps = found.unwrap_or_else(|| build(&key).into());
        if self.kept.len() >= KEPT_VIEWS {
            // The view drawn longest ago: closed, or a step of a drag.
            self.kept.remove(0);
        }
        self.kept.push((key, ramps.clone()));
        ramps
    }
}

/// Draws the soft edges of `picture` into `sink`.
pub(super) fn draw(ctx: &egui::Context, sink: &Sink, s: &OutputSettings, picture: Rect) {
    if !s.edges.any() {
        return;
    }
    let key = RampKey { edges: s.edges, gamma: s.drawn_gamma(), picture, keystone: sink.keystone() };
    let cache = egui::Id::new("softlight-soft-edges");
    let ramps = ctx.data_mut(|d| d.get_temp_mut_or_default::<RampCache>(cache).get(key, ready_ramps));
    for mesh in ramps.iter() {
        sink.ready(mesh.clone());
    }
}

/// The ramps of `key`, bent by its keystone.
fn ready_ramps(key: &RampKey) -> Vec<Arc<Mesh>> {
    let sides = Side::ALL.len();
    straight_ramps(key)
        .map(|mesh| {
            Arc::new(match &key.keystone {
                Some(k) => bend_mesh(&mesh, k, &mut (EDGE_BUDGET / sides)),
                None => mesh,
            })
        })
        .collect()
}

/// The straight ramp of each side that fades.
fn straight_ramps(key: &RampKey) -> impl Iterator<Item = Mesh> + '_ {
    let r = key.picture;
    Side::ALL.into_iter().filter(|side| key.edges.get(*side).drawn_width() > 0.0).map(move |side| {
        let edge = key.edges.get(side);
        let part = edge.drawn_width();
        let (depth, length) = if side.is_vertical() { (r.width() * part, r.height()) } else { (r.height() * part, r.width()) };
        // Bent, a ramp is cut along its side too, so it can follow the
        // perspective; straight, one piece is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1..=128
        let rows = if key.keystone.is_some() { (length / RAMP_ROW).ceil().clamp(1.0, MAX_RAMP_ROWS) as usize } else { 1 };
        ramp_mesh(r, side, depth, &ramp_stops(depth, edge, key.gamma), rows)
    })
}
/// The mesh of one side's ramp: black, its alpha `1 − multiplier` at each
/// stop (`ramp_stops`), from the picture's edge inwards.
fn ramp_mesh(r: Rect, side: Side, depth: f32, stops: &[(f32, f32)], rows: usize) -> Mesh {
    let at = |t: f32, f: f32| match side {
        Side::Left => Pos2::new(r.left() + depth * t, r.top() + r.height() * f),
        Side::Right => Pos2::new(r.right() - depth * t, r.top() + r.height() * f),
        Side::Top => Pos2::new(r.left() + r.width() * f, r.top() + depth * t),
        Side::Bottom => Pos2::new(r.left() + r.width() * f, r.bottom() - depth * t),
    };
    let mut mesh = Mesh::default();
    for &(t, multiplier) in stops {
        let color = Color32::from_black_alpha(super::alpha(1.0 - multiplier));
        for row in 0..=rows {
            #[allow(clippy::cast_precision_loss)] // a few dozen rows
            let f = row as f32 / rows as f32;
            mesh.vertices.push(Vertex { pos: at(t, f), uv: egui::epaint::WHITE_UV, color });
        }
    }
    let stride = u32::try_from(rows + 1).unwrap_or(u32::MAX);
    let (columns, rows) = (u32::try_from(stops.len().saturating_sub(1)).unwrap_or(0), u32::try_from(rows).unwrap_or(0));
    for column in 0..columns {
        for row in 0..rows {
            let a = column * stride + row;
            mesh.add_triangle(a, a + stride, a + 1);
            mesh.add_triangle(a + 1, a + stride, a + stride + 1);
        }
    }
    mesh
}

#[cfg(test)]
mod tests;
