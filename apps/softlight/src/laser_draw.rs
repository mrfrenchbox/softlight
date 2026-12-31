//! From the plan to a laser: the lines of the laser drawings laid on the
//! surfaces (`laser_media`), what a « Laser » output makes of them, and how
//! the screen shows both.
//!
//! `surface_lines` lays a drawing on its surface, in metres on the plan: its
//! warp, its holes, the masks above and the moves of the big timelines
//! count, as for a picture. `sent` is what a laser draws: the lines in the
//! output's zone, turned and bent by its calibration, cut by the forbidden
//! zones, as points (`sl_laser::trace`) that passed the last check
//! (`sl_laser::guard`). `laser_output` sends these very points; the
//! output's preview (`draw_output`) shows them, travels included.
//!
//! What a laser drawing leaves aside, being no picture: the surface's
//! picture frame, its colour correction, its soft edge, its blend and its
//! effects.
//!
//! `sent` is worked out at every tick, by the window's or the playback
//! thread, and again for the preview; the views draw on the window's
//! thread. All under the application's lock.

use std::sync::Arc;

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use sl_laser::clip::clip;
use sl_laser::guard::guard;
use sl_laser::{Path, Point, Scan, XY};

use crate::canvas_draw::Scene;
use crate::laser_media::{LaserDrawing, Moment, Support, dimmed};
use crate::layers::surface_visible;
use crate::media::Params;
use crate::model::Show;
use crate::output_view::LaserView;
use crate::outputs::{Output, OutputKind, Pattern};
use crate::state::Setting;
use crate::surface_draw::surface_level;
use crate::surfaces::{Surface, densify};
use crate::theme;

/// Longest straight stroke on a warped surface, as a part of it.
const BENT_STEP: f32 = 0.04;
/// Width of a laser's line on screen, in points.
const LINE: f32 = 1.6;
/// How the plan shows lines the laser does not draw now.
const HELD: f32 = 0.4;

const fn xy(p: Pos2) -> XY {
    [p.x, p.y]
}

const fn pos([x, y]: XY) -> Pos2 {
    Pos2::new(x, y)
}

fn corners(outline: &[Pos2]) -> Vec<XY> {
    outline.iter().copied().map(xy).collect()
}

/// The lines surface `index` shows when it plays the library entry `media`,
/// in metres on the plan, with its opacity; none for anything but a laser
/// drawing.
#[must_use]
pub fn surface_lines(show: &Show, index: usize, media: usize) -> Vec<Path> {
    let (Some(surface), Some(laser)) = (show.surfaces.get(index), show.library.get(media).and_then(|m| m.laser())) else { return Vec::new() };
    let moved = show.surface_move(index);
    if surface.mask || !surface_visible(show, index) || moved.is_some_and(|m| !m.seen()) {
        return Vec::new();
    }
    let mut lines = laid(show, index, (surface, laser), &show.surface_params(index, media));
    if let Some(moved) = moved {
        lines = lines.iter().map(|p| p.moved(|at| xy(moved.there(pos(at))))).collect();
    }
    lines = under_masks(show, index, lines);
    dimmed(lines, show.output.number(Setting::SurfaceOpacity(index), 1.0).clamp(0.0, 1.0))
}

/// The drawing on its surface at its place on the plan, cut by its edge and
/// its holes.
fn laid(show: &Show, index: usize, (surface, laser): (&Surface, &LaserDrawing), params: &Params) -> Vec<Path> {
    let bent = surface.warp.is_some();
    let edge = |points: &[Pos2]| corners(&if bent { densify(points) } else { points.to_vec() });
    let outlines: Vec<Vec<XY>> = std::iter::once(edge(&surface.local_outline())).chain(surface.cutouts.iter().map(|c| edge(&c.points))).collect();
    let paths = laser.paths(params, Moment::of(show), Support { aspect: show.surface_aspect(index), outlines: &outlines });
    let on_surface = |at: XY| xy(surface.local_to_stage(pos(at)));
    if laser.is_outline() {
        // It is the edge: cut by it, it would come and go.
        return paths.iter().map(|p| p.moved(on_surface)).collect();
    }
    // Spread over a group, each surface has its part of the drawing.
    let spread = show.output.index(Setting::SurfaceSpan(index)).map(|_| show.picture_bounds(index));
    let placed: Vec<Path> = paths
        .iter()
        .map(|path| match spread {
            Some(all) => path.moved(|at| xy(all.min + pos(at).to_vec2() * all.size())),
            None if bent => path.finer(BENT_STEP).moved(on_surface),
            None => path.moved(on_surface),
        })
        .collect();
    let inside = clip(&placed, &[corners(&surface.stage_outline())], true);
    clip(&inside, &surface.cutout_outlines().iter().map(|o| corners(o)).collect::<Vec<_>>(), false)
}

