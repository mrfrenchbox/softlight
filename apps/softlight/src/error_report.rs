//! Errors that must not be lost when softlight has no console: a release
//! build on Windows is a window application, where `eprintln!` goes
//! nowhere. `note` prints the line (read in a debug build) and adds it to
//! `softlight-erreur.txt` in the system's temporary folder; `fatal` also
//! shows it in a native message box, for a failure before the window
//! exists (no graphics card found, no window).
//!
//! `main` calls `fatal` and `watch_panics`; `note` is called from any
//! thread (the window's, the playback thread, the graphics card's error
//! callback): the file is written under a small lock of its own, never the
//! application's. A run writes at most `MAX_LINES` lines, and a line equal
//! to the one before is not written again, so an error repeated every frame
//! cannot fill the disk.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The file's name, in the system's temporary folder.
pub const FILE_NAME: &str = "softlight-erreur.txt";
/// Most lines one run of softlight writes.
const MAX_LINES: usize = 200;
/// A file left bigger than this by earlier runs is started again.
const MAX_FILE_BYTES: u64 = 256 * 1024;

/// What this run has written so far.
#[derive(Debug)]
struct Written {
    /// Lines written by this run.
    lines: usize,
    /// The last line written, to leave out its repeats.
    last: String,
}

impl Written {
    /// Whether `text` is worth a line: not the repeat of the one before,
    /// and the run's share not used up. Counts it when it is.
    fn takes(&mut self, text: &str) -> bool {
        if self.lines >= MAX_LINES || self.last == text {
            return false;
        }
        self.lines += 1;
        text.clone_into(&mut self.last);
        true
    }
}

/// This run's count, shared by every thread that notes an error.
static WRITTEN: Mutex<Written> = Mutex::new(Written { lines: 0, last: String::new() });

/// Where the errors are written.
#[must_use]
pub fn file() -> PathBuf {
    std::env::temp_dir().join(FILE_NAME)
}

/// Notes an error nobody may be there to read: on the console, and in the
/// errors file. Returns whether the file took it (a repeat is not written
/// again; a disk that refuses is no reason to stop).
pub fn note(text: impl AsRef<str>) -> bool {
    let text = text.as_ref();
    eprintln!("{text}");
    let mut written = WRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
    let first = written.lines == 0;
    written.takes(text) && append(&file(), text, first).is_ok()
}

/// Adds one line to `path`. The run's first line comes after a heading
/// with softlight's version; a file grown past `MAX_FILE_BYTES` is started
/// again then.
fn append(path: &Path, text: &str, first: bool) -> std::io::Result<()> {
    let too_big = std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_FILE_BYTES);
    let mut file = std::fs::OpenOptions::new().create(true).append(!(first && too_big)).write(true).truncate(first && too_big).open(path)?;
    if first {
        writeln!(file, "--- softlight {} ({} {}) ---", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH)?;
    }
    writeln!(file, "{text}")
}

/// The message box's text for a start-up failure: what happened, what to
/// try, and where it was also written (`file`, when the file took it).
#[must_use]
pub fn fatal_message(error: &str, file: Option<&Path>) -> String {
    let mut text = format!(
        "softlight n'a pas pu démarrer.\n\n{error}\n\n\
         Si aucune carte graphique n'est trouvée : installez le pilote graphique du fabricant (Intel, AMD ou NVIDIA, depuis son site), redémarrez, puis relancez softlight."
    );
    if let Some(file) = file {
        text.push_str("\n\nCe message est aussi écrit dans le fichier :\n");
        text.push_str(&file.display().to_string());
    }
    text
}

/// softlight could not start: the error goes to the errors file and into a
/// native message box (none for a review run, which must end by itself).
/// Blocks until the box is closed. Called by `main`, on the main thread.
pub fn fatal(error: &dyn std::fmt::Display, show_box: bool) {
    let error = error.to_string();
    let kept = note(format!("softlight n'a pas pu démarrer : {error}"));
    if !show_box {
        return;
    }
    let text = fatal_message(&error, kept.then(file).as_deref());
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("softlight").set_description(text).set_buttons(rfd::MessageButtons::Ok).show();
}

/// From now on a panic, on any thread, is also written to the errors file
/// (then handled as before). Called once by `main`.
pub fn watch_panics() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        note(format!("arrêt inattendu (fil « {} ») : {info}", thread.name().unwrap_or("sans nom")));
        before(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_line_is_written_once_and_a_run_has_a_limit() {
        let mut written = Written { lines: 0, last: String::new() };
        assert!(written.takes("carte graphique : perdue"));
        assert!(!written.takes("carte graphique : perdue"), "the same again: left out");
        assert!(written.takes("autre chose"));
        assert!(written.takes("carte graphique : perdue"), "not the one just before: written");
        for i in 0..MAX_LINES {
            written.takes(&format!("ligne {i}"));
        }
        assert_eq!(written.lines, MAX_LINES);
        assert!(!written.takes("une de trop"));
    }

    #[test]
    fn lines_are_added_under_one_heading_per_run() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        append(&path, "première", true).unwrap();
        append(&path, "seconde", false).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[0].starts_with("--- softlight "), "{text}");
        assert_eq!(&lines[1..], ["première", "seconde"]);
        // The next run adds to the same file.
        append(&path, "plus tard", true).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 5);
    }

    #[test]
    fn a_file_grown_too_big_is_started_again_by_the_next_run() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        let big = usize::try_from(MAX_FILE_BYTES).unwrap() + 1;
        std::fs::write(&path, "x".repeat(big)).unwrap();
        append(&path, "pas la première ligne du lancement", false).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > MAX_FILE_BYTES, "kept during a run");
        append(&path, "nouveau lancement", true).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 2, "heading and line only");
        assert!(text.ends_with("nouveau lancement\n"));
    }

    #[test]
    fn the_start_up_message_gives_the_error_and_names_the_file() {
        let file = Path::new("C:/Temp/softlight-erreur.txt");
        let text = fatal_message("aucune carte graphique trouvée", Some(file));
        assert!(text.contains("softlight n'a pas pu démarrer"), "{text}");
        assert!(text.contains("aucune carte graphique trouvée"), "{text}");
        assert!(text.contains("softlight-erreur.txt"), "{text}");
        assert!(!fatal_message("x", None).contains("fichier :"), "no file: not promised");
    }
}
