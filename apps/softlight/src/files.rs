//! Opening, saving and closing shows, for the window. The last show opens
//! at launch; a recovery copy left by an unexpected close is offered;
//! unsaved changes are never lost without asking. While a question is on
//! screen, nothing else acts (it could delete the very copy offered).
//!
//! Methods of `DesignApp`, all on the window's thread, under the
//! application's lock. `DesignApp::new` calls `open_at_launch`; `frame`
//! calls `file_shortcuts` and `follow_files` every frame; `hidden_work`,
//! while the window is hidden, calls `follow_close_request` and
//! `check_file_state`; `exit` calls `keep_changes_on_exit`. What would
//! hold the lock for long is only recorded here and done once the frame is
//! over, the lock released (`deferred.rs`): the file dialogs, which hold
//! the window while they are open, and the writing of the show or of its
//! recovery copy (`open_picked`, `finish_save` and `finish_recovery` then
//! go on). In Live mode no file dialog opens (it would freeze the output
//! windows and the blackout key) and no other show takes the place of the
//! one playing (it would cut the light and the video): « Nouveau show »,
//! the demonstration, « Ouvrir… », a show file dropped on the window,
//! « Enregistrer sous… » and « Enregistrer » for a show without a file are
//! refused with a line in the status bar (`file_action_allowed`); saving a
//! show to its own file, and the recovery copy, go on. Opening a show still reads the whole file
//! under the lock (the DMX output is switched off first anyway), and so
//! does the recovery copy written when softlight ends. Every two seconds
//! `check_file_state` turns the canvas into text to compare it with the
//! saved one, but for the scenes that did not change (`Files::scene_texts`).
//! A show opened with files it cannot find (materials missing from the
//! folder and from the file's own copies, images, videos) raises an alert
//! after any recovery question (`files/missing.rs`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Color32, Key, KeyboardShortcut, Modifiers, ViewportCommand};

use crate::bars::FileAction;
use crate::deferred::Deferred;
use crate::dialogs::{Answer, Intent, Question};
use crate::model::Show;
use crate::preferences::{Folders, Preferences};
use crate::session::{self, Current, Session, Snapshot};
use crate::data_paths::{materials, samples};
use crate::missing_files::Missing;
use crate::{document, material_copies, theme};

mod missing;

/// How often the canvas is compared with the saved one (it is turned into
/// text each time: rare enough to stay light on a big show).
const CHECK_EVERY: Duration = Duration::from_secs(2);
/// How long a confirmation stays in the status bar.
const MESSAGE_FOR: Duration = Duration::from_secs(6);

/// The file side of the window (`DesignApp::files`): the show's session,
/// the question on screen, and what the status bar and title say.
#[derive(Debug)]
pub struct Files {
    session: Session,
    folders: Folders,
    preferences: Preferences,
    /// A review picture is being taken: the user's preferences are left
    /// as they are.
    review: bool,
    /// Whether this is the only softlight open: the lock is held here.
    only_one: crate::only_one::Standing,
    /// The question waiting for an answer, if any.
    question: Option<Question>,
    /// Files the show just opened cannot find, to be told once the question
    /// on screen is answered (a recovery copy offered at the same time).
    waiting_missing: Option<Missing>,
    /// The window may close (questions answered).
    closing: bool,
    /// Whether the show differs from its file, as of the last check.
    modified: bool,
    /// When the file state was last checked; `None`: at the next frame.
    checked: Option<Instant>,
    /// Last message: text, whether it is an error, when.
    message: Option<(String, bool, Instant)>,
    /// The window title last sent, so it is sent again only when it changes.
    title: String,
    /// The scenes as text, kept between two looks at the show.
    scene_texts: document::SceneTexts,
}

impl Files {
    /// A new untitled session for `show`.
    #[must_use]
    pub fn new(show: &Show, patch: &sl_show::Show, monitors: &[crate::output_window::Monitor]) -> Self {
        Self::in_folders(Folders::of_this_computer(), show, patch, monitors)
    }

