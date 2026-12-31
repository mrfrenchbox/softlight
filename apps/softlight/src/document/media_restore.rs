//! A saved library entry back in the library, at its place, even when its
//! file is missing. A user material is looked for in the materials folder;
//! if its file is not there, the copy the show file carried
//! (`material_copies.rs`) stands in for it; with neither, it is listed in
//! what is missing (`missing_files.rs`) and waits for its file. An image or
//! a video that is not there is listed too. A camera is only a name to look
//! for: nothing is opened here.
//!
//! Called by `from_text_with` (`document.rs`) for each saved entry, on the
//! window's thread, while a show opens.

use std::path::{Component, Path, PathBuf};

use super::{SavedMedia, SavedOrigin};
use crate::laser_media::Drawing;
use crate::material_copies::Copies;
use crate::media::{self, Media, Origin, ShaderSource};
use crate::missing_files::Missing;

/// Where a saved user material is on this computer. Since format 2 it is
/// saved by its path in the materials folder. Format 1 saved the absolute
/// path on the computer that wrote it; that path, like any that does not
/// lead to a file inside this materials folder (the other computer, the
/// project folder since moved, a file edited by hand), gives way to the
/// file of the same name in the folder, since only that folder's files
/// are followed (`media::scan_user_shaders`).
pub(super) fn user_material_path(saved: &Path, materials: &Path) -> PathBuf {
    let path = materials.join(saved);
    // Only plain names stay inside the folder: no root, no drive, no "..".
    let inside = saved.components().all(|c| matches!(c, Component::Normal(_)));
    if inside && path.is_file() {
        return path;
    }
    // Split on both systems' separators: a Windows path read on the Mac is
    // a single name.
    match saved.to_str().and_then(|s| s.rsplit(['/', '\\']).next()) {
        Some(name) if !matches!(name, "" | "." | "..") => materials.join(name),
        _ => path,
    }
}

/// What opening the show must tell the user, besides the entries.
pub(super) struct Lost<'a> {
    /// The sentences for the status line.
    pub warnings: &'a mut Vec<String>,
    /// What is missing, for the alert.
    pub missing: &'a mut Missing,
}

/// A saved library entry, back in the library at its place even when its
/// file or built-in material is missing (the user is told).
pub(super) fn restored_media(saved: SavedMedia, materials: &Path, copies: &Copies, lost: &mut Lost<'_>) -> Media {
    if let Some(camera) = saved.camera {
        // Not plugged in now: it may come later, its inspector says so.
        return crate::camera::media_of(&saved.name, camera.into());
    }
    let mut media = match &saved.origin {
        SavedOrigin::BuiltIn(name) => crate::builtin_shaders::BUILTIN.iter().find(|(n, _)| n == name).map_or_else(
            || {
                lost.warnings.push(format!("matériau intégré « {name} » inconnu de cette version"));
                Media::from_shader(name, ShaderSource::new(Origin::File(PathBuf::from(name)), String::new(), 0, None))
            },
            |(n, text)| Media::from_shader(n, ShaderSource::new(Origin::BuiltIn(n), (*text).to_owned(), 0, None)),
        ),
        SavedOrigin::UserMaterial(file) => user_material(&user_material_path(file, materials), copies, lost),
        SavedOrigin::File(path) => {
            if !path.exists() {
                lost.warnings.push(format!("média introuvable : {}", path.display()));
                lost.missing.add_media(path);
            }
            media::from_file(path).unwrap_or_else(|| Media::from_shader(&saved.name, ShaderSource::new(Origin::File(path.clone()), String::new(), 0, None)))
        }
        SavedOrigin::Laser(drawing) => {
            if let Drawing::File(path) = drawing
                && !path.exists()
            {
                lost.warnings.push(format!("dessin laser introuvable : {}", path.display()));
                lost.missing.add_media(path);
            }
            crate::laser_media::media_of(&saved.name, drawing.clone())
        }
    };
    media.name = saved.name;
    media.defaults = saved.defaults;
    media
}

/// A user material: its file; else the show's copy of it; else nothing,
/// said (the entry waits for its file in the folder).
fn user_material(path: &Path, copies: &Copies, lost: &mut Lost<'_>) -> Media {
    if path.is_file() {
        return media::load_user_shader(path, 0);
    }
    if let Some(text) = copies.get(path) {
        return media::load_shader_copy(path, text);
    }
    lost.warnings.push(format!("matériau introuvable : {}", path.display()));
    lost.missing.add_material(path);
    media::load_user_shader(path, 0)
}

#[cfg(test)]
mod tests {
    use super::super::{from_text_with, to_text};
    use crate::material_copies;
    use crate::model::Show;
    use crate::session::{Current, Session};

