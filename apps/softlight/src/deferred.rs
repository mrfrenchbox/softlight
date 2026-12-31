//! Work the window's thread does once the application's lock is released:
//! the native file dialogs (open a show, save as, GDTF file, SVG import
//! and export, media to add), which hold that thread until the user
//! answers, and the disk work that follows (writing a show or its recovery
//! copy, reading a GDTF or SVG file, a folder of media). Done under the lock, they would stop the playback
//! thread, and the light with it, for as long as a dialog stays open.
//!
//! During a frame, under the lock, the application only records what is
//! asked: `files.rs` pushes `Deferred` items itself (`DesignApp::defer`),
//! and a view that only has egui's context leaves an `Ask` (`ask`), turned
//! into an item at the end of the frame (`DesignApp::collect_asked`, where
//! Live mode's rules are checked). After the frame the window's shell
//! (`shell.rs`) calls `serve`: each item runs with the lock free, then its
//! `Outcome` is applied under the lock again (`DesignApp::apply_outcome`).
//! For the user nothing changes: the dialog opens on the click, and the
//! window waits for it.
//!
//! While a dialog is open the playback thread keeps the light going, but
//! the window's thread draws nothing: the output windows stay on their
//! last picture and the blackout key is not read. So Live mode opens no
//! file dialog at all (`Show::file_actions_allowed`): what would open one
//! is refused with a line in the status bar (`collect_asked` here,
//! `files.rs` for « Ouvrir… » and « Enregistrer sous… »). Saving a show
//! that has its file, and the recovery copy, open none and go on in Live.
//!
//! Between the moment a piece of work is recorded and the moment its
//! outcome is applied, other outcomes of the same batch may have been
//! applied: a save, and with it another show put in place or softlight
//! closing. An outcome is therefore checked against the state it finds
//! (`finish_recovery` removes a recovery copy that is nobody's any more).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::dialogs::Intent;
use crate::export_3d::{Exported, Plan};
use crate::fixture_library::{Done, Work};
use crate::media;
use crate::media_add::{Gathered, gather};
use crate::missing_files::{self, Found, Missing};
use crate::session::{self, Snapshot};
use crate::svg;
use crate::threads::lock;

/// Rounds of deferred work served after one frame at most: applying an
/// outcome may ask for more (a stale recovery copy to remove; never more
/// than one more round today).
const MAX_ROUNDS: usize = 4;

/// What a view asks for when it has no reach to the application: left in
/// egui's memory (`ask`), read at the end of the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Pick an SVG file and import its shapes as surfaces.
    ImportSvg,
    /// Write every surface to an SVG file.
    ExportSvg,
    /// Write the plan's fixtures to an MVR file (`export_3d.rs`).
    ExportPlan,
    /// Pick a fixture sheet (GDTF or another program's) for the add dialog.
    Gdtf,
    /// Pick a show file and take its MIDI assignments.
    ImportMidi,
    /// Pick a sound file for a big timeline (`timelines_ui/songs.rs`).
    Song,
    /// Pick images and videos for the library (`media_add.rs`).
    AddFiles,
    /// Pick a folder of images and videos for the library.
    AddFolder,
}

/// What decides whether something asked for may open its dialog.
#[derive(Debug, Clone, Copy)]
struct Rules {
    /// The layout may change (`Show::layout_editable`: not in Live).
    layout_editable: bool,
    /// The patch may change (`Show::patch_editable`: not in Live).
    patch_editable: bool,
    /// The add dialog, which the GDTF button belongs to, is open.
    add_dialog_open: bool,
    /// A file dialog may open (`Show::file_actions_allowed`: not in Live,
    /// where it would freeze the output windows and the blackout key).
    file_dialogs: bool,
}

impl Rules {
    /// Live opens no file dialog, whatever is asked: not even an export,
    /// which changes nothing in the show. Besides, the layout must be
    /// editable for an SVG import, the patch for a GDTF type, and a GDTF
    /// file is for the add dialog only.
    const fn allow(self, asked: Ask) -> bool {
        self.file_dialogs
            && match asked {
                Ask::ImportSvg | Ask::Song => self.layout_editable,
                Ask::Gdtf => self.patch_editable && self.add_dialog_open,
                Ask::ExportSvg | Ask::ExportPlan | Ask::ImportMidi | Ask::AddFiles | Ask::AddFolder => true,
            }
    }

    /// What the status bar says when something asked for is refused, if
    /// the user is to be told: that Live opens no file dialog. (A GDTF
    /// button that outlived its dialog is refused without a word.)
    const fn refusal(self) -> Option<&'static str> {
        if self.file_dialogs { None } else { Some(crate::edit_rules::FILE_ACTION_LOCKED) }
    }
}

