//! The main window itself: its size, fitted once to the screen it opens
//! on, and, on macOS, keeping the displays awake while softlight runs.
//! `main()` uses the sizes before the window exists; `DesignApp::frame` fits
//! the window in its first frames. All on the window's thread.

/// The main window's designed size, in points.
pub const WINDOW_SIZE: [f32; 2] = [1680.0, 980.0];
/// The smallest size the panels fit in, in points.
pub const MIN_SIZE: [f32; 2] = [1100.0, 700.0];
/// Room left around the window on a smaller screen: the menu bar, the
/// taskbar or Dock, and the window's own title bar.
const SCREEN_MARGIN: [f32; 2] = [40.0, 120.0];
/// Where a window shrunk to its screen is put, from the screen's top left
/// (below a macOS menu bar).
const FITTED_AT: [f32; 2] = [20.0, 40.0];

/// The window's size on a screen of `screen` points: as designed, or
/// smaller to fit, never below `MIN_SIZE` (on a screen smaller than that,
/// no layout fits and the window overflows).
#[must_use]
pub fn fitted_size(screen: [f32; 2]) -> [f32; 2] {
    let fit = |designed: f32, room: f32, margin: f32, min: f32| designed.min(room - margin).max(min);
    [fit(WINDOW_SIZE[0], screen[0], SCREEN_MARGIN[0], MIN_SIZE[0]), fit(WINDOW_SIZE[1], screen[1], SCREEN_MARGIN[1], MIN_SIZE[1])]
}

/// Shrinks the window to its screen when it is larger, so its status bar
/// is never below the screen's edge on a laptop. Returns whether it could
/// decide: egui knows the screen's size in points only once the window is
/// on it (asked before, a scaled Windows screen can answer in other units).
/// Call in the first frames until it returns true.
pub fn fit_to_screen(ctx: &egui::Context) -> bool {
    let (screen, window) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().inner_rect.map(|r| r.size())));
    let (Some(screen), Some(window)) = (screen, window) else { return false };
    let [width, height] = fitted_size([screen.x, screen.y]);
    if window.x > width + 0.5 || window.y > height + 0.5 {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, height)));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(FITTED_AT[0], FITTED_AT[1])));
    }
    true
}

/// macOS: keeps the displays (projectors included) and the computer awake
/// while softlight runs, as `caffeinate` does for any program. Without it
/// macOS turns the displays off after a few idle minutes, in the middle of
/// a show. `-w` ends it with softlight, so nobody waits for it.
#[cfg(target_os = "macos")]
#[allow(clippy::zombie_processes)]
pub fn stay_awake() {
    let child = std::process::Command::new("/usr/bin/caffeinate").args(["-dis", "-w", &std::process::id().to_string()]).spawn();
    if let Err(e) = child {
        crate::error_report::note(format!("veille des écrans non empêchée (caffeinate : {e})"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_fits_a_laptop_screen() {
        assert_eq!(fitted_size([2560.0, 1440.0]), WINDOW_SIZE, "a big screen: as designed");
        let [width, height] = fitted_size([1512.0, 982.0]); // a MacBook Pro 14"
        assert!(width <= 1512.0 - SCREEN_MARGIN[0] && height <= 982.0 - SCREEN_MARGIN[1]);
        assert_eq!(fitted_size([800.0, 600.0]), MIN_SIZE, "never below what the panels need");
    }
}
