// A release build on Windows is a window application: no console opens
// behind it. Debug builds keep the console for messages while developing.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! softlight — the régie screen, MadMapper model, becoming the real
//! software step by step (see docs/etape-1.md, "La maquette devient le
//! logiciel"). Media play on surfaces; outputs broadcast zones of the
//! canvas; scenes store every setting (geometry stays shared) and can carry
//! a looping timeline; cues play a few settings or an animation on top.
//! Opens the last show at launch (an empty one when there is none); the
//! demonstration show is in the ☰ menu.
//!
//! The window holds two shows. The canvas (`model::Show`, `show`) is what
//! is drawn and played: fixtures on the plan, surfaces, outputs, media,
//! scenes, cues. The real patch (`sl_show::Show`, `patch`) holds fixture
//! types, DMX addresses and where each universe is sent. A canvas fixture
//! drives a patch fixture by its number; `patch_bridge` turns what the
//! canvas gives it into DMX every frame. One show file holds both
//! (`files.rs`).
//!
//! `DesignApp` sits behind one lock, held by the window's shell
//! (`shell.rs`, what eframe calls) while a frame is worked out, and by the
//! playback thread (`playback_thread.rs`) for each of its ticks: when the
//! window is slow, hidden or held by a file dialog, that thread keeps the
//! show playing and its DMX computed every 20 ms (`tick.rs`).
//!
//! One frame (`DesignApp::frame`), on the window's thread, each part timed
//! for the Performances window (`perf.rs`). Before it, without the lock:
//! the screens (every 3 s) and the user's materials folder (every second),
//! asked of the system and read from the disk (`between_frames.rs`), then
//! the wait for the frame slot (the cap on frames per second,
//! `frame_pace.rs`). Then: the blackout key; the review scenario; file
//! shortcuts and dropped files; what the patch says each fixture is
//! (`real_types::sync`, only when the patch changed); what the MIDI
//! controllers sent (`midi.rs`); the canvas' output
//! (`Show::update`); the pictures, on the graphics card
//! (`Layers::update`); the shortcuts (`keys.rs`) and the panels; the
//! actions asked; files (the question, the unsaved mark, the recovery
//! copy); then DMX (`send_dmx`). After it, the output windows: each drawn
//! under the lock and shown without it (`output_window::show_windows`),
//! then `DesignApp::end_frame`. Then, without the lock again: the file
//! dialogs and the disk writes the frame asked for
//! (`deferred.rs`). While nothing is drawn, `DesignApp::hidden_work` does
//! what only the window's thread can (a close asked, the unsaved mark, the
//! recovery copy), every 100 ms. Other threads, which never take the lock:
//! the network and USB watchers (`interfaces.rs`, `discovery.rs`), the DMX
//! output's sending threads (`dmx_output.rs`), and one per playing video
//! (`assets.rs`).

mod ai_bridge;
mod add_fixtures;
mod assets;
mod bank_cells;
mod bar_fit;
mod bars;
mod between_frames;
mod blend_draw;
mod builtin_shaders;
mod camera;
mod camera_ui;
mod canvas;
mod canvas_bar;
mod canvas_draw;
mod canvas_grab;
mod canvas_laser;
mod capture;
mod curve_editor;
mod data_paths;
mod deferred;
mod demo;
mod dialogs;
mod discovery;
mod dmx_output;
mod dmx_routes;
mod document;
mod files;
mod edit_rules;
mod error_report;
mod fine_mesh;
mod fixture_delete;
mod fixture_menu;
mod fixture_models;
mod fixture_palettes;
mod fixtures;
mod frame_pace;
#[cfg(test)]
mod gpu_bench;
mod gpu_choice;
mod gpu_programs;
mod history;
mod inspector;
mod inspector_fixtures;
mod inspector_groups;
mod inspector_inputs;
mod inspector_library;
mod inspector_output;
mod inspector_stage;
mod inspector_surface;
mod inspector_video;
mod interfaces;
mod interfaces_midi;
mod interfaces_pads;
mod interfaces_view;
mod isf;
mod joystick;
mod keys;
mod laser;
mod laser_ui;
mod layers;
mod listen;
mod main_window;
mod material_copies;
mod media;
mod media_grid;
mod media_marks;
mod media_trial;
mod mesh_cache;
mod midi;
mod midi_list;
mod missing_files;
mod model;
mod motion;
mod moved;
#[cfg(test)]
mod off_screen;
mod only_one;
mod output_view;
mod output_warp;
mod output_window;
mod outputs;
mod pads;
mod palette;
mod patch_bridge;
mod patch_view;
mod panels;
mod pen;
mod perf;
mod perf_window;
mod picture_fit;
mod pixel_map;
mod playback_thread;
mod preferences;
mod real_types;
mod render;
mod remote;
mod remote_window;
mod right_click;
mod scenes_ui;
mod session;
mod shell;
mod show_timeline;
mod sidebar;
mod sound;
mod sound_menu;
mod state;
mod surface_draw;
mod tempo_menu;
mod surface_fit_ui;
mod surface_id;
mod surface_points;
mod surfaces;
mod svg;
mod theme;
mod threads;
mod tick;
mod tiles;
mod tiles_ui;
mod timeline;
mod timeline_ui;
mod timecode;
mod timelines_ui;
mod video_convert;
mod video_play;
mod video_settings;
mod warp;
mod widgets;