/// One piece of work for the window's thread, the lock released.
#[derive(Debug)]
pub enum Deferred {
    /// « Ouvrir… »: ask which show file.
    OpenShow,
    /// Write the show.
    Save {
        /// Its file; `None` asks where (« Enregistrer sous… », or a show
        /// never saved).
        path: Option<PathBuf>,
        /// The file name the dialog proposes.
        name: String,
        /// The show as it was when the save was asked.
        snapshot: Snapshot,
        /// What the user was doing when asked to save first (close, open
        /// another show…): carried out once the show is saved.
        then: Option<Intent>,
    },
    /// Write the recovery copy at `path`.
    Recovery { path: PathBuf, snapshot: Snapshot },
    /// Remove the recovery copy at `path`, written for a show that was
    /// saved or replaced meanwhile (`DesignApp::finish_recovery`).
    DiscardCopy { path: PathBuf },
    /// « Fichier… » of the add dialog: ask which fixture sheet, and read
    /// it.
    Gdtf,
    /// Something with the fixture library's files (`fixture_library.rs`).
    Library(Work),
    /// Ask which SVG file, and read its drawing.
    ImportSvg,
    /// Ask where, and write `text` (the surfaces as SVG) there.
    ExportSvg { text: String },
    /// Ask where, and write the plan as an MVR file there.
    ExportPlan(Plan),
    /// Ask which show file, and read its MIDI assignments.
    ImportMidi,
    /// Ask which sound file a big timeline plays.
    Song,
    /// Ask which images and videos join the library.
    AddFiles,
    /// Ask which folder's images and videos join the library.
    AddFolder,
    /// Look for images and videos in what was dropped on the window;
    /// in its folders too, if they may be read (`folders`).
    Dropped { paths: Vec<PathBuf>, folders: bool },
    /// The alert's search buttons: look for what `missing` lists in
    /// `folder` (`None`: ask which), and copy the materials found into
    /// `materials`.
    Search { missing: Missing, materials: PathBuf, folder: Option<PathBuf> },
}

/// What a piece of work gave, to apply under the lock.
#[derive(Debug)]
pub enum Outcome {
    /// The show file picked to open.
    OpenShow(PathBuf),
    /// The show was written at `path`, or could not be (`written`).
    Saved { path: PathBuf, snapshot: Snapshot, written: Result<(), String>, then: Option<Intent> },
    /// The recovery copy was written at `path`, or could not be. The show
    /// it was made for may have been saved or replaced since.
    Recovery { path: PathBuf, snapshot: Snapshot, written: Result<(), String> },
    /// A recovery copy that is nobody's any more could not be removed: why.
    CopyNotDiscarded(String),
    /// The fixture sheet picked, and what reading it gave.
    Gdtf { path: PathBuf, read: Result<Box<sl_library::Sheet>, String> },
    /// What a work on the fixture library gave.
    Library(Done),
    /// The SVG file picked: the name for its surfaces, and its drawing.
    SvgRead { name: String, read: Result<svg::Drawing, svg::SvgError> },
    /// The surfaces were written at this path, or why they could not be.
    SvgExported(Result<PathBuf, String>),
    /// The plan was written, or why it could not be.
    PlanExported(Result<Exported, String>),
    /// The show file picked, and its MIDI assignments.
    MidiRead { path: PathBuf, read: Result<crate::midi::import::Imported, String> },
    /// The sound file picked; it is read in the background afterwards.
    SongPicked(PathBuf),
    /// The images and videos picked or dropped.
    MediaGathered(Gathered),
    /// The folder was searched.
    Searched(Found),
    /// No folder was picked: what was missing still is.
    SearchCancelled(Missing),
}

/// Asks the user for a file. The real one opens the system's dialogs and
/// blocks until they close; tests answer at once.
pub trait Chooser {
    /// A file to open, among those named `kind` with these extensions.
    fn open(&mut self, kind: &str, extensions: &[&str]) -> Option<PathBuf>;
    /// Files to open, one or several; none if cancelled. One at most by
    /// default, asked as `open` does.
    fn open_several(&mut self, kind: &str, extensions: &[&str]) -> Vec<PathBuf> {
        self.open(kind, extensions).into_iter().collect()
    }
    /// Where to save a file of that `kind`, `name` proposed.
    fn save(&mut self, kind: &str, extensions: &[&str], name: &str) -> Option<PathBuf>;
    /// A folder to look in, `title` on the dialog. Never answers by
    /// default, so a chooser that opens no dialog needs no change.
    fn folder(&mut self, _title: &str) -> Option<PathBuf> {
        None
    }
}

/// The system's own file dialogs (`rfd`), on the window's thread. Each
/// belongs to softlight's main window (`parent`, the window eframe hands
/// its frame for): it opens over it and stays in front of it.
#[derive(Clone, Copy)]
pub struct Native<'a> {
    /// The main window, as eframe gives it to `Shell::ui` and
    /// `Shell::logic`.
    pub parent: &'a eframe::Frame,
}

