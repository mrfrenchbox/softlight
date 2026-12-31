//! Real outputs: each output sent to a display gets its own borderless
//! full-screen window there (or a normal window, to test on one screen).
//! Échap or closing the window brings it back to "preview only", so a
//! window opened on the wrong screen can always be closed. In Live mode
//! Échap does nothing there (a stray key must not take a projection off
//! during a show): an output is then stopped from its inspector or with the
//! "Vidéo" button.
//!
//! Output windows open without taking the keyboard, so the régie window's
//! shortcuts keep working; Ctrl+B (blackout) works from them too. Échap
//! reaches an output window only once it has the keyboard (after a click
//! on it).
//!
//! The window's shell (`shell.rs`) calls `show_windows` once per frame,
//! after the main window's frame, on the window's thread. Each output
//! window is an immediate viewport: egui draws it and shows it inside that
//! call. The application's lock is held to draw it (its surface meshes:
//! well under a millisecond; about two with the strongest keystone tried,
//! nine surfaces and four soft edges, `output_warp`; with a delay,
//! `output_delay` gives the card that drawing to keep, without waiting for
//! it), not while it is shown: showing is quick when
//! softlight is the program in front and the card keeps up (measured on an
//! RTX 3070 at a cap of 60 frames per second: 0.4, 0.7 and 1.1 ms for 1, 2
//! and 3 test windows; with two outputs full screen on 60 Hz screens, one
//! refresh for both together, the windows do not add their waits), but
//! behind another program a driver may hold each window for a refresh or
//! more (`frame_pace::Standing`), and a window the system does not show
//! can wait a second. The playback thread plays the show and computes the
//! light during all of these waits.
//!
//! `monitors` asks the system for the displays each time, which can take
//! long while a projector is being plugged in or out: it is called at
//! launch, then every 3 s, or at once when the output inspector's button
//! sets `relist_now`, between two frames and without the application's
//! lock (`between_frames.rs`).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use egui::{ViewportBuilder, ViewportClass, ViewportId};

use crate::canvas_draw::{Scene, Transform};
use crate::model::Show;
use crate::outputs::Destination;
use crate::threads::lock;

/// Size of the test window, in points.
const TEST_WINDOW: [f32; 2] = [960.0, 540.0];

/// A display connected to the computer.
#[derive(Debug, Clone)]
pub struct Monitor {
    /// The system's friendly name when it gives one, else its own name.
    pub name: String,
    /// Size in pixels (on macOS the system gives points: converted).
    pub width: u32,
    /// Height in pixels, like `width`.
    pub height: u32,
    /// The system's main display.
    pub primary: bool,
    /// Refresh rate in Hz (0 when the system does not say).
    pub refresh_hz: f32,
}

impl Monitor {
    /// How the display is named in the output's menu (`index`: its place
    /// in the list, from 0).
    #[must_use]
    pub fn label(&self, index: usize) -> String {
        let main = if self.primary { " · écran principal" } else { "" };
        let rate = if self.refresh_hz > 0.0 { format!(" · {:.0} Hz", self.refresh_hz) } else { String::new() };
        let unusable = if self.usable() { "" } else { " · inaccessible (en recopie ? passe-le en écran étendu)" };
        format!("Écran {} · {} · {} × {}{rate}{main}{unusable}", index + 1, self.name, self.width, self.height)
    }

    /// Whether a full-screen output may open there. On macOS a display the
    /// window system cannot reach (a mirrored one, some docks) would make
    /// the full-screen call end the program: it stays listed, so numbers
    /// keep matching the system's, but never receives an output.
    #[must_use]
    pub fn usable(&self) -> bool {
        reachable(&self.name)
    }
}