    /// `new`, with softlight's folders somewhere else (tests).
    fn in_folders(folders: Folders, show: &Show, patch: &sl_show::Show, monitors: &[crate::output_window::Monitor]) -> Self {
        let preferences = Preferences::load(&folders.settings);
        let mut scene_texts = document::SceneTexts::default();
        let (canvas, message) = match document::to_text_with(show, monitors, &mut scene_texts) {
            Ok(canvas) => (canvas, None),
            Err(e) => (String::new(), Some((e, true, Instant::now()))),
        };
        let session = Session::new(&folders.data, Current { canvas: &canvas, patch });
        Self { session, folders, preferences, review: false, only_one: crate::only_one::Standing::default(), question: None, waiting_missing: None, closing: false, modified: false, checked: None, message, title: String::new(), scene_texts }
    }

    /// A review picture is being taken: the window may close without asking
    /// anything (nothing is saved, no question must stay on screen), and
    /// nothing it plays or shows changes the user's preferences.
    pub const fn for_review(&mut self) {
        self.closing = true;
        self.review = true;
    }

    /// Changes what this computer remembers, and writes it at once (a small
    /// file) when something did change. Never for a review picture.
    fn remember(&mut self, change: impl FnOnce(&mut Preferences)) {
        if self.review {
            return;
        }
        let mut changed = self.preferences.clone();
        change(&mut changed);
        if changed == self.preferences {
            return;
        }
        self.preferences = changed;
        if let Err(e) = self.preferences.save(&self.folders.settings) {
            self.error(format!("préférences non enregistrées : {e}"));
        }
    }

    /// Looks whether another softlight is open on this computer, and says
    /// so in the status bar. Called once, at launch.
    pub fn watch_for_another(&mut self) {
        self.only_one = crate::only_one::Standing::take(&self.folders.data);
        if self.only_one.is_second() {
            self.error(crate::only_one::WARNING);
        }
    }

    /// Whether a question is waiting for an answer.
    #[must_use]
    pub const fn asking(&self) -> bool {
        self.question.is_some()
    }

    /// The show's file, once it was saved or opened from one.
    #[must_use]
    pub fn show_file(&self) -> Option<&Path> {
        self.session.path()
    }