impl std::fmt::Debug for Native<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Native").finish_non_exhaustive()
    }
}

impl Native<'_> {
    /// A file dialog for files named `kind` with these extensions, owned
    /// by the main window (where the system gives the window's handle;
    /// elsewhere the dialog simply has no owner).
    fn dialog(&self, kind: &str, extensions: &[impl ToString]) -> rfd::FileDialog {
        rfd::FileDialog::new().add_filter(kind, extensions).set_parent(self.parent)
    }
}

/// The extensions a dialog shows files of. On Linux some of the system's
/// dialogs tell `.JPG` from `.jpg`, and cameras write the first: in
/// capitals too. Windows and macOS never do.
fn any_case(extensions: &[&str]) -> Vec<String> {
    let capitals = extensions.iter().filter(|_| cfg!(target_os = "linux")).map(|e| e.to_uppercase());
    extensions.iter().map(|e| (*e).to_owned()).chain(capitals).collect()
}

impl Chooser for Native<'_> {
    fn open(&mut self, kind: &str, extensions: &[&str]) -> Option<PathBuf> {
        self.dialog(kind, &any_case(extensions)).pick_file()
    }

    fn open_several(&mut self, kind: &str, extensions: &[&str]) -> Vec<PathBuf> {
        self.dialog(kind, &any_case(extensions)).pick_files().unwrap_or_default()
    }

    fn save(&mut self, kind: &str, extensions: &[&str], name: &str) -> Option<PathBuf> {
        self.dialog(kind, extensions).set_file_name(name).save_file()
    }

    fn folder(&mut self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().set_title(title).set_parent(self.parent).pick_folder()
    }
}

/// `path` with the show files' extension, whatever was typed.
fn as_show_file(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none_or(|e| e != session::EXTENSION) {
        path.set_extension(session::EXTENSION);
    }
    path
}

impl Deferred {
    /// Does the work: the dialog if there is one, then the disk. `None`
    /// when the user cancelled the dialog (nothing then happens). Must be
    /// called without the application's lock.
    pub fn run(self, chooser: &mut dyn Chooser) -> Option<Outcome> {
        const SHOW_FILES: &str = "Show softlight";
        match self {
            Self::OpenShow => chooser.open(SHOW_FILES, &[session::EXTENSION]).map(Outcome::OpenShow),
            Self::Save { path, name, snapshot, then } => {
                let path = match path {
                    Some(path) => path,
                    None => as_show_file(chooser.save(SHOW_FILES, &[session::EXTENSION], &name)?),
                };
                let written = snapshot.write_to(&path).map_err(|e| e.to_string());
                Some(Outcome::Saved { path, snapshot, written, then })
            }
            Self::Recovery { path, snapshot } => {
                let written = snapshot.write_recovery_to(&path).map_err(|e| e.to_string());
                Some(Outcome::Recovery { path, snapshot, written })
            }
            // Removed: nothing more to say.
            Self::DiscardCopy { path } => session::discard_copy(&path).err().map(|e| Outcome::CopyNotDiscarded(e.to_string())),
            Self::Gdtf => {
                let path = chooser.open("Fiche de projecteur", &sl_library::EXTENSIONS)?;
                let read = sl_library::read_file(&path).map(Box::new).map_err(|e| e.to_string());
                Some(Outcome::Gdtf { path, read })
            }
            Self::Library(work) => work.run(chooser, crate::data_paths::fixtures()).map(Outcome::Library),
            Self::ImportSvg => {
                let path = chooser.open("SVG", &["svg"])?;
                let (name, read) = svg::read_file(&path);
                Some(Outcome::SvgRead { name, read })
            }
            Self::ExportSvg { text } => {
                let path = chooser.save("SVG", &["svg"], "surfaces.svg")?;
                let written = std::fs::write(&path, text).map_err(|e| e.to_string());
                Some(Outcome::SvgExported(written.map(|()| path)))
            }
            Self::ExportPlan(plan) => plan.export(chooser, &[crate::data_paths::fixtures(), crate::data_paths::packs()]).map(Outcome::PlanExported),
            Self::ImportMidi => {
                let path = chooser.open(SHOW_FILES, &[session::EXTENSION])?;
                let read = crate::midi::import::read(&path);
                Some(Outcome::MidiRead { path, read })
            }
            Self::Song => chooser.open("Fichier son", &crate::timelines_ui::songs::EXTENSIONS).map(Outcome::SongPicked),
            Self::AddFiles => {
                let paths = chooser.open_several("Images, vidéos et dessins laser", &[&media::IMAGE_FILES[..], &media::VIDEO_FILES[..], &crate::laser_media::LASER_FILES[..]].concat());
                (!paths.is_empty()).then(|| Outcome::MediaGathered(gather(&paths, true)))
            }
            Self::AddFolder => chooser.folder("Dossier à ajouter, avec ses sous-dossiers").map(|folder| Outcome::MediaGathered(gather(&[folder], true))),
            Self::Dropped { paths, folders } => Some(Outcome::MediaGathered(gather(&paths, folders))),
            Self::Search { missing, materials, folder } => match folder.or_else(|| chooser.folder("Dossier où chercher les fichiers qui manquent")) {
                Some(folder) => Some(Outcome::Searched(missing_files::search(&missing, &folder, &materials))),
                None => Some(Outcome::SearchCancelled(missing)),
            },
        }
    }
}

