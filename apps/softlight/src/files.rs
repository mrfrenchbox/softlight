//! Opening, saving and closing shows, for the window. The last show opens
//! at launch; a recovery copy left by an unexpected close is offered;
//! unsaved changes are never lost without asking. While a question is on
//! screen, nothing else acts (it could delete the very copy offered).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Color32, Key, KeyboardShortcut, Modifiers, ViewportCommand};

use crate::bars::FileAction;
use crate::dialogs::{Answer, Intent, Question};
use crate::model::Show;
use crate::preferences::{Folders, Preferences};
use crate::session::{self, Current, Session};
use crate::{MATERIALS, SAMPLES, document, theme};

/// How often the canvas is compared with the saved one (it is turned into
/// text each time: rare enough to stay light on a big show).
const CHECK_EVERY: Duration = Duration::from_secs(2);
/// How long a confirmation stays in the status bar.
const MESSAGE_FOR: Duration = Duration::from_secs(6);

#[derive(Debug)]
pub struct Files {
    session: Session,
    folders: Folders,
    preferences: Preferences,
    question: Option<Question>,
    /// The window may close (questions answered).
    closing: bool,
    modified: bool,
    checked: Option<Instant>,
    /// Last message: text, whether it is an error, when.
    message: Option<(String, bool, Instant)>,
    title: String,
}

impl Files {
    /// A new untitled session for `show`.
    #[must_use]
    pub fn new(show: &Show, patch: &sl_show::Show, monitors: &[crate::output_window::Monitor]) -> Self {
        let folders = Folders::of_this_computer();
        let preferences = Preferences::load(&folders.settings);
        let (canvas, message) = match document::to_text(show, monitors) {
            Ok(canvas) => (canvas, None),
            Err(e) => (String::new(), Some((e, true, Instant::now()))),
        };
        let session = Session::new(&folders.data, Current { canvas: &canvas, patch });
        Self { session, folders, preferences, question: None, closing: false, modified: false, checked: None, message, title: String::new() }
    }

    /// The window may close without asking anything: a review picture,
    /// which never saves, must never leave a question on screen.
    pub const fn close_without_asking(&mut self) {
        self.closing = true;
    }

    /// Whether a question is waiting for an answer.
    #[must_use]
    pub const fn asking(&self) -> bool {
        self.question.is_some()
    }

    /// The status bar's line: the last message, or the save state.
    #[must_use]
    pub fn status(&self) -> (String, Color32) {
        if let Some((text, error, at)) = &self.message
            && (*error || at.elapsed() < MESSAGE_FOR)
        {
            return (text.clone(), if *error { theme::DANGER } else { theme::TEXT_MUTED });
        }
        match (self.session.path(), self.modified) {
            (None, _) => ("Pas encore enregistré · Ctrl+S".to_owned(), theme::TEXT_FAINT),
            (Some(_), true) => ("Modifié · Ctrl+S pour enregistrer".to_owned(), theme::WARN),
            (Some(_), false) => ("Enregistré".to_owned(), theme::TEXT_FAINT),
        }
    }

    fn info(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), false, Instant::now()));
    }

    fn error(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), true, Instant::now()));
    }
}

impl crate::DesignApp {
    fn canvas(&self) -> Result<String, String> {
        document::to_text(&self.show, &self.monitors)
    }

    /// At launch: the last show, and a recovery copy if one is waiting
    /// (that show's, even if the show itself no longer opens, or else an
    /// untitled show's).
    pub fn open_at_launch(&mut self) {
        let last = self.files.preferences.last_show.clone();
        match last.as_deref().filter(|p| p.exists()) {
            Some(path) => {
                // The untitled show of the launch is simply set aside.
                if self.load(path).is_none() {
                    self.offer_recovery(Some(path));
                }
            }
            None => self.offer_recovery(last.as_deref()),
        }
        if !self.files.asking() {
            self.offer_recovery(None);
        }
    }

    fn offer_recovery(&mut self, show: Option<&Path>) {
        if let Some(copy) = session::pending_recovery(show, &self.files.folders.data) {
            self.files.question = Some(Question::Recovery { copy, show: show.map(Path::to_path_buf) });
        }
    }

