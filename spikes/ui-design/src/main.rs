//! Spike 2b — ergonomic mock-up of the régie screen.
//!
//! Not connected to any hardware: a demo festival rig animated in memory.
//! It shows the layout, the minimal dark style and the interactions the
//! real software will offer (selection, grid launching, MIDI learn,
//! drag and drop, shortcuts, command palette, help).

mod bars;
mod canvas;
mod canvas_draw;
mod capture;
mod grid;
mod inspector;
mod model;
mod palette;
mod sidebar;
mod theme;
mod widgets;

use egui::{Key, KeyboardShortcut, Modifiers};

use crate::canvas::CanvasState;
use crate::inspector::InspectorState;
use crate::model::{Mode, Show, View};
use crate::palette::{Action, PaletteState};

/// Panel sizes, in points.
const SIDEBAR_WIDTH: f32 = 250.0;
const INSPECTOR_WIDTH: f32 = 330.0;
const GRID_HEIGHT: f32 = 300.0;

struct DesignApp {
    show: Show,
    canvas: CanvasState,
    inspector: InspectorState,
    palette: PaletteState,
    search: String,
    frame_ms: f32,
    capture: capture::Capture,
}

impl DesignApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        Self {
            show: Show::demo(),
            canvas: CanvasState::default(),
            inspector: InspectorState::default(),
            palette: PaletteState::default(),
            search: String::new(),
            frame_ms: 16.0,
            capture: capture::Capture::from_env(),
        }
    }

    /// Applies the screenshot scenario: a group selected, a scene playing.
    fn apply_capture_step(&mut self, step: capture::Step, now: f64) {
        if let capture::Step::Script { help, palette } = step {
            self.show.select_group(1);
            self.show.launch_scene(2, now - 2.0);
            self.show
                .midi_map
                .push(("Intensité".to_owned(), "CC 21".to_owned()));
            self.palette.help_open = help;
            self.palette.open = palette;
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
            Action::SelectAll => show.selection = (0..show.elements.len()).collect(),
            Action::Release => show.release_selection(),
            Action::ResetView => self.canvas.reset_view(),
            Action::Help => self.palette.help_open = true,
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
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl(Key::A))) && !ctx.egui_wants_keyboard_input()
        {
            return Some(Action::SelectAll);
        }
        if ctx.egui_wants_keyboard_input() || self.palette.open {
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
        ];
        if let Some((_, action)) = single.iter().find(|(k, _)| pressed(*k)) {
            return Some(*action);
        }
        if pressed(Key::Escape) {
            // Escape undoes the most recent "mode": MIDI learn, then hand-set
            // values, then the selection itself.
            if self.show.midi_learn.take().is_some() {
                return None;
            }
            if self.show.selection_has_manual() {
                return Some(Action::Release);
            }
            self.show.selection.clear();
        }
        None
    }
}

impl eframe::App for DesignApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.frame_ms = self.frame_ms * 0.95 + ctx.input(|i| i.unstable_dt) * 1000.0 * 0.05;
        let step = self.capture.update(&ctx, now);
        self.apply_capture_step(step, now);
        self.show.update_playback(now);

        let mut actions: Vec<Action> = self.shortcuts(&ctx).into_iter().collect();
        actions.extend(palette::palette(&ctx, &self.show, &mut self.palette));
        palette::help(&ctx, &self.show, &mut self.palette);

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
                sidebar::side_bar(ui, &mut self.show, &mut self.search);
            });
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(INSPECTOR_WIDTH)
            .frame(frame(theme::BG_PANEL))
            .show(ui, |ui| {
                inspector::inspector(ui, &mut self.show, &mut self.inspector);
            });
        egui::Panel::bottom("grid")
            .resizable(true)
            .default_size(GRID_HEIGHT)
            .frame(frame(theme::BG_PANEL))
            .show(ui, |ui| {
                grid::grid(ui, &mut self.show);
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG_CANVAS))
            .show(ui, |ui| match self.show.view {
                View::Canvas => canvas::canvas(ui, &mut self.show, &mut self.canvas),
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
            .with_inner_size([1600.0, 940.0])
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