/// Where views leave what they ask for, in egui's memory.
fn asked_id() -> egui::Id {
    egui::Id::new("softlight: travail demandé par une vue")
}

/// Asks for a dialog from a view that only has egui's context. It opens
/// once the frame is drawn.
pub fn ask(ctx: &egui::Context, what: Ask) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<Ask>>(asked_id()).push(what));
}

/// What views asked for since the last call, in order.
#[must_use]
pub fn take_asked(ctx: &egui::Context) -> Vec<Ask> {
    ctx.data_mut(|d| d.remove_temp::<Vec<Ask>>(asked_id())).unwrap_or_default()
}

/// Runs the work recorded in `state`, the lock released while each piece
/// runs: `take` empties the record under the lock, `apply` puts each
/// outcome back under it. Called by the window's shell after each frame,
/// on the window's thread, never with the lock held.
pub fn serve<T>(state: &Mutex<T>, chooser: &mut dyn Chooser, take: impl Fn(&mut T) -> Vec<Deferred>, apply: impl Fn(&mut T, Outcome)) {
    for _ in 0..MAX_ROUNDS {
        let work = take(&mut lock(state));
        if work.is_empty() {
            return;
        }
        for item in work {
            // No lock here: a dialog may stay open for minutes.
            let outcome = item.run(chooser);
            if let Some(outcome) = outcome {
                apply(&mut lock(state), outcome);
            }
        }
    }
}

impl crate::DesignApp {
    /// Records work to do once the frame is over and the lock released.
    pub(crate) fn defer(&mut self, work: Deferred) {
        self.deferred.push(work);
    }

    /// The work recorded, emptied: for `serve`.
    pub(crate) fn take_deferred(&mut self) -> Vec<Deferred> {
        std::mem::take(&mut self.deferred)
    }

    /// At the end of a frame: what the views asked for becomes work, where
    /// the rules allow it (Live opens no file dialog, and says so in the
    /// status bar; the GDTF button belongs to the add dialog).
    pub(crate) fn collect_asked(&mut self, ctx: &egui::Context) {
        self.collect_library_work();
        for asked in take_asked(ctx) {
            let rules = Rules {
                layout_editable: self.show.layout_editable(),
                patch_editable: self.show.patch_editable(),
                add_dialog_open: self.patch_view.add.is_some(),
                file_dialogs: self.show.file_actions_allowed(),
            };
            if !rules.allow(asked) {
                if let Some(why) = rules.refusal() {
                    self.files.tell(why, false);
                }
                continue;
            }
            match asked {
                Ask::ImportSvg => self.defer(Deferred::ImportSvg),
                Ask::Gdtf => self.defer(Deferred::Gdtf),
                Ask::ImportMidi => self.defer(Deferred::ImportMidi),
                Ask::Song => self.defer(Deferred::Song),
                Ask::AddFiles => self.defer(Deferred::AddFiles),
                Ask::AddFolder => self.defer(Deferred::AddFolder),
                Ask::ExportSvg => {
                    // The surfaces as they are now: the show is not read
                    // again once the lock is released.
                    let text = svg::export(&self.show.surfaces, self.show.stage.size());
                    self.defer(Deferred::ExportSvg { text });
                }
                Ask::ExportPlan => {
                    let plan = Plan::of(&self.show, self.patch.patch());
                    if plan.is_empty() {
                        self.files.tell("Aucun projecteur patché sur le plan : rien à exporter en 3D", true);
                    } else {
                        self.defer(Deferred::ExportPlan(plan));
                    }
                }
            }
        }
    }

