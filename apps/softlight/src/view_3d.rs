//! The « Vue 3D » window: the fixtures of the plan in the room, playing
//! live, to see at a glance what the show looks like. A reference, not a
//! simulation: a box for each fixture, its beam in its colour, where its
//! pan and tilt really are. The exact rendering stays the export's
//! (`export_3d.rs`, for BlenderDMX). Heights and hooks are those of the
//! inspector's « En 3D » section (`model/mount.rs`).
//!
//! Left out: surfaces, screens and gobos.
//!
//! Any view opens it (`ask`). `DesignApp::frame` calls `window` every frame
//! on the window's thread, under the application's lock; closed, it costs
//! nothing. `view_3d/room.rs` says what is lit, `view_3d/eye.rs` from where
//! it is seen, `view_3d/paint.rs` draws it.

mod eye;
mod paint;
mod room;

use egui::{Align, Layout, PointerButton, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::layers::Layers;
use crate::model::Show;
use crate::pixel_map::{PixelMap, Placements};
use crate::theme;
use eye::{Eye, Seat};

/// The window when it first opens, and its smallest, in points.
const SIZE: Vec2 = Vec2::new(760.0, 460.0);
const LEAST: Vec2 = Vec2::new(320.0, 200.0);
/// What the window is, on the buttons that open it.
pub const TIP: &str = "Les projecteurs du plan dans l'espace, qui jouent en direct : un repère pour voir à quoi ressemble le show. La hauteur de chacun se règle dans l'inspecteur, section « En 3D »";
/// How much nearer one point of the wheel comes.
const WHEEL: f32 = 0.0025;

/// The window's state, not kept from one launch to the next.
#[derive(Debug, Default)]
pub struct View3d {
    open: bool,
    /// Where one looks from; `None`: from the audience, the whole stage.
    eye: Option<Eye>,
    /// What pixel mapping reads the surfaces with, kept from frame to frame.
    placed: Placements,
}

fn asked() -> egui::Id {
    egui::Id::new("softlight: vue 3D demandée")
}

/// Opens the window, from a view that only has egui's context.
pub fn ask(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(asked(), true));
}

impl View3d {
    /// Draws the window when it is open.
    pub fn window(&mut self, ctx: &egui::Context, show: &Show, layers: &Layers) {
        self.open |= ctx.data_mut(|d| d.remove_temp::<bool>(asked())).unwrap_or(false);
        if !self.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Vue 3D").open(&mut open).default_size(SIZE).min_size(LEAST).show(ctx, |ui| self.contents(ui, show, layers));
        self.open = open;
    }

    /// The buttons, then the room in all the space left.
    fn contents(&mut self, ui: &mut Ui, show: &Show, layers: &Layers) {
        let stage = show.stage.size();
        let mut seat = self.eye.is_none().then_some(Seat::Audience);
        let highest = show.elements.iter().map(|e| e.mount.height).fold(3.0, f32::max);
        ui.horizontal(|ui| {
            for (place, name, tip) in [(Seat::Audience, "Public", "Toute la scène, vue du public"), (Seat::Side, "De côté", "Toute la scène, vue de trois quarts"), (Seat::Above, "Dessus", "Toute la scène, vue de dessus, comme le plan")] {
                if ui.button(name).on_hover_text(tip).clicked() {
                    seat = Some(place);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if room::lasers_held(show) {
                    ui.colored_label(theme::WARN, format!("{} Lasers coupés", icon::WARNING)).on_hover_text("Le show les allumerait, mais le bouton « Laser », le noir ou le général les retient");
                }
                ui.label(RichText::new(format!("{} aide", icon::QUESTION)).small().color(theme::TEXT_FAINT)).on_hover_text(HELP);
            });
        });
        let (rect, response) = ui.allocate_exact_size(ui.available_size().max(Vec2::splat(1.0)), Sense::click_and_drag());
        let on = |seat| Eye::on(stage, highest, seat, rect.size());
        let eye = seat.map(on).or(self.eye).unwrap_or_else(|| on(Seat::Audience));
        let looked = look(ui, &response, eye);
        // From the audience at first, whatever the window's size becomes,
        // until one looks from elsewhere.
        if looked != eye || (seat.is_some() && self.eye.is_some()) || seat.is_some_and(|s| s != Seat::Audience) {
            self.eye = Some(looked);
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, theme::BG_CANVAS);
        let map = PixelMap::new(show, layers.sampled(), &mut self.placed);
        let room = room::room(show, &map, ui.input(|i| i.time));
        paint::paint(&painter, &looked.view(rect), &room, stage);
        if show.elements.is_empty() {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Aucun projecteur sur le plan", theme::small_font(), theme::TEXT_MUTED);
        }
    }
}

/// How to use it, on hover.
const HELP: &str = "Glisser : tourner autour de la scène. Clic droit ou molette appuyée et glisser : se déplacer. Molette : approcher ou reculer.\n\nChaque projecteur est à la hauteur et à l'accroche de la section « En 3D » de l'inspecteur. C'est un repère : pour un rendu fidèle, « Exporter en 3D » puis BlenderDMX. Les surfaces, les écrans et les dessins des gobos ne sont pas montrés.";

/// Where one looks from after this frame's drag and wheel.
fn look(ui: &Ui, response: &egui::Response, eye: Eye) -> Eye {
    let drag = response.drag_delta();
    let eye = if response.dragged_by(PointerButton::Primary) {
        eye.turned(drag)
    } else if response.dragged() {
        eye.moved(drag, response.rect.height())
    } else {
        eye
    };
    if !response.hovered() {
        return eye;
    }
    let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
    if wheel == 0.0 && (pinch - 1.0).abs() < f32::EPSILON { eye } else { eye.nearer((wheel * WHEEL).exp() * pinch) }
}

#[cfg(test)]
mod tests;
