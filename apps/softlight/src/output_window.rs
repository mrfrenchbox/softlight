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
    /// Refresh rate in Hz (0 when the system does not say).
    pub refresh_hz: f32,
}

impl Monitor {
    #[must_use]
    pub fn label(&self, index: usize) -> String {
        let main = if self.primary { " · écran principal" } else { "" };
        let rate = if self.refresh_hz > 0.0 { format!(" · {:.0} Hz", self.refresh_hz) } else { String::new() };
        format!("Écran {} · {} · {} × {}{rate}{main}", index + 1, self.name, self.width, self.height)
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
                refresh_hz: d.frequency,
            })
            .collect(),
        Err(e) => {
            eprintln!("liste des écrans indisponible : {e}");
            Vec::new()
        }
    }
}

/// Set in egui's memory to have the screens listed again right away.
#[must_use]
pub fn relist_now() -> egui::Id {
    egui::Id::new("softlight: relire les écrans")
}

/// A screen as softlight recognises it from one computer or one plug-in
/// to the next: its name and size, and its rank among identical screens
/// (two projectors of the same model report the same name and size).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScreenId {
    pub name: String,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub rank: usize,
}

/// The identity of the screen at `index` in `monitors`.
#[must_use]
pub fn screen_id(monitors: &[Monitor], index: usize) -> Option<ScreenId> {
    let screen = monitors.get(index)?;
    let rank = monitors.iter().take(index).filter(|m| m.name == screen.name && m.width == screen.width && m.height == screen.height).count();
    Some(ScreenId { name: screen.name.clone(), width: screen.width, height: screen.height, rank })
}

/// One way of recognising a wanted screen at an index of the list.
type MatchRule<'a> = &'a dyn Fn(&ScreenId, usize) -> bool;

/// The screen each output wants, found among `monitors`, each screen
/// given to one output at most: same name, size and rank first, then same
/// name and size, then same name. `None`: not plugged in.
#[must_use]
pub fn find_screens(wanted: &[Option<ScreenId>], monitors: &[Monitor]) -> Vec<Option<usize>> {
    let mut found: Vec<Option<usize>> = vec![None; wanted.len()];
    let mut taken = vec![false; monitors.len()];
    let passes: [MatchRule<'_>; 3] = [
        &|w, i| screen_id(monitors, i).as_ref() == Some(w),
        &|w, i| monitors.get(i).is_some_and(|m| m.name == w.name && m.width == w.width && m.height == w.height),
        &|w, i| monitors.get(i).is_some_and(|m| m.name == w.name),
    ];
    for matches in passes {
        for (slot, want) in found.iter_mut().zip(wanted) {
            let (None, Some(want)) = (*slot, want) else { continue };
            if let Some(index) = (0..monitors.len()).find(|&i| !taken[i] && matches(want, i)) {
                taken[index] = true;
                *slot = Some(index);
            }
        }
    }
    found
}

/// The screen an output is sent to, or waits for.
#[must_use]
pub fn wanted_screen(output: &crate::outputs::Output, monitors: &[Monitor]) -> Option<ScreenId> {
    match output.destination {
        Destination::Monitor(index) => screen_id(monitors, index).or_else(|| output.awaited_screen.clone()),
        Destination::Preview => output.awaited_screen.clone(),
        Destination::Window => None,
    }
}

/// Sends each output to the screen it wants among `monitors`, or to
/// preview (waiting for it) when that screen is missing. Returns the
/// outputs left waiting.
pub fn place_outputs(wanted: &[Option<ScreenId>], monitors: &[Monitor], outputs: &mut [crate::outputs::Output]) -> Vec<String> {
    let mut waiting = Vec::new();
    for ((output, want), found) in outputs.iter_mut().zip(wanted).zip(find_screens(wanted, monitors)) {
        let Some(want) = want else { continue };
        match found {
            Some(index) => {
                output.destination = Destination::Monitor(index);
                output.awaited_screen = None;
            }
            None => {
                output.destination = Destination::Preview;
                output.awaited_screen = Some(want.clone());
                waiting.push(format!("sortie « {} » : l'écran « {} » n'est pas branché, elle attend en aperçu", output.name, want.name));
            }
        }
    }
    waiting
}

/// The list of screens changed (one plugged in or out, the system
/// renumbered them): each output follows its own screen to its new
/// number, waits in preview while it is unplugged, and comes back to it
/// when it returns. A picture never jumps to another screen. An empty
/// list (the system could not answer) changes nothing.
pub fn follow_screens(before: &[Monitor], now: &[Monitor], outputs: &mut [crate::outputs::Output]) {
    if now.is_empty() {
        return;
    }
    let wanted: Vec<Option<ScreenId>> = outputs.iter().map(|o| wanted_screen(o, before)).collect();
    place_outputs(&wanted, now, outputs);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(name: &str) -> Monitor {
        Monitor { name: name.to_owned(), width: 1920, height: 1080, primary: false, refresh_hz: 60.0 }
    }

    #[test]
    fn outputs_follow_their_screen_when_the_list_changes() {
        let before = vec![screen("Portable"), screen("VP jardin"), screen("VP cour")];
        let mut outputs = crate::outputs::demo();
        outputs.truncate(2);
        outputs[0].destination = Destination::Monitor(1);
        outputs[1].destination = Destination::Monitor(2);
        // "VP jardin" is unplugged: "VP cour" becomes screen 2.
        let now = vec![screen("Portable"), screen("VP cour")];
        follow_screens(&before, &now, &mut outputs);
        assert_eq!(outputs[0].destination, Destination::Preview, "its screen is gone");
        assert_eq!(outputs[1].destination, Destination::Monitor(1), "still on VP cour");
        // Plugged back in (now last): the output returns to it by itself.
        let back = vec![screen("Portable"), screen("VP cour"), screen("VP jardin")];
        follow_screens(&now, &back, &mut outputs);
        assert_eq!(outputs[0].destination, Destination::Monitor(2));
        assert_eq!(outputs[1].destination, Destination::Monitor(1));
        // The system could not list the screens: nothing moves.
        follow_screens(&back, &[], &mut outputs);
        assert_eq!(outputs[0].destination, Destination::Monitor(2));
    }

    #[test]
    fn two_identical_projectors_keep_one_output_each() {
        let before = vec![screen("Portable"), screen("EPSON"), screen("EPSON")];
        let mut outputs = crate::outputs::demo();
        outputs.truncate(2);
        outputs[0].destination = Destination::Monitor(1);
        outputs[1].destination = Destination::Monitor(2);
        // The first projector is unplugged: the second one's output stays
        // on it, the first one's waits.
        let now = vec![screen("Portable"), screen("EPSON")];
        follow_screens(&before, &now, &mut outputs);
        let on_screen = outputs.iter().filter(|o| o.destination == Destination::Monitor(1)).count();
        assert_eq!(on_screen, 1, "never two outputs on one screen");
        assert!(outputs.iter().any(|o| o.destination == Destination::Preview && o.awaited_screen.is_some()));
    }
}