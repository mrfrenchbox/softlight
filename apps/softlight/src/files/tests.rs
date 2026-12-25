//! Tests of `files.rs`: Live mode's refusals, the preferences a review
//! picture leaves alone, saving and the recovery copy in one frame, the
//! recovery copies removed or kept, the status bar's notices.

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
