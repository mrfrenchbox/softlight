//! The main window's panels, drawn every frame by `DesignApp::frame`
//! (`main.rs`), on the window's thread, under the application's lock: the
//! top bar (`bars.rs`), the status bar, the sidebar, the inspector, the
//! bottom panel and the central view (canvas, patch or Interfaces), then
//! what their buttons asked (`draw_panels`); and « Supprimer » for
//! fixtures, asked by any view (`serve_delete`).

use crate::model::View;
use crate::{add_fixtures, bars, canvas, discovery, dmx_output, dmx_routes, fixture_delete, history, inspector, interfaces, interfaces_view, panels, patch_view, sidebar, theme};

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

impl crate::DesignApp {
    /// Every panel of the main window, then what their buttons asked.
    pub fn draw_panels(&mut self, ui: &mut egui::Ui) {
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
        if let Some(message) = add_fixtures::add_dialog(ui.ctx(), &mut self.patch_view.add, &mut self.show, &mut self.patch, &mut self.panels.fixtures.library) {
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
            Some(bars::BarAction::Osc) => self.osc_view.open = true,
            Some(bars::BarAction::Feedback) => self.feedback.open = true,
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
    pub fn serve_delete(&mut self, ctx: &egui::Context) {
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
        let steps = bars::Steps { undo: self.history.next_undo(), redo: self.history.next_redo(), ask_before_deleting: self.files.asks_before_deleting(), ai_allowed: self.ai.allowed(), remote_on: self.remote.is_on(), osc_on: self.osc.is_on() };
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
                // What is pinned is this computer's: a right-click that
                // changed it is kept at once (`inspector_fixtures/pins.rs`).
                let mut pins = self.files.pins().clone();
                inspector::inspector(ui, &mut self.show, &mut self.patch, &mut pins, &self.layers, &self.monitors);
                self.files.remember_pins(&pins);
            });
        egui::Panel::bottom("bottom").resizable(true).default_size(BOTTOM_HEIGHT).frame(panel_frame()).show(ui, |ui| {
            self.panels.timelines.songs.hear(self.sound.song_trouble(&self.show));
            self.panels.timelines.timecode.see(&self.timecode, &self.listen.devices.inputs);
            let mut around = crate::fixture_editor::Around { patch: &mut self.patch, dmx_on: self.dmx.is_on() };
            panels::bottom_panel(ui, &mut self.show, &mut self.panels, &self.frames, &mut around);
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
                    patch_view::patch_view(ui, &mut self.show, &mut self.patch, &mut self.patch_view);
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
}
