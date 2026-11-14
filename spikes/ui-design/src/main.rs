//! Spike 2b — ergonomic mock-up of the régie screen, MadMapper model.
//!
//! Not connected to any hardware: a demo rig animated in memory. Media play
//! on surfaces; outputs broadcast zones of the canvas; scenes store every
//! setting (geometry stays shared) and can carry a looping timeline; cues
//! play a few settings or an animation on top. Left column in compact
//! tabs per kind; bottom panel chosen from a menu, as in MadMapper.

mod assets;
mod bars;
mod canvas;
mod canvas_draw;
mod capture;
mod demo;
mod fine_mesh;
mod fixtures;
mod inspector;
mod inspector_fixtures;
mod inspector_groups;
mod inspector_output;
mod inspector_surface;
mod layers;
mod media;
mod model;
mod output_view;
mod output_window;
mod outputs;
mod palette;
mod panels;
mod pen;
mod render;
mod scenes_ui;
mod sidebar;
mod state;
mod surface_draw;
mod surfaces;
mod svg;
mod theme;
mod timeline;
mod timeline_ui;
mod warp;
mod widgets;

use std::path::{Path, PathBuf};

use egui::{Key, KeyboardShortcut, Modifiers};

use crate::assets::Assets;
use crate::canvas::CanvasState;
use crate::layers::Layers;
use crate::model::{Focus, Mode, Show, Tab, View};
use crate::palette::{Action, PaletteState};
use crate::panels::PanelState;
use crate::sidebar::SidebarState;

/// Panel sizes, in points.
const SIDEBAR_WIDTH: f32 = 290.0;
const INSPECTOR_WIDTH: f32 = 340.0;
const BOTTOM_HEIGHT: f32 = 300.0;
/// Sample media generated for the mock-up (videos and images).
const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/samples");

struct DesignApp {
    show: Show,
    canvas: CanvasState,
    palette: PaletteState,
    sidebar: SidebarState,
    panels: PanelState,
    assets: Assets,
    layers: Layers,
    frame_ms: f32,
    capture: capture::Capture,
    /// Displays connected, to send outputs to.
    monitors: Vec<output_window::Monitor>,
}

