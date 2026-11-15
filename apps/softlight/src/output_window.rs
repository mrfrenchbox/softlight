//! Real outputs: each output sent to a display gets its own borderless
//! full-screen window there (or a normal window, to test on one screen).
//! Échap or closing the window brings it back to "preview only", so a
//! window opened on the wrong screen can always be closed.

use egui::{Color32, CornerRadius, ViewportBuilder, ViewportClass, ViewportId};

use crate::canvas_draw::{Scene, Transform};
use crate::layers::Layers;
use crate::model::Show;
use crate::outputs::Destination;

/// Size of the test window, in points.
const TEST_WINDOW: [f32; 2] = [960.0, 540.0];

/// A display connected to the computer.
#[derive(Debug, Clone)]
pub struct Monitor {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

impl Monitor {
    #[must_use]
    pub fn label(&self, index: usize) -> String {
        let main = if self.primary { " · écran principal" } else { "" };
        format!("Écran {} · {} · {} × {}{main}", index + 1, self.name, self.width, self.height)
    }
}

/// Displays connected now, in the system's order (the order used to open
/// full-screen windows). Empty if the system cannot list them.
#[must_use]
pub fn monitors() -> Vec<Monitor> {
    match display_info::DisplayInfo::all() {
        Ok(list) => list
            .into_iter()
            .map(|d| Monitor {
                name: if d.friendly_name.is_empty() { d.name } else { d.friendly_name },
                width: d.width,
                height: d.height,
                primary: d.is_primary,
            })
            .collect(),
        Err(e) => {
            eprintln!("liste des écrans indisponible : {e}");
            Vec::new()
        }
    }
}

/// Shows a window for every output being sent. Call once per frame.
pub fn show_windows(ctx: &egui::Context, show: &mut Show, layers: &Layers) {
    let mut closed = Vec::new();
    for index in 0..show.outputs.len() {
        let output = &show.outputs[index];
        if !output.enabled || output.destination == Destination::Preview {
            continue;
        }
        let title = format!("softlight · {}", output.name);
        let builder = match output.destination {
            Destination::Monitor(monitor) => ViewportBuilder::default()
                .with_title(title)
                .with_monitor(monitor)
                .with_fullscreen(true)
                .with_decorations(false),
            _ => ViewportBuilder::default().with_title(title).with_inner_size(TEST_WINDOW).with_always_on_top(),
        };
        let id = ViewportId::from_hash_of(("softlight-output", index, output.destination));
        let scene_show: &Show = show;
        let close = ctx.show_viewport_immediate(id, builder, |ui, class| {
            let rect = ui.max_rect();
            let scene = Scene { show: scene_show, layers, t: Transform { origin: rect.min, zoom: 1.0 }, time: ui.input(|i| i.time) };
            if class == ViewportClass::EmbeddedWindow {
                ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);
            }
            crate::output_view::draw(ui.painter(), &scene, &scene_show.outputs[index], rect);
            ui.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape))
        });
        if close {
            closed.push(index);
        }
    }
    for index in closed {
        if let Some(output) = show.outputs.get_mut(index) {
            output.destination = Destination::Preview;
        }
    }
}
