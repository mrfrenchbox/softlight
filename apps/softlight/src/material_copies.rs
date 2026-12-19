//! The copy of the user's materials a show file carries, so the show opens
//! complete on another computer: one part of the file, `materiaux`, holding
//! each material file's text by its file name. The patch and the canvas are
//! not touched, and no format number changes: a show without the part opens
//! as before, and an older softlight keeps the part it does not know
//! (`session.rs`).
//!
//! A copy only stands in for a file that is missing (`document/media_restore.rs`).
//! The file wins whenever it is there; the copy is written again from what
//! the library holds at each save (`text_of`), so it follows the file.
//!
//! Called by `files.rs` on the window's thread, under the application's
//! lock: `text_of` before a save or a recovery copy (a few small strings),
//! `Copies::read` when a show opens.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::media::{Origin, Source};
use crate::model::Show;

/// Name of this part in the show file.
pub const PART: &str = "materiaux";
/// Version of this part. Only ever read by a softlight that knows it.
const FORMAT: u32 = 1;
/// The largest material text kept in a show. A real material is a few
/// kilobytes; this only stops a wrong file (a video renamed `.fs`) from
/// swelling every save.
// shortcut: a text over the limit is left out without a word; say so in the
// save line if it ever happens.
pub const MAX_COPY: usize = 1 << 20;

/// The part as written.
#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    format: u32,
    /// Each material file's text, by file name.
    files: BTreeMap<String, String>,
}

/// The copies a show file carried, read back.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Copies(BTreeMap<String, String>);

impl Copies {
    /// The copies in the part's text (`None`: the show has none, as one
    /// saved before this part existed). A part that cannot be read costs
    /// the copies and a warning, never the show.
    #[must_use]
    pub fn read(text: Option<&str>, warnings: &mut Vec<String>) -> Self {
        let Some(text) = text else { return Self::default() };
        match serde_json::from_str::<Saved>(text) {
            Ok(saved) if saved.format <= FORMAT => Self(saved.files),
            Ok(saved) => {
                warnings.push(format!("copies des matériaux d'une version plus récente de softlight (format {}) : ignorées", saved.format));
                Self::default()
            }
            Err(e) => {
                warnings.push(format!("copies des matériaux illisibles : {e}"));
                Self::default()
            }
        }
    }

    /// The text kept for the material file at `path` (its name counts).
    #[must_use]
    pub fn get(&self, path: &Path) -> Option<&str> {
        let name = path.file_name()?.to_string_lossy();
        self.0.get(name.as_ref()).map(String::as_str)
    }
}

/// The part's text for `show`: the text of each user material the library
/// holds, as last read from its file or from the show's own copy. `None`
/// when there is nothing to keep (the part is then left out of the file).
/// A material whose file was deleted, or could not be read, has no text to
/// keep.
#[must_use]
pub fn text_of(show: &Show) -> Option<String> {
    let mut files = BTreeMap::new();
    for media in &show.library {
        let Source::Shader(shader) = &media.source else { continue };
        let Origin::File(path) = &shader.origin else { continue };
        let readable = shader.from_copy || shader.modified.is_some();
        if !readable || shader.text.is_empty() || shader.text.len() > MAX_COPY {
            continue;
        }
        if let Some(name) = path.file_name() {
            files.insert(name.to_string_lossy().into_owned(), shader.text.clone());
        }
    }
    if files.is_empty() {
        return None;
    }
    // Strings only: writing them cannot fail.
    serde_json::to_string(&Saved { format: FORMAT, files }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_with(names: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for name in names {
            std::fs::write(dir.path().join(name), crate::builtin_shaders::TEMPLATE).unwrap();
        }
        dir
    }

    #[test]
    fn a_show_with_no_user_material_keeps_no_part() {
        let empty = folder_with(&[]);
        assert_eq!(text_of(&Show::empty(empty.path())), None);
    }

    #[test]
    fn the_text_of_each_material_file_is_kept_by_name_and_read_back() {
        let dir = folder_with(&["vague.fs", "eclair.fs"]);
        let show = Show::empty(dir.path());
        let text = text_of(&show).expect("two materials to keep");
        let mut warnings = Vec::new();
        let copies = Copies::read(Some(&text), &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(copies.get(Path::new("vague.fs")), Some(crate::builtin_shaders::TEMPLATE));
        assert_eq!(copies.get(&dir.path().join("eclair.fs")), Some(crate::builtin_shaders::TEMPLATE), "found by its name, wherever the folder is");
        assert_eq!(copies.get(Path::new("autre.fs")), None);
    }

    #[test]
    fn built_in_materials_are_never_copied() {
        let dir = folder_with(&["vague.fs"]);
        let text = text_of(&Show::empty(dir.path())).unwrap();
        let saved: Saved = serde_json::from_str(&text).unwrap();
        assert_eq!(saved.files.keys().collect::<Vec<_>>(), ["vague.fs"]);
    }

    #[test]
    fn a_file_that_cannot_be_read_or_is_too_large_is_not_copied() {
        let dir = folder_with(&["vague.fs"]);
        let mut show = Show::empty(dir.path());
        std::fs::remove_file(dir.path().join("vague.fs")).unwrap();
        show.reload_user_materials();
        assert_eq!(text_of(&show), None, "deleted: nothing left to keep");
        let big = tempfile::tempdir().unwrap();
        std::fs::write(big.path().join("enorme.fs"), "x".repeat(MAX_COPY + 1)).unwrap();
        assert_eq!(text_of(&Show::empty(big.path())), None);
    }

    #[test]
    fn forty_materials_of_eight_kilobytes_stay_small_and_save_quickly() {
        let dir = tempfile::tempdir().unwrap();
        let text = format!("{}\n// {}\n", crate::builtin_shaders::TEMPLATE, "x".repeat(8_000));
        for n in 0..40 {
            std::fs::write(dir.path().join(format!("matiere-{n}.fs")), &text).unwrap();
        }
        let show = Show::empty(dir.path());
        let started = std::time::Instant::now();
        let part = text_of(&show).unwrap();
        let file = dir.path().join("concert.softlight");
        let mut session = crate::session::Session::new(dir.path(), crate::session::Current { canvas: "vide", patch: &sl_show::Show::new() });
        session.set_materials(Some(part.clone()));
        session.prepare(crate::session::Current { canvas: "vide", patch: &sl_show::Show::new() }).write_to(&file).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "{:?}", started.elapsed());
        assert!(part.len() < 400_000, "{} bytes", part.len());
        assert!(std::fs::metadata(&file).unwrap().len() < 600_000);
    }

    #[test]
    fn a_show_without_the_part_has_no_copies() {
        let mut warnings = Vec::new();
        assert_eq!(Copies::read(None, &mut warnings), Copies::default());
        assert!(warnings.is_empty());
    }

    #[test]
    fn an_unreadable_or_newer_part_costs_the_copies_and_a_warning_only() {
        for text in ["pas du json", r#"{"format":99,"files":{"a.fs":"x"}}"#] {
            let mut warnings = Vec::new();
            let copies = Copies::read(Some(text), &mut warnings);
            assert_eq!(copies.get(Path::new("a.fs")), None, "{text}");
            assert_eq!(warnings.len(), 1, "{text}: {warnings:?}");
        }
    }
}