impl DesignApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let mut show = Show::demo(Path::new(SAMPLES));
        // Test hook: opens the first output in a window on this screen.
        if std::env::var_os("SPIKE_TEST_OUTPUT").is_some()
            && let Some(output) = show.outputs.first_mut()
        {
            output.destination = outputs::Destination::Window;
            show.aids.on_outputs = true;
        }
        Self {
            show,
            canvas: CanvasState::default(),
            palette: PaletteState::default(),
            sidebar: SidebarState::default(),
            panels: PanelState::default(),
            assets: Assets::default(),
            layers: Layers::default(),
            frame_ms: 16.0,
            capture: capture::Capture::from_env(),
            monitors: output_window::monitors(),
        }
    }

    /// Applies the screenshot scenario: the verse scene playing, one view.
    fn apply_capture_step(&mut self, step: capture::Step) {
        let capture::Step::Script {
            help,
            palette,
            focus,
        } = step
        else {
            return;
        };
        self.show.launch_scene(1);
        self.palette.help_open = help;
        self.palette.open = palette;
        match focus {
            Some("surface") => {
                self.show.focus = Focus::Surface(1);
                self.show.tab = Tab::Surfaces;
            }
            Some("media") => {
                self.show.focus = self
                    .show
                    .find_media("Plasma")
                    .map_or(Focus::Fixtures, Focus::Media);
                self.show.tab = Tab::Media;
            }
            Some("look") => {
                self.show.focus = Focus::Output(0);
                self.show.tab = Tab::Outputs;
            }
            Some("output") => {
                if let Some(output) = self.show.outputs.get_mut(1) {
                    output.settings.pattern = outputs::Pattern::Grid;
                    output.settings.blend_right = 0.15;
                }
                self.show.focus = Focus::Output(1);
                self.show.tab = Tab::Outputs;
            }
            Some("warp") => {
                if let Some(wall) = self.show.surfaces.get_mut(1) {
                    wall.warp = Some(warp::WarpGrid::new(3, 3));
                    let bulge = wall.local_to_stage(egui::Pos2::new(1.0 / 3.0, 2.0 / 3.0)) + egui::vec2(-0.35, 0.25);
                    wall.set_warp_point(9, bulge);
                    wall.feather = 0.04;
                }
                self.show.focus = Focus::Surface(1);
                self.show.tab = Tab::Surfaces;
            }
            Some("group") => {
                self.show.focus = self
                    .show
                    .groups
                    .iter()
                    .position(|g| g.kind.is_none())
                    .map_or(Focus::Fixtures, Focus::Group);
                self.show.tab = Tab::Groups;
            }
            Some("spots") => {
                self.show.select_group(0);
                self.show.tab = Tab::Spots;
            }
            _ => {
                self.show.select_group(1);
                self.show.tab = Tab::Washes;
            }
        }
    }

    fn run(&mut self, action: Action) {
        let show = &mut self.show;
        match action {
            Action::LaunchScene(scene) => show.launch_scene(scene),
            Action::NextScene => show.go(),
            Action::StoreScene => show.store_scene(),
            Action::UpdateScene => show.update_scene(),
            Action::ToggleCue(cue) => show.toggle_cue(cue),
            Action::ToggleBlackout => show.blackout = !show.blackout,
            Action::SetMode(mode) => show.mode = mode,
            Action::SelectGroup(group) => show.select_group(group),
            Action::SelectAll => {
                show.selection = (0..show.elements.len()).collect();
                show.focus = Focus::Fixtures;
            }
            Action::Release => show.revert_selection(),
            Action::ResetView => self.canvas.reset_view(),
            Action::Help => self.palette.help_open = true,
            Action::AddQuad => surfaces::add_surface(show, "quad"),
            Action::DrawQuad => show.aids.start_pen(model::PenTarget::Quad),
            Action::DrawShape => show.aids.start_pen(model::PenTarget::Shape),
            Action::ToggleOutputCursor => show.aids.on_outputs = !show.aids.on_outputs,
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
        for (key, action) in [
            (Key::B, Action::ToggleBlackout),
            (Key::S, Action::StoreScene),
            (Key::U, Action::UpdateScene),
        ] {
            if ctx.input_mut(|i| i.consume_shortcut(&ctrl(key))) {
                return Some(action);
            }
        }
        if ctx.egui_wants_keyboard_input() || self.palette.open {
            return None;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl(Key::A))) {
            return Some(Action::SelectAll);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::SHIFT, Key::Q))) {
            return Some(Action::DrawQuad);
        }
        if self.show.aids.pen.is_some() {
            // Enter, Backspace and Escape belong to the drawing tool.
            return None;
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
            (Key::P, Action::DrawShape),
            (Key::C, Action::ToggleOutputCursor),
        ];
        if let Some((_, action)) = single.iter().find(|(k, _)| pressed(*k)) {
            return Some(*action);
        }
        if pressed(Key::Delete)
            && let Focus::Surface(index) = self.show.focus
            && self.show.mode == Mode::Edit
        {
            self.show.delete_surface(index);
        }
        if pressed(Key::Escape) && self.show.midi_learn.take().is_none() {
            self.show.focus = Focus::Fixtures;
            self.show.selection.clear();
        }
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
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
            {
                if let Err(e) = svg::import_file(&mut self.show, &path) {
                    eprintln!("import SVG {} : {e}", path.display());
                }
            } else if let Some(media) = media::from_file(&path) {
                self.show.library.push(media);
                self.show.focus = Focus::Media(self.show.library.len() - 1);
                self.show.tab = Tab::Media;
            }
        }
    }

    fn draw_panels(&mut self, ui: &mut egui::Ui) {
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
            .size_range(INSPECTOR_WIDTH..=INSPECTOR_WIDTH * 1.6)
            .frame(frame(theme::BG_PANEL))
            .show(ui, |ui| {
                inspector::inspector(ui, &mut self.show, &self.layers, &mut self.monitors);
            });
        egui::Panel::bottom("bottom")
            .resizable(true)
            .default_size(BOTTOM_HEIGHT)
            .frame(frame(theme::BG_PANEL))
            .show(ui, |ui| {
                panels::bottom_panel(ui, &mut self.show, &mut self.panels);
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
        self.show.now = now;
        let step = self.capture.update(&ctx, now);
        self.apply_capture_step(step);
        self.import_dropped(&ctx);
        self.show.update(now);
        self.layers.update(&ctx, &self.show, &mut self.assets, now);

        let mut actions: Vec<Action> = self.shortcuts(&ctx).into_iter().collect();
        actions.extend(palette::palette(&ctx, &self.show, &mut self.palette));
        palette::help(&ctx, &self.show, &mut self.palette);
        self.draw_panels(ui);
        output_window::show_windows(&ctx, &mut self.show, &self.layers);
        for action in actions {
            self.run(action);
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
