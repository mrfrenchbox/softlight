//! What a show file refers to and cannot find when it opens: materials
//! (neither the file in the materials folder nor the show's own copy,
//! `material_copies.rs`), images, videos and the big timelines' songs. `document.rs` lists them
//! while it rebuilds the show; the window then shows them in an alert
//! (`dialogs.rs`) that offers to look for them in a folder the user picks.
//!
//! The search itself (`search`) reads the picked folder and copies the
//! materials it finds into the materials folder, never over a file that is
//! already there; it runs once the application's lock is released
//! (`deferred.rs`, `Deferred::Search`). `apply` then puts the result in the
//! show under the lock: materials are read from their folder again, an
//! image or a video found is pointed to where it was found (never copied).

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::media::Source;
use crate::model::Show;
use crate::show_timeline::Clock;

/// How deep a picked folder is searched: a stick holding a project folder
/// holding the materials folder.
const MAX_DEPTH: usize = 4;
/// How many directory entries a search looks at at most, so that picking a
/// whole disk cannot hold the window for long.
const MAX_ENTRIES: usize = 50_000;

/// What could not be found when a show opened.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Missing {
    /// Material files, by file name.
    pub materials: Vec<String>,
    /// Image, video and song files, by the path the show kept.
    pub media: Vec<PathBuf>,
}

impl Missing {
    /// Nothing is missing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.materials.is_empty() && self.media.is_empty()
    }

    /// The material file at `path` is missing (once per file name: variants
    /// of a material share its file).
    pub fn add_material(&mut self, path: &Path) {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        if !self.materials.contains(&name) {
            self.materials.push(name);
        }
    }

    /// The image or video at `path` is missing (once per path).
    pub fn add_media(&mut self, path: &Path) {
        if !self.media.iter().any(|p| p == path) {
            self.media.push(path.to_path_buf());
        }
    }
}

/// What a search found, and what it could not do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The materials found (by file name), now in the materials folder.
    pub materials: Vec<String>,
    /// The images and videos found: the path the show kept, and where it is.
    pub media: Vec<(PathBuf, PathBuf)>,
    /// What was asked for and is still missing.
    pub still: Missing,
    /// Files found but not copied, and why.
    pub errors: Vec<String>,
}

/// Looks for what `missing` lists in `folder` (and below it), copying the
/// materials into `materials` unless a file of that name is already there.
/// Reads the disk: not for the application's lock.
#[must_use]
pub fn search(missing: &Missing, folder: &Path, materials: &Path) -> Found {
    let index = index_of(folder);
    let mut found = Found::default();
    for name in &missing.materials {
        match index.get(&name.to_lowercase()) {
            Some(source) => match copy_in(source, materials, name) {
                Ok(()) => found.materials.push(name.clone()),
                Err(e) => {
                    found.errors.push(format!("{name} : {e}"));
                    found.still.materials.push(name.clone());
                }
            },
            None => found.still.materials.push(name.clone()),
        }
    }
    for path in &missing.media {
        match path.file_name().and_then(|n| index.get(&n.to_string_lossy().to_lowercase())) {
            Some(there) => found.media.push((path.clone(), there.clone())),
            None => found.still.media.push(path.clone()),
        }
    }
    found
}

/// Puts what a search found in `show`: the materials are read again from
/// their folder (every library entry of a file gets its text, variants
/// included), the images, the videos and the songs point to where they
/// were found.
pub fn apply(show: &mut Show, found: &Found) {
    if !found.materials.is_empty() {
        show.reload_user_materials();
    }
    for timeline in &mut show.timelines {
        let Clock::Seconds { song: Some(song), .. } = &mut timeline.clock else { continue };
        if let Some((_, there)) = found.media.iter().find(|(old, _)| *old == song.path) {
            song.path.clone_from(there);
        }
    }
    for entry in &mut show.library {
        let Source::File(path) = &entry.source else { continue };
        if let Some((_, there)) = found.media.iter().find(|(old, _)| old == path) {
            entry.source = Source::File(there.clone());
        }
    }
}

/// The files under `folder` by lower-case file name, the first found
/// (in name order) for a name. Hidden files and links are left out.
fn index_of(folder: &Path) -> HashMap<String, PathBuf> {
    let mut index = HashMap::new();
    let mut seen = 0;
    let mut level = vec![folder.to_path_buf()];
    for _ in 0..=MAX_DEPTH {
        let mut next = Vec::new();
        for dir in &level {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                seen += 1;
                if seen > MAX_ENTRIES {
                    return index;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                // The type of the entry itself: a link is neither.
                let Ok(kind) = entry.file_type() else { continue };
                if name.starts_with('.') {
                    continue;
                }
                if kind.is_dir() {
                    next.push(entry.path());
                } else if kind.is_file() {
                    index.entry(name.to_lowercase()).or_insert_with(|| entry.path());
                }
            }
        }
        level = next;
    }
    index
}