use std::path::PathBuf;

use crate::assets::Assets;
use crate::canvas::CanvasState;
use crate::layers::Layers;
use crate::model::{Focus, Show, Tab, View};
use crate::palette::{Action, PaletteState};
use crate::panels::PanelState;
use crate::sidebar::SidebarState;

/// The frame of the main window's panels. No fill: the window is cleared
/// with the panels' colour (`clear_color`), so they are not painted twice
/// (a whole layer of pixels each frame, which a weak graphics card feels).
fn panel_frame() -> egui::Frame {
    egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8))
}

/// What was found around the computer, read once per frame for the status
/// bar and the Interfaces view.
struct Around<'a> {
    /// The last listing of network cards and USB devices.
    watched: &'a interfaces::Watched,
    /// Art-Net nodes heard from recently.
    nodes: &'a [discovery::Node],
    /// Why nodes cannot be searched for right now, if they cannot.
    discovery_error: Option<&'a str>,
    /// The DMX output's network part.
    dmx_status: &'a dmx_output::Status,
}

/// The sidebar's first width, in points (it can be resized).
const SIDEBAR_WIDTH: f32 = 290.0;
/// The inspector's width, in points: at least this, at most 1.6 times it.
const INSPECTOR_WIDTH: f32 = 340.0;
/// The bottom panel's first height, in points (it can be resized).
const BOTTOM_HEIGHT: f32 = 300.0;
/// Default cap on frames per second: smooth for a projector, light on the machine.
const DEFAULT_FPS: u32 = 60;

