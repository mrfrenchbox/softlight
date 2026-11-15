//! Automatic screenshot for reviewing the mock-up without a person at the
//! screen. Set `SOFTLIGHT_APERCU=out.png` (and optionally
//! `SOFTLIGHT_APERCU_VUE=help`, `palette`, `surface`, `output`…); the
//! demonstration show is used: the app plays a short scripted scenario, saves the window
//! as PNG and closes. Without the variable this module does nothing.

use std::path::PathBuf;

/// Seconds before the scenario starts, to let the window settle.
const SCRIPT_AT: f64 = 1.0;
/// Seconds before the screenshot is taken.
const SHOT_AT: f64 = 3.0;

#[derive(Debug, Default)]
pub struct Capture {
    path: Option<PathBuf>,
    extra: Option<String>,
    scripted: bool,
    requested: bool,
}

/// What the scenario asks the app to do this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// Select a group, launch a scene, and optionally open an overlay.
    Script {
        help: bool,
        palette: bool,
        /// Inspector focus to show: "surface", "media" or "look".
        focus: Option<&'static str>,
    },
}

impl Capture {
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            path: std::env::var_os("SOFTLIGHT_APERCU").map(PathBuf::from),
            extra: std::env::var("SOFTLIGHT_APERCU_VUE").ok(),
            ..Self::default()
        }
    }

    /// Whether a review picture was asked for.
    #[must_use]
    pub const fn active(&self) -> bool {
        self.path.is_some()
    }

    /// `SOFTLIGHT_APERCU_VUE=vide`: the picture of a new, empty show, with
    /// no scenario played.
    #[must_use]
    pub fn wants_empty(&self) -> bool {
        self.extra.as_deref() == Some("vide")
    }

    /// Advances the scenario; returns the step to apply.
    pub fn update(&mut self, ctx: &egui::Context, now: f64) -> Step {
        if self.path.is_none() {
            return Step::Nothing;
        }
        if !self.scripted && now > SCRIPT_AT {
            self.scripted = true;
            let extra = self.extra.as_deref();
            let focus = ["surface", "media", "look", "group", "spots", "output", "warp", "fit", "interfaces", "patch"]
                .into_iter()
                .find(|f| extra == Some(*f));
            return Step::Script {
                help: extra == Some("help"),
                palette: extra == Some("palette"),
                focus,
            };
        }
        if !self.requested && now > SHOT_AT {
            self.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        self.save_if_ready(ctx);
        Step::Nothing
    }

    fn save_if_ready(&self, ctx: &egui::Context) {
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
            eprintln!("could not save screenshot to {}", path.display());
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}
