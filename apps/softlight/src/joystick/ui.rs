//! The virtual joystick of the inspector's Position section: a pad where
//! each selected head is a dot (where its motor is now, `drawn_attr`) with
//! a ring where it is going; dragging the pad moves them (relative by
//! default, keeping their spread; absolute: they all go under the
//! pointer); Shift makes the move ten times finer; « Centrer » puts them
//! at the middle of their travel. The axes are in degrees, from the real
//! travel of each type (`motion/`).
//!
//! Values are set by hand (`Show::set_by_hand`): a drag is one step of the
//! undo history (the history looks when the button is let go). Drawn by
//! `inspector_fixtures` every frame while fixtures with pan or tilt are
//! selected, on the window's thread. The mode is remembered by egui
//! (screen state only, never saved).

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};

use super::{FINE, Head, Move, absolute, centre, centred, heads, relative, set_by_hand, spans};
use crate::fixtures::Attribute;
use crate::model::Show;
use crate::theme;
use crate::widgets::choice_button;

/// The pad's height, in points (its width follows the panel).
const HEIGHT: f32 = 150.0;
/// A grid line every this many degrees.
const GRID_DEGREES: f32 = 90.0;
/// A head's dot and its ring.
const DOT: f32 = 4.0;
const RING: f32 = 6.0;
/// The handle (the middle of the heads).
const HANDLE: f32 = 9.0;

/// The pad (see the module's header). Nothing for a selection that does
/// not turn.
pub fn joystick(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    let found = heads(show, selected);
    if found.is_empty() {
        return;
    }
    let mode_id = ui.make_persistent_id("joystick-absolute");
    let mut absolute_mode = ui.data(|d| d.get_temp::<bool>(mode_id)).unwrap_or(false);
    ui.horizontal(|ui| {
        if ui.add(choice_button(!absolute_mode, "Relatif")).on_hover_text("Glisser déplace toutes les lyres du même angle, en gardant leur écart").clicked() {
            absolute_mode = false;
        }
        if ui.add(choice_button(absolute_mode, "Absolu")).on_hover_text("Toutes les lyres vont sous le pointeur").clicked() {
            absolute_mode = true;
        }
        if ui.button("Centrer").on_hover_text("Pan et tilt au milieu de leur course").clicked() {
            set_by_hand(show, &centred(&found));
        }
    });
    ui.data_mut(|d| d.insert_temp(mode_id, absolute_mode));
    let width = ui.available_width().max(HEIGHT);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::click_and_drag());
    let pad = Pad { rect, spans: spans(&found) };
    let response = response.on_hover_text("Glisser : pan (gauche-droite) et tilt (haut-bas). Maj : 10 fois plus fin. Haut du cadre : tilt 0.");
    if let Some(moves) = drag_moves(ui, &response, &pad, &found, absolute_mode) {
        set_by_hand(show, &moves);
    }
    pad.draw(ui, show, &found, response.dragged());
    let [pan, tilt] = pad.spans;
    ui.label(RichText::new(format!("Pan ±{:.0}° · tilt ±{:.0}°", pan / 2.0, tilt / 2.0)).small().color(theme::TEXT_FAINT));
}

/// What the pointer asks this frame, if anything.
fn drag_moves(ui: &Ui, response: &egui::Response, pad: &Pad, found: &[Head], absolute_mode: bool) -> Option<Vec<Move>> {
    let fine = ui.input(|i| i.modifiers.shift);
    if absolute_mode && !fine {
        let pressed = response.is_pointer_button_down_on() || response.clicked();
        let at = response.interact_pointer_pos().filter(|_| pressed)?;
        return Some(absolute(found, pad.degrees_at(at)));
    }
    if !response.dragged() {
        return None;
    }
    let delta = response.drag_delta();
    let scale = if fine { FINE } else { 1.0 };
    let degrees = [delta.x / pad.rect.width() * pad.spans[0] * scale, delta.y / pad.rect.height() * pad.spans[1] * scale];
    Some(relative(found, degrees))
}

/// The pad's place on the screen and the degrees it spans.
struct Pad {
    rect: Rect,
    spans: [f32; 2],
}

impl Pad {
    /// The point of the screen at `degrees` from the middle (`[pan, tilt]`).
    fn point(&self, degrees: [f32; 2]) -> Pos2 {
        let x = self.rect.center().x + degrees[0] / self.spans[0].max(1.0) * self.rect.width();
        let y = self.rect.center().y + degrees[1] / self.spans[1].max(1.0) * self.rect.height();
        self.rect.clamp(Pos2::new(x, y))
    }

    /// The degrees under a point of the screen.
    fn degrees_at(&self, at: Pos2) -> [f32; 2] {
        let offset = at - self.rect.center();
        [offset.x / self.rect.width() * self.spans[0], offset.y / self.rect.height() * self.spans[1]]
    }

    /// The frame, its grid, each head and the handle.
    fn draw(&self, ui: &Ui, show: &Show, found: &[Head], active: bool) {
        let painter = ui.painter_at(self.rect);
        painter.rect_filled(self.rect, 4.0, theme::BG_CANVAS);
        let faint = Stroke::new(1.0, theme::TEXT_FAINT.gamma_multiply(0.35));
        for axis in 0..2 {
            let half = self.spans[axis] / 2.0;
            let mut at = -((half / GRID_DEGREES).floor()) * GRID_DEGREES;
            while at <= half {
                let degrees = if axis == 0 { [at, 0.0] } else { [0.0, at] };
                let point = self.point(degrees);
                let stroke = if at.abs() < f32::EPSILON { Stroke::new(1.0, theme::TEXT_MUTED.gamma_multiply(0.6)) } else { faint };
                if axis == 0 {
                    painter.vline(point.x, self.rect.y_range(), stroke);
                } else {
                    painter.hline(self.rect.x_range(), point.y, stroke);
                }
                at += GRID_DEGREES;
            }
        }
        for head in found {
            let angle = |attribute: Attribute, value: f32| {
                let axis = usize::from(attribute == Attribute::Tilt);
                head.axes[axis].map_or(0.0, |t| (value - 0.5) * t.degrees)
            };
            let going = self.point([angle(Attribute::Pan, show.attr(head.fixture, Attribute::Pan)), angle(Attribute::Tilt, show.attr(head.fixture, Attribute::Tilt))]);
            let at = self.point([angle(Attribute::Pan, show.drawn_attr(head.fixture, Attribute::Pan)), angle(Attribute::Tilt, show.drawn_attr(head.fixture, Attribute::Tilt))]);
            painter.circle_stroke(going, RING, Stroke::new(1.0, theme::TEXT_MUTED));
            painter.circle_filled(at, DOT, theme::ACCENT);
        }
        let [pan, tilt] = centre(found);
        let handle = self.point([pan.unwrap_or(0.0), tilt.unwrap_or(0.0)]);
        let color = if active { theme::ACCENT } else { Color32::WHITE.gamma_multiply(0.8) };
        painter.circle_stroke(handle, HANDLE, Stroke::new(2.0, color));
        painter.rect_stroke(self.rect, 4.0, Stroke::new(1.0, theme::TEXT_FAINT), egui::StrokeKind::Inside);
    }
}