/// The whole program's state, behind the shell's lock (`shell.rs`): used
/// by the window's thread for its frames, and by the playback thread for
/// its ticks (the show, the patch and the DMX output only).
struct DesignApp {
    /// The canvas: what is drawn and played (`model::Show`).
    show: Show,
    /// The plan's view: zoom, pan, the drag in progress.
    canvas: CanvasState,
    /// The command palette and help sheet.
    palette: PaletteState,
    sidebar: SidebarState,
    /// The bottom panel: which panel it shows.
    panels: PanelState,
    /// Images and video players for the surfaces (`assets.rs`).
    assets: Assets,
    /// Pictures computed on the graphics card each frame (`layers.rs`).
    layers: Layers,
    /// Time between two frames in milliseconds, smoothed: the status bar's
    /// frames per second.
    frame_ms: f32,
    /// The review picture (`SOFTLIGHT_APERCU`); does nothing unless asked.
    capture: capture::Capture,
    /// Displays connected, to send outputs to.
    monitors: Vec<output_window::Monitor>,
    /// When the displays were last listed (screens come and go): they are
    /// listed again without the lock (`between_frames.rs`).
    monitors_checked: std::time::Instant,
    /// The show file: opening, saving, recovery copy.
    files: files::Files,
    /// Network cards, Art-Net nodes and USB boxes, watched in the background.
    interfaces: interfaces::Interfaces,
    /// The MIDI controllers, their ports followed in the background.
    midi: midi::Midi,
    /// The gamepads, read in the background.
    pads: pads::Pads,
    /// The phone remote, its web server in the background.
    remote: remote::Remote,
    /// The « Télécommande » window.
    remote_view: remote_window::RemoteView,
    /// « Source du tempo »: the tempo heard in the sound, listened to in
    /// the background.
    listen: listen::Listen,
    /// The videos' sound, played in the background.
    sound: sound::Sound,
    /// The timecodes received, that a big timeline may follow.
    timecode: timecode::Timecodes,
    /// The real patch: fixture types, fixtures, addresses, destinations.
    patch: sl_show::Show,
    /// The DMX output: off at launch and whenever another show is put in
    /// place; switched from the top bar or the Interfaces view.
    dmx: dmx_output::DmxOutput,
    /// What the DMX monitor shows: the frames last computed.
    frames: sl_engine::Frames,
    /// What making the DMX works out at each tick, to reuse its memory.
    buffers: patch_bridge::Buffers,
    /// The patch view's state (selection, add dialog).
    patch_view: patch_view::PatchViewState,
    /// Undo and redo for the whole show (`history.rs`).
    history: history::History,
    /// HAP copies of videos being made (`video_convert`).
    conversions: video_convert::Conversions,
    /// Cap on frames per second, to spare the CPU and graphics card (set in
    /// the status bar; `None`: no cap).
    fps_limit: Option<u32>,
    /// When the user's materials folder was last checked for changes, in
    /// seconds of egui's clock (read without the lock too,
    /// `between_frames.rs`).
    last_reload: f64,
    /// When the last frame started, in seconds of egui's clock.
    last_frame: f64,
    /// The real time of that start: with `last_frame`, where the show's
    /// clock carries on from between two frames (`DesignApp::clock`).
    /// `None` until the first frame: nobody plays the show before it.
    frame_start: Option<std::time::Instant>,
    /// Each part of the last frames' times, for the Performances window.
    timings: perf::Timings,
    /// When the show was last played and its DMX computed, and by whom
    /// (`tick.rs`): read by the playback thread and the Performances window.
    ticks: perf::TickLog,
    /// The playback thread runs (set by the shell once it has started).
    /// Without it the window plays the show alone, hidden or not.
    thread_playing: bool,
    /// File dialogs and disk writes asked during the frame, done by the
    /// shell once the lock is released (`deferred.rs`).
    deferred: Vec<deferred::Deferred>,
    /// The Performances window (`perf_window`).
    perf_view: perf_window::PerfView,
    /// A frame ran since the last `hidden_work`: the window is drawn, so
    /// `hidden_work` has nothing to do.
    drawn: bool,
    /// The window has been fitted to its screen (`main_window`).
    fitted: bool,
    /// What the graphics card softlight draws with makes it start with
    /// (`gpu_choice::start_settings`): the picture quality of every show
    /// put in place, the first frame cap, the status bar's warning.
    start: gpu_choice::StartSettings,
    /// Whether softlight is the program in front, and held back when not
    /// (`frame_pace::Standing`).
    standing: frame_pace::Standing,
    /// The AI bridge (« Autoriser l'IA » in the ☰ menu, off at launch):
    /// its orders are carried out by `serve_ai` (`ai_bridge.rs`).
    ai: ai_bridge::Bridge,
}

/// Pace of the work done while nothing is drawn (the window minimized or
/// covered): files only, the playback thread plays the show.
const HIDDEN_STEP: std::time::Duration = std::time::Duration::from_millis(100);

/// The show softlight starts on, before the last one is opened: an empty
/// one, or the demonstration show for a review picture, at the picture
/// `quality` that suits the graphics card.
fn first_show(capture: &capture::Capture, quality: render::Quality) -> Show {
    // The review pictures play their scenario on the demonstration show.
    let mut show = if capture.active() && !capture.wants_empty() { Show::demo(data_paths::samples(), data_paths::materials()) } else { Show::empty(data_paths::materials()) };
    // Test hook: opens the first output in a window on this screen, or
    // the first few (`SOFTLIGHT_TEST_SORTIE=3`).
    if let Some(asked) = std::env::var_os("SOFTLIGHT_TEST_SORTIE") {
        let count = asked.to_str().and_then(|text| text.trim().parse::<usize>().ok()).unwrap_or(1);
        for output in show.outputs.iter_mut().take(count) {
            output.destination = outputs::Destination::Window;
        }
        show.aids.on_outputs = true;
        show.video_on = true;
    }
    show.render_quality = quality;
    show
}

