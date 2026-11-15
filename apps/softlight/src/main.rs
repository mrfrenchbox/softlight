//! softlight — the régie screen, MadMapper model, becoming the real
//! software step by step (see docs/etape-1.md, "La maquette devient le
//! logiciel"). Media play on surfaces; outputs broadcast zones of the
//! canvas; scenes store every setting (geometry stays shared) and can carry
//! a looping timeline; cues play a few settings or an animation on top.
//! Starts on an empty show; the demonstration show is in the ☰ menu.

mod add_fixtures;
mod assets;
mod bars;
mod builtin_shaders;
mod canvas;
mod canvas_draw;
mod canvas_grab;
mod capture;
mod demo;
mod dialogs;
mod discovery;
mod dmx_output;
mod dmx_routes;
mod document;
mod files;
mod edit_rules;
mod fine_mesh;
mod fixtures;
mod gpu_programs;
mod inspector;
mod inspector_fixtures;
mod inspector_groups;
mod inspector_inputs;
mod inspector_library;
mod inspector_output;
mod inspector_surface;
mod interfaces;
mod interfaces_view;
mod isf;
mod layers;
mod media;
mod model;
mod output_view;
mod output_window;
mod outputs;
mod palette;
mod patch_bridge;
mod patch_view;
mod panels;
mod pen;
mod picture_fit;
mod preferences;
mod render;
mod scenes_ui;
mod session;
mod sidebar;
mod state;
mod surface_draw;
mod surface_fit_ui;
mod surfaces;
mod svg;
mod theme;
mod threads;
mod timeline;
mod timeline_ui;
mod usb;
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
/// Default cap on frames per second: smooth for a projector, light on the machine.
const DEFAULT_FPS: u32 = 60;
/// Time between two listings of the screens.
const SCREENS_EVERY: std::time::Duration = std::time::Duration::from_secs(3);
/// Seconds between two checks of the user's materials folder.
const RELOAD_EVERY: f64 = 1.0;
/// Sample media of the demonstration show (videos and images).
const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/demo");
/// The user's own ISF materials and effects, at the top of the project.
const MATERIALS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../materiaux");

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
    /// When the displays were last listed (screens come and go).
    monitors_checked: std::time::Instant,
    /// The show file: opening, saving, recovery copy.
    files: files::Files,
    /// Network cards, Art-Net nodes and USB boxes, watched in the background.
    interfaces: interfaces::Interfaces,
    /// The real patch: fixture types, fixtures, addresses, destinations.
    patch: sl_show::Show,
    /// The DMX output: off at launch, switched on from the top bar.
    dmx: dmx_output::DmxOutput,
    /// What the DMX monitor shows: the frames last computed.
    frames: sl_engine::Frames,
    /// The patch view's state (selection, add dialog).
    patch_view: patch_view::PatchViewState,
    /// Cap on frames per second, to spare the CPU and graphics card.
    fps_limit: Option<u32>,
    /// When the user's materials folder was last checked for changes.
    last_reload: f64,
    /// When the previous frame started.
    last_frame: f64,
    /// Wall-clock start of the previous frame, for the frame cap.
    frame_start: std::time::Instant,
}

