//! Where softlight finds the folders it reads at run time: the media of the
//! demonstration show (`demo`), the fixture packs that come with it
//! (`packs`), the user's own ISF materials (`materiaux`) and fixture types
//! (`projecteurs`).
//!
//! A portable copy (the release zip) keeps these folders next to the
//! program, so it works on any computer. A program run from the project
//! (`cargo run`, with or without `--release`) has no such folders next to
//! it and uses the project's own: a debug build knows where it was built;
//! any build finds the project around its own place when it sits in the
//! project's build folder (`<project>/target/<profile>/`, `sources_root`).
//! A release build never carries the path of the computer it was built on,
//! which means nothing elsewhere. A release program put where it cannot
//! write (no `materiaux` next to it, and none can be made) keeps the user's
//! materials and fixtures in the user's own softlight folder instead; the
//! demonstration media and the packs are then simply absent.
//! The answer is worked out once, the first time a show is built or opened,
//! on the window's thread.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The demonstration media inside the project, for runs from the sources.
#[cfg(debug_assertions)]
const PROJECT_SAMPLES: Option<&str> = Some(concat!(env!("CARGO_MANIFEST_DIR"), "/demo"));
/// A release build does not carry the place it was built at.
#[cfg(not(debug_assertions))]
const PROJECT_SAMPLES: Option<&str> = None;
/// The user's materials at the top of the project, for runs from the sources.
#[cfg(debug_assertions)]
const PROJECT_MATERIALS: Option<&str> = Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../../materiaux"));
/// A release build does not carry the place it was built at.
#[cfg(not(debug_assertions))]
const PROJECT_MATERIALS: Option<&str> = None;
/// The user's fixture types at the top of the project.
#[cfg(debug_assertions)]
const PROJECT_FIXTURES: Option<&str> = Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../../projecteurs"));
/// A release build does not carry the place it was built at.
#[cfg(not(debug_assertions))]
const PROJECT_FIXTURES: Option<&str> = None;
/// The packs that come with softlight, at the top of the project.
#[cfg(debug_assertions)]
const PROJECT_PACKS: Option<&str> = Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
/// A release build does not carry the place it was built at.
#[cfg(not(debug_assertions))]
const PROJECT_PACKS: Option<&str> = None;
/// The demonstration media, from the project's top folder.
const SAMPLES_IN_PROJECT: &str = "apps/softlight/demo";
/// The application's sources, from the project's top folder: with the
/// workspace's `Cargo.toml`, what tells a softlight project.
const APP_IN_PROJECT: &str = "apps/softlight";
/// Folders looked at above the program's for the project: its build folder
/// is `target/<profile>`, or `target/<machine>/<profile>`.
const LEVELS_TO_PROJECT: usize = 3;
/// Name of the demonstration media folder next to the program.
pub const SAMPLES_FOLDER: &str = "demo";
/// Name of the user's materials folder next to the program.
pub const MATERIALS_FOLDER: &str = "materiaux";
/// Name of the user's fixture library next to the program.
pub const FIXTURES_FOLDER: &str = "projecteurs";
/// Name of the folder of the packs that come with softlight.
pub const PACKS_FOLDER: &str = "packs";

/// The folder holding the demonstration show's images and videos.
#[must_use]
pub fn samples() -> &'static Path {
    static FOUND: OnceLock<PathBuf> = OnceLock::new();
    // Read only: never looked for (or made) in the user's own folder.
    FOUND.get_or_init(|| locate(SAMPLES_FOLDER, PROJECT_SAMPLES, SAMPLES_IN_PROJECT, None))
}

/// The folder holding the user's own ISF materials and effects.
#[must_use]
pub fn materials() -> &'static Path {
    static FOUND: OnceLock<PathBuf> = OnceLock::new();
    FOUND.get_or_init(|| locate(MATERIALS_FOLDER, PROJECT_MATERIALS, MATERIALS_FOLDER, user_folder(MATERIALS_FOLDER)))
}

/// The folder holding the user's fixture library.
#[must_use]
pub fn fixtures() -> &'static Path {
    static FOUND: OnceLock<PathBuf> = OnceLock::new();
    FOUND.get_or_init(|| locate(FIXTURES_FOLDER, PROJECT_FIXTURES, FIXTURES_FOLDER, user_folder(FIXTURES_FOLDER)))
}

/// The folder holding the fixture packs that come with softlight: read
/// only, maybe absent.
#[must_use]
pub fn packs() -> &'static Path {
    static FOUND: OnceLock<PathBuf> = OnceLock::new();
    FOUND.get_or_init(|| locate(PACKS_FOLDER, PROJECT_PACKS, PACKS_FOLDER, None))
}