    /// Whether the show differs from its file, as of the last check
    /// (every `CHECK_EVERY`).
    #[must_use]
    pub const fn modified(&self) -> bool {
        self.modified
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

    /// Shows a line in the status bar: an error (`error`, in red) stays
    /// until the next message, other lines for a few seconds.
    pub fn tell(&mut self, text: impl Into<String>, error: bool) {
        self.message = Some((text.into(), error, Instant::now()));
    }

    /// Whether to ask before deleting fixtures (a preference of this
    /// computer, `fixture_delete`).
    #[must_use]
    pub const fn asks_before_deleting(&self) -> bool {
        !self.preferences.delete_without_asking
    }

    /// Where the tempo comes from, as this computer remembers it.
    #[must_use]
    pub const fn tempo_source(&self) -> &sl_beat::Choice {
        &self.preferences.tempo
    }

    /// Guest mode, as this computer remembers it.
    #[must_use]
    pub const fn guest_mode(&self) -> bool {
        self.preferences.guest_mode
    }

    /// Guest auto-resume delay, as this computer remembers it, in seconds.
    #[must_use]
    pub const fn guest_delay(&self) -> u32 {
        self.preferences.guest_auto_resume_seconds
    }

    /// Keeps a new « Source du tempo » in the preferences (written at once).
    pub fn remember_tempo_source(&mut self, choice: &sl_beat::Choice) {
        if self.preferences.tempo != *choice {
            self.remember(|p| p.tempo = choice.clone());
        }
    }

    /// The favourite media and the last ones played, as this computer
    /// remembers them.
    #[must_use]
    pub const fn media_marks(&self) -> &crate::media_marks::MediaMarks {
        &self.preferences.media_marks
    }

    /// Keeps the favourite media and the last ones played in the
    /// preferences (written at once when they changed).
    pub fn remember_media_marks(&mut self, marks: &crate::media_marks::MediaMarks) {
        if self.preferences.media_marks != *marks {
            self.remember(|p| p.media_marks = marks.clone());
        }
    }

    /// Whether the graphics card may decode heavy videos, as this computer
    /// remembers it.
    #[must_use]
    pub const fn card_videos(&self) -> bool {
        self.preferences.card_videos
    }

    /// Lets the graphics card decode heavy videos or not, and keeps it in
    /// the preferences.
    pub fn set_card_videos(&mut self, on: bool) {
        self.remember(|p| p.card_videos = on);
    }

    /// The phone remote's switch and port, as this computer remembers them.
    #[must_use]
    pub const fn remote(&self) -> crate::remote::Choice {
        self.preferences.remote
    }

    /// Keeps the phone remote's switch and port in the preferences.
    pub fn set_remote(&mut self, choice: crate::remote::Choice) {
        self.remember(|p| p.remote = choice);
    }

    /// The videos' sound, as this computer remembers it.
    #[must_use]
    pub const fn sound(&self) -> &crate::sound::Choice {
        &self.preferences.sound
    }

    /// Keeps the choices made for the sound in the preferences.
    pub fn remember_sound(&mut self, choice: &crate::sound::Choice) {
        if self.preferences.sound != *choice {
            self.remember(|p| p.sound = choice.clone());
        }
    }

    /// The sound input timecodes come by; `None`: the system's.
    #[must_use]
    pub const fn timecode_input(&self) -> &Option<String> {
        &self.preferences.timecode_input
    }

    pub fn remember_timecode_input(&mut self, device: &Option<String>) {
        if self.preferences.timecode_input != *device {
            self.remember(|p| p.timecode_input.clone_from(device));
        }
    }

    /// The phones paired on this computer.
    #[must_use]
    pub fn phones(&self) -> Vec<sl_remote::Phone> {
        crate::remote::phones::load(&self.folders.settings)
    }

    /// Keeps the paired phones (a small file, written at once).
    pub fn keep_phones(&mut self, phones: &[sl_remote::Phone]) {
        if self.review {
            return;
        }
        if let Err(e) = crate::remote::phones::save(&self.folders.settings, phones) {
            self.error(format!("téléphones appairés non enregistrés : {e}"));
        }
    }

    /// Turns guest mode on or off, and keeps it in the preferences
    /// (a small file, written at once).
    pub fn set_guest_mode(&mut self, mode: bool) {
        if self.preferences.guest_mode != mode {
            self.remember(|p| p.guest_mode = mode);
        }
    }

    /// Keeps the guest auto-resume delay, in seconds (bounded to 5..=600),
    /// in the preferences (a small file, written at once).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn set_guest_delay(&mut self, delay: f64) {
        let delay = delay.clamp(5.0, 600.0) as u32;
        if self.preferences.guest_auto_resume_seconds != delay {
            self.remember(|p| p.guest_auto_resume_seconds = delay);
        }
    }

    /// Turns the question before deleting fixtures on or off, and keeps it
    /// in the preferences (a small file, written at once).
    pub fn ask_before_deleting(&mut self, ask: bool) {
        self.remember(|p| p.delete_without_asking = !ask);
    }
}

/// Where a view leaves a line for the status bar (`notify`).
fn notice_id() -> egui::Id {
    egui::Id::new("softlight-status-notice")
}

/// Leaves a line for the status bar, from any view that has no reach to
/// `Files` (an import, a refusal): shown from the next frame on, like a
/// file message (`Files::tell`). A later line of the same frame wins.
pub fn notify(ctx: &egui::Context, text: impl Into<String>, error: bool) {
    let notice: (String, bool) = (text.into(), error);
    ctx.data_mut(|d| d.insert_temp(notice_id(), notice));
}

/// The line a view left with `notify`, taken once.
fn take_notice(ctx: &egui::Context) -> Option<(String, bool)> {
    ctx.data_mut(|d| d.remove_temp::<(String, bool)>(notice_id()))
}