impl DesignApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let capture = capture::Capture::from_env();
        // The review pictures play their scenario on the demonstration show.
        let mut show = if capture.active() && !capture.wants_empty() { Show::demo(Path::new(SAMPLES), Path::new(MATERIALS)) } else { Show::empty(Path::new(MATERIALS)) };
        // Test hook: opens the first output in a window on this screen.
        if std::env::var_os("SOFTLIGHT_TEST_SORTIE").is_some()
            && let Some(output) = show.outputs.first_mut()
        {
            output.destination = outputs::Destination::Window;
            show.aids.on_outputs = true;
        }
        let monitors = output_window::monitors();
        let patch = sl_show::Show::new();
        let files = files::Files::new(&show, &patch, &monitors);
        let review = capture.active();
        let mut app = Self {
            show,
            canvas: CanvasState::default(),
            palette: PaletteState::default(),
            sidebar: SidebarState::default(),
            panels: PanelState::default(),
            assets: Assets::default(),
            layers: Layers::default(),
            frame_ms: 16.0,
            capture,
            monitors,
            monitors_checked: std::time::Instant::now(),
            files,
            interfaces: interfaces::Interfaces::start(),
            patch,
            dmx: dmx_output::DmxOutput::default(),
            frames: sl_engine::Frames::default(),
            patch_view: patch_view::PatchViewState::default(),
            fps_limit: Some(DEFAULT_FPS),
            last_reload: 0.0,
            last_frame: 0.0,
            frame_start: std::time::Instant::now(),
        };
        // A review picture never touches the user's shows, and closes by
        // itself without the unsaved-changes question.
        if review {
            app.files.close_without_asking();
        } else {
            app.open_at_launch();
        }
        app
    }

    /// Puts another show in place, forgetting the pictures computed for the
    /// previous one.
    fn replace_show(&mut self, show: Show, patch: sl_show::Show) {
        // The output stops (light cut, heads in place): the new show is
        // sent only once the user switches it on again.
        self.dmx.stop();
        self.show = show;
        self.patch = patch;
        self.patch_view = patch_view::PatchViewState::default();
        self.canvas = CanvasState::default();
        self.sidebar = SidebarState::default();
        self.panels = PanelState::default();
        self.assets = Assets::default();
        self.layers = Layers::default();
    }

    /// Holds the frame back so frames are at least 1/limit apart: the
    /// processor and the graphics card rest in between.
    fn wait_for_frame_slot(&mut self) {
        if let Some(limit) = self.fps_limit {
            let slot = std::time::Duration::from_secs_f64(1.0 / f64::from(limit.max(1)));
            if let Some(rest) = slot.checked_sub(self.frame_start.elapsed()) {
                std::thread::sleep(rest);
            }
        }
        self.frame_start = std::time::Instant::now();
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
            Some("interfaces") => self.show.view = View::Outputs,
            Some("patch") => {
                // Two real wash fixtures and a LED bar, lit by the demo's scene.
                let fixture = |id: u32, ty: usize, channel: u16| sl_show::Fixture {
                    id: sl_show::FixtureId(id),
                    name: format!("Test {id}"),
                    fixture_type: ty,
                    mode: 0,
                    address: Some(sl_show::Address { universe: 1, channel }),
                    position: sl_show::Position::default(),
                };
                let washes = vec![fixture(301, sl_show::builtin::MOVING_HEAD, 1), fixture(302, sl_show::builtin::MOVING_HEAD, 12)];
                if let Err(e) = patch_bridge::add(&mut self.show, &mut self.patch, washes, model::Kind::Wash) {
                    eprintln!("aperçu : {e}");
                }
                if let Err(e) = patch_bridge::add(&mut self.show, &mut self.patch, vec![fixture(401, sl_show::builtin::RGBW, 30)], model::Kind::LedBar) {
                    eprintln!("aperçu : {e}");
                }
                self.show.view = View::Patch;
                self.panels.current = panels::BottomPanel::DmxMonitor;
            }
            Some("fit") => {
                // The central screen shows its fractal whole, with bars.
                if let Some(screen) = self.show.surfaces.get_mut(0) {
                    screen.frame.fit = surfaces::Fit::Contain;
                }
                self.show.focus = Focus::Surface(0);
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
        let changes_layout = matches!(action, Action::AddQuad | Action::DrawQuad | Action::DrawShape | Action::ImportSvg);
        if changes_layout && !show.layout_editable() {
            // Live mode: the layout is locked during the show.
            return;
        }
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
            Action::Deselect => {
                show.focus = Focus::Fixtures;
                show.selection.clear();
            }
            Action::ResetView => self.canvas.reset_view(),
            Action::Help => self.palette.help_open = true,
            Action::AddQuad => surfaces::add_surface(show, "quad"),
            Action::DrawQuad => {
                show.tab = Tab::Surfaces;
                show.aids.start_pen(model::PenTarget::Quad);
            }
            Action::DrawShape => {
                show.tab = Tab::Surfaces;
                show.aids.start_pen(model::PenTarget::Shape);
            }
            Action::ToggleOutputCursor => show.aids.on_outputs = !show.aids.on_outputs,
            Action::ImportSvg => svg::import_with_dialog(show),
            Action::ExportSvg => svg::export_with_dialog(show),
        }
    }

    /// Keyboard shortcuts; single keys are ignored while typing in a field.
    fn shortcuts(&mut self, ctx: &egui::Context) -> Option<Action> {
        let ctrl = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        if ctx.egui_wants_keyboard_input() {
            // Typing in a field: no shortcut, not even with Ctrl.
            return None;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl(Key::K))) {
            self.palette.open = true;
            return None;
        }
        // Ctrl+S saves the show (see `files.rs`); a scene is Ctrl+Alt+S.
        if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, Key::S))) {
            return Some(Action::StoreScene);
        }
        for (key, action) in [(Key::B, Action::ToggleBlackout), (Key::U, Action::UpdateScene)] {
            if ctx.input_mut(|i| i.consume_shortcut(&ctrl(key))) {
                return Some(action);
            }
        }
        if self.palette.open || self.palette.help_open {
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
            && self.show.layout_editable()
            && self.show.surfaces.get(index).is_some_and(|s| !s.locked)
        {
            self.show.delete_surface(index);
        }
        if pressed(Key::Escape) && self.show.midi_learn.take().is_none() {
            return Some(Action::Deselect);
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
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(session::EXTENSION)) {
                self.open_dropped(ctx, path);
                return;
            }
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
            {
                if !self.show.layout_editable() {
                    continue;
                }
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
        let mut file_action = None;
        egui::Panel::top("top")
            .exact_size(48.0)
            .frame(frame(theme::BG_PANEL))
            .show(ui, |ui| {
                let dmx = match (self.dmx.is_on(), self.dmx.is_healthy()) {
                    (false, _) => bars::DmxState::Off,
                    (true, true) => bars::DmxState::Sending,
                    (true, false) => bars::DmxState::Failed,
                };
                file_action = bars::top_bar(ui, &mut self.show, &mut self.palette.open, dmx);
            });
        let (watched, nodes, discovery_error) = (self.interfaces.watched(), self.interfaces.nodes(), self.interfaces.discovery_error());
        let dmx_status = self.dmx.status();
        let mut toggle_dmx = false;
        let links = bars::Links {
            dmx_sending: if let dmx_output::Status::Running { frames_per_second, .. } = dmx_status { Some(frames_per_second) } else { None },
            nodes: nodes.len(),
            discovery_error: discovery_error.is_some(),
            usb_boxes: watched.usb.as_ref().map_or(0, |d| d.iter().filter(|d| matches!(d.kind, usb::Kind::Dmx { .. })).count()),
            maybe_boxes: watched.usb.as_ref().map_or(0, |d| d.iter().filter(|d| d.kind == usb::Kind::MaybeDmx).count()),
        };
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .frame(frame(theme::BG_PANEL).inner_margin(egui::Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                let fps = if self.frame_ms > 0.0 {
                    1000.0 / self.frame_ms
                } else {
                    0.0
                };
                let (text, color) = self.files.status();
                bars::status_bar(ui, &self.show, fps, &mut self.fps_limit, (&text, color), &links);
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
                inspector::inspector(ui, &mut self.show, &self.layers, &self.monitors);
            });
        egui::Panel::bottom("bottom")
            .resizable(true)
            .default_size(BOTTOM_HEIGHT)
            .frame(frame(theme::BG_PANEL))
            .show(ui, |ui| {
                panels::bottom_panel(ui, &mut self.show, &mut self.panels, &self.frames);
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG_CANVAS))
            .show(ui, |ui| match self.show.view {
                View::Canvas => canvas::canvas(ui, &mut self.show, &mut self.canvas, &self.layers),
                View::Patch => patch_view::patch_view(ui, &self.show, &mut self.patch, &mut self.patch_view),
                View::Outputs => {
                    let seen = interfaces_view::Seen { monitors: &self.monitors, watched: &watched, nodes: &nodes, discovery_error: discovery_error.as_deref() };
                    toggle_dmx = interfaces_view::interfaces(ui, &self.show, &seen, &mut self.patch, &dmx_status);
                }
            });
        if let Some(kind) = add_fixtures::take_request(ui.ctx()) {
            self.patch_view.add = Some(add_fixtures::AddDialog::new(&self.patch, kind));
        }
        if let Some(message) = add_fixtures::add_dialog(ui.ctx(), &mut self.patch_view.add, &mut self.show, &mut self.patch) {
            self.patch_view.message = Some(message);
        }
        match file_action {
            Some(bars::BarAction::File(action)) => {
                let ctx = ui.ctx().clone();
                self.file_action(&ctx, action);
            }
            Some(bars::BarAction::ToggleDmx) => self.toggle_dmx(),
            None => {}
        }
        if toggle_dmx {
            self.toggle_dmx();
        }
    }

    /// What the canvas gives every patched fixture, as DMX, to the output
    /// (when it is on) and to the monitor.
    fn send_dmx(&mut self) {
        patch_bridge::sync_addresses(&mut self.show, &self.patch);
        self.frames = patch_bridge::frames(&self.show, &self.patch);
        self.dmx.set_blackout(self.show.blackout);
        if self.dmx.is_on() {
            self.dmx.sync(self.patch.outputs(), self.frames.clone());
        }
    }

    fn toggle_dmx(&mut self) {
        if self.dmx.is_healthy() {
            self.dmx.stop();
        } else {
            // Off, failed to open, or stopped by itself: (re)start.
            self.dmx.start(self.patch.outputs(), self.frames.clone());
        }
    }

    /// Lists the screens again every few seconds: a projector plugged in
    /// or out keeps each output on its own screen, found by name.
    fn follow_screens(&mut self, ctx: &egui::Context) {
        let asked = ctx.data_mut(|d| d.remove_temp::<bool>(output_window::relist_now())).unwrap_or(false);
        if !asked && self.monitors_checked.elapsed() < SCREENS_EVERY {
            return;
        }
        self.monitors_checked = std::time::Instant::now();
        let now = output_window::monitors();
        // An empty list means the system could not answer: keep the last one.
        if !now.is_empty() && now.iter().map(|m| (&m.name, m.width, m.height)).ne(self.monitors.iter().map(|m| (&m.name, m.width, m.height))) {
            output_window::follow_screens(&self.monitors, &now, &mut self.show.outputs);
            self.monitors = now;
        }
    }
}

