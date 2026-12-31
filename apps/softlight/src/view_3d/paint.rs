//! Paints the 3D view with egui's own painter: the floor and its grid, the
//! fixtures' boxes, their lit faces, then the light, added to what is under
//! it (a colour whose opacity is 0 adds, in egui's premultiplied colours),
//! so beams crossing each other need no order.
//!
//! No picture of its own on the graphics card: a few thousand triangles
//! made each frame by `view_3d.rs`, only while the view is open. Window's
//! thread.

use egui::{Align2, Color32, Mesh, Painter, Pos2, Shape, Stroke, Vec2};

use super::eye::{P3, View, add, dot, sub, unit};
use super::room::{Beam, Body, Room};
use crate::canvas_draw::BODY;
use crate::theme;

/// The sides of a beam, and where it is cut along its length (0..1).
const SIDES: u16 = 14;
const CUTS: [f32; 5] = [0.0, 0.12, 0.35, 0.65, 1.0];
/// How bright a beam is in the air at its start, and its pool of light on
/// the floor, for a whole fixture.
const AIR: f32 = 0.42;
const POOL: f32 = 0.55;
/// What is left of a beam in the air when it reaches the floor.
const LEFT: f32 = 0.3;
/// A grazing beam would light the floor for ever: no further than this, in
/// metres.
const FURTHEST_POOL: f32 = 40.0;
const FLOOR: Color32 = Color32::from_rgb(0x15, 0x16, 0x1A);
const LINE: Color32 = Color32::from_rgb(0x22, 0x24, 0x2A);
/// Lines of the floor at most in each direction.
const MOST_LINES: f32 = 30.0;

/// The whole room, for a stage of `stage` metres.
pub fn paint(painter: &Painter, view: &View, room: &Room, stage: Vec2) {
    floor(painter, view, stage);
    let mut bodies: Vec<&Body> = room.bodies.iter().collect();
    bodies.sort_by(|a, b| view.depth(b.center).total_cmp(&view.depth(a.center)));
    for body in bodies {
        box_of(painter, view, body);
    }
    let mut light = Mesh::default();
    for (corners, color) in &room.cells {
        if let [Some(a), Some(b), Some(c), Some(d)] = corners.map(|p| view.point(p)) {
            quad(&mut light, [a, b, c, d], *color);
        }
    }
    for beam in &room.beams {
        if beam.color != Color32::BLACK {
            air(&mut light, view, beam);
            pool(&mut light, view, beam);
        }
    }
    painter.add(Shape::mesh(light));
    for (from, to, color) in &room.rays {
        if let Some(line) = view.line(*from, *to) {
            painter.line_segment(line, Stroke::new(1.4, added(*color, 1.0)));
        }
    }
}

/// A colour that adds to what is under it, `by` its strength.
fn added(color: Color32, by: f32) -> Color32 {
    let [r, g, b, _] = theme::dim(color, by).to_array();
    Color32::from_rgba_premultiplied(r, g, b, 0)
}

/// The stage's floor, its grid, and where the audience is.
fn floor(painter: &Painter, view: &View, stage: Vec2) {
    let (side, back) = (stage.x / 2.0, stage.y);
    if let [Some(a), Some(b), Some(c), Some(d)] = [[-side, 0.0, 0.0], [side, 0.0, 0.0], [side, back, 0.0], [-side, back, 0.0]].map(|p| view.point(p)) {
        painter.add(Shape::convex_polygon(vec![a, b, c, d], FLOOR, Stroke::NONE));
    }
    let step = [1.0, 2.0, 5.0, 10.0, 50.0].into_iter().find(|step| stage.max_elem() / step <= MOST_LINES).unwrap_or(100.0);
    let line = |a: P3, b: P3, stroke: Stroke| {
        if let Some(line) = view.line(a, b) {
            painter.line_segment(line, stroke);
        }
    };
    let thin = Stroke::new(1.0, LINE);
    let steps = |to: f32| (0u16..).map(move |k| f32::from(k) * step).take_while(move |at| *at < to);
    for x in steps(side) {
        line([x, 0.0, 0.0], [x, back, 0.0], thin);
        line([-x, 0.0, 0.0], [-x, back, 0.0], thin);
    }
    for y in steps(back) {
        line([-side, y, 0.0], [side, y, 0.0], thin);
    }
    let edge = Stroke::new(1.0, theme::BORDER);
    line([-side, 0.0, 0.0], [-side, back, 0.0], edge);
    line([side, 0.0, 0.0], [side, back, 0.0], edge);
    line([-side, back, 0.0], [side, back, 0.0], edge);
    line([-side, 0.0, 0.0], [side, 0.0, 0.0], Stroke::new(1.5, theme::TEXT_FAINT));
    if let Some(at) = view.point([0.0, -0.6, 0.0]) {
        painter.text(at, Align2::CENTER_CENTER, "PUBLIC", theme::small_font(), theme::TEXT_FAINT);
    }
}

/// A fixture's box: the faces turned to the eye, a little lighter on top.
fn box_of(painter: &Painter, view: &View, body: &Body) {
    let stroke = if body.selected { Stroke::new(1.5, theme::ACCENT) } else { Stroke::new(1.0, theme::BORDER) };
    let at = |signs: P3| (0..3).fold(body.center, |p, k| add(p, body.axes[k], signs[k] * body.half[k]));
    for axis in 0..3 {
        for way in [-1.0, 1.0] {
            let middle = add(body.center, body.axes[axis], way * body.half[axis]);
            if way * dot(body.axes[axis], sub(view.eye, middle)) <= 0.0 {
                continue;
            }
            let corner = |a: f32, b: f32| {
                let mut signs = [0.0; 3];
                (signs[axis], signs[(axis + 1) % 3], signs[(axis + 2) % 3]) = (way, a, b);
                view.point(at(signs))
            };
            if let [Some(a), Some(b), Some(c), Some(d)] = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)] {
                painter.add(Shape::convex_polygon(vec![a, b, c, d], BODY, Stroke::NONE));
                // Side by side rather than around: a face seen edge-on would
                // have its corners drawn as long spikes.
                for side in [[a, b], [b, c], [c, d], [d, a]] {
                    painter.line_segment(side, stroke);
                }
            }
        }
    }
}