/// Copies `source` to `name` in `materials` (made if needed), leaving a
/// file already there alone. The same file counts as copied.
fn copy_in(source: &Path, materials: &Path, name: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(materials)?;
    let target = materials.join(name);
    let mut from = std::fs::File::open(source)?;
    // `create_new`: never over a file that exists, even one that appeared
    // since the show opened.
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&target) {
        Ok(mut to) => {
            std::io::copy(&mut from, &mut to)?;
            to.flush()
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn missing(materials: &[&str], media: &[&str]) -> Missing {
        Missing { materials: materials.iter().map(|s| (*s).to_owned()).collect(), media: media.iter().map(PathBuf::from).collect() }
    }

    #[test]
    fn a_name_or_a_path_is_listed_once() {
        let mut list = Missing::default();
        list.add_material(Path::new("/a/vague.fs"));
        list.add_material(Path::new("/b/vague.fs"));
        list.add_media(Path::new("/c/clip.mp4"));
        list.add_media(Path::new("/c/clip.mp4"));
        assert_eq!(list, missing(&["vague.fs"], &["/c/clip.mp4"]));
        assert!(!list.is_empty());
        assert!(Missing::default().is_empty());
    }

    #[test]
    fn materials_found_in_a_folder_are_copied_into_the_materials_folder() {
        let (stick, mine) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write(&stick.path().join("projet/materiaux/vague.fs"), "la vague");
        write(&stick.path().join("projet/.cache/eclair.fs"), "caché");
        let found = search(&missing(&["Vague.FS", "eclair.fs"], &[]), stick.path(), &mine.path().join("materiaux"));
        assert_eq!(found.materials, ["Vague.FS"], "found whatever the case");
        assert_eq!(found.still, missing(&["eclair.fs"], &[]), "hidden folders are not searched");
        assert_eq!(std::fs::read_to_string(mine.path().join("materiaux/Vague.FS")).unwrap(), "la vague");
    }

    #[test]
    fn a_material_already_in_the_materials_folder_is_never_overwritten() {
        let (stick, mine) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write(&stick.path().join("vague.fs"), "de la clé");
        write(&mine.path().join("vague.fs"), "à moi");
        let found = search(&missing(&["vague.fs"], &[]), stick.path(), mine.path());
        assert_eq!(found.materials, ["vague.fs"]);
        assert_eq!(std::fs::read_to_string(mine.path().join("vague.fs")).unwrap(), "à moi");
        // The materials folder itself picked: found where it is.
        let again = search(&missing(&["vague.fs"], &[]), mine.path(), mine.path());
        assert_eq!(again.materials, ["vague.fs"]);
        assert_eq!(std::fs::read_to_string(mine.path().join("vague.fs")).unwrap(), "à moi");
    }

    #[test]
    fn a_picture_or_a_video_found_is_pointed_to_and_never_copied() {
        let (stick, mine) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write(&stick.path().join("videos/clip.mp4"), "vidéo");
        let found = search(&missing(&[], &["/disparu/clip.mp4", "/disparu/photo.png"]), stick.path(), mine.path());
        assert_eq!(found.media, [(PathBuf::from("/disparu/clip.mp4"), stick.path().join("videos/clip.mp4"))]);
        assert_eq!(found.still, missing(&[], &["/disparu/photo.png"]));
        assert_eq!(std::fs::read_dir(mine.path()).unwrap().count(), 0, "nothing copied");
    }

    #[test]
    fn a_folder_that_cannot_be_read_finds_nothing() {
        let mine = tempfile::tempdir().unwrap();
        let found = search(&missing(&["vague.fs"], &["/x/clip.mp4"]), &mine.path().join("absent"), mine.path());
        assert!(found.materials.is_empty() && found.media.is_empty());
        assert_eq!(found.still, missing(&["vague.fs"], &["/x/clip.mp4"]));
    }

    #[test]
    fn a_material_found_fills_its_waiting_entry_and_nothing_else_moves() {
        let (pc, stick, mine) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write(&pc.path().join("vague.fs"), crate::builtin_shaders::TEMPLATE);
        write(&stick.path().join("usb/vague.fs"), crate::builtin_shaders::TEMPLATE);
        let canvas = crate::document::to_text(&Show::empty(pc.path()), &[]).unwrap();
        let mut opened = crate::document::from_text_with(&canvas, mine.path(), &[], None).unwrap();
        let (count, waiting) = (opened.show.library.len(), opened.show.library.iter().position(|m| m.user_file().is_some()).unwrap());
        assert!(opened.show.library[waiting].error().is_some());
        let found = search(&opened.missing, stick.path(), mine.path());
        assert!(found.still.is_empty(), "{found:?}");
        apply(&mut opened.show, &found);
        assert_eq!(opened.show.library.len(), count);
        assert!(opened.show.library[waiting].error().is_none(), "the entry plays the file found");
        assert!(mine.path().join("vague.fs").is_file());
    }

    #[test]
    fn what_was_found_goes_into_the_show() {
        let (stick, mine) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write(&stick.path().join("clip.mp4"), "vidéo");
        let mut show = Show::empty(mine.path());
        show.library.push(crate::media::from_file(Path::new("/disparu/clip.mp4")).unwrap());
        let last = show.library.len() - 1;
        let found = Found { media: vec![(PathBuf::from("/disparu/clip.mp4"), stick.path().join("clip.mp4"))], ..Found::default() };
        apply(&mut show, &found);
        assert!(matches!(&show.library[last].source, Source::File(p) if p == &stick.path().join("clip.mp4")));
        assert_eq!(show.library.len(), last + 1, "no entry added or lost");
    }
}