    /// Applies what a piece of deferred work gave, under the lock again.
    /// Since the work was recorded, the show has played (the playback
    /// thread), and the outcomes served before this one in the same batch
    /// were applied: a save may have put another show in place, or be
    /// closing softlight. Each outcome is checked against what it finds
    /// (the rules for an SVG or a GDTF type, the session for a recovery
    /// copy).
    pub(crate) fn apply_outcome(&mut self, ctx: &egui::Context, outcome: Outcome) {
        match outcome {
            Outcome::OpenShow(path) => self.open_picked(ctx, path),
            Outcome::Saved { path, snapshot, written, then } => self.finish_save(ctx, &path, &snapshot, written, then),
            Outcome::Recovery { path, snapshot, written } => self.finish_recovery(path, &snapshot, written),
            Outcome::CopyNotDiscarded(e) => self.files.tell(format!("copie de secours non supprimée : {e}"), true),
            Outcome::Gdtf { path, read } => self.gdtf_picked(&path, read),
            Outcome::Library(done) => self.library_done(done),
            Outcome::SvgRead { name, read } => {
                // Checked again: the rule is the show's, not the dialog's.
                if self.show.layout_editable() {
                    let (text, error) = svg::import_read(&mut self.show, &name, read);
                    self.files.tell(text, error);
                }
            }
            Outcome::SvgExported(Ok(path)) => self.files.tell(format!("Surfaces exportées : {}", path.display()), false),
            Outcome::SvgExported(Err(e)) => self.files.tell(format!("export SVG impossible : {e}"), true),
            Outcome::PlanExported(exported) => {
                let (text, error) = crate::export_3d::message(&exported);
                self.files.tell(text, error);
            }
            Outcome::MidiRead { path, read } => {
                let (text, error) = crate::midi::import::apply(&mut self.show, &path, read);
                self.files.tell(text, error);
            }
            Outcome::SongPicked(path) => self.panels.timelines.songs.picked(path),
            Outcome::MediaGathered(gathered) => self.media_gathered(&gathered),
            Outcome::Searched(found) => self.search_done(found),
            Outcome::SearchCancelled(missing) => self.search_cancelled(missing),
        }
    }

    /// The GDTF file picked for the add dialog: its type joins the patch,
    /// if the dialog is still open and the patch may change. A maker's
    /// GDTF file also joins the fixture library, as it is: the next show
    /// finds it there, and the 3D export takes its shape.
    fn gdtf_picked(&mut self, path: &Path, read: Result<Box<sl_library::Sheet>, String>) {
        if !self.show.patch_editable() {
            return;
        }
        if let Some(dialog) = self.patch_view.add.as_mut() {
            if let Ok(sheet) = &read {
                self.panels.fixtures.library.ask(Work::Keep { path: path.to_owned(), fixture_type: sheet.fixture_type.clone() });
            }
            self.patch_view.message = Some(crate::add_fixtures::sheet_read(path, read, dialog, &mut self.show, &mut self.patch));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Current, Session};

    /// Answers the dialogs at once, noting whether the state's lock was
    /// free each time one "opened".
    struct Fake<'a, T> {
        state: &'a Mutex<T>,
        answer: Option<PathBuf>,
        asked: Vec<String>,
        lock_was_free: Vec<bool>,
    }

    impl<'a, T> Fake<'a, T> {
        fn new(state: &'a Mutex<T>, answer: Option<PathBuf>) -> Self {
            Self { state, answer, asked: Vec::new(), lock_was_free: Vec::new() }
        }

        fn note(&mut self, what: String) -> Option<PathBuf> {
            self.asked.push(what);
            self.lock_was_free.push(self.state.try_lock().is_ok());
            self.answer.clone()
        }
    }

    impl<T> Chooser for Fake<'_, T> {
        fn open(&mut self, kind: &str, extensions: &[&str]) -> Option<PathBuf> {
            self.note(format!("ouvrir {kind} {extensions:?}"))
        }

        fn save(&mut self, kind: &str, extensions: &[&str], name: &str) -> Option<PathBuf> {
            self.note(format!("enregistrer {kind} {extensions:?} {name}"))
        }