fn quad(mesh: &mut Mesh, corners: [Pos2; 4], color: Color32) {
    let Ok(first) = u32::try_from(mesh.vertices.len()) else { return };
    corners.into_iter().for_each(|corner| mesh.colored_vertex(corner, color));
    mesh.add_triangle(first, first + 1, first + 2);
    mesh.add_triangle(first, first + 2, first + 3);
}

/// The directions around a beam, as its two directions across weigh in.
fn around(k: u16) -> (f32, f32) {
    let (sin, cos) = (f32::from(k % SIDES) / f32::from(SIDES) * std::f32::consts::TAU).sin_cos();
    (cos, sin)
}

/// The edge of a beam, `far` metres along it, on its side `k`.
fn edge(beam: &Beam, far: f32, k: u16) -> P3 {
    let (a, b) = around(k);
    let middle = add(beam.from, beam.aim, far);
    let wide = beam.widens * far;
    add(add(middle, beam.across[0], a * (beam.half[0] + wide)), beam.across[1], b * (beam.half[1] + wide))
}

/// A beam in the air: its skin, brightest where the eye looks through the
/// most of it, fading along its way.
fn air(mesh: &mut Mesh, view: &View, beam: &Beam) {
    let toward = unit(sub(view.eye, add(beam.from, beam.aim, beam.length / 2.0)));
    // Looked at along its axis, it shines whole.
    let along = dot(beam.aim, toward).abs().powi(6);
    let left = if beam.floor { LEFT } else { 0.0 };
    let bright = |far: f32, k: u16| {
        let (a, b) = around(k);
        let out = add(beam.across[0].map(|v| v * a), beam.across[1], b);
        let through = dot(unit(out), toward).abs().powf(1.6);
        AIR * beam.share * (through + (1.0 - through) * along) * (left + (1.0 - left) * (1.0 - far).powf(1.5))
    };
    let Ok(first) = u32::try_from(mesh.vertices.len()) else { return };
    let mut points = Vec::with_capacity(CUTS.len() * usize::from(SIDES));
    for far in CUTS {
        for k in 0..SIDES {
            let Some(at) = view.point(edge(beam, far * beam.length, k)) else { return };
            points.push((at, added(beam.color, bright(far, k))));
        }
    }
    points.into_iter().for_each(|(at, color)| mesh.colored_vertex(at, color));
    let sides = u32::from(SIDES);
    for ring in (first..).step_by(usize::from(SIDES)).take(CUTS.len() - 1) {
        for k in 0..sides {
            let (a, b) = (ring + k, ring + (k + 1) % sides);
            mesh.add_triangle(a, b, b + sides);
            mesh.add_triangle(a, b + sides, a + sides);
        }
    }
}

/// Where the skin of a beam meets the floor on its side `k`.
fn on_floor(beam: &Beam, k: u16) -> P3 {
    let start = edge(beam, 0.0, k);
    let way = sub(edge(beam, 1.0, k), start);
    let far = if way[2] < -1e-3 { (start[2] / -way[2]).min(FURTHEST_POOL) } else { FURTHEST_POOL };
    let [x, y, _] = add(start, way, far.max(0.0));
    [x, y, 0.0]
}

/// The light on the floor, softer at its edge.
fn pool(mesh: &mut Mesh, view: &View, beam: &Beam) {
    if !beam.floor {
        return;
    }
    let Some(middle) = view.point(add(beam.from, beam.aim, beam.length)) else { return };
    let ring: Option<Vec<Pos2>> = (0..SIDES).map(|k| view.point(on_floor(beam, k))).collect();
    let (Some(ring), Ok(first)) = (ring, u32::try_from(mesh.vertices.len())) else { return };
    mesh.colored_vertex(middle, added(beam.color, POOL * beam.share));
    ring.into_iter().for_each(|at| mesh.colored_vertex(at, added(beam.color, POOL * beam.share * 0.35)));
    for k in 0..u32::from(SIDES) {
        mesh.add_triangle(first, first + 1 + k, first + 1 + (k + 1) % u32::from(SIDES));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beam(aim: P3) -> Beam {
        Beam { from: [0.0, 2.0, 4.0], aim, across: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], half: [0.1; 2], widens: 0.25, length: 4.0, floor: true, color: Color32::RED, share: 1.0 }
    }

    #[test]
    fn light_adds_to_what_is_under_it() {
        assert_eq!(added(Color32::from_rgb(200, 100, 0), 0.5).to_array(), [100, 50, 0, 0], "opacity 0: nothing is hidden");
    }

    #[test]
    fn a_beam_straight_down_makes_a_round_pool_under_it() {
        for k in 0..SIDES {
            let [x, y, z] = on_floor(&beam([0.0, 0.0, -1.0]), k);
            assert!(((x.powi(2) + (y - 2.0).powi(2)).sqrt() - 1.1).abs() < 1e-3 && z == 0.0, "4 m down, 25 cm wider per metre");
        }
    }

    #[test]
    fn a_grazing_beam_does_not_light_the_floor_for_ever() {
        for k in 0..SIDES {
            let [x, y, _] = on_floor(&beam(unit([0.0, 1.0, -0.05])), k);
            assert!(x.abs() < 60.0 && y.abs() < 60.0);
        }
    }
}
