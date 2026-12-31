//! The output inspector's preview: exactly what is sent, in the screen's
//! proportions (or the processor's whole picture, for an LED wall sent
//! pixel for pixel, with its outline). A projector's keystone corners are
//! dragged there, a laser's too; the same coloured handles show on the real projection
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
    let movable = show.layout_editable() && matches!(output.kind, OutputKind::Projector | OutputKind::Laser);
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

/// A keystone corner being dragged: which one, where it was when it was
/// grabbed (in pixels) and where the mouse pressed (in points).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Grab {
    corner: usize,
    start: Vec2,
    from: Pos2,
}

/// The keystone corners over the preview, dragged with the mouse. A corner
/// is taken where the button was pressed and follows the mouse from there,
/// so a fast gesture loses nothing; its values are whole pixels once let
/// go. A keystone that would twist the picture is refused: the corner
/// waits at its last good place and comes back under the mouse.
fn keystone_handles(ui: &Ui, show: &mut Show, index: usize, output: &Output, rect: Rect, response: &Response) {
    let corners = keystone_corners(output, rect);
    let id = egui::Id::new(("keystone-corner", output.id));
    let nearest = |pointer: Pos2| corners.iter().position(|c| c.distance(pointer) <= GRAB);
    if response.drag_started() {
        let pressed = ui.input(|i| i.pointer.press_origin());
        let grab = pressed.and_then(|from| nearest(from).map(|corner| Grab { corner, start: output.settings.keystone.corners[corner], from }));
        ui.ctx().data_mut(|d| d.insert_temp(id, grab));
    }
    let grab: Option<Grab> = ui.ctx().data(|d| d.get_temp(id)).flatten();
    if let (Some(grab), Some(pointer)) = (grab.filter(|_| response.dragged()), response.interact_pointer_pos()) {
        place_corner(show, index, grab.corner, grab.start + (pointer - grab.from) / pixel_scale(output, rect));
    }
    if response.drag_stopped() {
        if let Some(grab) = grab {
            round_corner(show, index, grab.corner);
        }
        ui.ctx().data_mut(|d| d.insert_temp(id, None::<Grab>));
    }
    if grab.is_none() && response.hover_pos().is_some_and(|p| nearest(p).is_some()) {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    let output = show.outputs.get(index).unwrap_or(output);
    let painter = ui.painter().with_clip_rect(rect.expand(HANDLE_RADIUS).intersect(ui.clip_rect()));
    draw_keystone_handles(&painter, output, rect, grab.map(|g| g.corner));
}

/// Puts a corner at `pixels` from its flat place, unless the picture would
/// then have no perspective or the corner would go too far.
fn place_corner(show: &mut Show, index: usize, corner: usize, pixels: Vec2) {
    let Some(output) = show.outputs.get_mut(index) else { return };
    let mut moved = output.settings.keystone;
    if let Some(at) = moved.corners.get_mut(corner) {
        *at = pixels;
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
    fn a_dropped_corner_lands_on_whole_pixels() {
        let mut show = show();
        place_corner(&mut show, 0, 1, Vec2::new(-40.4, 12.2));
        assert_eq!(show.outputs[0].settings.keystone.corners[1], Vec2::new(-40.4, 12.2));
        round_corner(&mut show, 0, 1);
        assert_eq!(show.outputs[0].settings.keystone.corners[1], Vec2::new(-40.0, 12.0));
    }

    #[test]
    fn a_corner_never_twists_the_picture() {
        let mut show = show();
        let before = show.outputs[0].settings.keystone;
        // Far past the opposite corner.
        place_corner(&mut show, 0, 0, Vec2::new(1900.0, 1060.0));
        assert_eq!(show.outputs[0].settings.keystone, before, "refused: the corner stays");
        place_corner(&mut show, 0, 0, Vec2::new(300.0, 100.0));
        assert_eq!(show.outputs[0].settings.keystone.corners[0], Vec2::new(300.0, 100.0));
    }
    /// One frame of the preview, 960 × 540 points at the top left of a
    /// bigger screen (two output pixels per point), with `events`.
    fn frame(ctx: &egui::Context, show: &mut Show, time: f64, events: Vec<egui::Event>) {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
        let input = egui::RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() };
        let layers = Layers::default();
        let mut full = ctx.run_ui(input, |ui| {
            let place = egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(40.0, 40.0), Vec2::new(960.0, 540.0)));
            ui.scope_builder(place, |ui| preview(ui, show, &layers, 0));
        });
        full.textures_delta.clear();
    }

    fn button(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    /// Presses on the top-left corner's handle, goes through `path`, lets go.
    fn drag_first_corner(show: &mut Show, path: &[Vec2]) {
        let ctx = egui::Context::default();
        let corner = Pos2::new(44.0, 43.0); // a little inside (40, 40)
        frame(&ctx, show, 0.0, vec![egui::Event::PointerMoved(corner)]);
        frame(&ctx, show, 0.1, vec![button(corner, true)]);
        let mut time = 0.1;
        for step in path {
            time += 0.016;
            frame(&ctx, show, time, vec![egui::Event::PointerMoved(corner + *step)]);
        }
        let last = path.last().copied().unwrap_or_default();
        frame(&ctx, show, time + 0.016, vec![button(corner + last, false)]);
    }

    #[test]
    fn a_corner_follows_the_mouse_even_in_one_fast_flick() {
        for path in [vec![Vec2::new(100.0, 60.0)], vec![Vec2::new(2.0, 1.0), Vec2::new(30.0, 20.0), Vec2::new(100.0, 60.0)]] {
            let mut show = show();
            drag_first_corner(&mut show, &path);
            assert_eq!(show.outputs[0].settings.keystone.corners[0], Vec2::new(200.0, 120.0), "two pixels per point, {path:?}");
            assert!(show.outputs[0].settings.keystone.corners[1..].iter().all(|c| *c == Vec2::ZERO));
        }
    }

    #[test]
    fn a_corner_held_back_at_an_impossible_place_comes_back_under_the_mouse() {
        let mut show = show();
        // Far past the bottom-right corner, then back to a possible place.
        drag_first_corner(&mut show, &[Vec2::new(20.0, 10.0), Vec2::new(1100.0, 700.0), Vec2::new(50.0, 25.0)]);
        assert_eq!(show.outputs[0].settings.keystone.corners[0], Vec2::new(100.0, 50.0));
    }

    #[test]
    fn in_live_mode_no_corner_moves() {
        let mut show = show();
        show.mode = crate::model::Mode::Live;
        drag_first_corner(&mut show, &[Vec2::new(20.0, 10.0), Vec2::new(100.0, 60.0)]);
        assert!(show.outputs[0].settings.keystone.is_flat());
    }
}