/// What the masks above surface `index` leave of its lines: they show
/// through a mask's own holes.
fn under_masks(show: &Show, index: usize, lines: Vec<Path>) -> Vec<Path> {
    let above = (index + 1..show.surfaces.len()).filter(|i| show.surfaces[*i].mask && surface_visible(show, *i));
    above.fold(lines, |lines, i| {
        let (mask, moved) = (&show.surfaces[i], show.surface_move(i));
        if moved.is_some_and(|m| !m.seen()) {
            return lines;
        }
        let there = |outline: &[Pos2]| outline.iter().map(|p| xy(moved.map_or(*p, |m| m.there(*p)))).collect::<Vec<_>>();
        let holes: Vec<Vec<XY>> = mask.cutout_outlines().iter().map(|o| there(o)).collect();
        let mut left = clip(&lines, &[there(&mask.stage_outline())], false);
        left.extend(clip(&lines, &holes, true));
        left
    })
}

/// A laser's picture, ready to send.
#[derive(Debug, Clone, Default)]
pub struct Sent {
    pub points: Arc<Vec<Point>>,
    /// Times a second it is drawn; `None` when there is nothing to draw.
    pub rate: Option<f32>,
    /// Lines the laser has no time for.
    pub left_out: usize,
}

/// What `output`, a laser, draws now: whether its light is allowed is not
/// decided here.
#[must_use]
pub fn sent(show: &Show, output: &Output) -> Sent {
    let laser = output.laser_box();
    let zones: Vec<_> = laser.zones.iter().map(|z| z.in_field()).collect();
    #[allow(clippy::cast_precision_loss)] // 60 000 at most
    let speed = laser.speed as f32;
    let mut traced = sl_laser::trace(&field_lines(show, output, &zones), Scan { speed });
    guard(&mut traced.points, &zones);
    Sent { rate: traced.rate(speed), left_out: traced.left_out, points: Arc::new(traced.points) }
}

/// The lines in the laser's own directions (-1..1, y up).
fn field_lines(show: &Show, output: &Output, zones: &[sl_laser::guard::Zone]) -> Vec<Path> {
    let level = surface_level(show) * output.settings.brightness.clamp(0.0, 1.0);
    if level <= 0.0 {
        return Vec::new();
    }
    let view = LaserView::new(output);
    let in_picture = if output.settings.pattern == Pattern::Off {
        let zone = [output.region.left_top(), output.region.right_top(), output.region.right_bottom(), output.region.left_bottom()];
        let all: Vec<Path> = (0..show.surfaces.len()).filter_map(|i| Some(surface_lines(show, i, show.output.media(Setting::SurfaceMedia(i))?))).flatten().collect();
        mapped(&clip(&all, &[corners(&zone)], true), |p| Some(view.oriented(p)))
    } else {
        frame_lines()
    };
    let field = mapped(&in_picture, |p| view.bent(p).map(|p| Pos2::new(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0)));
    let whole = sl_laser::guard::Zone { low: [-1.0; 2], high: [1.0; 2] };
    let seen = clip(&field, &[whole.outline()], true);
    dimmed(clip(&seen, &zones.iter().map(|z| z.outline()).collect::<Vec<_>>(), false), level)
}

/// `paths` through `place`; a line with a corner nowhere is left out.
fn mapped(paths: &[Path], place: impl Fn(Pos2) -> Option<Pos2>) -> Vec<Path> {
    let whole = |path: &&Path| path.vertices.iter().all(|v| place(pos(v.at)).is_some());
    paths.iter().filter(whole).map(|path| path.moved(|at| place(pos(at)).map_or(at, xy))).collect()
}