impl DesignApp {
    /// At launch: an empty show (the demonstration show for a review
    /// picture), the screens, the background watchers, then the last show
    /// and any recovery copy (`open_at_launch`).
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let capture = capture::Capture::from_env();
        // The processor drawing alone (no driver for the real card):
        // lighter pictures and a lower cap to start with.
        let card = cc.wgpu_render_state.as_ref().map_or(eframe::wgpu::DeviceType::Other, |state| state.adapter.get_info().device_type);
        // The programs of « Produit » and « Écran », for every window.
        if let Some(state) = cc.wgpu_render_state.as_ref() {
            blend_draw::install(&cc.egui_ctx, state);
        }
        let start = gpu_choice::start_settings(card);
        let show = first_show(&capture, start.quality);
        let review = capture.active();
        let mut app = Self::around(show, capture, start);
        // Before the first frame: `draw_panels` saves the show's guest
        // settings as the preferences, so the show of the launch must hold
        // them already, even when no last show opens (none, unreadable, or
        // waiting for the recovery question).
        app.show.take_guest_preferences(app.files.guest_mode(), app.files.guest_delay());
        app.show.media_marks = app.files.media_marks().clone();
        // A review picture never touches the user's shows, and closes by
        // itself without the unsaved-changes question.
        if review {
            app.files.for_review();
        } else {
            app.open_at_launch();
            // Last, so that its line is the one that stays.
            app.files.watch_for_another();
        }
        app
    }

    /// The application around its first show, as softlight starts: nothing
    /// drawn, played or sent yet, the screens listed (the system is asked
    /// here, before any other thread shares the state), the background
    /// watchers started.
    fn around(mut show: Show, capture: capture::Capture, start: gpu_choice::StartSettings) -> Self {
        let monitors = output_window::monitors();
        let patch = sl_show::Show::new();
        let files = files::Files::new(&show, &patch, &monitors);
        let history = history::History::new(&mut show, &patch, &monitors);
        // A review picture never takes the controllers from other programs.
        let midi = if capture.active() { midi::Midi::without_devices() } else { midi::Midi::start() };
        let pads = if capture.active() { pads::Pads::without_devices() } else { pads::Pads::start() };
        let remote = if capture.active() { remote::Remote::default() } else { remote::Remote::start(files.remote(), files.phones()) };
        let listen = if capture.active() { listen::Listen::without_devices() } else { listen::Listen::start(files.tempo_source().clone()) };
        let sound = sound::Sound::start(if capture.active() { sound::Choice::default() } else { files.sound().clone() });
        let interfaces = interfaces::Interfaces::start();
        let timecode = timecode::Timecodes::new(files.timecode_input().clone(), interfaces.timecodes());
        Self {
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
            interfaces,
            midi,
            pads,
            remote,
            remote_view: remote_window::RemoteView::default(),
            listen,
            sound,
            timecode,
            patch,
            dmx: dmx_output::DmxOutput::default(),
            frames: sl_engine::Frames::default(),
            buffers: patch_bridge::Buffers::default(),
            conversions: video_convert::Conversions::default(),
            patch_view: patch_view::PatchViewState::default(),
            history,
            fps_limit: start.fps_limit,
            last_reload: 0.0,
            last_frame: 0.0,
            frame_start: None,
            timings: perf::Timings::default(),
            ticks: perf::TickLog::default(),
            thread_playing: false,
            deferred: Vec::new(),
            perf_view: perf_window::PerfView::default(),
            drawn: true,
            fitted: false,
            start,
            standing: frame_pace::Standing::default(),
            ai: ai_bridge::Bridge::default(),
        }
    }

    /// Puts another show in place, forgetting the pictures computed for the
    /// previous one (freed on the graphics card at the next frame; the
    /// compiled shaders are kept) and stopping its video players. The DMX
    /// output is switched off first, which waits for the light cut.
    fn replace_show(&mut self, show: Show, patch: sl_show::Show) {
        // The output stops (light cut, heads in place): the new show is
        // sent only once the user switches it on again.
        self.dmx.stop();
        self.show = show;
        // Le mode invité et son délai sont des réglages de cet ordinateur,
        // pas du show : on les recopie des préférences à chaque ouverture
        // ou changement de show (au lancement : `new`).
        self.show.take_guest_preferences(self.files.guest_mode(), self.files.guest_delay());
        self.show.media_marks = self.files.media_marks().clone();
        // No show file holds the picture quality: each starts with what
        // suits the card (« Légère » when the processor draws alone).
        self.show.render_quality = self.start.quality;
        self.patch = patch;
        self.patch_view = patch_view::PatchViewState::default();
        self.canvas = CanvasState::default();
        self.sidebar = SidebarState::default();
        self.panels = PanelState::default();
        self.assets = Assets::default();
        self.layers.forget_show();
        self.midi.show_replaced();
        self.pads.show_replaced();
        self.remote.show_replaced();
        self.conversions.forget_show();
        // Opening a show is not a step: its history starts here.
        self.new_history();
    }

    /// Carries out an action asked by a shortcut or the palette. In Live
    /// mode, those that change the layout are refused. `ctx`: where an SVG
    /// import or export leaves its request (its dialog opens once the
    /// frame is drawn, `deferred.rs`, which refuses both in Live and says
    /// so in the status bar).
    fn run(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Undo => return self.undo_or_redo(ctx, history::Way::Undo),
            Action::Redo => return self.undo_or_redo(ctx, history::Way::Redo),
            Action::ToggleDmx => return self.toggle_dmx(),
            _ => {}
        }
        let show = &mut self.show;
        let changes_layout = matches!(action, Action::AddQuad | Action::DrawQuad | Action::DrawShape);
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
            Action::StartTimeline(index) => show.start_timeline(index, 0.0),
            Action::PlayTimeline => show.play_or_pause(),
            Action::StopTimeline => show.stop_timeline(),
            Action::Tap => show.tap(show.now),
            Action::ToggleBlackout => show.blackout = !show.blackout,
            Action::ToggleVideo => show.video_on = !show.video_on,
            Action::CutLasers => show.cut_lasers(),
            Action::SetMode(mode) => show.mode = mode,
            Action::SelectGroup(group) => show.select_group(group),
            Action::SelectModel(fixture) => {
                if let Some(model) = fixture_models::same_model(show, fixture) {
                    show.selection = model.members.into_iter().collect();
                    show.focus = Focus::Fixtures;
                }
            }
            Action::SelectAll => {
                show.selection = (0..show.elements.len()).collect();
                show.focus = Focus::Fixtures;
            }
            Action::Release => show.revert_selection(),
            Action::Deselect => {
                show.focus = Focus::Fixtures;
                show.selection.clear();
            }
            Action::ShowAll => self.canvas.show_all(),
            Action::Help => self.palette.help_open = true,
            Action::Performances => self.perf_view.open = true,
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
            Action::ImportSvg => svg::import_with_dialog(ctx),
            Action::ExportSvg => svg::export_with_dialog(ctx),
            Action::Output(action) => outputs::ops::run(ctx, show, action),
            Action::DeleteFixtures => fixture_delete::request(ctx, show.selection.iter().copied()),
            // Answered above.
            Action::Undo | Action::Redo | Action::ToggleDmx => {}
        }
    }

    /// Files dropped on the window: a show file opens (asking first about
    /// unsaved changes; the rest of the drop is ignored), images and videos
    /// join the library; in Edit mode, SVG files become surfaces and sound
    /// files big timelines, one each.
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
                self.open_picked(ctx, path);
                return;
            }
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
            {
                if !self.show.layout_editable() {
                    continue;
                }
                let (text, error) = svg::import_file(&mut self.show, &path);
                self.files.tell(text, error);
            } else if let Some(media) = media::from_file(&path) {
                self.show.library.push(media);
                self.show.focus = Focus::Media(self.show.library.len() - 1);
                self.show.tab = Tab::Media;
            } else if timelines_ui::songs::is_sound(&path) && self.show.layout_editable() {
                self.panels.timelines.songs.dropped(path);
                self.panels.current = panels::BottomPanel::Timelines;
            }
        }
    }

    /// Every panel of the main window, then what their buttons asked.
    fn draw_panels(&mut self, ui: &mut egui::Ui) {
        let file_action = self.top_panel(ui);
        let (watched, nodes, discovery_error) = (self.interfaces.watched(), self.interfaces.nodes(), self.interfaces.discovery_error());
        let dmx_status = self.dmx.status();
        let links = self.links(&watched, nodes.len(), discovery_error.is_some(), &dmx_status);
        self.side_panels(ui, &links);
        let around = Around { watched: &watched, nodes: &nodes, discovery_error: discovery_error.as_deref(), dmx_status: &dmx_status };
        let dmx_action = self.central_view(ui, &around);
        // Live locks the patch: a request then opens nothing.
        if let Some(kind) = add_fixtures::take_request(ui.ctx()).filter(|_| self.show.patch_editable()) {
            self.patch_view.add = Some(add_fixtures::AddDialog::new(&self.patch, kind));
        }
        self.follow_conversions(ui.ctx());
        if let Some(message) = add_fixtures::add_dialog(ui.ctx(), &mut self.patch_view.add, &mut self.show, &mut self.patch) {
            self.patch_view.message = Some(message);
        }
        match file_action {
            Some(bars::BarAction::File(action)) => {
                let ctx = ui.ctx().clone();
                self.file_action(&ctx, action);
            }
            Some(bars::BarAction::ToggleDmx) => self.toggle_dmx(),
            Some(bars::BarAction::Undo) => self.undo_or_redo(ui.ctx(), history::Way::Undo),
            Some(bars::BarAction::Redo) => self.undo_or_redo(ui.ctx(), history::Way::Redo),
            Some(bars::BarAction::AskBeforeDeleting(ask)) => self.files.ask_before_deleting(ask),
            Some(bars::BarAction::Remote) => self.remote_view.open = true,
            Some(bars::BarAction::AllowAi(allowed)) => {
                if let Err(why) = self.ai.allow(allowed) {
                    self.files.tell(why, true);
                }
            }
            None => {}
        }
        match dmx_action {
            Some(dmx_routes::DmxAction::Toggle) => self.toggle_dmx(),
            Some(dmx_routes::DmxAction::RestartNetwork) => self.dmx.restart_network(self.patch.outputs()),
            None => {}
        }
    }

    /// « Supprimer » for fixtures, asked by any view (`fixture_delete`):
    /// the question, the deletion, the status bar's line.
    fn serve_delete(&mut self, ctx: &egui::Context) {
        let served = fixture_delete::serve(ctx, &mut self.show, &mut self.patch, self.files.asks_before_deleting());
        if served.stop_asking {
            self.files.ask_before_deleting(false);
        }
        if served.deleted {
            // A controller's Flash, the menus remember fixtures by number.
            self.midi.show_replaced();
            self.pads.show_replaced();
            self.forget_numbers();
        }
        if let Some((text, error)) = served.message {
            self.files.tell(text, error);
        }
        // Les réglages invité sont des préférences de cet ordinateur :
        // les sauver dès qu'ils changent dans le menu du tempo.
        self.files.set_guest_mode(self.show.guest_mode);
        self.files.set_guest_delay(self.show.guest_auto_resume_seconds);
        // So are the favourite media and the last ones played.
        self.files.remember_media_marks(&self.show.media_marks);
    }

    /// The top bar: file menu, tabs, Vidéo, DMX, blackout. Returns what it
    /// asked for.
    fn top_panel(&mut self, ui: &mut egui::Ui) -> Option<bars::BarAction> {
        let dmx = match (self.dmx.is_on(), self.dmx.is_healthy()) {
            (false, _) => bars::DmxState::Off,
            (true, true) => bars::DmxState::Sending,
            (true, false) => bars::DmxState::Failed,
        };
        let steps = bars::Steps { undo: self.history.next_undo(), redo: self.history.next_redo(), ask_before_deleting: self.files.asks_before_deleting(), ai_allowed: self.ai.allowed(), remote_on: self.remote.is_on() };
        egui::Panel::top("top")
            .exact_size(bars::top_bar_height(ui.ctx()))
            .frame(panel_frame())
            .show(ui, |ui| bars::top_bar(ui, &mut self.show, (&mut self.listen, &mut self.sound), &mut self.palette.open, dmx, steps))
            .inner
    }

    /// The status bar, the sidebar, the inspector and the bottom panel.
    fn side_panels(&mut self, ui: &mut egui::Ui, links: &bars::Links) {
        for (text, error) in self.midi.take_messages().into_iter().chain(self.pads.take_messages()).chain(self.remote.take_messages()) {
            self.files.tell(text, error);
        }
        egui::Panel::bottom("status").exact_size(28.0).frame(panel_frame().inner_margin(egui::Margin::symmetric(12, 4))).show(ui, |ui| {
            let (text, color) = self.files.status();
            self.perf_view.open |= bars::status_bar(ui, &self.show, self.fps(), &mut self.fps_limit, (&text, color), links);
        });
        egui::Panel::left("sidebar").resizable(true).default_size(SIDEBAR_WIDTH).frame(panel_frame()).show(ui, |ui| {
            sidebar::side_bar(ui, &mut self.show, &mut self.sidebar, &self.layers);
        });
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(INSPECTOR_WIDTH)
            .size_range(INSPECTOR_WIDTH..=INSPECTOR_WIDTH * 1.6)
            .frame(panel_frame())
            .show(ui, |ui| {
                inspector::inspector(ui, &mut self.show, &self.layers, &self.monitors);
            });
        egui::Panel::bottom("bottom").resizable(true).default_size(BOTTOM_HEIGHT).frame(panel_frame()).show(ui, |ui| {
            self.panels.timelines.songs.hear(self.sound.song_trouble(&self.show));
            self.panels.timelines.timecode.see(&self.timecode, &self.listen.devices.inputs);
            panels::bottom_panel(ui, &mut self.show, &mut self.panels, &self.frames);
            self.follow_timecode_choice();
        });
    }

    /// What the timelines' panel asked about the sound input a timecode
    /// comes by: a preference of this computer.
    fn follow_timecode_choice(&mut self) {
        let view = &mut self.panels.timelines.timecode;
        if std::mem::take(&mut view.list_inputs) {
            self.listen.ask_devices();
        }
        if let Some(device) = view.chosen.take() {
            self.files.remember_timecode_input(&device);
            self.timecode.choose(device);
        }
    }

    /// The canvas, the patch or the Interfaces view. Returns what the DMX
    /// output's buttons of the Interfaces view asked, if anything.
    fn central_view(&mut self, ui: &mut egui::Ui, around: &Around<'_>) -> Option<dmx_routes::DmxAction> {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG_CANVAS))
            .show(ui, |ui| match self.show.view {
                View::Canvas => {
                    canvas::canvas(ui, &mut self.show, &mut self.canvas, &self.layers);
                    None
                }
                View::Patch => {
                    patch_view::patch_view(ui, &self.show, &mut self.patch, &mut self.patch_view);
                    None
                }
                View::Outputs => {
                    // Built only here: one line per box, while the view is open.
                    let usb_lines = self.dmx.usb_lines();
                    let seen = interfaces_view::Seen { monitors: &self.monitors, watched: around.watched, nodes: around.nodes, discovery_error: around.discovery_error, usb_lines: &usb_lines, midi: &self.midi, pads: &self.pads };
                    let dmx = interfaces_view::DmxSeen { status: around.dmx_status, on: self.dmx.is_on(), network_down: self.dmx.network_down(), usb_error: self.dmx.usb_error() };
                    interfaces_view::interfaces(ui, &mut self.show, &seen, &mut self.patch, dmx)
                }
            })
            .inner
    }

    /// What the status bar shows of the output and the equipment around.
    /// Cheap: called every frame.
    fn links(&self, watched: &interfaces::Watched, nodes: usize, discovery_error: bool, dmx_status: &dmx_output::Status) -> bars::Links {
        let boxes = watched.usb.as_ref().map(|l| l.boxes.as_slice()).unwrap_or_default();
        bars::Links {
            dmx: bars::DmxLink::of(self.dmx.is_on(), self.dmx.is_healthy(), dmx_status),
            nodes,
            discovery_error,
            usb_boxes: boxes.iter().filter(|b| b.recognised.alternatives.is_empty()).count(),
            maybe_boxes: boxes.iter().filter(|b| !b.recognised.alternatives.is_empty()).count(),
            usb_waiting: self.dmx.usb_waiting(),
            card_warning: self.start.warning,
            slowed_behind: self.standing.slowed,
            ai: self.ai.status(),
        }
    }

    /// The frame's work before anything is drawn: the blackout key, the
    /// window's fit, the review scenario, file shortcuts and drops, the
    /// patch's mirror, the show's output (`now`, on its clock, is the
    /// instant `at`) and its sound, then the pictures on the graphics card. (The screens and the user's materials were looked up
    /// just before the frame, without the lock: `between_frames.rs`.)
    fn prepare_frame(&mut self, ctx: &egui::Context, frame: &eframe::Frame, (now, at): (f64, std::time::Instant)) {
        // Safety first: before any field or question can take the keys,
        // and to the output at once, before the frame's long work.
        keys::safety_shortcuts(ctx, &mut self.show);
        self.dmx.set_blackout(self.show.blackout);
        // A press begins a gesture: what is pending is a step of its own.
        self.history_before(ctx);
        if !self.fitted {
            self.fitted = main_window::fit_to_screen(ctx);
        }
        let step = self.capture.update(ctx, now);
        if !self.capture.wants_empty() {
            self.apply_capture_step(step);
        }
        self.file_shortcuts(ctx);
        if !self.files.asking() {
            self.import_dropped(ctx);
        }
        // The mirror of the patch, before anything reads it this frame.
        real_types::sync(&mut self.show, &self.patch);
        self.midi.input(&mut self.show, now);
        self.pads.input(&mut self.show, now);
        self.remote.input(&mut self.show, now);
        self.listen.input(&mut self.show, now, std::time::Instant::now());
        self.timecode.input(&mut self.show, self.midi.take_timecodes(), at);
        self.show.update(now);
        self.sound.follow(&self.show, at);
        self.timings.lap(perf::Part::Prepare);
        if let Some(render_state) = frame.wgpu_render_state() {
            self.assets.videos.set_card(self.files.card_videos());
            self.layers.update(render_state, &self.show, &mut self.assets, now);
        }
        for (text, bad) in self.assets.cameras.news() {
            files::notify(ctx, text, bad);
        }
        // What is known of the videos, for their playheads.
        self.assets.videos.learn_library(&self.show.library);
        for (path, clip) in self.assets.videos.learnt() {
            self.show.videos.note_clip(&path, clip);
        }
        self.timings.lap(perf::Part::Pictures);
    }
}

