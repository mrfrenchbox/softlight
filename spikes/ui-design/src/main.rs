//! Spike 2b — ergonomic mock-up of the régie screen.
//!
//! Not connected to any hardware: a demo festival rig animated in memory.
//! It shows the layout, the minimal dark style and the interactions the
//! real software will offer: selection, grid launching, a media library
//! sorted like MadMapper (images, videos, materials, live, effects), effect
//! stacks, projection surfaces with warping and masks, SVG import/export,
//! MIDI learn, drag and drop, shortcuts, command palette and help.

mod assets;
mod bars;
mod canvas;
mod canvas_draw;
mod capture;
mod grid;
mod inspector;
mod layers;
mod media;
mod model;
mod palette;
mod render;
mod sidebar;
mod surface_draw;
mod surfaces;
mod svg;
mod theme;
mod widgets;

use std::path::{Path, PathBuf};

use egui::{Key, KeyboardShortcut, Modifiers};

use crate::assets::Assets;
use crate::canvas::CanvasState;
use crate::inspector::InspectorState;
use crate::layers::Layers;
use crate::model::{Focus, Mode, Show, View};
use crate::palette::{Action, PaletteState};
use crate::sidebar::SidebarState;

/// Panel sizes, in points.
const SIDEBAR_WIDTH: f32 = 280.0;
const INSPECTOR_WIDTH: f32 = 340.0;
const GRID_HEIGHT: f32 = 300.0;
/// Sample media generated for the mock-up (videos and images).
const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/samples");

struct DesignApp {
    show: Show,
    canvas: CanvasState,
    inspector: InspectorState,
    palette: PaletteState,
    sidebar: SidebarState,
    assets: Assets,
    layers: Layers,
    frame_ms: f32,
    capture: capture::Capture,
}