impl crate::DesignApp {
    fn canvas(&mut self) -> Result<String, String> {
        document::to_text_with(&self.show, &self.monitors, &mut self.files.scene_texts)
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

    /// Asks about the recovery copy of `show` (`None`: an untitled show),
    /// if there is one worth offering (`session::pending_recovery`).
    fn offer_recovery(&mut self, show: Option<&Path>) {
        if let Some(copy) = session::pending_recovery(show, &self.files.folders.data) {
            // What the show just opened could not find waits for this answer.
            if let Some(Question::Missing(missing)) = self.files.question.take() {
                self.files.waiting_missing = Some(missing);
            }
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

    /// Whether a file dialog may open, or another show be put in place, now:
    /// not in Live mode (`Show::file_actions_allowed`). The status bar then
    /// says how to get there.
    fn file_action_allowed(&mut self) -> bool {
        let allowed = self.show.file_actions_allowed();
        if !allowed {
            self.files.tell(crate::edit_rules::FILE_ACTION_LOCKED, false);
        }
        allowed
    }

    /// What the ☰ menu or a file shortcut asked. Ignored while a question
    /// is open; anything that closes the show asks about unsaved changes;
    /// in Live mode only saving a show to its own file is carried out
    /// (`refused_in_live`).
    pub fn file_action(&mut self, ctx: &egui::Context, action: FileAction) {
        if self.files.asking() {
            return;
        }
        if refused_in_live(action, self.files.session.path().is_some()) && !self.file_action_allowed() {
            return;
        }
        match action {
            FileAction::New => self.unless_unsaved(ctx, Intent::New),
            FileAction::OpenDemo => self.unless_unsaved(ctx, Intent::Demo),
            // The dialog opens once the frame is drawn (`deferred.rs`);
            // `open_picked` then goes on.
            FileAction::Open => self.defer(Deferred::OpenShow),
            FileAction::Save => self.save(None),
            FileAction::SaveAs => self.save_as(None),
        }
    }

    /// Carries out `intent` at once, or first asks about unsaved changes.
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
                let show = if intent == Intent::Demo { Show::demo(samples(), materials()) } else { Show::empty(materials()) };
                let patch = sl_show::Show::new();
                let canvas = document::to_text_with(&show, &self.monitors, &mut self.files.scene_texts).unwrap_or_default();
                self.files.waiting_missing = None;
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
        let opened = Session::open(path, &self.files.folders.data).map_err(|e| e.to_string()).and_then(|(session, canvas, data)| {
            let copies = session.materials_text().map(str::to_owned);
            self.rebuild(canvas, copies.as_deref()).map(|rebuilt| (session, rebuilt, data))
        });
        match opened {
            Ok((mut session, (show, warnings, missing), data)) => {
                let patch = sl_show::Show::from_data(data);
                // The file's own state: compared with later to spot changes.
                if let Ok(canvas) = document::to_text_with(&show, &self.monitors, &mut self.files.scene_texts) {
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
                self.alert_missing(missing);
                Some(old)
            }
            Err(e) => {
                self.files.error(format!("{} : {e}", path.display()));
                None
            }
        }
    }

    /// The show described by a saved canvas (an empty one if there is none),
    /// with the file's copy of the user's materials (`copies`) standing in
    /// for those missing from the folder, and what is missing all the same.
    fn rebuild(&self, canvas: Option<String>, copies: Option<&str>) -> Result<(Show, Vec<String>, Missing), String> {
        let Some(text) = canvas else { return Ok((Show::empty(materials()), Vec::new(), Missing::default())) };
        let document::Opened { mut show, mut warnings, missing } = document::from_text_with(&text, materials(), &self.monitors, copies)?;
        warnings.extend(crate::patch_bridge::repair_links(&mut show));
        Ok((show, warnings, missing))
    }

    /// `path` becomes the show opened at the next launch.
    fn remember(&mut self, path: &Path) {
        self.files.remember(|p| p.last_show = Some(path.to_path_buf()));
    }

    /// Saves to the show's file (asking where for a show never saved);
    /// `then` is carried out once the show is saved. Here the show is only
    /// turned into what the file will hold; the dialog and the writing
    /// happen once the frame is drawn, without the application's lock
    /// (`deferred.rs`), and `finish_save` ends the save.
    fn save(&mut self, then: Option<Intent>) {
        let path = self.files.session.path().map(Path::to_path_buf);
        self.save_to(path, then);
    }

    /// Ctrl+S asked by the AI bridge (`ai_bridge/computer.rs`): the show
    /// written to its own file, as `save`. Never a dialog: a show never
    /// saved is not saved here.
    pub(crate) fn save_to_own_file(&mut self) {
        if let Some(path) = self.files.session.path().map(Path::to_path_buf) {
            self.save_to(Some(path), None);
        }
    }

    /// Saves to a file picked in a dialog; the rest as `save`.
    fn save_as(&mut self, then: Option<Intent>) {
        self.save_to(None, then);
    }

    /// Records the save for after the frame: to `path`, or where a dialog
    /// will say (`None`). Live mode opens no dialog: a show without a file
    /// is then not saved (nor is what waited for the save carried out),
    /// and the status bar says why.
    fn save_to(&mut self, path: Option<PathBuf>, then: Option<Intent>) {
        if path.is_none() && !self.file_action_allowed() {
            return;
        }
        let canvas = match document::to_saved_text_with(&self.show, &self.monitors, &mut self.files.scene_texts) {
            Ok(canvas) => canvas,
            Err(e) => return self.files.error(e),
        };
        self.files.session.set_materials(material_copies::text_of(&self.show));
        let snapshot = self.files.session.prepare(Current { canvas: &canvas, patch: &self.patch });
        let name = format!("{}.{}", self.files.session.title(), session::EXTENSION);
        self.defer(Deferred::Save { path, name, snapshot, then });
    }

    /// The show was written at `path` (or could not be): the session
    /// follows, the file is remembered for the next launch and named in
    /// the status bar, the file state is checked again at the next frame,
    /// then what waited for the save (`then`) is carried out. After a
    /// failure nothing else happens: the show stays open, unsaved.
    pub(crate) fn finish_save(&mut self, ctx: &egui::Context, path: &Path, snapshot: &Snapshot, written: Result<(), String>, then: Option<Intent>) {
        if let Err(e) = written {
            return self.files.error(format!("show non enregistré : {e}"));
        }
        self.files.session.saved_to(path, snapshot);
        self.remember(path);
        self.files.info(format!("Enregistré : {}", path.display()));
        self.files.checked = None;
        if let Some(intent) = then {
            self.carry_out(ctx, intent);
        }
    }

    /// The recovery copy was written at `path` (or could not be). Since it
    /// was asked for, the show may have been saved, another show put in
    /// place, or softlight be closing (a save served just before, in the
    /// same batch): the copy is then nobody's, and is removed once the
    /// lock is released again (`after_recovery`). A copy that could not be
    /// written is only told about while it is still wanted.
    pub(crate) fn finish_recovery(&mut self, path: PathBuf, snapshot: &Snapshot, written: Result<(), String>) {
        match written {
            Ok(()) => {
                if let Some(tidy) = after_recovery(&mut self.files.session, self.files.closing, path, snapshot) {
                    self.defer(tidy);
                }
            }
            Err(e) if !self.files.closing && path == self.files.session.recovery_path() => self.files.error(format!("copie de secours impossible : {e}")),
            Err(_) => {}
        }
    }

    fn answer(&mut self, ctx: &egui::Context, question: Question, answer: Answer) {
        match (question, answer) {
            // The intent is carried out once the show is saved.
            (Question::Unsaved(intent), Answer::Save) => self.save(Some(intent)),
            (Question::Unsaved(intent), Answer::DontSave) => self.carry_out(ctx, intent),
            (Question::Recovery { copy, show }, Answer::Recover) => self.recover(&copy, show.as_deref()),
            // The saved show stays: what it could not find is told now.
            (Question::Recovery { .. }, Answer::Ignore) => self.files.question = self.files.waiting_missing.take().map(Question::Missing),
            (Question::Missing(missing), Answer::SearchFolder) => self.search_missing(missing),
            // Cancel, or go on without: nothing to do.
            (Question::Unsaved(_), Answer::Cancel | Answer::Recover | Answer::Ignore | Answer::SearchFolder | Answer::Continue)
            | (Question::Recovery { .. }, Answer::Save | Answer::DontSave | Answer::Cancel | Answer::SearchFolder | Answer::Continue)
            | (Question::Missing(_), Answer::Save | Answer::DontSave | Answer::Cancel | Answer::Recover | Answer::Ignore | Answer::Continue) => {}
        }
    }

    fn recover(&mut self, copy: &Path, show: Option<&Path>) {
        let recovered = Session::recover(copy, show, &self.files.folders.data).map_err(|e| e.to_string()).and_then(|(session, canvas, data)| {
            let copies = session.materials_text().map(str::to_owned);
            self.rebuild(canvas, copies.as_deref()).map(|rebuilt| (session, rebuilt, data))
        });
        match recovered {
            Ok((session, (show, warnings, missing), data)) => {
                self.files.session = session;
                self.alert_missing(missing);
                self.replace_show(show, sl_show::Show::from_data(data));
                match warnings.first() {
                    Some(first) => self.files.error(format!("Copie de secours récupérée, à vérifier : {first}{}", more(warnings.len()))),
                    None => self.files.info("Copie de secours récupérée : enregistre (Ctrl+S) pour la garder"),
                }
            }
            Err(e) => {
                self.files.error(format!("copie de secours illisible : {e}"));
                // The saved show stays: what it could not find is told now.
                self.files.question = self.files.waiting_missing.take().map(Question::Missing);
            }
        }
    }

    /// Each frame: closing, the question on screen, then the file state.
    pub fn follow_files(&mut self, ctx: &egui::Context) {
        if let Some((text, error)) = take_notice(ctx) {
            self.files.tell(text, error);
        }
        self.follow_close_request(ctx);
        if let Some(question) = self.files.question.clone() {
            let title = self.files.session.title();
            if let Some(answer) = crate::dialogs::ask(ctx, &question, &title, self.show.file_actions_allowed()) {
                self.files.question = None;
                self.answer(ctx, question, answer);
            }
        }
        self.check_file_state(ctx);
    }

    /// A close asked by the system (the window's button, the taskbar)
    /// waits for the unsaved-changes question, unless it was answered.
    /// Draws nothing: also called while the window is hidden.
    pub fn follow_close_request(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.files.closing {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if !self.files.asking() {
                self.unless_unsaved(ctx, Intent::Quit);
            }
        }
    }

    /// Every `CHECK_EVERY`: the unsaved-changes mark, the recovery copy,
    /// the window title. Draws nothing: also called while the window is
    /// hidden, so a show playing minimized still gets its recovery copy.
    pub fn check_file_state(&mut self, ctx: &egui::Context) {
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
            // Prepared here, written once the lock is released
            // (`deferred.rs`); `finish_recovery` then notes it.
            match document::check(&self.show, &self.monitors, &mut self.files.scene_texts) {
                Ok(()) => {
                    self.files.session.set_materials(material_copies::text_of(&self.show));
                    if let Some((path, snapshot)) = self.files.session.prepare_recovery(now, Instant::now()) {
                        self.defer(Deferred::Recovery { path, snapshot });
                    }
                }
                Err(e) => self.files.error(format!("copie de secours impossible : {e}")),
            }
        }
        let title = format!("softlight — {}{}", self.files.session.title(), if self.files.modified { " •" } else { "" });
        if title != self.files.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.files.title = title;
        }
    }

    /// softlight ends without the close question having been answered (⌘Q
    /// on a Mac, a logout or a shutdown): the changes that no file or copy
    /// holds yet go into the recovery copy, offered at the next launch.
    /// After a confirmed quit nothing is written.
    pub fn keep_changes_on_exit(&mut self) {
        if self.files.closing {
            return;
        }
        self.files.session.set_materials(material_copies::text_of(&self.show));
        let written = document::to_saved_text_with(&self.show, &self.monitors, &mut self.files.scene_texts).and_then(|checked| self.files.session.write_recovery_now(Current { canvas: &checked, patch: &self.patch }).map_err(|e| e.to_string()));
        if let Err(e) = written {
            // The window is going: the errors file is all that is left.
            crate::error_report::note(format!("copie de secours impossible à la fermeture : {e}"));
        }
    }

    /// A show file picked in the « Ouvrir… » dialog or dropped on the
    /// window: opened, after the unsaved-changes question if needed; refused
    /// in Live mode.
    pub fn open_picked(&mut self, ctx: &egui::Context, path: PathBuf) {
        if !self.files.asking() && self.file_action_allowed() {
            self.unless_unsaved(ctx, Intent::Open(path));
        }
    }
}

/// Whether Live mode refuses a file action: everything that puts another
/// show in place, which cuts the light and the video (Ctrl+N is next to the
/// blackout's Ctrl+B), or opens a file dialog of the system. Left: saving
/// a show that has its file (`has_file`).
const fn refused_in_live(action: FileAction, has_file: bool) -> bool {
    match action {
        FileAction::New | FileAction::OpenDemo | FileAction::Open | FileAction::SaveAs => true,
        FileAction::Save => !has_file,
    }
}

/// What follows a recovery copy written at `path`: nothing when `session`
/// noted it as its own (`Session::recovery_written_at`); when it is stale,
/// or softlight is closing (the close was confirmed: no copy is to be
/// left), the work that removes it.
fn after_recovery(session: &mut Session, closing: bool, path: PathBuf, snapshot: &Snapshot) -> Option<Deferred> {
    let kept = !closing && session.recovery_written_at(&path, snapshot);
    (!kept).then_some(Deferred::DiscardCopy { path })
}

fn more(count: usize) -> String {
    if count > 1 { format!(" (et {} autre(s))", count - 1) } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_only_lets_a_show_be_saved_to_its_own_file() {
        for has_file in [false, true] {
            for action in [FileAction::New, FileAction::OpenDemo, FileAction::Open, FileAction::SaveAs] {
                assert!(refused_in_live(action, has_file), "{action:?}");
            }
        }
        assert!(refused_in_live(FileAction::Save, false), "a show never saved asks where");
        assert!(!refused_in_live(FileAction::Save, true), "Ctrl+S on a show that has its file");
    }

    /// The file side of an empty show, its preferences and copies in `dir`.
    fn files_in(dir: &Path) -> Files {
        let folders = Folders { settings: dir.join("config"), data: dir.join("data") };
        Files::in_folders(folders, &Show::empty(materials()), &sl_show::Show::new(), &[])
    }

    #[test]
    fn a_review_picture_leaves_the_preferences_alone() {
        let dir = tempfile::tempdir().unwrap();
        let sound = sl_beat::Choice { source: sl_beat::Source::Computer, device: None };
        let mut files = files_in(dir.path());
        files.remember_tempo_source(&sound);
        files.set_guest_mode(true);

        // The review listens to nothing (« Manuel ») and plays a scenario.
        let mut review = files_in(dir.path());
        review.for_review();
        review.remember_tempo_source(&sl_beat::Choice::default());
        review.set_guest_mode(false);
        review.set_guest_delay(300.0);
        review.ask_before_deleting(false);
        review.remember_media_marks(&crate::media_marks::MediaMarks { favourites: Vec::new(), recent: vec!["fichier:/v/Demo.mp4".into()] });

        let again = files_in(dir.path());
        assert_eq!(again.preferences, files.preferences);
        assert_eq!(again.tempo_source(), &sound, "the sound still sets the tempo");
    }

    #[test]
    fn a_change_of_preference_is_written_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut files = files_in(dir.path());
        files.set_guest_delay(45.0);
        files.ask_before_deleting(false);
        let again = files_in(dir.path());
        assert_eq!(again.guest_delay(), 45);
        assert!(!again.asks_before_deleting());
    }