impl DesignApp {
    /// One frame of the main window: everything it shows and, at its end,
    /// one tick of the DMX. Called by the shell with the lock held, after
    /// the cap's wait (`waited`, taken without the lock). The output
    /// windows come next (`output_window::show_windows`, which the shell
    /// calls without the lock), then `end_frame`.
    fn frame(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame, waited: std::time::Duration) {
        let ctx = ui.ctx().clone();
        let at = std::time::Instant::now();
        let now = self.clock(at);
        self.timings.begin(waited, now);
        self.prepare_frame(&ctx, frame, (now, at));

        // While a question is on screen, only its answer acts.
        let asking = self.files.asking() || fixture_delete::asking(&ctx) || tiles_ui::asking(&ctx) || laser_ui::asking(&ctx);
        let mut actions: Vec<Action> = if asking { Vec::new() } else { self.shortcuts(&ctx).into_iter().collect() };
        actions.extend(palette::palette(&ctx, &self.show, &mut self.palette));
        palette::help(&ctx, &self.show, &mut self.palette);
        media_grid::media_grid(&ctx, &mut self.show, &self.layers);
        self.draw_panels(ui);
        // Une cue tenue à la souris s'arrête au relâché, même quand sa carte
        // n'est plus affichée (onglet changé pendant l'appui).
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.show.release_mouse_cues();
        }
        self.performances(&ctx, frame);
        self.remote_window(&ctx);
        self.timings.lap(perf::Part::Panels);
        if !asking {
            for action in actions {
                self.run(&ctx, action);
            }
        }
        // « Supprimer » asked by a menu, a key or the palette this frame:
        // served before the history looks, so it is one step at once.
        self.serve_delete(&ctx);
        // A gesture over is a step of the undo history.
        self.history_after(&ctx);
        self.follow_files(&ctx);
        // A new « Source du tempo » is a preference of this computer.
        self.files.remember_tempo_source(&self.listen.choice);
        // So is the sound's; its volume once the slider is let go.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.files.remember_sound(self.sound.choice());
        }
        self.collect_asked(&ctx);
        self.send_dmx();
        self.timings.lap(perf::Part::FilesDmx);
        self.drawn = true;
    }

    /// The frame is over: the output windows have been drawn and shown
    /// (their time is noted), and `locked` is how long the frame held the
    /// lock in all, as the shell measured it. Called by the shell with the
    /// lock held.
    fn end_frame(&mut self, ctx: &egui::Context, frame: &eframe::Frame, locked: std::time::Duration) {
        self.timings.lap(perf::Part::Outputs);
        self.timings.end(frame.info().cpu_usage, locked);
        self.write_perf_log(ctx, frame);
    }

    /// Called by the shell before every frame, and alone while nothing is
    /// drawn (the main window minimized or fully covered, no output window
    /// on screen). Alone, it does what only the window's thread can while
    /// the playback thread plays the show: a close still waits for the
    /// unsaved-changes question, the unsaved mark and the recovery copy are
    /// kept, idle video players stop. Before a frame, it does nothing.
    fn hidden_work(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.drawn) {
            return;
        }
        if !self.thread_playing {
            // No playback thread (the system refused one): the window
            // plays the show itself, as often as that thread would.
            self.tick(std::time::Instant::now(), perf::Ticker::Window);
        }
        // Nothing asks for pictures while hidden: video players stop after
        // a pause instead of decoding for nobody.
        self.assets.retire_idle(self.show.now);
        // A review run whose windows are all minimized draws no frame: it
        // could neither write what it was asked nor end.
        if self.capture.overdue_while_hidden(self.show.now) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let asked_before = self.files.asking();
        self.follow_close_request(ctx);
        if !asked_before && self.files.asking() {
            // The question is drawn once the window shows: bring it back.
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        self.check_file_state(ctx);
        ctx.request_repaint_after(if self.thread_playing { HIDDEN_STEP } else { playback_thread::STEP });
    }

    /// softlight ends (the playback thread is already stopped).
    fn exit(&mut self) {
        // Light cut, moving heads left in place, before the window goes.
        self.dmx.stop();
        // Ended without the close question (⌘Q, logout): changes kept.
        self.keep_changes_on_exit();
    }
}

/// Opens the main window (`shell::run`); from then on eframe calls the
/// shell. A start that fails (no graphics card found, no window) is said
/// in a message box and written to the errors file (`error_report.rs`): a
/// release build has no console to print it on.
fn main() -> std::process::ExitCode {
    error_report::watch_panics();
    match shell::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            // A review run ends by itself: nobody is there to close a box.
            let review = capture::Capture::from_env().active();
            error_report::fatal(&e, !review);
            std::process::ExitCode::FAILURE
        }
    }
}
