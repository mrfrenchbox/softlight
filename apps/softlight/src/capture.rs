//! Automatic screenshot for reviewing the mock-up without a person at the
//! screen. Set `SOFTLIGHT_APERCU=out.png` (and optionally
//! `SOFTLIGHT_APERCU_VUE=help`, `palette`, `surface`, `output`…); the
//! demonstration show is used: the app plays a short scripted scenario, saves the window
//! as PNG and closes. Without the variable this module does nothing.
//! `SOFTLIGHT_APERCU_VUE=vide` shows a new, empty show instead, with no
//! scenario. A review picture never opens or saves the user's shows, and
//! closes without the unsaved-changes question (`DesignApp::new`).
//!
//! `SOFTLIGHT_PERF_LOG=<file>` runs the same way (with or without a
//! picture): the timing report (`perf_window.rs`) is written to the file
//! `PERF_AT` seconds after launch. The window closes once everything asked
//! is written; a run nobody can see (every window minimized: no frame is
//! drawn) ends anyway after `HIDDEN_END_AT` seconds, with nothing written.
//!
//! `DesignApp::frame` calls `Capture::update` every frame, on the window's
//! thread; the PNG is written there too, once. What each view shows is in
//! `capture/scenario.rs` (`DesignApp::apply_capture_step`).

use std::path::PathBuf;

mod scenario;

/// Seconds before the scenario starts, to let the window settle.
const SCRIPT_AT: f64 = 1.0;
/// Seconds before the screenshot is taken.
const SHOT_AT: f64 = 3.0;
/// Seconds before the timing report is written: the scenario played and
/// the shaders built, the last second's timings are steady.
const PERF_AT: f64 = 6.0;
/// Tries at writing the timing report: a file held for a moment by another
/// program gets a second chance, a wrong path does not keep the window
/// open for ever.
const LOG_TRIES: u32 = 3;
/// Seconds between two tries.
const LOG_RETRY_AFTER: f64 = 1.0;
/// Seconds after which a review run that cannot be seen ends anyway: with
/// every window of softlight minimized no frame is drawn, so neither the
/// picture nor the report can be made, and the run would stay for ever.
const HIDDEN_END_AT: f64 = 20.0;

/// The review picture asked by the environment, and how far it has gone.
#[derive(Debug, Default)]
pub struct Capture {
    /// Where the PNG goes (`SOFTLIGHT_APERCU`); `None`: no picture asked.
    path: Option<PathBuf>,
    /// Where the timing report goes (`SOFTLIGHT_PERF_LOG`).
    perf_log: Option<PathBuf>,
    /// The view asked (`SOFTLIGHT_APERCU_VUE`).
    extra: Option<String>,
    /// The scenario's step was given.
    scripted: bool,
    /// The screenshot was asked of the window.
    requested: bool,
    /// The PNG was written (or could not be).
    shot_done: bool,
    /// The timing report is over: written, or given up after `LOG_TRIES`
    /// failed writes.
    log_over: bool,
    /// Writes of the timing report that failed so far.
    log_failures: u32,
    /// When the last one failed, in seconds.
    log_failed_at: f64,
}

/// What the scenario asks the app to do this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Nothing this frame.
    Nothing,
    /// Launch scene 1 (the verse), open an overlay if asked, and show one
    /// view (`DesignApp::apply_capture_step`).
    Script {
        /// Open the help sheet.
        help: bool,
        /// Open the command palette.
        palette: bool,
        /// The view to show: "surface", "media", "look", "group", "spots"
        /// (« Lyres face » in the Lyres tab), "lyres" (all 14 demo lyres,
        /// spots and washes), "output", "warp", "fit", "interfaces",
        /// "patch", "plateau" (a 60 × 40 m stage, « Tout voir ») or
        /// "inspecteur" (two patched Lyre basique and a demo wash selected
        /// together: the inspector of a mixed selection), "performances"
        /// (the Performances window over the default view); `None`:
        /// the Lyres tab with « Lyres contre » (the washes) selected.
        focus: Option<&'static str>,
    },
}