    /// Never asked: the work of these tests opens no dialog.
    struct NoDialog;

    impl crate::deferred::Chooser for NoDialog {
        fn open(&mut self, _kind: &str, _extensions: &[&str]) -> Option<PathBuf> {
            None
        }

        fn save(&mut self, _kind: &str, _extensions: &[&str], _name: &str) -> Option<PathBuf> {
            None
        }
    }

    /// A stand-in for the application's file side: the session, whether
    /// softlight is closing, and the work recorded.
    struct Desk {
        session: Session,
        closing: bool,
        deferred: Vec<Deferred>,
        /// Where an untitled show keeps its recovery copy.
        data: PathBuf,
    }

    impl Desk {
        /// As `DesignApp::apply_outcome` for a save and a recovery copy;
        /// a show saved « before a new one » is replaced by an empty one.
        fn apply(&mut self, outcome: crate::deferred::Outcome) {
            use crate::deferred::Outcome;
            match outcome {
                Outcome::Saved { path, snapshot, written, then } => {
                    assert_eq!(written, Ok(()));
                    self.session.saved_to(&path, &snapshot);
                    match then {
                        Some(Intent::New) => self.session = Session::new(&self.data, Current { canvas: "vide", patch: &sl_show::Show::new() }),
                        Some(Intent::Quit) => self.closing = true,
                        _ => {}
                    }
                }
                Outcome::Recovery { path, snapshot, written } => {
                    assert_eq!(written, Ok(()));
                    self.deferred.extend(after_recovery(&mut self.session, self.closing, path, &snapshot));
                }
                other => panic!("unexpected: {other:?}"),
            }
        }
    }