        fn folder(&mut self, title: &str) -> Option<PathBuf> {
            self.note(format!("dossier {title}"))
        }
    }

    /// A stand-in for the application: the work recorded, what came back.
    #[derive(Debug, Default)]
    struct App {
        deferred: Vec<Deferred>,
        applied: Vec<String>,
    }

    fn served(app: App, answer: Option<PathBuf>) -> (App, Vec<String>, Vec<bool>) {
        let state = Mutex::new(app);
        let mut chooser = Fake::new(&state, answer);
        serve(&state, &mut chooser, |app| std::mem::take(&mut app.deferred), |app, outcome| app.applied.push(format!("{outcome:?}")));
        let (asked, free) = (chooser.asked, chooser.lock_was_free);
        (state.into_inner().unwrap(), asked, free)
    }

    /// A new session and its show as it is with `canvas`, ready to write.
    fn snapshot(canvas: &str) -> (Session, Snapshot, tempfile::TempDir, sl_show::Show) {
        let dir = tempfile::tempdir().unwrap();
        let patch = sl_show::Show::new();
        let session = Session::new(dir.path(), Current { canvas: "vide", patch: &patch });
        let snapshot = session.prepare(Current { canvas, patch: &patch });
        (session, snapshot, dir, patch)
    }

    #[test]
    fn a_dialog_runs_with_the_lock_free_and_its_answer_is_applied() {
        let picked = PathBuf::from("C:/shows/concert.softlight");
        let (app, asked, free) = served(App { deferred: vec![Deferred::OpenShow], applied: Vec::new() }, Some(picked));
        assert_eq!(asked, ["ouvrir Show softlight [\"softlight\"]"]);
        assert_eq!(free, [true], "the playback thread can take the lock while the dialog is open");
        assert_eq!(app.applied.len(), 1);
        assert!(app.applied[0].starts_with("OpenShow("), "{:?}", app.applied);
        assert!(app.deferred.is_empty());
    }

    #[test]
    fn a_cancelled_dialog_changes_nothing() {
        let work = vec![Deferred::OpenShow, Deferred::Gdtf, Deferred::ImportSvg, Deferred::ExportSvg { text: "<svg/>".to_owned() }];
        let (app, asked, free) = served(App { deferred: work, applied: Vec::new() }, None);
        assert_eq!(asked.len(), 4, "each was asked");
        assert!(free.iter().all(|free| *free));
        assert!(app.applied.is_empty(), "{:?}", app.applied);
    }

    #[test]
    fn the_search_for_missing_files_asks_for_a_folder_with_the_lock_free() {
        let (stick, mine) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(stick.path().join("vague.fs"), "la vague").unwrap();
        let missing = Missing { materials: vec!["vague.fs".to_owned(), "eclair.fs".to_owned()], media: Vec::new() };
        let search = Deferred::Search { missing: missing.clone(), materials: mine.path().to_path_buf(), folder: None };
        let (app, asked, free) = served(App { deferred: vec![search], applied: Vec::new() }, Some(stick.path().to_path_buf()));
        assert_eq!(asked.len(), 1);
        assert_eq!(free, [true], "the dialog and the reading of the folder do not hold the lock");
        assert!(app.applied[0].starts_with("Searched("), "{:?}", app.applied);
        assert_eq!(std::fs::read_to_string(mine.path().join("vague.fs")).unwrap(), "la vague");
        // No folder picked: the alert comes back with the same list.
        let search = Deferred::Search { missing: missing.clone(), materials: mine.path().to_path_buf(), folder: None };
        let (app, _, _) = served(App { deferred: vec![search], applied: Vec::new() }, None);
        assert_eq!(app.applied, [format!("{:?}", Outcome::SearchCancelled(missing.clone()))]);
        // The show's own folder: searched below too, and nothing is asked.
        let show = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(show.path().join("medias/fs")).unwrap();
        std::fs::write(show.path().join("medias/fs/Eclair.fs"), "l'éclair").unwrap();
        let search = Deferred::Search { missing, materials: mine.path().to_path_buf(), folder: Some(show.path().to_path_buf()) };
        let (app, asked, _) = served(App { deferred: vec![search], applied: Vec::new() }, None);
        assert!(asked.is_empty(), "{asked:?}");
        assert!(app.applied[0].starts_with("Searched("), "{:?}", app.applied);
        assert_eq!(std::fs::read_to_string(mine.path().join("eclair.fs")).unwrap(), "l'éclair");
    }

    #[test]
    fn media_are_picked_and_their_folder_read_with_the_lock_free() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Lave.MP4"), "").unwrap();
        let (app, asked, free) = served(App { deferred: vec![Deferred::AddFiles], applied: Vec::new() }, Some(dir.path().join("Lave.MP4")));
        assert_eq!(asked, [r#"ouvrir Images, vidéos et dessins laser ["png", "jpg", "jpeg", "mp4", "mov", "avi", "mkv", "webm", "m4v", "ild"]"#]);
        assert!(app.applied[0].starts_with("MediaGathered(") && app.applied[0].contains("Lave.MP4"), "{:?}", app.applied);
        assert_eq!(free, [true]);
        let (app, asked, free) = served(App { deferred: vec![Deferred::AddFolder], applied: Vec::new() }, Some(dir.path().to_path_buf()));
        assert_eq!(asked, ["dossier Dossier à ajouter, avec ses sous-dossiers"]);
        assert!(app.applied[0].contains("Lave.MP4"), "{:?}", app.applied);
        assert_eq!(free, [true]);
        // Cancelled: nothing happens, no line says anything.
        let (app, asked, _) = served(App { deferred: vec![Deferred::AddFiles, Deferred::AddFolder], applied: Vec::new() }, None);
        assert_eq!(asked.len(), 2);
        assert!(app.applied.is_empty(), "{:?}", app.applied);
    }

    #[test]
    fn a_dialog_on_linux_shows_files_named_in_capitals_too() {
        let shown = any_case(&["jpg", "mp4"]);
        assert_eq!(shown[..2], ["jpg", "mp4"]);
        assert_eq!(shown.len(), if cfg!(target_os = "linux") { 4 } else { 2 }, "{shown:?}");
    }

    #[test]
    fn save_as_asks_where_then_writes_the_show_there() {
        let (mut session, snapshot, dir, patch) = snapshot("une surface");
        // Typed without the extension: it is added.
        let typed = dir.path().join("concert");
        let state = Mutex::new(());
        let mut chooser = Fake::new(&state, Some(typed));
        let work = Deferred::Save { path: None, name: "Sans titre.softlight".to_owned(), snapshot, then: Some(Intent::New) };
        let Some(Outcome::Saved { path, snapshot, written, then }) = work.run(&mut chooser) else { panic!("saved") };
        assert_eq!(chooser.asked, ["enregistrer Show softlight [\"softlight\"] Sans titre.softlight"]);
        assert_eq!(path, dir.path().join("concert.softlight"));
        assert_eq!(written, Ok(()));
        assert_eq!(then, Some(Intent::New), "what was waiting for the save comes back with it");
        // Applied under the lock: the session now says saved, and the file
        // opens with what was prepared.
        session.saved_to(&path, &snapshot);
        assert!(!session.is_modified(Current { canvas: "une surface", patch: &patch }));
        assert!(session.is_modified(Current { canvas: "changée depuis", patch: &patch }));
        let (_, canvas, _) = Session::open(&path, dir.path()).unwrap();
        assert_eq!(canvas.as_deref(), Some("une surface"));
    }

    #[test]
    fn a_show_with_a_file_is_saved_without_a_dialog() {
        let (_, snapshot, dir, _) = snapshot("a");
        let path = dir.path().join("concert.softlight");
        let state = Mutex::new(());
        let mut chooser = Fake::new(&state, None);
        let work = Deferred::Save { path: Some(path.clone()), name: String::new(), snapshot, then: None };
        assert!(matches!(work.run(&mut chooser), Some(Outcome::Saved { written: Ok(()), .. })));
        assert!(chooser.asked.is_empty(), "no dialog");
        assert!(path.exists());
    }

    #[test]
    fn a_save_that_fails_says_why_and_the_recovery_copy_makes_its_folder() {
        let (_, snapshot, dir, _) = snapshot("a");
        let state = Mutex::new(());
        let mut chooser = Fake::new(&state, None);
        // A folder where the file should be: the disk refuses.
        let work = Deferred::Save { path: Some(dir.path().to_path_buf()), name: String::new(), snapshot: snapshot.clone(), then: None };
        let Some(Outcome::Saved { written, .. }) = work.run(&mut chooser) else { panic!("an outcome") };
        assert!(written.is_err());
        let copy = dir.path().join("copies").join("sans-titre.softlight.secours");
        let work = Deferred::Recovery { path: copy.clone(), snapshot };
        assert!(matches!(work.run(&mut chooser), Some(Outcome::Recovery { written: Ok(()), .. })));
        assert!(copy.exists());
    }

    #[test]
    fn an_svg_is_read_and_another_written_outside_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let drawing = dir.path().join("Plan de scène.svg");
        std::fs::write(&drawing, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="4" height="2"/></svg>"#).unwrap();
        let state = Mutex::new(());
        let mut chooser = Fake::new(&state, Some(drawing));
        let Some(Outcome::SvgRead { name, read }) = Deferred::ImportSvg.run(&mut chooser) else { panic!("read") };
        assert_eq!(name, "Plan de scène");
        let mut show = crate::model::Show::empty(Path::new("pas-de-materiaux"));
        let (line, check) = svg::import_read(&mut show, &name, read);
        assert!(!check && line.contains("1 surface(s)"), "{line}");
        assert_eq!(show.surfaces.len(), 1);
        // Export: the text prepared under the lock is what the file holds.
        let out = dir.path().join("surfaces.svg");
        let mut chooser = Fake::new(&state, Some(out.clone()));
        let text = svg::export(&show.surfaces, show.stage.size());
        let Some(Outcome::SvgExported(Ok(path))) = (Deferred::ExportSvg { text: text.clone() }).run(&mut chooser) else { panic!("written") };
        assert_eq!(std::fs::read_to_string(path).unwrap(), text);
        assert_eq!(chooser.asked, ["enregistrer SVG [\"svg\"] surfaces.svg"]);
    }

    #[test]
    fn a_gdtf_file_that_cannot_be_read_comes_back_with_the_reason() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("lyre.gdtf");
        std::fs::write(&file, b"pas un fichier gdtf").unwrap();
        let state = Mutex::new(());
        let mut chooser = Fake::new(&state, Some(file.clone()));
        let Some(Outcome::Gdtf { path, read }) = Deferred::Gdtf.run(&mut chooser) else { panic!("an outcome") };
        assert_eq!(path, file);
        assert!(read.is_err());
        // Applied: the dialog says why, the patch is untouched.
        let mut patch = sl_show::Show::new();
        let types = patch.patch().types.len();
        let mut show = crate::model::Show::empty(Path::new("pas-de-materiaux"));
        let mut dialog = crate::add_fixtures::AddDialog::new(&patch, crate::model::Kind::MovingHead);
        let (message, error) = crate::add_fixtures::sheet_read(&path, read, &mut dialog, &mut show, &mut patch);
        assert!(error && message.contains("lyre.gdtf"), "{message}");
        assert_eq!(patch.patch().types.len(), types);
    }

    #[test]
    fn live_mode_keeps_its_rules_when_a_dialog_is_asked_for() {
        let edit = Rules { layout_editable: true, patch_editable: true, add_dialog_open: true, file_dialogs: true };
        assert!(edit.allow(Ask::ImportSvg) && edit.allow(Ask::ExportSvg) && edit.allow(Ask::Gdtf));
        assert_eq!(edit.refusal(), None);
        let live = Rules { layout_editable: false, patch_editable: false, add_dialog_open: true, file_dialogs: false };
        assert!(!live.allow(Ask::ImportSvg), "the layout is locked");
        assert!(!live.allow(Ask::Gdtf), "the patch is locked");
        assert!(!live.allow(Ask::ExportSvg), "exporting changes nothing, but its dialog would freeze the outputs");
        assert!(!live.allow(Ask::ImportMidi) && edit.allow(Ask::ImportMidi));
        assert_eq!(live.refusal(), Some(crate::edit_rules::FILE_ACTION_LOCKED), "said in the status bar");
        let closed = Rules { add_dialog_open: false, ..edit };
        assert!(!closed.allow(Ask::Gdtf), "the add dialog was closed meanwhile");
        assert_eq!(closed.refusal(), None, "nothing to say");
    }

    #[test]
    fn no_file_dialog_opens_in_live_whatever_else_would_be_allowed() {
        // Only the dialogs are refused: the rule does not lean on the
        // layout's or the patch's own locks.
        let rules = Rules { layout_editable: true, patch_editable: true, add_dialog_open: true, file_dialogs: false };
        for asked in [Ask::ImportSvg, Ask::ExportSvg, Ask::ExportPlan, Ask::Gdtf, Ask::ImportMidi, Ask::Song, Ask::AddFiles, Ask::AddFolder] {
            assert!(!rules.allow(asked), "{asked:?}");
        }
        let mut show = crate::model::Show::empty(Path::new("pas-de-materiaux"));
        assert!(show.file_actions_allowed());
        show.mode = crate::model::Mode::Live;
        assert!(!show.file_actions_allowed());
    }

    #[test]
    fn a_stale_recovery_copy_is_removed_and_one_already_gone_is_no_error() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("sans-titre.softlight.secours");
        std::fs::write(&copy, b"une copie").unwrap();
        let state = Mutex::new(());
        let mut chooser = Fake::new(&state, None);
        assert!((Deferred::DiscardCopy { path: copy.clone() }).run(&mut chooser).is_none());
        assert!(!copy.exists());
        assert!((Deferred::DiscardCopy { path: copy }).run(&mut chooser).is_none(), "already gone");
        assert!(chooser.asked.is_empty(), "no dialog");
    }

    #[test]
    fn what_views_ask_for_is_taken_once_in_order() {
        let ctx = egui::Context::default();
        assert!(take_asked(&ctx).is_empty());
        ask(&ctx, Ask::ExportSvg);
        ask(&ctx, Ask::Gdtf);
        assert_eq!(take_asked(&ctx), [Ask::ExportSvg, Ask::Gdtf]);
        assert!(take_asked(&ctx).is_empty());
    }

    #[test]
    fn work_asked_for_by_an_outcome_is_served_in_the_same_call() {
        // The first outcome records more work; it runs before `serve` ends.
        let state = Mutex::new(App { deferred: vec![Deferred::OpenShow], applied: Vec::new() });
        let mut chooser = Fake::new(&state, Some(PathBuf::from("a.softlight")));
        serve(
            &state,
            &mut chooser,
            |app| std::mem::take(&mut app.deferred),
            |app, outcome| {
                if app.applied.is_empty() {
                    app.deferred.push(Deferred::ImportSvg);
                }
                app.applied.push(format!("{outcome:?}"));
            },
        );
        let asked = chooser.asked.len();
        assert_eq!(asked, 2);
        assert_eq!(lock(&state).applied.len(), 2);
    }
}