impl Capture {
    /// Reads `SOFTLIGHT_APERCU`, `SOFTLIGHT_APERCU_VUE` and
    /// `SOFTLIGHT_PERF_LOG`.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            path: std::env::var_os("SOFTLIGHT_APERCU").map(PathBuf::from),
            perf_log: std::env::var_os("SOFTLIGHT_PERF_LOG").map(PathBuf::from),
            extra: std::env::var("SOFTLIGHT_APERCU_VUE").ok(),
            ..Self::default()
        }
    }

    /// Whether a review picture or a timing report was asked for.
    #[must_use]
    pub const fn active(&self) -> bool {
        self.path.is_some() || self.perf_log.is_some()
    }

    /// Where to write the timing report, once it is due and not written
    /// (after a failed write: a little later).
    #[must_use]
    pub fn perf_log_due(&self, now: f64) -> Option<&std::path::Path> {
        let retry = self.log_failures == 0 || now - self.log_failed_at >= LOG_RETRY_AFTER;
        self.perf_log.as_deref().filter(|_| !self.log_over && now > PERF_AT && retry)
    }

    /// The timing report was written.
    pub const fn perf_log_written(&mut self) {
        self.log_over = true;
    }

    /// The timing report could not be written at `now`: it is tried again
    /// a little later, `LOG_TRIES` times in all. Returns whether that was
    /// the last try (the window then closes without its report).
    pub fn perf_log_failed(&mut self, now: f64) -> bool {
        self.log_failures += 1;
        self.log_failed_at = now;
        self.log_over = self.log_failures >= LOG_TRIES;
        self.log_over
    }

    /// Everything asked was written (or given up): the window may close.
    const fn finished(&self) -> bool {
        (self.path.is_none() || self.shot_done) && (self.perf_log.is_none() || self.log_over)
    }

    /// Whether a review run must end without what it was asked: still not
    /// finished at `now` (seconds since launch) while nothing is drawn.
    /// Asked by `DesignApp::hidden_work`, which then closes the window.
    #[must_use]
    pub fn overdue_while_hidden(&self, now: f64) -> bool {
        self.active() && !self.finished() && now > HIDDEN_END_AT
    }

    /// `SOFTLIGHT_APERCU_VUE=vide`: the picture of a new, empty show, with
    /// no scenario played.
    #[must_use]
    pub fn wants_empty(&self) -> bool {
        self.extra.as_deref() == Some("vide")
    }

    /// Advances the scenario; returns the step to apply.
    pub fn update(&mut self, ctx: &egui::Context, now: f64) -> Step {
        if !self.active() {
            return Step::Nothing;
        }
        if !self.scripted && now > SCRIPT_AT {
            self.scripted = true;
            let extra = self.extra.as_deref();
            let focus = ["surface", "media", "look", "group", "spots", "lyres", "output", "warp", "fit", "interfaces", "patch", "plateau", "inspecteur", "performances"]
                .into_iter()
                .find(|f| extra == Some(*f));
            return Step::Script {
                help: extra == Some("help"),
                palette: extra == Some("palette"),
                focus,
            };
        }
        if self.path.is_some() && !self.requested && now > SHOT_AT {
            self.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        self.save_if_ready(ctx);
        if self.finished() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        Step::Nothing
    }

    /// Once the window has sent the screenshot: writes the PNG (the window
    /// then closes once everything asked is written, even if the PNG could
    /// not be written).
    fn save_if_ready(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.path else { return };
        let image = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        let Some(image) = image else { return };
        let [width, height] = image.size;
        let saved = u32::try_from(width)
            .ok()
            .zip(u32::try_from(height).ok())
            .and_then(|(w, h)| {
                image::save_buffer(path, image.as_raw(), w, h, image::ExtendedColorType::Rgba8).ok()
            });
        if saved.is_none() {
            crate::error_report::note(format!("aperçu : image non enregistrée dans {}", path.display()));
        }
        self.shot_done = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_log() -> Capture {
        Capture { perf_log: Some(PathBuf::from("rapport.txt")), ..Capture::default() }
    }

    #[test]
    fn the_timing_report_is_due_once_after_a_few_seconds() {
        let mut capture = with_log();
        assert!(capture.perf_log_due(PERF_AT - 1.0).is_none(), "too early");
        assert!(capture.perf_log_due(PERF_AT + 0.1).is_some());
        assert!(!capture.finished());
        capture.perf_log_written();
        assert!(capture.perf_log_due(PERF_AT + 0.2).is_none(), "written once");
        assert!(capture.finished());
        assert!(Capture::default().perf_log_due(100.0).is_none(), "not asked for");
    }

    #[test]
    fn a_review_run_nobody_can_see_ends_by_itself() {
        let mut capture = with_log();
        assert!(!capture.overdue_while_hidden(PERF_AT + 1.0), "hidden for a moment: it may come back");
        assert!(capture.overdue_while_hidden(HIDDEN_END_AT + 0.1), "minimized for good: the run ends without its report");
        capture.perf_log_written();
        assert!(!capture.overdue_while_hidden(HIDDEN_END_AT + 0.1), "everything written: the usual end");
        assert!(!Capture::default().overdue_while_hidden(1000.0), "softlight used normally never closes by itself");
    }

    #[test]
    fn a_failed_write_is_not_taken_for_a_written_report() {
        let mut capture = with_log();
        let first = PERF_AT + 0.1;
        assert!(!capture.perf_log_failed(first), "tried again later");
        assert!(!capture.finished(), "not written: the window stays for the next try");
        assert!(capture.perf_log_due(first + 0.1).is_none(), "not at every frame");
        assert!(capture.perf_log_due(first + LOG_RETRY_AFTER).is_some());
        capture.perf_log_written();
        assert!(capture.finished());
    }

    #[test]
    fn a_report_that_cannot_be_written_does_not_keep_the_window_open() {
        let mut capture = with_log();
        let mut now = PERF_AT + 0.1;
        let mut gave_up = false;
        for _ in 0..LOG_TRIES {
            assert!(capture.perf_log_due(now).is_some());
            gave_up = capture.perf_log_failed(now);
            now += LOG_RETRY_AFTER;
        }
        assert!(gave_up);
        assert!(capture.finished(), "the review run ends by itself");
        assert!(capture.perf_log_due(now).is_none());
    }
}