/// The places one folder may be, in the order `choose` tries them.
#[derive(Debug, Clone, Default)]
struct Places {
    /// Next to the program.
    beside: Option<PathBuf>,
    /// The project's own copy, for a run from the sources.
    project: Option<PathBuf>,
    /// In the user's softlight folder, for a folder softlight writes in.
    user: Option<PathBuf>,
}

/// `folder` among its possible places (see [`choose`]). The project's
/// copy is the one a debug build was built with (`built_at`), or else
/// `in_project` under the project found around the program, if any.
fn locate(folder: &str, built_at: Option<&str>, in_project: &str, user: Option<PathBuf>) -> PathBuf {
    let program = program_folder();
    let around = || program.as_deref().and_then(|dir| sources_root(dir, is_project)).map(|root| root.join(in_project));
    let project = built_at.map(PathBuf::from).or_else(around);
    let places = Places { beside: program.as_deref().map(|dir| dir.join(folder)), project, user };
    choose(places, Path::is_dir, |path| !inside_mac_app(path) && can_be_made(path)).unwrap_or_else(|| PathBuf::from(folder))
}

/// Whether `path` lies inside a Mac application (`….app/Contents/…`). No
/// folder is made there: a file added inside the app breaks its signature
/// and is lost at the next update, so the user's materials go to the
/// user's own softlight folder instead.
fn inside_mac_app(path: &Path) -> bool {
    path.ancestors().any(|dir| dir.file_name().is_some_and(|name| name == "Contents") && dir.parent().and_then(Path::extension).is_some_and(|ext| ext.eq_ignore_ascii_case("app")))
}

/// The project's top folder when the program sits in its build folder
/// (`<project>/target/<profile>/`): the first folder above the program's,
/// within `LEVELS_TO_PROJECT`, that `is_project` recognises. Found from
/// where the program is now, never from where it was built.
fn sources_root(program_folder: &Path, is_project: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    program_folder.ancestors().skip(1).take(LEVELS_TO_PROJECT).find(|dir| is_project(dir)).map(Path::to_path_buf)
}

/// Whether `dir` is the top of a softlight project: the workspace's
/// `Cargo.toml` and the application's sources.
fn is_project(dir: &Path) -> bool {
    dir.join("Cargo.toml").is_file() && dir.join(APP_IN_PROJECT).is_dir()
}

/// The folder the running program sits in, if the system can tell.
fn program_folder() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// `folder` in the user's softlight data folder (on Windows
/// `%APPDATA%\softlight\data`, on macOS
/// `~/Library/Application Support/softlight`), if the system gives one.
fn user_folder(folder: &str) -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "softlight").map(|dirs| dirs.data_dir().join(folder))
}

/// Whether a folder missing at `path` could be made there: its parent
/// takes a new file (tried with a small one, removed at once).
fn can_be_made(path: &Path) -> bool {
    let Some(parent) = path.parent() else { return false };
    let probe = parent.join(format!(".softlight-essai-{}", std::process::id()));
    let made = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe).is_ok();
    if made {
        // Best effort: an empty file left behind harms nothing.
        let _ = std::fs::remove_file(&probe);
    }
    made
}