impl DesignApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        Self {
            show: Show::demo(Path::new(SAMPLES)),
            canvas: CanvasState::default(),
            inspector: InspectorState::default(),
            palette: PaletteState::default(),
            sidebar: SidebarState::default(),
            assets: Assets::default(),
            layers: Layers::default(),
            frame_ms: 16.0,
            capture: capture::Capture::from_env(),
        }
    }

    /// Applies the screenshot scenario: a group selected, a scene playing.
    fn apply_capture_step(&mut self, step: capture::Step, now: f64) {
        if let capture::Step::Script {
            help,
            palette,
            focus,
        } = step
        {
            self.show.select_group(1);
            self.show.launch_scene(2, now - 2.0);
            self.show
                .midi_map
                .push(("Intensité".to_owned(), "CC 21".to_owned()));
            self.palette.help_open = help;
            self.palette.open = palette;
            match focus {
                Some("surface") => self.show.focus = Focus::Surface(0),
                Some("media") => {
                    self.show.focus = self
                        .show
                        .library
                        .iter()
                        .position(|m| m.name == "Plasma")
                        .map_or(Focus::Fixtures, Focus::Media)
                }
                Some("look") => self.show.focus = Focus::Look(0, 2),
                _ => {}
            }
        }
    }

    fn run(&mut self, action: Action, now: f64) {
        let show = &mut self.show;
        match action {
            Action::LaunchScene(scene) => show.launch_scene(scene, now),
            Action::NextScene => {
                let current = show.tracks.iter().filter_map(|t| t.active).max();
                let next = current.map_or(0, |s| (s + 1) % show.scenes.len().max(1));
                show.launch_scene(next, now);
            }
            Action::ToggleBlackout => show.blackout = !show.blackout,
            Action::SetMode(mode) => show.mode = mode,
            Action::SelectGroup(group) => show.select_group(group),
            Action::SelectAll => {
                show.selection = (0..show.elements.len()).collect();
                show.focus = Focus::Fixtures;
            }
            Action::Release => show.release_selection(),
            Action::ResetView => self.canvas.reset_view(),
            Action::Help => self.palette.help_open = true,
            Action::AddQuad => surfaces::add_surface(show, "quad"),
            Action::ImportSvg => svg::import_with_dialog(show),
            Action::ExportSvg => svg::export_with_dialog(show),
        }
    }

    /// Keyboard shortcuts; single keys are ignored while typing in a field.
    fn shortcuts(&mut self, ctx: &egui::Context) -> Option<Action> {
        let ctrl = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl(Key::K))) {
            self.palette.open = true;
            return None;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl(Key::B))) {
            return Some(Action::ToggleBlackout);
        }
        if ctx.egui_wants_keyboard_input() || self.palette.open {
            return None;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl(Key::A))) {
            return Some(Action::SelectAll);
        }
        let pressed = |key| ctx.input(|i| i.key_pressed(key) && i.modifiers.is_none());
        if self.show.midi_learn.is_some() && pressed(Key::M) {
            self.show.finish_midi_learn();
            return None;
        }
        const SCENE_KEYS: [Key; 9] = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        if let Some(scene) = SCENE_KEYS.iter().position(|k| pressed(*k)) {
            return Some(Action::LaunchScene(scene));
        }
        let single = [
            (Key::F1, Action::Help),
            (Key::G, Action::NextScene),
            (Key::L, Action::SetMode(Mode::Live)),
            (Key::E, Action::SetMode(Mode::Edit)),
            (Key::Home, Action::ResetView),
            (Key::Q, Action::AddQuad),
        ];
        if let Some((_, action)) = single.iter().find(|(k, _)| pressed(*k)) {
            return Some(*action);
        }
        if pressed(Key::Delete)
            && let Focus::Surface(index) = self.show.focus
            && self.show.mode == Mode::Edit
        {
            surfaces::delete_surface(&mut self.show, index);
        }
        if pressed(Key::Escape) {
            return self.escape();
        }
        None
    }

    /// Escape undoes the most recent "mode": MIDI learn, then hand-set
    /// values, then the focus and selection.
    fn escape(&mut self) -> Option<Action> {
        if self.show.midi_learn.take().is_some() {
            return None;
        }
        if self.show.focus == Focus::Fixtures && self.show.selection_has_manual() {
            return Some(Action::Release);
        }
        self.show.focus = Focus::Fixtures;
        self.show.selection.clear();
        None
    }

    /// Files dropped on the window: images and videos join the library,
    /// SVG files become surfaces.
    fn import_dropped(&mut self, ctx: &egui::Context) {
        let paths: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        for path in paths {
            let is_svg = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
            if is_svg {
                if let Err(e) = svg::import_file(&mut self.show, &path) {
                    eprintln!("import SVG {} : {e}", path.display());
                }
            } else if let Some(media) = media::from_file(&path) {
                self.show.library.push(media);
                self.show.focus = Focus::Media(self.show.library.len() - 1);
            }
        }
    }

    fn panels(&mut self, ui: &mut egui::Ui) {
        let frame = |fill| {
            egui::Frame::new()
                .fill(fill)
                .inner_margin(egui::Margin::symmetric(12, 8))
        };
        egui::Panel::top("top")
            .exact_size(48.0)
            .frame(frame(theme::BG_PANEL))
            .show(ui, |ui| {
                bars::top_bar(ui, &mut self.show, &mut self.palette.open);
            });
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .frame(frame(theme::BG_PANEL).inner_margin(egui::Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                let fps = if self.frame_ms > 0.0 {
                    1000.0 / self.frame_ms
                } else {
                    0.0
                };
                bars::status_bar(ui, &self.show, fps);
            });
        egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(SIDEBAR_WIDTH)
            .frame(frame(theme::BG_PANEL))
            .show(ui, |ui| {
                sidebar::side_bar(ui, &mut self.show, &mut self.sidebar, &self.layers);
            });
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(INSPECTOR_WIDTH)
            .frame(frame(theme::BG_PANEL))
            .show(ui, |ui| {
                inspector::inspector(ui, &mut self.show, &mut self.inspector, &self.layers);
            });
        egui::Panel::bottom("grid")
            .resizable(true)
            .default_size(GRID_HEIGHT)
            .frame(frame(theme::BG_PANEL))
            .show(ui, |ui| {
                grid::grid(ui, &mut self.show, &self.layers);
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG_CANVAS))
            .show(ui, |ui| match self.show.view {
                View::Canvas => canvas::canvas(ui, &mut self.show, &mut self.canvas, &self.layers),
                View::Patch => widgets::empty_state(
                    ui,
                    egui_phosphor::regular::PLUGS_CONNECTED,
                    "Patch",
                    "Cette vue arrive à l'étape 1 : bibliothèque, adresses, modes.",
                ),
                View::Outputs => widgets::empty_state(
                    ui,
                    egui_phosphor::regular::BROADCAST,
                    "Sorties",
                    "Cette vue arrive à l'étape 1 : univers, nodes Art-Net/sACN, boîtiers USB.",
                ),
            });
    }
}

impl eframe::App for DesignApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.frame_ms = self.frame_ms * 0.95 + ctx.input(|i| i.unstable_dt) * 1000.0 * 0.05;
        let step = self.capture.update(&ctx, now);
        self.apply_capture_step(step, now);
        self.import_dropped(&ctx);
        self.show.update_playback(now);
        self.layers.update(&ctx, &self.show, &mut self.assets, now);

        let mut actions: Vec<Action> = self.shortcuts(&ctx).into_iter().collect();
        actions.extend(palette::palette(&ctx, &self.show, &mut self.palette));
        palette::help(&ctx, &self.show, &mut self.palette);
        self.panels(ui);
        for action in actions {
            self.run(action, now);
        }
        ctx.request_repaint();
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("softlight — maquette")
            .with_inner_size([1680.0, 980.0])
            .with_min_inner_size([1100.0, 700.0]),
        renderer: eframe::Renderer::Wgpu,
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "softlight-maquette",
        options,
        Box::new(|cc| Ok(Box::new(DesignApp::new(cc)))),
    )
}
