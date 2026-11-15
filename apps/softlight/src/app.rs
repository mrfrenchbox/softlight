//! The application: the show being worked on, the DMX output, node
//! discovery, and the window's frame. Opens the last show at launch with
//! the output off; asks before losing unsaved changes; offers a recovery
//! copy left by an unexpected close.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Key, KeyboardShortcut, Modifiers, ViewportCommand};
use sl_engine::Frames;

use crate::capture::Capture;
use crate::discovery::{Card, Discovery, cards};
use crate::dmx_output::DmxOutput;
use crate::preferences::{Folders, Preferences};
use crate::session::{self, Session};
use crate::theme;
use crate::ui::dialogs::{Answer, Intent, Question};
use crate::ui::{self, Action, Message, Tab, UiState};

/// Frames per second of the window: smooth, and light on the machine.
const FPS: f64 = 60.0;
/// Redraw at least this often, for the output's and nodes' status.
const IDLE_REPAINT: Duration = Duration::from_millis(250);
/// Time between two looks at the network cards.
const CARDS_EVERY: Duration = Duration::from_secs(5);

pub struct App {
    session: Session,
    folders: Folders,
    preferences: Preferences,
    output: DmxOutput,
    discovery: Discovery,
    cards: Vec<Card>,
    cards_checked: Instant,
    state: UiState,
    question: Option<Question>,
    /// The show's frames, recomputed when it changes, for the monitor.
    frames: Frames,
    frames_revision: Option<u64>,
    /// The window may close (questions answered, output dark).
    closing: bool,
    frame_start: Instant,
    title: String,
    capture: Capture,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let folders = Folders::of_this_computer();
        let preferences = Preferences::load(&folders.settings);
        // Before any output, so discovery holds the Art-Net port.
        let discovery = Discovery::start();
        let mut app = Self {
            session: Session::new(&folders.data),
            folders,
            preferences,
            output: DmxOutput::default(),
            discovery,
            cards: cards(),
            cards_checked: Instant::now(),
            state: UiState::default(),
            question: None,
            frames: Frames::default(),
            frames_revision: None,
            closing: false,
            frame_start: Instant::now(),
            title: String::new(),
            capture: Capture::from_env(),
        };
        if !app.capture.active() {
            app.open_at_launch();
        }
        app
    }

    fn open_at_launch(&mut self) {
        let last = self.preferences.last_show.clone().filter(|p| p.exists());
        match last.as_deref().filter(|p| p.exists()) {
            // Offers the show's recovery copy too, if one is waiting.
            Some(path) => {
                self.load(path);
            }
            // The copy of a show since moved or deleted, or of an untitled one.
            None => self.offer_recovery(last.as_deref()),
        }
    }

    /// Asks whether to take a recovery copy newer than `show`, if any.
    fn offer_recovery(&mut self, show: Option<&Path>) {
        if let Some(copy) = session::pending_recovery(show, &self.folders.data) {
            self.question = Some(Question::Recovery { copy, show: show.map(Path::to_path_buf) });
        }
    }

    /// Opens a show in place of the current one, which is given back so
    /// the caller decides what becomes of its recovery copy.
    fn load(&mut self, path: &Path) -> Option<Session> {
        match Session::open(path, &self.folders.data) {
            Ok(session) => {
                let old = self.replace_session(session);
                self.state.message = Some(Message::info(format!("« {} » ouvert — sortie DMX arrêtée jusqu'à ce que tu la démarres", self.session.title())));
                self.remember(path);
                self.offer_recovery(Some(path));
                Some(old)
            }
            Err(e) => {
                self.state.message = Some(Message::error(format!("{} : {e}", path.display())));
                None
            }
        }
    }

    /// Puts another show in place. The output stops (light cut, heads in
    /// place): the new show's look and destinations are sent only once the
    /// user starts it again.
    fn replace_session(&mut self, session: Session) -> Session {
        self.output.stop();
        self.state.selection.clear();
        self.state.universe = None;
        self.state.add = None;
        self.frames_revision = None;
        std::mem::replace(&mut self.session, session)
    }

    /// Removes the recovery copy of a show closed on purpose.
    fn discard(&mut self, closed: &Session) {
        if let Err(e) = closed.discard_recovery() {
            self.state.message = Some(Message::error(format!("copie de secours non supprimée : {e}")));
        }
    }

    fn remember(&mut self, path: &Path) {
        self.preferences.last_show = Some(path.to_path_buf());
        if let Err(e) = self.preferences.save(&self.folders.settings) {
            self.state.message = Some(Message::error(format!("préférences non enregistrées : {e}")));
        }
    }

    fn run(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::New => self.unless_unsaved(ctx, Intent::New),
            Action::Open => {
                if let Some(path) = rfd::FileDialog::new().add_filter("Show softlight", &[session::EXTENSION]).pick_file() {
                    self.unless_unsaved(ctx, Intent::Open(path));
                }
            }
            Action::Save => {
                self.save();
            }
            Action::SaveAs => {
                self.save_as();
            }
            Action::Undo => {
                self.session.show.undo();
            }
            Action::Redo => {
                self.session.show.redo();
            }
            Action::ToggleOutput => {
                if self.output.is_healthy() {
                    self.output.stop();
                } else {
                    // Off, failed to open, or stopped by itself: (re)start.
                    self.output.start(&self.session.show);
                }
            }
            Action::ToggleBlackout => self.output.set_blackout(!self.output.blackout()),
        }
    }

    /// Goes on with `intent`, after asking if unsaved changes would be lost.
    fn unless_unsaved(&mut self, ctx: &egui::Context, intent: Intent) {
        if self.session.is_modified() {
            self.question = Some(Question::Unsaved(intent));
        } else {
            self.carry_out(ctx, intent);
        }
    }

    /// Closes the current show on purpose. Its recovery copy goes only once
    /// what replaces it is in place: a show that fails to open leaves the
    /// current one, copy included, untouched.
    fn carry_out(&mut self, ctx: &egui::Context, intent: Intent) {
        match intent {
            Intent::Quit => {
                if let Err(e) = self.session.discard_recovery() {
                    // Harmless: a copy older than the saved show is never offered.
                    self.state.message = Some(Message::error(format!("copie de secours non supprimée : {e}")));
                }
                self.closing = true;
                self.output.stop();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Intent::New => {
                let closed = self.replace_session(Session::new(&self.folders.data));
                self.discard(&closed);
            }
            Intent::Open(path) => {
                if let Some(closed) = self.load(&path)
                    && closed.recovery_path() != self.session.recovery_path()
                {
                    self.discard(&closed);
                }
            }
        }
    }

    /// Saves; returns whether the show is now saved.
    fn save(&mut self) -> bool {
        match self.session.save() {
            Ok(true) => {
                self.saved();
                true
            }
            Ok(false) => self.save_as(),
            Err(e) => {
                self.state.message = Some(Message::error(format!("show non enregistré : {e}")));
                false
            }
        }
    }

    fn save_as(&mut self) -> bool {
        let name = format!("{}.{}", self.session.title(), session::EXTENSION);
        let Some(mut path) = rfd::FileDialog::new().add_filter("Show softlight", &[session::EXTENSION]).set_file_name(name).save_file() else { return false };
        if path.extension().is_none_or(|e| e != session::EXTENSION) {
            path.set_extension(session::EXTENSION);
        }
        match self.session.save_as(&path) {
            Ok(()) => {
                self.saved();
                true
            }
            Err(e) => {
                self.state.message = Some(Message::error(format!("show non enregistré : {e}")));
                false
            }
        }
    }

    fn saved(&mut self) {
        if let Some(path) = self.session.path().map(Path::to_path_buf) {
            self.remember(&path);
            self.state.message = Some(Message::info(format!("Enregistré : {}", path.display())));
        }
    }

    fn answer(&mut self, ctx: &egui::Context, question: Question, answer: Answer) {
        match (question, answer) {
            (Question::Unsaved(intent), Answer::Save) => {
                if self.save() {
                    self.carry_out(ctx, intent);
                }
            }
            (Question::Unsaved(intent), Answer::DontSave) => self.carry_out(ctx, intent),
            (Question::Recovery { copy, show }, Answer::Recover) => match Session::recover(&copy, show.as_deref(), &self.folders.data) {
                Ok(session) => {
                    // The show opened at launch is set aside; its file is untouched.
                    let _set_aside = self.replace_session(session);
                    self.state.message = Some(Message::info("Copie de secours récupérée : enregistre (Ctrl+S) pour la garder"));
                }
                Err(e) => self.state.message = Some(Message::error(format!("copie de secours illisible : {e}"))),
            },
            // Cancel, or keep the saved show: nothing to do.
            (Question::Unsaved(_), Answer::Cancel | Answer::Recover | Answer::Ignore) | (Question::Recovery { .. }, Answer::Ignore | Answer::Save | Answer::DontSave | Answer::Cancel) => {}
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) -> Vec<Action> {
        let mut actions = Vec::new();
        let take = |modifiers: Modifiers, key: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(modifiers, key)));
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        // Always available, even while typing in a field.
        for (modifiers, key, action) in [(ctrl_shift, Key::S, Action::SaveAs), (Modifiers::COMMAND, Key::S, Action::Save), (Modifiers::COMMAND, Key::B, Action::ToggleBlackout), (Modifiers::COMMAND, Key::O, Action::Open), (Modifiers::COMMAND, Key::N, Action::New)] {
            if take(modifiers, key) {
                actions.push(action);
            }
        }
        if ctx.egui_wants_keyboard_input() || self.question.is_some() {
            // A field keeps its own undo and keys.
            return actions;
        }
        for (modifiers, key, action) in [(ctrl_shift, Key::Z, Action::Redo), (Modifiers::COMMAND, Key::Z, Action::Undo), (Modifiers::COMMAND, Key::Y, Action::Redo)] {
            if take(modifiers, key) {
                actions.push(action);
            }
        }
        if take(Modifiers::COMMAND, Key::A) {
            self.state.selection = self.session.show.patch().fixtures.iter().map(|f| f.id).collect();
        }
        let pressed = |key| ctx.input(|i| i.key_pressed(key) && i.modifiers.is_none());
        if pressed(Key::Delete) && self.state.tab == Tab::Fixtures {
            ui::fixture_list::remove_selection(&mut self.session, &mut self.state);
        }
        if pressed(Key::Escape) {
            self.state.selection.clear();
        }
        if pressed(Key::Home) {
            self.state.plan.reset();
        }
        actions
    }

    fn panels(&mut self, ui: &mut egui::Ui) -> Vec<Action> {
        let frame = |fill| egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(12, 8));
        let mut actions = Vec::new();
        let output = ui::top_bar::OutputState { on: self.output.is_on(), healthy: self.output.is_healthy(), blackout: self.output.blackout() };
        egui::Panel::top("haut").exact_size(48.0).frame(frame(theme::BG_PANEL)).show(ui, |ui| {
            actions = ui::top_bar::top_bar(ui, &mut self.session, output, &mut self.state.message);
        });
        let status = self.output.status();
        let nodes = self.discovery.nodes();
        egui::Panel::bottom("état").exact_size(28.0).frame(frame(theme::BG_PANEL).inner_margin(egui::Margin::symmetric(12, 4))).show(ui, |ui| {
            ui::status_bar::status_bar(ui, &status, nodes.len(), self.state.message.as_ref());
        });
        egui::Panel::left("liste").resizable(true).default_size(300.0).frame(frame(theme::BG_PANEL)).show(ui, |ui| {
            self.left_column(ui, &nodes);
        });
        egui::Panel::right("inspecteur").resizable(true).default_size(440.0).size_range(360.0..=640.0).frame(frame(theme::BG_PANEL)).show(ui, |ui| {
            ui::inspector::inspector(ui, &mut self.session, &mut self.state, &nodes);
        });
        egui::Panel::bottom("moniteur").resizable(true).default_size(290.0).size_range(240.0..=600.0).frame(frame(theme::BG_PANEL)).show(ui, |ui| {
            ui::dmx_monitor::dmx_monitor(ui, &self.session.show, &self.frames, &mut self.state, self.output.blackout());
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG_CANVAS)).show(ui, |ui| {
            ui::plan::plan(ui, &mut self.session, &mut self.state, self.output.blackout());
        });
        actions
    }

    fn left_column(&mut self, ui: &mut egui::Ui, nodes: &[crate::discovery::Node]) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.state.tab, Tab::Fixtures, "Projecteurs");
            ui.selectable_value(&mut self.state.tab, Tab::Outputs, "Sorties");
        });
        ui.separator();
        match self.state.tab {
            Tab::Fixtures => ui::fixture_list::fixture_list(ui, &mut self.session, &mut self.state),
            Tab::Outputs => {
                if self.cards_checked.elapsed() > CARDS_EVERY {
                    self.cards = cards();
                    self.cards_checked = Instant::now();
                }
                let error = self.discovery.error();
                ui::outputs_panel::outputs_tab(ui, &mut self.session, &mut self.state, nodes, &self.cards, error.as_deref());
            }
        }
    }

    /// After the frame's changes: output, recovery copy, monitor, title.
    fn follow_changes(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.pointer.any_down()) && ctx.memory(|m| m.focused().is_none()) {
            self.session.show.end_gesture();
        }
        self.state.prune_selection(&self.session.show);
        if self.state.message.as_ref().is_some_and(Message::expired) {
            self.state.message = None;
        }
        self.output.sync(&self.session.show);
        if let Err(e) = self.session.write_recovery_if_due(Instant::now()) {
            self.state.message = Some(Message::error(format!("copie de secours impossible : {e}")));
        }
        let revision = self.session.show.revision();
        if self.frames_revision != Some(revision) {
            self.frames = self.session.show.frames();
            self.frames_revision = Some(revision);
        }
        let title = format!("softlight — {}{}", self.session.title(), if self.session.is_modified() { " •" } else { "" });
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// Holds the frame back so frames are at least 1/60 s apart.
    fn wait_for_frame_slot(&mut self) {
        let slot = Duration::from_secs_f64(1.0 / FPS);
        if let Some(rest) = slot.checked_sub(self.frame_start.elapsed()) {
            std::thread::sleep(rest);
        }
        self.frame_start = Instant::now();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.wait_for_frame_slot();
        let ctx = ui.ctx().clone();
        if self.capture.update(&ctx, &mut self.session, &mut self.state) {
            self.closing = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        // While a question is open, only its answer acts: closing, files
        // dropped and shortcuts wait (they could delete the very recovery
        // copy being offered).
        let asking = self.question.is_some();
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if !asking {
                self.unless_unsaved(&ctx, Intent::Quit);
            }
        }
        if let (false, Some(path)) = (asking, dropped_show(&ctx)) {
            self.unless_unsaved(&ctx, Intent::Open(path));
        }
        let mut actions = if asking { Vec::new() } else { self.shortcuts(&ctx) };
        let from_panels = self.panels(ui);
        if !asking {
            actions.extend(from_panels);
        }
        ui::add_fixtures::add_dialog(&ctx, &mut self.session, &mut self.state);
        if let Some(question) = self.question.clone() {
            let title = self.session.title();
            if let Some(answer) = ui::dialogs::ask(&ctx, &question, &title) {
                self.question = None;
                self.answer(&ctx, question, answer);
            }
        }
        for action in actions {
            self.run(&ctx, action);
        }
        self.follow_changes(&ctx);
        ctx.request_repaint_after(IDLE_REPAINT);
    }

    fn on_exit(&mut self) {
        // Light cut, moving heads left in place, before the window goes.
        self.output.stop();
    }
}

/// A show file dropped on the window, to open.
fn dropped_show(ctx: &egui::Context) -> Option<PathBuf> {
    ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| p.extension().is_some_and(|e| e == session::EXTENSION)))
}