/// The folder next to the program when it exists; otherwise the project's
/// when it exists (a run from the sources); otherwise the one next
/// to the program if it could be made there (a portable copy expects it: a
/// new material creates it) or if there is no user folder to fall back on;
/// otherwise the user's. `None` only when no place is known at all.
fn choose(places: Places, exists: impl Fn(&Path) -> bool, can_be_made: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let Places { beside, project, user } = places;
    match beside {
        Some(here) if exists(&here) => Some(here),
        _ if project.as_deref().is_some_and(&exists) => project,
        Some(here) if user.is_none() || can_be_made(&here) => Some(here),
        _ => user.or(project),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(beside: Option<&str>, project: Option<&str>, user: Option<&str>) -> Places {
        Places { beside: beside.map(PathBuf::from), project: project.map(PathBuf::from), user: user.map(PathBuf::from) }
    }

    #[test]
    fn nothing_is_made_inside_a_mac_app() {
        assert!(inside_mac_app(Path::new("/Users/a/Applications/softlight.app/Contents/MacOS/materiaux")));
        assert!(!inside_mac_app(Path::new("/Users/a/softlight/materiaux")));
        assert!(!inside_mac_app(Path::new("/Users/a/Contents/MacOS/materiaux")), "a folder named Contents outside an app");
    }

    #[test]
    fn a_portable_copy_uses_the_folder_next_to_the_program() {
        let chosen = choose(places(Some("C:/softlight/demo"), Some("D:/projet/demo"), Some("C:/Users/a/softlight/demo")), |_| true, |_| true);
        assert_eq!(chosen, Some(PathBuf::from("C:/softlight/demo")));
    }

    #[test]
    fn a_run_from_the_sources_uses_the_project_folder() {
        let wanted = PathBuf::from("D:/projet/demo");
        let chosen = choose(places(Some("D:/projet/target/debug/demo"), Some("D:/projet/demo"), None), |p| p == wanted, |_| true);
        assert_eq!(chosen, Some(wanted));
    }

    #[test]
    fn with_neither_folder_the_one_next_to_the_program_is_expected() {
        let beside = PathBuf::from("E:/cle/softlight/materiaux");
        let chosen = choose(places(Some("E:/cle/softlight/materiaux"), Some("D:/absent/materiaux"), Some("C:/Users/a/softlight/materiaux")), |_| false, |_| true);
        assert_eq!(chosen, Some(beside), "it can be made there: a portable copy");
        let fallback = choose(places(None, Some("D:/absent/materiaux"), None), |_| false, |_| false);
        assert_eq!(fallback, Some(PathBuf::from("D:/absent/materiaux")));
    }

    #[test]
    fn a_release_program_never_reads_the_computer_it_was_built_on() {
        // No project place (a release build), the program where nothing
        // can be written: the user's own folder.
        let user = PathBuf::from("C:/Users/a/AppData/Roaming/softlight/data/materiaux");
        let read_only = places(Some("C:/Program Files/softlight/materiaux"), None, Some("C:/Users/a/AppData/Roaming/softlight/data/materiaux"));
        assert_eq!(choose(read_only.clone(), |_| false, |_| false), Some(user));
        assert_eq!(choose(read_only, |_| false, |_| true), Some(PathBuf::from("C:/Program Files/softlight/materiaux")), "writable: next to the program");
        // The demonstration media have no user folder: next to the program
        // or absent, never elsewhere.
        let demo = places(Some("C:/Program Files/softlight/demo"), None, None);
        assert_eq!(choose(demo, |_| false, |_| false), Some(PathBuf::from("C:/Program Files/softlight/demo")));
        assert_eq!(choose(Places::default(), |_| true, |_| true), None);
    }

    #[test]
    fn only_a_debug_build_carries_the_place_it_was_built_at() {
        assert_eq!(PROJECT_SAMPLES.is_some(), cfg!(debug_assertions));
        assert_eq!(PROJECT_MATERIALS.is_some(), cfg!(debug_assertions));
    }

    #[test]
    fn a_program_in_the_build_folder_finds_the_project_around_it() {
        let project = PathBuf::from("D:/projet");
        let is_project = |dir: &Path| dir == project;
        assert_eq!(sources_root(Path::new("D:/projet/target/release"), is_project), Some(project.clone()), "cargo run --release");
        assert_eq!(sources_root(Path::new("D:/projet/target/aarch64-apple-darwin/release"), is_project), Some(project.clone()));
        assert_eq!(sources_root(Path::new("D:/projet"), is_project), None, "not in a build folder");
        assert_eq!(sources_root(Path::new("D:/projet/a/b/c/d"), is_project), None, "too deep to be a build folder");
        // A portable copy anywhere else: no project around it.
        assert_eq!(sources_root(Path::new("E:/cle/softlight"), is_project), None);
    }

    #[test]
    fn this_project_is_recognised_and_holds_what_is_looked_for() {
        // Where the tests are built from: the application's folder, two
        // levels under the project's top.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(is_project(&root), "{}", root.display());
        assert!(!is_project(Path::new(env!("CARGO_MANIFEST_DIR"))), "the application's own folder is not the top");
        assert!(root.join(SAMPLES_IN_PROJECT).is_dir());
        assert!(root.join(MATERIALS_FOLDER).is_dir());
        // As `cargo run` leaves the program: found from the build folder.
        let found = sources_root(&root.join("target").join("release"), is_project).unwrap();
        assert!(found.join(APP_IN_PROJECT).is_dir());
    }

    #[test]
    fn a_folder_can_be_made_where_files_can_be_written() {
        let dir = tempfile::tempdir().unwrap();
        assert!(can_be_made(&dir.path().join("materiaux")));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "the trial file is removed");
        assert!(!can_be_made(&dir.path().join("absent").join("materiaux")), "no parent folder: no");
    }
}