    /// Ctrl+N, O, S, Maj+S: available even while typing in a field.
    pub fn file_shortcuts(&mut self, ctx: &egui::Context) {
        if self.files.asking() || ctx.input(|i| i.modifiers.alt) {
            return;
        }
        let take = |modifiers: Modifiers, key: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(modifiers, key)));
        for (modifiers, key, action) in [
            (Modifiers::COMMAND | Modifiers::SHIFT, Key::S, FileAction::SaveAs),
            (Modifiers::COMMAND, Key::S, FileAction::Save),
            (Modifiers::COMMAND, Key::O, FileAction::Open),
            (Modifiers::COMMAND, Key::N, FileAction::New),
        ] {
            if take(modifiers, key) {
                self.file_action(ctx, action);
            }
        }
    }

    pub fn file_action(&mut self, ctx: &egui::Context, action: FileAction) {
        if self.files.asking() {
            return;
        }
        match action {
            FileAction::New => self.unless_unsaved(ctx, Intent::New),
            FileAction::OpenDemo => self.unless_unsaved(ctx, Intent::Demo),
            FileAction::Open => {
                if let Some(path) = rfd::FileDialog::new().add_filter("Show softlight", &[session::EXTENSION]).pick_file() {
                    self.unless_unsaved(ctx, Intent::Open(path));
                }
            }
            FileAction::Save => {
                self.save();
            }
            FileAction::SaveAs => {
                self.save_as();
            }
        }
    }

    fn unless_unsaved(&mut self, ctx: &egui::Context, intent: Intent) {
        let modified = self.canvas().map_or(true, |c| self.files.session.is_modified(Current { canvas: &c, patch: &self.patch }));
        if modified {
            self.files.question = Some(Question::Unsaved(intent));
        } else {
            self.carry_out(ctx, intent);
        }
    }

    /// Closes the current show on purpose. Its recovery copy goes only once
    /// what replaces it is in place.
    fn carry_out(&mut self, ctx: &egui::Context, intent: Intent) {
        match intent {
            Intent::Quit => {
                if let Err(e) = self.files.session.discard_recovery() {
                    self.files.error(format!("copie de secours non supprimée : {e}"));
                }
                self.files.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Intent::New | Intent::Demo => {
                let show = if intent == Intent::Demo { Show::demo(Path::new(SAMPLES), Path::new(MATERIALS)) } else { Show::empty(Path::new(MATERIALS)) };
                let patch = sl_show::Show::new();
                let canvas = document::to_text(&show, &self.monitors).unwrap_or_default();
                let closed = std::mem::replace(&mut self.files.session, Session::new(&self.files.folders.data, Current { canvas: &canvas, patch: &patch }));
                self.discard(&closed);
                self.replace_show(show, patch);
            }
            Intent::Open(path) => {
                if let Some(closed) = self.load(&path)
                    && closed.recovery_path() != self.files.session.recovery_path()
                {
                    self.discard(&closed);
                }
            }
        }
    }

    fn discard(&mut self, closed: &Session) {
        if let Err(e) = closed.discard_recovery() {
            self.files.error(format!("copie de secours non supprimée : {e}"));
        }
    }

    /// Opens a show file in place of the current show, which is given back.
    fn load(&mut self, path: &Path) -> Option<Session> {
        let opened = Session::open(path, &self.files.folders.data).map_err(|e| e.to_string()).and_then(|(session, canvas, data)| self.rebuild(canvas).map(|show| (session, show, data)));
        match opened {
            Ok((mut session, (show, warnings), data)) => {
                let patch = sl_show::Show::from_data(data);
                // The file's own state: compared with later to spot changes.
                if let Ok(canvas) = document::to_text(&show, &self.monitors) {
                    session.mark_saved(Current { canvas: &canvas, patch: &patch });
                }
                let old = std::mem::replace(&mut self.files.session, session);
                self.replace_show(show, patch);
                self.remember(path);
                match warnings.first() {
                    Some(first) => self.files.error(format!("{} ouvert, à vérifier : {first}{}", self.files.session.title(), more(warnings.len()))),
                    None => self.files.info(format!("« {} » ouvert", self.files.session.title())),
                }
                self.offer_recovery(Some(path));
                Some(old)
            }
            Err(e) => {
                self.files.error(format!("{} : {e}", path.display()));
                None
            }
        }
    }

    /// The show described by a saved canvas (an empty one if there is none).
    fn rebuild(&self, canvas: Option<String>) -> Result<(Show, Vec<String>), String> {
        let (mut show, mut warnings) = canvas.map_or_else(|| Ok((Show::empty(Path::new(MATERIALS)), Vec::new())), |text| document::from_text(&text, Path::new(MATERIALS), &self.monitors))?;
        warnings.extend(crate::patch_bridge::repair_links(&mut show));
        Ok((show, warnings))
    }

    fn remember(&mut self, path: &Path) {
        self.files.preferences.last_show = Some(path.to_path_buf());
        if let Err(e) = self.files.preferences.save(&self.files.folders.settings) {
            self.files.error(format!("préférences non enregistrées : {e}"));
        }
    }

    /// Saves; returns whether the show is now saved.
    fn save(&mut self) -> bool {
        let canvas = match document::to_saved_text(&self.show, &self.monitors) {
            Ok(canvas) => canvas,
            Err(e) => {
                self.files.error(e);
                return false;
            }
        };
        match self.files.session.save(Current { canvas: &canvas, patch: &self.patch }) {
            Ok(true) => self.saved(),
            Ok(false) => self.save_as(),
            Err(e) => {
                self.files.error(format!("show non enregistré : {e}"));
                false
            }
        }
    }

    fn save_as(&mut self) -> bool {
        let name = format!("{}.{}", self.files.session.title(), session::EXTENSION);
        let Some(mut path) = rfd::FileDialog::new().add_filter("Show softlight", &[session::EXTENSION]).set_file_name(name).save_file() else { return false };
        if path.extension().is_none_or(|e| e != session::EXTENSION) {
            path.set_extension(session::EXTENSION);
        }
        let canvas = match document::to_saved_text(&self.show, &self.monitors) {
            Ok(canvas) => canvas,
            Err(e) => {
                self.files.error(e);
                return false;
            }
        };
        match self.files.session.save_as(&path, Current { canvas: &canvas, patch: &self.patch }) {
            Ok(()) => self.saved(),
            Err(e) => {
                self.files.error(format!("show non enregistré : {e}"));
                false
            }
        }
    }

    fn saved(&mut self) -> bool {
        if let Some(path) = self.files.session.path().map(Path::to_path_buf) {
            self.remember(&path);
            self.files.info(format!("Enregistré : {}", path.display()));
        }
        self.files.checked = None;
        true
    }

    fn answer(&mut self, ctx: &egui::Context, question: Question, answer: Answer) {
        match (question, answer) {
            (Question::Unsaved(intent), Answer::Save) => {
                if self.save() {
                    self.carry_out(ctx, intent);
                }
            }
            (Question::Unsaved(intent), Answer::DontSave) => self.carry_out(ctx, intent),
            (Question::Recovery { copy, show }, Answer::Recover) => self.recover(&copy, show.as_deref()),
            // Cancel, or keep the saved show: nothing to do.
            (Question::Unsaved(_), Answer::Cancel | Answer::Recover | Answer::Ignore) | (Question::Recovery { .. }, Answer::Ignore | Answer::Save | Answer::DontSave | Answer::Cancel) => {}
        }
    }

    fn recover(&mut self, copy: &Path, show: Option<&Path>) {
        let recovered = Session::recover(copy, show, &self.files.folders.data).map_err(|e| e.to_string()).and_then(|(session, canvas, data)| self.rebuild(canvas).map(|show| (session, show, data)));
        match recovered {
            Ok((session, (show, warnings), data)) => {
                self.files.session = session;
                self.replace_show(show, sl_show::Show::from_data(data));
                match warnings.first() {
                    Some(first) => self.files.error(format!("Copie de secours récupérée, à vérifier : {first}{}", more(warnings.len()))),
                    None => self.files.info("Copie de secours récupérée : enregistre (Ctrl+S) pour la garder"),
                }
            }
            Err(e) => self.files.error(format!("copie de secours illisible : {e}")),
        }
    }

    /// Each frame: the question on screen, closing, the unsaved-changes
    /// mark, the recovery copy, the window title.
    pub fn follow_files(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.files.closing {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if !self.files.asking() {
                self.unless_unsaved(ctx, Intent::Quit);
            }
        }
        if let Some(question) = self.files.question.clone() {
            let title = self.files.session.title();
            if let Some(answer) = crate::dialogs::ask(ctx, &question, &title) {
                self.files.question = None;
                self.answer(ctx, question, answer);
            }
        }
        if self.files.checked.is_some_and(|t| t.elapsed() < CHECK_EVERY) {
            return;
        }
        self.files.checked = Some(Instant::now());
        let canvas = match self.canvas() {
            Ok(canvas) => canvas,
            Err(e) => {
                self.files.modified = true;
                self.files.error(e);
                return;
            }
        };
        let now = Current { canvas: &canvas, patch: &self.patch };
        self.files.modified = self.files.session.is_modified(now);
        if self.files.session.recovery_due(now, Instant::now()) {
            let written = document::to_saved_text(&self.show, &self.monitors)
                .and_then(|checked| self.files.session.write_recovery_if_due(Current { canvas: &checked, patch: &self.patch }, Instant::now()).map_err(|e| e.to_string()));
            if let Err(e) = written {
                self.files.error(format!("copie de secours impossible : {e}"));
            }
        }
        let title = format!("softlight — {}{}", self.files.session.title(), if self.files.modified { " •" } else { "" });
        if title != self.files.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.files.title = title;
        }
    }

    /// A show file dropped on the window, to open.
    pub fn open_dropped(&mut self, ctx: &egui::Context, path: PathBuf) {
        if !self.files.asking() {
            self.unless_unsaved(ctx, Intent::Open(path));
        }
    }
}

fn more(count: usize) -> String {
    if count > 1 { format!(" (et {} autre(s))", count - 1) } else { String::new() }
}