/// Displays connected now, in the system's order (the order used to open
/// full-screen windows). Empty if the system cannot list them.
#[must_use]
pub fn monitors() -> Vec<Monitor> {
    match display_info::DisplayInfo::all() {
        Ok(list) => list
            .into_iter()
            .map(|d| {
                // macOS gives points (half the pixels on a Retina screen);
                // Windows already gives pixels. A turned display's scale is
                // measured across its other side: its points are kept.
                let upright = d.rotation == 0.0 || d.rotation == 180.0;
                let scale = if cfg!(target_os = "macos") && upright { d.scale_factor.round().clamp(1.0, 2.0) } else { 1.0 };
                Monitor {
                    name: if d.friendly_name.is_empty() { d.name } else { d.friendly_name },
                    width: in_pixels(d.width, scale),
                    height: in_pixels(d.height, scale),
                    primary: d.is_primary,
                    refresh_hz: d.frequency,
                }
            })
            .collect(),
        Err(e) => {
            // The same line every 3 s is written once (`error_report`).
            crate::error_report::note(format!("liste des écrans indisponible : {e}"));
            Vec::new()
        }
    }
}

/// Whether the window system can reach a display, judged from the name
/// the listing gives it. On macOS, display-info names a display without a
/// window-system screen "Unknown Display <n>": opening a full-screen
/// window there makes winit panic.
fn reachable(name: &str) -> bool {
    !(cfg!(target_os = "macos") && name.starts_with("Unknown Display"))
}

