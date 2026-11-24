//! The output inspector's preview: exactly what is sent, in the screen's
//! proportions (or the processor's whole picture, for an LED wall sent
//! pixel for pixel, with its outline). A projector's keystone corners are
//! dragged there; the same coloured handles show on the real projection
//! while the cursor is on it (C), so a corner on the wall is found here.
//!
//! Drawn by `output_panel` every frame, on the window's thread.

use egui::{CursorIcon, Pos2, Rect, Response, Sense, Ui, Vec2};

use crate::canvas_draw::{Scene, Transform};
use crate::layers::Layers;
use crate::model::Show;
use crate::outputs::{Output, OutputKind};
use crate::output_view::{HANDLE_RADIUS, draw_keystone_handles, keystone_corners, pixel_scale};
use crate::theme;

/// Distance from a keystone handle at which a drag grabs it, in points.
const GRAB: f32 = HANDLE_RADIUS * 2.0;

/// The output's picture at the panel's width, with its keystone handles.
pub(super) fn preview(ui: &mut Ui, show: &mut Show, layers: &Layers, index: usize) {
    let Some(output) = show.outputs.get(index).cloned() else { return };
    let movable = show.layout_editable() && output.kind == OutputKind::Projector;
    let width = ui.available_width();
    let size = Vec2::new(width, width / output.preview_aspect().max(0.1));
    let (rect, response) = ui.allocate_exact_size(size, if movable { Sense::click_and_drag() } else { Sense::hover() });
    let scene = Scene { show, layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: ui.input(|i| i.time) };
    crate::output_view::draw(ui.painter(), &scene, &output, rect);
    if output.pixel_exact() {
        let frame = crate::outputs::input_frame(rect, output.wall().input);
        ui.painter().rect_stroke(frame, egui::CornerRadius::ZERO, egui::Stroke::new(1.0, theme::TEXT_FAINT), egui::StrokeKind::Inside);
    }
    crate::outputs::preview_frame(ui.painter(), rect);
    if movable {
        keystone_handles(ui, show, index, &output, rect, &response);
    }
}

/// The keystone corners over the preview, dragged with the mouse. While a
/// corner is dragged its values follow in whole pixels; a keystone that
/// would twist the picture is refused (the corner stays where it was).
fn keystone_handles(ui: &Ui, show: &mut Show, index: usize, output: &Output, rect: Rect, response: &Response) {
    let corners = keystone_corners(output, rect);
    let grabbed = egui::Id::new(("keystone-corner", index));
    let nearest = |pointer: Pos2| corners.iter().position(|c| c.distance(pointer) <= GRAB);
    if response.drag_started() {
        let corner = response.interact_pointer_pos().and_then(nearest);
        ui.ctx().data_mut(|d| d.insert_temp(grabbed, corner));
    }
    let active: Option<usize> = ui.ctx().data(|d| d.get_temp(grabbed)).flatten();
    if let Some(corner) = active.filter(|_| response.dragged()) {
        move_corner(show, index, corner, response.drag_delta() / pixel_scale(output, rect));
    }
    if response.drag_stopped() {
        if let Some(corner) = active {
            round_corner(show, index, corner);
        }
        ui.ctx().data_mut(|d| d.insert_temp(grabbed, None::<usize>));
    }
    if active.is_none() && response.hover_pos().is_some_and(|p| nearest(p).is_some()) {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    let shown = show.outputs.get(index).map_or(corners, |o| keystone_corners(o, rect));
    let output = show.outputs.get(index).unwrap_or(output);
    draw_keystone_handles(&ui.painter().with_clip_rect(rect.expand(HANDLE_RADIUS).intersect(ui.clip_rect())), output, shown, active);
}

/// Moves a corner by `pixels`, unless the picture would then have no
/// perspective or a corner would go too far.
fn move_corner(show: &mut Show, index: usize, corner: usize, pixels: Vec2) {
    let Some(output) = show.outputs.get_mut(index) else { return };
    let mut moved = output.settings.keystone;
    if let Some(at) = moved.corners.get_mut(corner) {
        *at += pixels;
    }
    if moved.fits(output.pixels()) {
        output.settings.keystone = moved;
    }
}

/// Rounds a corner's values to whole pixels, once it is dropped.
fn round_corner(show: &mut Show, index: usize, corner: usize) {
    let Some(output) = show.outputs.get_mut(index) else { return };
    let mut rounded = output.settings.keystone;
    if let Some(at) = rounded.corners.get_mut(corner) {
        *at = Vec2::new(at.x.round(), at.y.round());
    }
    if rounded.fits(output.pixels()) {
        output.settings.keystone = rounded;
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn show() -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.outputs.push(Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (1920, 1080)));
        show
    }

    #[test]
    fn a_dragged_corner_moves_by_its_pixels_and_lands_on_whole_ones() {
        let mut show = show();
        move_corner(&mut show, 0, 1, Vec2::new(-30.4, 12.2));
        move_corner(&mut show, 0, 1, Vec2::new(-10.0, 0.0));
        assert!((show.outputs[0].settings.keystone.corners[1] - Vec2::new(-40.4, 12.2)).length() < 1e-3);
        round_corner(&mut show, 0, 1);
        assert_eq!(show.outputs[0].settings.keystone.corners[1], Vec2::new(-40.0, 12.0));
    }

    #[test]
    fn a_corner_never_twists_the_picture() {
        let mut show = show();
        let before = show.outputs[0].settings.keystone;
        // Far past the opposite corner.
        move_corner(&mut show, 0, 0, Vec2::new(1900.0, 1060.0));
        assert_eq!(show.outputs[0].settings.keystone, before, "refused: the corner stays");
        move_corner(&mut show, 0, 0, Vec2::new(300.0, 100.0));
        assert_eq!(show.outputs[0].settings.keystone.corners[0], Vec2::new(300.0, 100.0));
    }
}
