//! Where the `ffmpeg` program is, and how it is started: only on a file of
//! this computer, without a console window.
//!
//! `find_ffmpeg` runs once per program run (`apps/softlight`, `assets.rs`);
//! the rest each time a process is started, on a decoder's own threads.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where Homebrew and MacPorts put `ffmpeg`: a program started from the
/// Finder or an editor may not have those folders on its PATH.
const MAC_PLACES: [&str; 3] = [
    "/opt/homebrew/bin/ffmpeg",
    "/usr/local/bin/ffmpeg",
    "/opt/local/bin/ffmpeg",
];

/// The `ffmpeg` program: `chosen` (the variable `SOFTLIGHT_FFMPEG`) when
/// it is a file, else one in `beside` (softlight's own folder: a portable
/// copy can carry it), else the first of `paths` (the PATH), else (macOS)
/// where Homebrew and MacPorts put it.
#[must_use]
pub fn find_ffmpeg(
    chosen: Option<OsString>,
    beside: Option<PathBuf>,
    paths: Option<OsString>,
) -> Option<PathBuf> {
    let is_file = |path: &PathBuf| path.is_file();
    if let Some(path) = chosen.map(PathBuf::from).filter(is_file) {
        return Some(path);
    }
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    if let Some(path) = beside.map(|dir| dir.join(name)).filter(is_file) {
        return Some(path);
    }
    let on_path = paths.and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(name))
            .find(is_file)
    });
    let usual: &[&str] = if cfg!(target_os = "macos") {
        &MAC_PLACES
    } else {
        &[]
    };
    on_path.or_else(|| usual.iter().map(PathBuf::from).find(is_file))
}

/// Whether `path` looks like an address rather than a file of this
/// computer. A show file may hold any text as a video's path.
#[must_use]
pub fn is_address(path: &Path) -> bool {
    path.to_string_lossy().contains("://")
}

/// What is said of an address.
pub const NOT_A_LOCAL_FILE: &str = "pas un fichier de cet ordinateur";

/// The arguments that name the input file, before anything about it.
/// `ffmpeg` may only open local files (`-protocol_whitelist file`, which
/// also covers what a playlist or a container would open) and the input
/// goes through the `file:` protocol, so a name such as `concat:…` or
/// `-x` stays a file name. `seek`: options put just before it. An address
/// is refused, with a short reason in French.
pub fn input(path: &Path, seek: &[OsString]) -> Result<Vec<OsString>, String> {
    if is_address(path) {
        return Err(NOT_A_LOCAL_FILE.to_owned());
    }
    let mut file = OsString::from("file:");
    file.push(path.as_os_str());
    let mut args: Vec<OsString> = ["-hide_banner", "-nostdin", "-protocol_whitelist", "file"]
        .iter()
        .map(OsString::from)
        .collect();
    args.extend_from_slice(seek);
    args.push("-i".into());
    args.push(file);
    Ok(args)
}

/// The program, ready to be given arguments: no console window, nothing
/// to read, its output and messages piped.
pub fn command(program: &Path) -> Command {
    let mut command = without_console(Command::new(program));
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Windows' flag for a console program started without a console window
/// (`CREATE_NO_WINDOW`).
#[cfg(windows)]
const NO_CONSOLE_WINDOW: u32 = 0x0800_0000;

/// `command`, set to run without a console window of its own. On Windows
/// a release build of softlight has no console, so each `ffmpeg` got a new
/// one: a terminal window opened in front of softlight for every video
/// played, and took the keyboard. softlight was then no longer the program
/// in front, which some graphics drivers slow down (NVIDIA's « Fréquence
/// d'images max. en arrière-plan » : 60 pictures per second for all its
/// windows together, so 30, 20, 15 with 1, 2, 3 output windows). Elsewhere
/// nothing to do: a child shares its parent's terminal or has none.
#[cfg(windows)]
fn without_console(mut command: Command) -> Command {
    use std::os::windows::process::CommandExt as _;
    command.creation_flags(NO_CONSOLE_WINDOW);
    command
}

/// Outside Windows a child opens no window: `command` as it is.
#[cfg(not(windows))]
fn without_console(command: Command) -> Command {
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_is_found_where_it_was_put() {
        let dir = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        let program = dir.path().join(name);
        std::fs::write(&program, b"").unwrap();
        let chosen = find_ffmpeg(Some(program.clone().into()), None, None);
        assert_eq!(chosen, Some(program.clone()), "chosen by SOFTLIGHT_FFMPEG");
        let beside = find_ffmpeg(None, Some(dir.path().to_path_buf()), None);
        assert_eq!(beside, Some(program.clone()), "next to softlight");
        let on_path = find_ffmpeg(None, None, Some(dir.path().as_os_str().to_owned()));
        assert_eq!(on_path, Some(program), "on the PATH");
        let empty = tempfile::tempdir().unwrap();
        let nowhere = empty.path().to_path_buf();
        if !cfg!(target_os = "macos") {
            let found = find_ffmpeg(None, Some(nowhere.clone()), Some(nowhere.into()));
            assert_eq!(found, None);
        }
    }

    #[test]
    fn ffmpeg_may_only_open_the_local_file_it_is_given() {
        let args = input(Path::new("C:\\clips\\boucle.mp4"), &["-ss".into(), "1.5".into()]).unwrap();
        let at = |word: &str| args.iter().position(|a| a == word).unwrap();
        assert_eq!(args[at("-protocol_whitelist") + 1], "file");
        assert!(at("-protocol_whitelist") < at("-i"), "an input option");
        assert!(at("-ss") < at("-i"), "so is the seek");
        assert_eq!(args[at("-i") + 1], "file:C:\\clips\\boucle.mp4");
        let tricky = input(Path::new("concat:a.mp4|b.mp4"), &[]).unwrap();
        assert!(tricky.iter().any(|a| a == "file:concat:a.mp4|b.mp4"), "a file name");
    }

    #[test]
    fn an_address_is_refused_before_ffmpeg_starts() {
        for address in ["http://example.com/clip.mp4", "rtmp://host/live", "file://C:/clip.mp4"] {
            let refused = input(Path::new(address), &[]).unwrap_err();
            assert_eq!(refused, "pas un fichier de cet ordinateur", "{address}");
        }
        assert!(!is_address(Path::new("C:\\clips\\a.mp4")));
        assert!(!is_address(Path::new("/Users/moi/clips/a.mp4")));
    }
}