impl eframe::App for DesignApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.wait_for_frame_slot();
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        // Real time between two frames (not the time spent computing one).
        #[allow(clippy::cast_possible_truncation)] // a frame interval in ms
        let interval = ((now - self.last_frame) * 1000.0) as f32;
        self.last_frame = now;
        self.frame_ms = self.frame_ms * 0.95 + interval.clamp(0.0, 1000.0) * 0.05;
        self.show.now = now;
        let step = self.capture.update(&ctx, now);
        if !self.capture.wants_empty() {
            self.apply_capture_step(step);
        }
        self.file_shortcuts(&ctx);
        if !self.files.asking() {
            self.import_dropped(&ctx);
        }
        self.follow_screens(&ctx);
        self.show.update(now);
        if now - self.last_reload > RELOAD_EVERY {
            self.last_reload = now;
            self.show.reload_user_materials();
        }
        if let Some(render_state) = frame.wgpu_render_state() {
            self.layers.update(render_state, &self.show, &mut self.assets, now);
        }

        // While a question is on screen, only its answer acts.
        let asking = self.files.asking();
        let mut actions: Vec<Action> = if asking { Vec::new() } else { self.shortcuts(&ctx).into_iter().collect() };
        actions.extend(palette::palette(&ctx, &self.show, &mut self.palette));
        palette::help(&ctx, &self.show, &mut self.palette);
        self.draw_panels(ui);
        output_window::show_windows(&ctx, &mut self.show, &self.layers);
        if !asking {
            for action in actions {
                self.run(action);
            }
        }
        self.follow_files(&ctx);
        self.send_dmx();
        match self.fps_limit {
            Some(limit) => ctx.request_repaint_after(std::time::Duration::from_secs_f64(1.0 / f64::from(limit.max(1)))),
            None => ctx.request_repaint(),
        }
    }

    fn on_exit(&mut self) {
        // Light cut, moving heads left in place, before the window goes.
        self.dmx.stop();
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("softlight")
            .with_inner_size([1680.0, 980.0])
            .with_min_inner_size([1100.0, 700.0]),
        renderer: eframe::Renderer::Wgpu,
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "softlight",
        options,
        Box::new(|cc| Ok(Box::new(DesignApp::new(cc)))),
    )
}