/// A size in points turned into pixels (`scale`: pixels per point; a
/// value below 1 or not a number keeps the size as it is).
fn in_pixels(points: u32, scale: f32) -> u32 {
    if scale.is_nan() || scale < 1.0 {
        return points;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // a screen size, small and positive
    let pixels = (points as f32 * scale).round() as u32;
    pixels
}

/// Set in egui's memory to have the screens listed again right away.
#[must_use]
pub fn relist_now() -> egui::Id {
    egui::Id::new("softlight: relire les écrans")
}

/// A screen as softlight recognises it from one computer or one plug-in
/// to the next: its name and size, and its rank among identical screens
/// (two projectors of the same model report the same name and size).
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ScreenId {
    /// The display's name, as in `Monitor`.
    pub name: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// How many identical screens (same name and size) come before it in
    /// the system's list.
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
/// preview (waiting for it) when that screen is missing. Returns one
/// message per output left waiting.
pub fn place_outputs(wanted: &[Option<ScreenId>], monitors: &[Monitor], outputs: &mut [crate::outputs::Output]) -> Vec<String> {
    let mut waiting = Vec::new();
    for ((output, want), found) in outputs.iter_mut().zip(wanted).zip(find_screens(wanted, monitors)) {
        let Some(want) = want else { continue };
        match found {
            Some(index) => {
                output.destination = Destination::Monitor(index);
                output.awaited_screen = None;
                // An LED processor's picture is its screen's size.
                if let Some(m) = monitors.get(index) {
                    output.screen_is((m.width, m.height));
                }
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

/// The window of an output: borderless and full screen on its display, or
/// a normal window kept on top to test on one screen.
fn window_builder(output: &crate::outputs::Output) -> ViewportBuilder {
    let title = format!("softlight · {}", output.name);
    let builder = match output.destination {
        Destination::Monitor(monitor) => ViewportBuilder::default().with_title(title).with_monitor(monitor).with_fullscreen(true).with_decorations(false),
        _ => ViewportBuilder::default().with_title(title).with_inner_size(TEST_WINDOW).with_always_on_top(),
    };
    // Never take the keyboard from the régie window: its shortcuts must
    // keep working while outputs open (Vidéo switched on, a projector
    // plugged back in the middle of a show).
    builder.with_active(false)
}

/// Whether an output gets its own window while the "Vidéo" button is on:
/// enabled, sent to a window or a screen, and never full screen on a
/// display the window system cannot reach.
fn gets_window(output: &crate::outputs::Output, monitors: &[Monitor]) -> bool {
    if !output.enabled || output.destination == Destination::Preview {
        return false;
    }
    !matches!(output.destination, Destination::Monitor(screen) if monitors.get(screen).is_some_and(|m| !m.usable()))
}

/// Whether an output's window starts each frame black, so nothing has to
/// paint its background. eframe 0.36 clears a window of its own drawn
/// inside the frame (an "immediate" one, what `show_windows` asks for)
/// with transparent black, which an opaque window shows as black; the
/// main window and the windows it draws later are cleared with the
/// panels' colour (`Shell::clear_color`), and an output shown inside the
/// main window (a system without several windows) has the main window
/// behind it: black is painted for those.
fn cleared_black(class: ViewportClass) -> bool {
    class == ViewportClass::Immediate
}

/// Output windows on screen now (each one drawn every frame), for the
/// Performances window.
#[must_use]
pub fn windows_shown(show: &Show, monitors: &[Monitor]) -> usize {
    if !show.video_on {
        return 0;
    }
    show.outputs.iter().filter(|output| gets_window(output, monitors)).count()
}

/// The next output that gets a window, from place `from` in the show's
/// list: its place, its window's identity and how the window is built.
/// `None`: no other one, or the "Vidéo" button is off.
fn next_window(show: &Show, monitors: &[Monitor], from: usize) -> Option<(usize, ViewportId, ViewportBuilder)> {
    if !show.video_on {
        return None;
    }
    let (index, output) = show.outputs.iter().enumerate().skip(from).find(|(_, output)| gets_window(output, monitors))?;
    // Named after the output itself (`Output::id`), not its place: deleting
    // another output must not close this window and open it again (a black
    // flash on a live projector). And after the screen itself, not its
    // number: when the system
    // renumbers the screens (one plugged in or out), the window stays
    // the same instead of being closed and opened again (on macOS a
    // new full-screen window plays a one-second animation).
    let id = ViewportId::from_hash_of(("softlight-output", output.id, output.destination == Destination::Window, wanted_screen(output, monitors)));
    Some((index, id, window_builder(output)))
}

/// Shows a window for every output being sent, while the "Vidéo" button
/// is on. Call once per frame, after the main window's frame and without
/// the application's lock: a window not shown in a frame is closed by
/// egui, so switching the video off removes every output from its screen.
/// Each window is drawn, then shown, inside this call. The lock is taken
/// to choose the next window and to draw it (`DesignApp::draw_output`),
/// never while the window is shown: that can wait for the screen, and the
/// playback thread keeps the light going meanwhile. Returns how long the
/// lock was held in all, for the Performances window.
pub fn show_windows(ctx: &egui::Context, app: &Mutex<crate::DesignApp>) -> Duration {
    let mut locked = Duration::ZERO;
    let mut from = 0;
    loop {
        let next = {
            let mut app = lock(app);
            let since = Instant::now();
            let next = next_window(&app.show, &app.monitors, from);
            if next.is_none() {
                // Every output window of this frame is drawn: the pictures
                // kept for the others are let go.
                app.delays.sweep();
                app.share_outputs(ctx);
            }
            locked += since.elapsed();
            next
        };
        let Some((index, id, builder)) = next else { break };
        // egui calls the closure to draw the window, then shows it.
        ctx.show_viewport_immediate(id, builder, |ui, class| {
            let mut app = lock(app);
            let since = Instant::now();
            app.draw_output(ui, class, index);
            locked += since.elapsed();
        });
        from = index + 1;
    }
    locked
}

impl crate::DesignApp {
    /// Sends the outputs that ask for it to other programs.
    fn share_outputs(&mut self, ctx: &egui::Context) {
        self.show.shared_outputs = self.shared.follow(ctx, self.delays.card(), &self.show, &self.layers);
    }

    /// Draws output `index` in its own window (`ui`), and answers its
    /// keys: Ctrl+B toggles the blackout, given to the DMX output at once;
    /// Échap or closing the window brings the output back to "preview
    /// only" (Échap not in Live mode). Called by `show_windows`, with the
    /// lock held.
    fn draw_output(&mut self, ui: &egui::Ui, class: ViewportClass, index: usize) {
        let Some(output) = self.show.outputs.get(index) else { return };
        let rect = ui.max_rect();
        let scene = Scene { show: &self.show, layers: &self.layers, t: Transform { origin: rect.min, zoom: 1.0 }, time: ui.input(|i| i.time) };
        // With a delay, the picture drawn that long ago covers the window
        // (never during the blackout).
        if !self.delays.show(ui, &scene, output, rect) {
            if cleared_black(class) {
                crate::output_view::draw_on_black(ui.painter(), &scene, output, rect);
            } else {
                crate::output_view::draw(ui.painter(), &scene, output, rect);
            }
        }
        if ui.input_mut(|i| i.consume_shortcut(&crate::keys::BLACKOUT_KEY)) {
            self.show.blackout = !self.show.blackout;
            self.dmx.set_blackout(self.show.blackout);
        }
        let live = !self.show.layout_editable();
        let close = ui.input(|i| i.viewport().close_requested() || (!live && i.key_pressed(egui::Key::Escape)));
        if close && let Some(output) = self.show.outputs.get_mut(index) {
            output.destination = Destination::Preview;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retina_points_become_pixels() {
        assert_eq!(in_pixels(1512, 2.0), 3024);
        assert_eq!(in_pixels(1920, 1.0), 1920);
        assert_eq!(in_pixels(1920, f32::NAN), 1920, "a wrong scale keeps the size");
        assert_eq!(in_pixels(1920, 0.5), 1920);
    }

    #[test]
    fn only_macos_refuses_an_unknown_display() {
        assert!(reachable("EPSON PJ"));
        assert_eq!(reachable("Unknown Display 3"), !cfg!(target_os = "macos"));
    }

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
    fn windows_come_in_the_outputs_order_and_only_for_outputs_sent_somewhere() {
        let mut show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
        let monitors = vec![screen("Portable")];
        assert!(show.outputs.len() >= 3, "the demonstration show has three outputs");
        show.outputs[0].destination = Destination::Preview;
        show.outputs[1].destination = Destination::Window;
        show.outputs[2].destination = Destination::Window;
        show.video_on = false;
        assert!(next_window(&show, &monitors, 0).is_none(), "« Vidéo » off: no window at all");
        show.video_on = true;
        let (first, first_id, _) = next_window(&show, &monitors, 0).unwrap();
        assert_eq!(first, 1, "the output in preview only is passed over");
        let (second, second_id, _) = next_window(&show, &monitors, first + 1).unwrap();
        assert_eq!(second, 2);
        assert_ne!(first_id, second_id, "one window each");
        assert!(next_window(&show, &monitors, second + 1).is_none());
        assert_eq!(windows_shown(&show, &monitors), 2);
        // An output switched off gets none.
        show.outputs[1].enabled = false;
        assert_eq!(next_window(&show, &monitors, 0).map(|(index, ..)| index), Some(2));
    }

    /// The windows of a show, in order: which output, and the window's identity.
    fn windows(show: &Show, monitors: &[Monitor]) -> Vec<(String, ViewportId)> {
        let mut found = Vec::new();
        let mut from = 0;
        while let Some((index, id, _)) = next_window(show, monitors, from) {
            found.push((show.outputs[index].name.clone(), id));
            from = index + 1;
        }
        found
    }

    #[test]
    fn deleting_or_adding_an_output_leaves_every_other_window_open() {
        let mut show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
        let monitors = vec![screen("Portable"), screen("VP jardin"), screen("VP cour")];
        show.video_on = true;
        show.outputs[0].destination = Destination::Window;
        show.outputs[1].destination = Destination::Monitor(1);
        show.outputs[2].destination = Destination::Monitor(2);
        let before = windows(&show, &monitors);
        assert_eq!(before.len(), 3);
        crate::outputs::ops::duplicate(&mut show, 1);
        assert_eq!(windows(&show, &monitors), before, "the copy is in preview, nothing else moves");
        crate::outputs::ops::delete(&mut show, 0);
        assert_eq!(windows(&show, &monitors), before[1..], "the later windows are the same ones: not closed, not opened again");
        // Two test windows at once are still two windows.
        show.outputs[0].destination = Destination::Window;
        show.outputs[1].destination = Destination::Window;
        let both = windows(&show, &monitors);
        assert!(both.len() == 2 && both[0].1 != both[1].1);
    }

    #[test]
    fn only_an_output_s_own_window_counts_as_cleared_black() {
        assert!(cleared_black(ViewportClass::Immediate), "eframe clears it to black");
        // Everywhere else black is painted first.
        assert!(!cleared_black(ViewportClass::Root));
        assert!(!cleared_black(ViewportClass::Deferred), "cleared with the panels' colour");
        assert!(!cleared_black(ViewportClass::EmbeddedWindow), "inside the main window");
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