/// The « Grille » of a laser, to align it: the edge of its field, a cross,
/// and an arrow that shows the top.
fn frame_lines() -> Vec<Path> {
    const IN: f32 = 0.004;
    let line = |points: &[XY], color, closed| Path::plain(points, color, closed);
    let (white, green, red) = ([1.0; 3], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
    vec![
        line(&[[IN, IN], [1.0 - IN, IN], [1.0 - IN, 1.0 - IN], [IN, 1.0 - IN]], white, true),
        line(&[[0.5, 1.0 - IN], [0.5, IN]], green, false),
        line(&[[IN, 0.5], [1.0 - IN, 0.5]], green, false),
        line(&[[0.44, 0.14], [0.5, 0.06], [0.56, 0.14]], red, false),
    ]
}

fn color32(color: sl_laser::Color) -> Color32 {
    let [r, g, b] = color.map(crate::render::byte);
    Color32::from_rgb(r, g, b)
}

fn draw_lines(painter: &Painter, lines: &[Path], place: impl Fn(Pos2) -> Pos2) {
    for (a, b) in lines.iter().flat_map(Path::segments) {
        let color = color32([0, 1, 2].map(|i| f32::midpoint(a.color[i], b.color[i])));
        painter.line_segment([place(pos(a.at)), place(pos(b.at))], Stroke::new(LINE, color));
    }
}

/// The laser lines of surface `index` on the plan, playing `media` (or
/// trying it): full when the laser may draw them, else faint, so the plan
/// still says where they would be.
pub fn draw_on_plan(painter: &Painter, scene: &Scene<'_>, index: usize, media: Option<usize>) {
    let Some(media) = media else { return };
    let lines = surface_lines(scene.show, index, media);
    if lines.is_empty() {
        return;
    }
    let level = if scene.show.lasers_armed() { surface_level(scene.show).max(HELD) } else { HELD };
    draw_lines(painter, &dimmed(lines, level), |p| scene.t.to_screen(p));
}

/// A library entry as it is drawn on a surface of the shape of `rect`:
/// the pictures of the lists and of the inspector. `false`: it is no laser
/// drawing, nothing was drawn.
pub fn draw_media(painter: &Painter, rect: Rect, show: &Show, index: usize) -> bool {
    let Some(laser) = show.library.get(index).and_then(|m| m.laser()) else { return false };
    let shape: Vec<XY> = [[0.22, 0.12], [0.78, 0.12], [0.78, 0.88], [0.22, 0.88]].to_vec();
    let lines = laser.paths(&show.media_params(index), Moment::of(show), Support { aspect: rect.width() / rect.height().max(1.0), outlines: &[shape] });
    painter.rect_filled(rect, egui::CornerRadius::ZERO, Color32::BLACK);
    let inside = clip(&lines, &[vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]], true);
    draw_lines(painter, &inside, |p| rect.min + p.to_vec2() * rect.size());
    true
}

/// What `output`, a laser, draws, in `target`: its points, the travels of
/// its beam in grey, its forbidden zones in red.
pub fn draw_output(painter: &Painter, show: &Show, output: &Output, target: Rect) {
    let painter = painter.with_clip_rect(target);
    let place = |at: XY| target.min + Vec2::new(f32::midpoint(at[0], 1.0), (1.0 - at[1]) / 2.0) * target.size();
    for zone in output.laser_box().zones {
        let [min, max] = [zone.rect().min, zone.rect().max].map(|p| target.min + p.to_vec2() * target.size());
        let area = Rect::from_min_max(min, max);
        painter.rect_filled(area, egui::CornerRadius::ZERO, theme::DANGER.gamma_multiply(0.25));
        painter.rect_stroke(area, egui::CornerRadius::ZERO, Stroke::new(1.0, theme::DANGER), StrokeKind::Inside);
    }
    let sent = sent(show, output);
    for pair in sent.points.windows(2) {
        // A point's colour is the beam's on its way there.
        let (stroke, color) = if pair[1].is_lit() { (LINE, color32(shown(pair[1].color, output))) } else { (0.5, theme::TEXT_FAINT.gamma_multiply(0.5)) };
        painter.add(Shape::line_segment([place(pair[0].at), place(pair[1].at)], Stroke::new(stroke, color)));
    }
}

/// A colour as the preview shows it: without the output's power, which
/// would leave nothing to see while a laser is aligned at its lowest.
fn shown(color: sl_laser::Color, output: &Output) -> sl_laser::Color {
    color.map(|c| (c / output.settings.brightness.max(0.01)).clamp(0.0, 1.0))
}

/// Whether an output sends the drawing `media` plays on surface `index`: a
/// laser output, switched on, whose zone meets the surface.
#[must_use]
pub fn is_sent(show: &Show, index: usize) -> bool {
    let Some(surface) = show.surfaces.get(index) else { return false };
    show.outputs.iter().any(|o| o.kind == OutputKind::Laser && o.enabled && o.region.intersects(surface.reach_bounds()))
}

#[cfg(test)]
mod tests;