    /// A show changed a minute ago; in one frame the user asks to save it
    /// to `file` (before `then`) and its recovery copy falls due: the desk
    /// with both pieces of work recorded, and where the copy goes.
    fn save_and_copy_in_one_frame(dir: &Path, file: &Path, then: Option<Intent>) -> (Desk, PathBuf) {
        let patch = sl_show::Show::new();
        let mut session = Session::new(dir, Current { canvas: "vide", patch: &patch });
        let now = Current { canvas: "une surface", patch: &patch };
        let saved = session.prepare(now);
        let due = Instant::now() + session::RECOVERY_EVERY + Duration::from_secs(1);
        let (copy, snapshot) = session.prepare_recovery(now, due).unwrap();
        let save = Deferred::Save { path: Some(file.to_path_buf()), name: String::new(), snapshot: saved, then };
        let deferred = vec![save, Deferred::Recovery { path: copy.clone(), snapshot }];
        (Desk { session, closing: false, deferred, data: dir.to_path_buf() }, copy)
    }

    /// Serves everything the desk recorded, as the window's shell does.
    fn serve(desk: Desk) -> Desk {
        let state = std::sync::Mutex::new(desk);
        crate::deferred::serve(&state, &mut NoDialog, |desk| std::mem::take(&mut desk.deferred), Desk::apply);
        state.into_inner().unwrap()
    }

