//! The alert for the files a show just opened cannot find, and the search
//! the user may ask for in a folder (`missing_files.rs`). Methods of
//! `DesignApp`, on the window's thread, under the application's lock; the
//! folder dialog and the disk work of the search are deferred
//! (`deferred.rs`, `Deferred::Search`) and their result comes back to
//! `search_done`.
//!
//! Called by `files.rs`: `alert_missing` once a show or a recovery copy is
//! opened, `search_missing` when one of the alert's search buttons is
//! clicked.

use std::path::PathBuf;

use super::{Deferred, Question};
use crate::missing_files::{self, Found, Missing};

impl crate::DesignApp {
    /// A show was just put in place and could not find `missing`: the alert
    /// goes up now, or once the question already on screen is answered
    /// (a recovery copy offered for the same show).
    pub(super) fn alert_missing(&mut self, missing: Missing) {
        self.files.waiting_missing = None;
        if missing.is_empty() {
            return;
        }
        if self.files.asking() {
            self.files.waiting_missing = Some(missing);
        } else {
            self.files.question = Some(Question::Missing(missing));
        }
    }

    /// The alert's search buttons: search `folder` (the show's own), or ask
    /// which and search it, once the lock is released. Not in Live mode, which opens no file
    /// dialog: the alert then stays, and the status bar says why.
    pub(super) fn search_missing(&mut self, missing: Missing, folder: Option<PathBuf>) {
        if !self.file_action_allowed() {
            self.files.question = Some(Question::Missing(missing));
            return;
        }
        let materials = self.show.materials_dir.clone();
        self.defer(Deferred::Search { missing, materials, folder });
    }

    /// The folder dialog was cancelled: the alert comes back as it was.
    pub(crate) fn search_cancelled(&mut self, missing: Missing) {
        self.alert_missing(missing);
    }

    /// What the search found is put in the show (it is no step to undo, the
    /// files are the disk's), the status bar says what happened, and the
    /// alert comes back with what is still missing.
    pub(crate) fn search_done(&mut self, found: Found) {
        missing_files::apply(&mut self.show, &found);
        self.history.library_read(&self.show);
        let still = found.still.materials.len() + found.still.media.len();
        let report = report(&found);
        self.files.tell(report, still > 0 || !found.errors.is_empty());
        self.alert_missing(found.still);
    }
}

/// Choices told on the status line, at most.
const MOST_NOTES: usize = 2;

/// The status line after a search.
fn report(found: &Found) -> String {
    let mut parts = Vec::new();
    if !found.materials.is_empty() {
        parts.push(format!("{} matériau(x) retrouvé(s) et copié(s) dans le dossier de matériaux", found.materials.len()));
    }
    if !found.media.is_empty() {
        parts.push(format!("{} image(s) ou vidéo(s) retrouvée(s)", found.media.len()));
    }
    if parts.is_empty() {
        parts.push("Rien retrouvé dans ce dossier".to_owned());
    }
    let still = found.still.materials.len() + found.still.media.len();
    if still > 0 {
        parts.push(format!("{still} toujours introuvable(s)"));
    }
    parts.extend(found.notes.iter().take(MOST_NOTES).cloned());
    parts.extend(found.errors.iter().map(|e| format!("copie impossible, {e}")));
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_tells_what_was_found_and_what_is_still_missing() {
        let found = Found {
            materials: vec!["vague.fs".to_owned()],
            media: vec![("a.mp4".into(), "b/a.mp4".into())],
            still: Missing { materials: vec!["eclair.fs".to_owned()], media: Vec::new() },
            errors: Vec::new(),
            notes: vec!["2 fichiers « a.mp4 », pris : b/a.mp4".to_owned()],
        };
        let line = report(&found);
        assert!(line.contains("1 matériau(x) retrouvé(s)") && line.contains("1 image(s) ou vidéo(s)") && line.contains("1 toujours introuvable(s)") && line.contains("pris : b/a.mp4"), "{line}");
        assert!(report(&Found::default()).starts_with("Rien retrouvé"));
    }
}