    /// A materials folder holding one user material, `vague.fs`.
    fn folder_with_vague() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("vague.fs"), crate::builtin_shaders::TEMPLATE).unwrap();
        dir
    }

    /// A show using `vague.fs`, as saved: its canvas and its copies.
    fn saved(folder: &std::path::Path) -> (String, Option<String>, usize) {
        let show = Show::empty(folder);
        let index = show.library.iter().position(|m| m.user_file().is_some()).unwrap();
        (to_text(&show, &[]).unwrap(), material_copies::text_of(&show), index)
    }

    #[test]
    fn the_copy_stands_in_for_a_file_missing_from_the_folder_and_nothing_is_missing() {
        let (pc, elsewhere) = (folder_with_vague(), tempfile::tempdir().unwrap());
        let (canvas, copies, index) = saved(pc.path());
        let opened = from_text_with(&canvas, elsewhere.path(), &[], copies.as_deref()).unwrap();
        assert!(opened.warnings.is_empty(), "{:?}", opened.warnings);
        assert!(opened.missing.is_empty());
        let entry = &opened.show.library[index];
        assert!(entry.is_from_copy() && entry.error().is_none());
        assert_eq!(entry.user_file(), Some(elsewhere.path().join("vague.fs").as_path()));
        assert!(!elsewhere.path().join("vague.fs").exists(), "nothing is written into the folder");
    }

    #[test]
    fn a_material_from_a_copy_survives_the_folder_being_followed_every_second() {
        let (pc, elsewhere) = (folder_with_vague(), tempfile::tempdir().unwrap());
        let (canvas, copies, index) = saved(pc.path());
        let mut show = from_text_with(&canvas, elsewhere.path(), &[], copies.as_deref()).unwrap().show;
        for _ in 0..3 {
            show.reload_user_materials();
        }
        assert!(show.library[index].is_from_copy() && show.library[index].error().is_none(), "not taken for a deleted file");
        // Saved again, the copy goes on: the show stays complete.
        assert!(material_copies::text_of(&show).is_some());
    }

    #[test]
    fn the_file_wins_over_the_copy_whenever_it_is_there_and_replaces_it_when_it_comes_back() {
        let (pc, mine) = (folder_with_vague(), tempfile::tempdir().unwrap());
        let (canvas, copies, index) = saved(pc.path());
        // Another version of the file here: it is the one played.
        let here = format!("{}\n// version de ce PC\n", crate::builtin_shaders::TEMPLATE);
        std::fs::write(mine.path().join("vague.fs"), &here).unwrap();
        let opened = from_text_with(&canvas, mine.path(), &[], copies.as_deref()).unwrap();
        assert!(!opened.show.library[index].is_from_copy());
        let crate::media::Source::Shader(played) = &opened.show.library[index].source else { panic!("a shader") };
        assert_eq!(played.text, here, "the file, not the copy");
        // The file missing at first, then back.
        let elsewhere = tempfile::tempdir().unwrap();
        let mut show = from_text_with(&canvas, elsewhere.path(), &[], copies.as_deref()).unwrap().show;
        std::fs::write(elsewhere.path().join("vague.fs"), crate::builtin_shaders::TEMPLATE).unwrap();
        show.reload_user_materials();
        assert!(!show.library[index].is_from_copy(), "the file replaced the copy");
        assert!(show.library[index].error().is_none());
        // And then deleted for good: said to be gone, as before.
        std::fs::remove_file(elsewhere.path().join("vague.fs")).unwrap();
        show.reload_user_materials();
        assert!(show.library[index].error().is_some());
    }

    #[test]
    fn with_neither_file_nor_copy_the_material_is_listed_and_waits_for_its_file() {
        let (pc, elsewhere) = (folder_with_vague(), tempfile::tempdir().unwrap());
        let (canvas, _, index) = saved(pc.path());
        let opened = from_text_with(&canvas, elsewhere.path(), &[], None).unwrap();
        assert_eq!(opened.missing.materials, ["vague.fs"]);
        assert!(opened.missing.media.is_empty());
        assert_eq!(opened.warnings.len(), 1, "{:?}", opened.warnings);
        assert_eq!(opened.show.library.len(), Show::empty(pc.path()).library.len());
        assert!(opened.show.library[index].error().is_some());
    }

    #[test]
    fn a_show_saved_before_the_copies_opens_as_before() {
        let pc = folder_with_vague();
        let (canvas, _, _) = saved(pc.path());
        let opened = from_text_with(&canvas, pc.path(), &[], None).unwrap();
        assert!(opened.warnings.is_empty() && opened.missing.is_empty());
    }

    #[test]
    fn a_missing_image_or_video_is_listed_for_the_alert() {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        show.library.insert(0, crate::media::from_file(std::path::Path::new("disparu/clip.mp4")).unwrap());
        let opened = from_text_with(&to_text(&show, &[]).unwrap(), std::path::Path::new("pas-de-materiaux"), &[], None).unwrap();
        assert_eq!(opened.missing.media, [std::path::PathBuf::from("disparu/clip.mp4")]);
        assert!(opened.missing.materials.is_empty());
    }

    #[test]
    fn the_copies_travel_in_the_show_file_and_come_back_from_it() {
        let (pc, elsewhere, files) = (folder_with_vague(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let show = Show::empty(pc.path());
        let patch = sl_show::Show::new();
        let canvas = to_text(&show, &[]).unwrap();
        let mut session = Session::new(files.path(), Current { canvas: &canvas, patch: &patch });
        session.set_materials(material_copies::text_of(&show));
        let path = files.path().join("concert.softlight");
        session.save_as(&path, Current { canvas: &canvas, patch: &patch }).unwrap();
        // Another computer: the file is read, the materials folder is empty.
        let (opened, text, _) = Session::open(&path, files.path()).unwrap();
        let back = from_text_with(&text.unwrap(), elsewhere.path(), &[], opened.materials_text()).unwrap();
        assert!(back.warnings.is_empty() && back.missing.is_empty(), "{:?}", back.warnings);
        assert!(back.show.library.iter().any(|m| m.user_file().is_some() && m.is_from_copy()));
        // A save with no material left drops the stale copy.
        let mut reopened = opened;
        reopened.set_materials(None);
        assert_eq!(reopened.materials_text(), None);
    }
}