    #[test]
    fn a_recovery_copy_written_after_its_show_was_saved_and_replaced_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("concert.softlight");
        // « Enregistrer » before a new show: the copy of the old show is
        // written once the new, untitled one is in place, where the new
        // one keeps its own.
        let (desk, copy) = save_and_copy_in_one_frame(dir.path(), &file, Some(Intent::New));
        let desk = serve(desk);
        assert!(file.exists());
        assert!(!copy.exists(), "the copy of the show just saved is not left behind");
        assert_eq!(session::pending_recovery(None, dir.path()), None, "no needless question at the next launch");
        assert!(desk.deferred.is_empty());
        let patch = sl_show::Show::new();
        assert!(desk.session.recovery_due(Current { canvas: "autre", patch: &patch }, Instant::now() + session::RECOVERY_EVERY), "and nothing was noted on the new show");
    }

    #[test]
    fn a_recovery_copy_written_while_softlight_closes_after_a_save_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("concert.softlight");
        let (desk, _) = save_and_copy_in_one_frame(dir.path(), &file, Some(Intent::Quit));
        let desk = serve(desk);
        assert!(desk.closing);
        assert_eq!(session::pending_recovery(Some(&file), dir.path()), None);
        assert_eq!(session::pending_recovery(None, dir.path()), None);
    }

    #[test]
    fn a_recovery_copy_of_a_show_still_open_and_unsaved_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let patch = sl_show::Show::new();
        let mut session = Session::new(dir.path(), Current { canvas: "vide", patch: &patch });
        let due = Instant::now() + session::RECOVERY_EVERY + Duration::from_secs(1);
        let (copy, snapshot) = session.prepare_recovery(Current { canvas: "une surface", patch: &patch }, due).unwrap();
        let desk = Desk { session, closing: false, deferred: vec![Deferred::Recovery { path: copy.clone(), snapshot }], data: dir.path().to_path_buf() };
        serve(desk);
        assert!(copy.exists());
        assert_eq!(session::pending_recovery(None, dir.path()), Some(copy), "offered if softlight closes unexpectedly");
    }

    #[test]
    fn a_line_left_by_a_view_reaches_the_status_bar_once() {
        let ctx = egui::Context::default();
        notify(&ctx, "import SVG impossible", true);
        notify(&ctx, "Surfaces exportées", false);
        assert_eq!(take_notice(&ctx), Some(("Surfaces exportées".to_owned(), false)), "the later line wins");
        assert_eq!(take_notice(&ctx), None);
    }
}
