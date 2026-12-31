//! The media library, sorted like MadMapper: images, videos, materials,
//! live streams and effects. Cameras are in `camera`. Materials and effects
//! are ISF shaders (see `isf`): the built-in ones come with the program, and any
//! `.fs` file a user drops in the materials folder joins the library,
//! reloaded as soon as it is saved. Each shader's settings come from its
//! own header, so every material shows exactly its own values.
//!
//! All on the window's thread. A new show builds its library here
//! (`Show::empty`, `Show::demo`); a show file rebuilds it entry by entry
//! (`document.rs`). Every second the materials folder is looked at again
//! (`between_frames.rs`), in three steps so the disk is never waited for
//! under the application's lock: what the library holds is noted under the
//! lock (`loaded_user_shaders`); the folder is listed, each file's date
//! read, and the new or changed files read and parsed with the lock free
//! (`scan_user_shaders`); the result is put in the library under the lock
//! (`apply_user_shaders`). A file is read and parsed again only when it
//! changed. The graphics card compiles each shader once per origin
//! (`gpu_programs.rs`), and again when its version or date changes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::isf::{self, Input, InputKind};

/// Library categories, in the order shown in the side bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// A still picture file (PNG, JPEG).
    Image,
    /// A video file, played by its playheads (`video_play`).
    Video,
    /// An ISF shader that draws a picture.
    Material,
    /// Pictures that come from outside: a camera or a capture card. Also
    /// an ISF shader whose header says "live", which imitates one.
    Live,
    /// Lines for a laser (`laser_media`).
    Laser,
    /// An ISF filter laid over a surface's media.
    Effect,
}

impl Category {
    /// Every category, in the side bar's order.
    pub const ALL: [Self; 6] = [Self::Image, Self::Video, Self::Material, Self::Live, Self::Laser, Self::Effect];

    /// The section's name in the side bar.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Image => "Images",
            Self::Video => "Vidéos",
            Self::Material => "Matériaux",
            Self::Live => "Flux live",
            Self::Laser => "Dessins laser",
            Self::Effect => "Effets",
        }
    }

    /// What this kind of media is, in plain words, for a media that does
    /// not describe itself.
    #[must_use]
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::Image => "Une image fixe (PNG, JPEG). Pratique pour un logo, un fond, un décor.",
            Self::Video => "Un fichier vidéo : boucle, une fois ou aller-retour, vitesse, points d'entrée et de sortie, calage sur le tempo. Le format HAP est le plus fluide (clic droit : « Convertir en HAP »).",
            Self::Material => {
                "Un petit programme (format ISF, comme MadMapper) qui dessine l'image en direct sur la carte graphique. Chaque réglage change le résultat immédiatement et tout peut suivre le tempo. Tu peux écrire les tiens."
            }
            Self::Live => {
                "Une image qui arrive en direct : webcam, carte de capture (HDMI, SDI), caméra virtuelle d'un autre logiciel ou d'un téléphone, image d'un autre logiciel (NDI, Spout, Syphon). « Ajouter une caméra » la met dans la médiathèque ; elle se joue ensuite comme une vidéo."
            }
            Self::Laser => "Des traits pour un laser : contours, formes, textes, fichiers .ild. Ils se posent sur une surface comme une image ; seule une sortie « Laser » les envoie, un vidéoprojecteur ne les montre pas.",
            Self::Effect => {
                "Un traitement posé par-dessus un média (format ISF) : couleur, miroir, kaléidoscope, stroboscope… On les empile sur une surface, dans l'ordre."
            }
        }
    }
}

/// Where a shader comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Origin {
    /// Comes with softlight, by its name in `builtin_shaders::BUILTIN`.
    BuiltIn(&'static str),
    /// A file: a user's material, normally in the materials folder.
    File(PathBuf),
}

/// A shader as loaded: its text, and what reading it gave.
#[derive(Debug)]
pub struct ShaderSource {
    /// Built in or a file: also what the compiled programs are kept by
    /// (`gpu_programs.rs`).
    pub origin: Origin,
    /// The parsed shader, or why it could not be read.
    pub parsed: Result<isf::Shader, String>,
    /// Changes each time the file is reloaded, so the graphics card
    /// rebuilds its program.
    pub version: u64,
    /// The file's date when it was read (`None` for a built-in): another
    /// date means the file changed.
    pub modified: Option<SystemTime>,
    /// The file's text as read, kept so the show can carry a copy of it
    /// (`material_copies.rs`).
    pub text: String,
    /// Read from the copy the show file carries, the file itself being
    /// missing: the folder's follow-up must not take it for a deleted file
    /// (`mark_deleted`). The file coming back replaces it (`modified`).
    pub from_copy: bool,
}

impl ShaderSource {
    /// Parses `text`, keeping the error to show if it is not a valid ISF.
    #[must_use]
    pub fn new(origin: Origin, text: String, version: u64, modified: Option<SystemTime>) -> Self {
        let parsed = isf::Shader::parse(&text).map_err(|e| e.to_string());
        Self { origin, parsed, version, modified, text, from_copy: false }
    }

    /// The shader of the show file's own copy of a material whose file is
    /// missing: no date, so that the file, once there, is read in its place.
    #[must_use]
    pub fn from_copy(origin: Origin, text: String) -> Self {
        Self { from_copy: true, ..Self::new(origin, text, 0, None) }
    }

    /// Whether this shader's picture may change with time alone: its code
    /// reads the clock (`isf::reads_clock`, decided when it was parsed), or
    /// it could not be read at all (when in doubt, it moves). `layers`
    /// keeps a picture as it is only when no shader behind it does.
    #[must_use]
    pub fn reads_clock(&self) -> bool {
        match &self.parsed {
            Ok(shader) => shader.reads_clock,
            Err(_) => true,
        }
    }

    /// Category from the shader's header.
    #[must_use]
    pub fn category(&self) -> Category {
        match &self.parsed {
            Ok(s) if s.is_filter() => Category::Effect,
            Ok(s) if s.categories.iter().any(|c| c.eq_ignore_ascii_case("live")) => Category::Live,
            _ => Category::Material,
        }
    }
}

/// What a library entry plays.
#[derive(Debug, Clone)]
pub enum Source {
    /// An ISF shader, shared by every entry of the same file (a material
    /// and its variants).
    Shader(Arc<ShaderSource>),
    /// An image or video file, read by `assets.rs`.
    File(PathBuf),
    /// A camera or a capture card, read by `assets/cameras.rs`.
    Camera(crate::camera::CameraInput),
    /// Lines for a laser.
    Laser(Arc<crate::laser_media::LaserDrawing>),
}

/// The values of a media's settings, one per input of its shader, in the
/// shader's order. Numbers are stored between 0 and 1 (mapped to the
/// input's own range when sent to the graphics card); colours as RGBA.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Params {
    /// One slot per input: a number in `[0]`, a point in `[0]` and `[1]`,
    /// a colour as RGBA.
    pub values: [[f32; 4]; isf::MAX_INPUTS],
}

impl Default for Params {
    fn default() -> Self {
        Self { values: [[0.0; 4]; isf::MAX_INPUTS] }
    }
}

impl Params {
    /// Every input at its default.
    #[must_use]
    pub fn defaults(inputs: &[Input]) -> Self {
        let mut params = Self::default();
        for (slot, input) in params.values.iter_mut().zip(inputs) {
            *slot = match &input.kind {
                InputKind::Color { default } => *default,
                InputKind::Point { min, max, default } => {
                    let unit = |i: usize| if (max[i] - min[i]).abs() < f32::EPSILON { 0.0 } else { (default[i] - min[i]) / (max[i] - min[i]) };
                    [unit(0), unit(1), 0.0, 0.0]
                }
                _ => [input.default_unit(), 0.0, 0.0, 0.0],
            };
        }
        params
    }

    /// The number of input `index` (0..1).
    #[must_use]
    pub fn number(&self, index: usize) -> f32 {
        self.values.get(index).map_or(0.0, |v| v[0])
    }
}

/// One entry of the library. Scenes and surfaces point at it by its index
/// in `Show::library`.
#[derive(Debug, Clone)]
pub struct Media {
    /// As shown in the library; a variant's ends with "(variante)".
    pub name: String,
    /// Its section of the library.
    pub category: Category,
    /// What it plays: a shader, or an image or video file.
    pub source: Source,
    /// The settings when nothing else sets them.
    pub defaults: Params,
}

impl Media {
    /// A library entry for a shader.
    #[must_use]
    pub fn from_shader(name: &str, source: ShaderSource) -> Self {
        let category = source.category();
        let defaults = source.parsed.as_ref().map_or_else(|_| Params::default(), |s| Params::defaults(&s.inputs));
        Self { name: name.to_owned(), category, source: Source::Shader(Arc::new(source)), defaults }
    }

    /// The shader's inputs (empty for files).
    #[must_use]
    pub fn inputs(&self) -> &[Input] {
        match &self.source {
            Source::Shader(s) => s.parsed.as_ref().map_or(&[][..], |p| p.inputs.as_slice()),
            Source::Laser(laser) => laser.inputs(),
            Source::File(_) | Source::Camera(_) => &[],
        }
    }

    /// What it does and how to use it, in plain words.
    #[must_use]
    pub fn explanation(&self) -> &str {
        match &self.source {
            Source::Shader(s) => match &s.parsed {
                Ok(p) if !p.description.is_empty() => &p.description,
                _ => self.category.explanation(),
            },
            Source::Laser(laser) => laser.explanation(),
            Source::File(_) | Source::Camera(_) => self.category.explanation(),
        }
    }

    /// Something to know about this media's shader (unsupported parts).
    #[must_use]
    pub fn warning(&self) -> Option<&str> {
        match &self.source {
            Source::Shader(s) => s.parsed.as_ref().ok().and_then(|p| p.warning.as_deref()),
            Source::File(_) | Source::Camera(_) | Source::Laser(_) => None,
        }
    }

    /// Why this media cannot play, if it cannot.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        match &self.source {
            Source::Shader(s) => s.parsed.as_ref().err().map(String::as_str),
            Source::Laser(laser) => laser.error(),
            Source::File(_) | Source::Camera(_) => None,
        }
    }

    /// Whether it only imitates pictures that come from outside.
    #[must_use]
    pub const fn imitates_live(&self) -> bool {
        matches!((self.category, &self.source), (Category::Live, Source::Shader(_)))
    }

    /// The user's file behind this media, if it is one they can edit.
    #[must_use]
    pub fn user_file(&self) -> Option<&Path> {
        match &self.source {
            Source::Shader(s) => match &s.origin {
                Origin::File(path) => Some(path),
                Origin::BuiltIn(_) => None,
            },
            Source::File(_) | Source::Camera(_) | Source::Laser(_) => None,
        }
    }

    /// Whether this shader comes from the show file's copy of a material
    /// whose file is missing (`ShaderSource::from_copy`).
    #[must_use]
    pub fn is_from_copy(&self) -> bool {
        matches!(&self.source, Source::Shader(s) if s.from_copy)
    }

    /// Index of the input named `name`, if the shader has one.
    #[must_use]
    pub fn input_index(&self, name: &str) -> Option<usize> {
        self.inputs().iter().position(|i| i.name == name)
    }
}

/// The built-in library, the sample files found in `samples`, and the
/// user's own shaders in `materials`.
#[must_use]
pub fn library(samples: &Path, materials: &Path) -> Vec<Media> {
    let mut list = files_in(samples);
    list.extend(built_in_library(materials));
    list
}

/// The materials that come with softlight, then the user's own.
#[must_use]
pub fn built_in_library(materials: &Path) -> Vec<Media> {
    let mut list = Vec::new();
    list.extend(
        crate::builtin_shaders::BUILTIN
            .iter()
            .map(|(name, text)| Media::from_shader(name, ShaderSource::new(Origin::BuiltIn(name), (*text).to_owned(), 0, None))),
    );
    list.extend(shader_files(materials).unwrap_or_default().into_iter().map(|path| load_user_shader(&path, 0)));
    list
}

/// A user's shader file as a library entry (named after the file).
#[must_use]
pub fn load_user_shader(path: &Path, version: u64) -> Media {
    let name = path.file_stem().map_or_else(|| "Matériau".to_owned(), |s| s.to_string_lossy().into_owned());
    // The date first: a file written while it is read is read again.
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let (text, modified) = match std::fs::read_to_string(path) {
        Ok(text) => (text, modified),
        // Without a date it counts as changed: read again at the next look
        // at the folder (another program may be holding it).
        Err(e) => (format!("// {e}"), None),
    };
    Media::from_shader(&name, ShaderSource::new(Origin::File(path.to_path_buf()), text, version, modified))
}

/// A user's material from the copy its show carries, for a file that is
/// not in the folder (named after the file, like `load_user_shader`).
#[must_use]
pub fn load_shader_copy(path: &Path, text: &str) -> Media {
    let name = path.file_stem().map_or_else(|| "Matériau".to_owned(), |s| s.to_string_lossy().into_owned());
    Media::from_shader(&name, ShaderSource::from_copy(Origin::File(path.to_path_buf()), text.to_owned()))
}

/// Reloads the user's shaders in `dir` whose file changed: every library
/// entry of that file, so a variant (`Show::duplicate_media`) shares the
/// original's new program and the graphics card keeps one version per
/// file. Adds new files and marks deleted ones, keeping every library
/// index in place. The three steps in one go, for a show being opened or
/// a material just made; every second the window takes them apart, so the
/// folder is read without the application's lock (`between_frames.rs`).
pub fn reload_user_shaders(library: &mut Vec<Media>, dir: &Path) {
    let scan = scan_user_shaders(&loaded_user_shaders(library, dir));
    apply_user_shaders(library, dir, scan);
}

/// What a library holds of the user's shader files: all that reading the
/// folder again needs to know (`scan_user_shaders`). Cheap to make, under
/// the application's lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedShaders {
    /// The user's materials folder.
    dir: PathBuf,
    /// One per library entry that comes from a user's file: the file, its
    /// date when it was read, its version.
    entries: Vec<(PathBuf, Option<SystemTime>, u64)>,
}

impl LoadedShaders {
    /// For the library entries of the user's file at `path`: whether one
    /// of them is older than the file (`modified`), and their highest
    /// version. `None` while no entry comes from that file.
    fn state(&self, path: &Path, modified: Option<SystemTime>) -> Option<(bool, u64)> {
        self.entries
            .iter()
            .filter(|(file, _, _)| file == path)
            .map(|(_, read, version)| (*read != modified, *version))
            .reduce(|(older, version), (other, v)| (older || other, version.max(v)))
    }
}

/// What reading the user's materials folder found (`scan_user_shaders`),
/// to be put in the library (`apply_user_shaders`).
#[derive(Debug)]
pub struct ShaderScan {
    /// The folder that was read.
    dir: PathBuf,
    /// The `.fs` files it holds now; `None` when it could not be read.
    files: Option<Vec<PathBuf>>,
    /// The files no library entry came from, loaded, in the files' order.
    added: Vec<Media>,
    /// The files that changed since they were loaded, loaded again as
    /// their next version.
    changed: Vec<Media>,
}

/// First step, under the application's lock: what `library` holds of the
/// user's files in `dir`.
#[must_use]
pub fn loaded_user_shaders(library: &[Media], dir: &Path) -> LoadedShaders {
    let entries = library
        .iter()
        .filter_map(|media| match &media.source {
            Source::Shader(source) => media.user_file().map(|path| (path.to_path_buf(), source.modified, source.version)),
            Source::File(_) | Source::Camera(_) | Source::Laser(_) => None,
        })
        .collect();
    LoadedShaders { dir: dir.to_path_buf(), entries }
}

/// Second step, which needs nothing of the show and is done without the
/// application's lock: lists the folder, reads each file's date, then
/// reads and parses the files that are new or changed. All the disk work
/// of a reload is here. A folder that cannot be read (a drive or a network
/// that does not answer) changes nothing: its materials go on playing.
#[must_use]
pub fn scan_user_shaders(loaded: &LoadedShaders) -> ShaderScan {
    let files = shader_files(&loaded.dir).ok();
    let (mut added, mut changed) = (Vec::new(), Vec::new());
    for path in files.iter().flatten() {
        // Gone or out of reach since the folder was listed: next time.
        let Ok(modified) = std::fs::metadata(path).and_then(|m| m.modified()) else { continue };
        match loaded.state(path, Some(modified)) {
            None => added.push(load_user_shader(path, 0)),
            Some((true, last)) => changed.push(load_user_shader(path, last + 1)),
            Some((false, _)) => {}
        }
    }
    ShaderScan { dir: loaded.dir.clone(), files, added, changed }
}

/// Third step, under the lock again: puts what `scan` found in `library`,
/// whose materials folder is `dir`. Every entry of a changed file gets its
/// new source, new files are added at the end, deleted ones are marked;
/// every library index stays in place. Nothing if the scan is another
/// folder's (another show was put in place meanwhile).
pub fn apply_user_shaders(library: &mut Vec<Media>, dir: &Path, scan: ShaderScan) {
    if scan.dir != dir {
        return;
    }
    for fresh in scan.added {
        // Never twice, should the file have joined the library meanwhile.
        if !library.iter().any(|m| m.user_file() == fresh.user_file()) {
            library.push(fresh);
        }
    }
    for fresh in scan.changed {
        for entry in library.iter_mut().filter(|m| m.user_file() == fresh.user_file()) {
            // One shared source, so one program and one version per file.
            // Each entry keeps its name; its defaults are the new header's,
            // since a variant's own settings live in the show's state
            // (`Setting::MediaParam`).
            entry.source = fresh.source.clone();
            entry.category = fresh.category;
            entry.defaults = fresh.defaults;
        }
    }
    if let Some(files) = scan.files {
        mark_deleted(library, &files);
    }
}

/// Entries whose file left the folder say so, and keep their place so
/// scenes still point at the right media.
fn mark_deleted(library: &mut [Media], files: &[PathBuf]) {
    for entry in library {
        if let Some(path) = entry.user_file().map(Path::to_path_buf)
            && !files.contains(&path)
            && entry.error().is_none()
            && !entry.is_from_copy()
        {
            let gone = ShaderSource::new(Origin::File(path), String::new(), 0, None);
            entry.source = Source::Shader(Arc::new(gone));
        }
    }
}

/// The `.fs` files in the materials folder, sorted.
fn shader_files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = std::fs::read_dir(dir)?.map(|entry| entry.map(|e| e.path())).collect::<std::io::Result<Vec<PathBuf>>>()?;
    files.retain(|p| !is_hidden(p) && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fs")));
    files.sort();
    Ok(files)
}

/// A library entry with every setting at zero (images and videos have none).
fn media(name: &str, category: Category, source: Source) -> Media {
    Media { name: name.to_owned(), category, source, defaults: Params::default() }
}

/// The images and the videos the library takes, by extension.
pub const IMAGE_FILES: [&str; 3] = ["png", "jpg", "jpeg"];
pub const VIDEO_FILES: [&str; 6] = ["mp4", "mov", "avi", "mkv", "webm", "m4v"];

/// What a file is by its extension, for the library and for added files;
/// the file is not read.
#[must_use]
pub fn category_of(path: &Path) -> Option<Category> {
    let ext = path.extension()?.to_str()?;
    let is_one = |of: &[&str]| of.iter().any(|e| ext.eq_ignore_ascii_case(e));
    let category = if is_one(&IMAGE_FILES) {
        Category::Image
    } else if is_one(&VIDEO_FILES) {
        Category::Video
    } else if is_one(&crate::laser_media::LASER_FILES) {
        Category::Laser
    } else {
        return None;
    };
    Some(category)
}

/// The file as a library entry, if the library takes it. An ILDA file is
/// read whole here.
#[must_use]
pub fn from_file(path: &Path) -> Option<Media> {
    let category = category_of(path)?;
    let name = path.file_stem()?.to_string_lossy().into_owned();
    if category == Category::Laser {
        return Some(crate::laser_media::media_of(&name, crate::laser_media::Drawing::File(path.to_path_buf())));
    }
    Some(media(&name, category, Source::File(path.to_path_buf())))
}

/// The images and videos in `dir` (the demonstration's samples), sorted.
fn files_in(dir: &Path) -> Vec<Media> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).filter(|p| !is_hidden(p)).collect();
    files.sort();
    files.iter().filter_map(|p| from_file(p)).collect()
}

/// A hidden file: its name starts with a dot. macOS writes "._name"
/// companions next to every file on a FAT or exFAT stick, which are not
/// materials nor media.
fn is_hidden(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_files_are_neither_materials_nor_media() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("vague.fs"), crate::builtin_shaders::TEMPLATE).unwrap();
        // What macOS leaves next to it on a FAT or exFAT stick.
        std::fs::write(dir.path().join("._vague.fs"), [0u8; 8]).unwrap();
        std::fs::write(dir.path().join("._clip.mp4"), [0u8; 8]).unwrap();
        assert_eq!(shader_files(dir.path()).unwrap(), vec![dir.path().join("vague.fs")]);
        assert!(files_in(dir.path()).is_empty());
    }

    #[test]
    fn files_are_sorted_by_extension() {
        assert_eq!(from_file(Path::new("a/clip.MOV")).map(|m| m.category), Some(Category::Video));
        assert_eq!(from_file(Path::new("logo.png")).map(|m| m.category), Some(Category::Image));
        assert!(from_file(Path::new("notes.txt")).is_none());
        assert!(from_file(Path::new("noext")).is_none());
    }

    #[test]
    fn library_has_every_built_in_category() {
        let lib = library(Path::new("does-not-exist"), Path::new("does-not-exist"));
        for category in [Category::Material, Category::Live, Category::Effect] {
            assert!(lib.iter().any(|m| m.category == category), "{category:?}");
        }
        assert!(lib.iter().all(|m| m.error().is_none() && !m.explanation().is_empty()));
    }

    #[test]
    fn each_material_shows_its_own_settings() {
        let lib = library(Path::new("does-not-exist"), Path::new("does-not-exist"));
        let strobe = lib.iter().find(|m| m.name == "Stroboscope").map(Media::inputs).unwrap_or_default();
        let labels: Vec<&str> = strobe.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["Flashs", "Durée du flash", "Couleur"]);
    }

    #[test]
    fn defaults_follow_the_header() {
        let lib = library(Path::new("does-not-exist"), Path::new("does-not-exist"));
        let solid = lib.iter().find(|m| m.name == "Couleur unie");
        assert_eq!(solid.map(|m| m.defaults.values[0]), Some([1.0, 0.55, 0.15, 1.0]));
        assert_eq!(solid.map(|m| m.defaults.number(1)), Some(1.0));
    }

    #[test]
    fn a_broken_user_file_shows_why() {
        let media = Media::from_shader("Cassé", ShaderSource::new(Origin::BuiltIn("x"), "void main() {}".to_owned(), 0, None));
        assert!(media.error().is_some_and(|e| e.contains("en-tête")));
        assert!(media.inputs().is_empty());
    }

    #[test]
    fn a_shader_that_cannot_be_read_counts_as_moving() {
        let source = |text: &str| ShaderSource::new(Origin::BuiltIn("x"), text.to_owned(), 0, None);
        assert!(source("void main() {}").reads_clock(), "no header: when in doubt, it moves");
        assert!(!source("/*{}*/\nvoid main() { gl_FragColor = vec4(1.0); }").reads_clock());
        assert!(source("/*{}*/\nvoid main() { gl_FragColor = vec4(fract(TIME)); }").reads_clock());
    }

    /// A show with one user material and a variant of it, in `dir`:
    /// the show, the file, the original's and the variant's indices.
    fn material_and_variant(dir: &Path) -> (crate::model::Show, PathBuf, usize, usize) {
        let mut show = crate::model::Show::empty(dir);
        let path = show.new_user_material().unwrap();
        let original = show.library.iter().position(|m| m.user_file() == Some(path.as_path())).unwrap();
        show.duplicate_media(original);
        let variant = show.library.len() - 1;
        (show, path, original, variant)
    }

    /// Saves the file again, dated later than its first save whatever the
    /// file system's clock step.
    fn rewrite(path: &Path) {
        std::fs::write(path, format!("{}\n// modifié\n", crate::builtin_shaders::TEMPLATE)).unwrap();
        let later = SystemTime::now() + std::time::Duration::from_secs(60);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(later).unwrap();
    }

    fn shader_of(show: &crate::model::Show, index: usize) -> Arc<ShaderSource> {
        match &show.library[index].source {
            Source::Shader(s) => Arc::clone(s),
            _ => panic!("entry {index} is not a shader"),
        }
    }

    #[test]
    fn a_changed_material_file_reloads_its_variants_too() {
        let dir = tempfile::tempdir().unwrap();
        let (mut show, path, original, variant) = material_and_variant(dir.path());
        rewrite(&path);
        show.reload_user_materials();
        assert!(Arc::ptr_eq(&shader_of(&show, original), &shader_of(&show, variant)), "one source, so one program on the graphics card");
        assert_eq!(shader_of(&show, variant).version, 1);
        assert!(show.library[variant].name.ends_with("(variante)"), "the variant keeps its name");
        assert_eq!(show.library.len(), variant + 1, "nothing added");
    }

    #[test]
    fn the_folder_is_read_apart_from_the_library_then_the_result_applied() {
        let dir = tempfile::tempdir().unwrap();
        let (mut show, path, original, variant) = material_and_variant(dir.path());
        rewrite(&path);
        let new = dir.path().join("neuf.fs");
        std::fs::write(&new, crate::builtin_shaders::TEMPLATE).unwrap();
        // Under the lock: what the library holds. Then the folder is read
        // from that alone (the show is not borrowed), with the lock free.
        let loaded = show.user_materials_loaded();
        let count = show.library.len();
        let scan = scan_user_shaders(&loaded);
        assert_eq!(show.library.len(), count, "nothing changes until the result is applied");
        assert_eq!(shader_of(&show, variant).version, 0);
        // Under the lock again.
        show.apply_user_materials(scan);
        assert_eq!(shader_of(&show, variant).version, 1, "the changed file, read and parsed outside");
        assert!(Arc::ptr_eq(&shader_of(&show, original), &shader_of(&show, variant)));
        assert_eq!(show.library.len(), count + 1, "the new file joined the library");
        assert_eq!(show.library[count].user_file(), Some(new.as_path()));
        // The file removed: marked at the next round, its place kept.
        std::fs::remove_file(&new).unwrap();
        let scan = scan_user_shaders(&show.user_materials_loaded());
        show.apply_user_materials(scan);
        assert_eq!(show.library.len(), count + 1);
        assert!(show.library[count].error().is_some());
    }

    #[test]
    fn a_result_applied_twice_or_to_another_show_adds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (mut show, _, _, _) = material_and_variant(dir.path());
        std::fs::write(dir.path().join("neuf.fs"), crate::builtin_shaders::TEMPLATE).unwrap();
        let loaded = show.user_materials_loaded();
        show.apply_user_materials(scan_user_shaders(&loaded));
        let count = show.library.len();
        show.apply_user_materials(scan_user_shaders(&loaded));
        assert_eq!(show.library.len(), count, "already in the library: not added twice");
        // Another show was put in place while the folder was read: its
        // materials are elsewhere, the result is not for it.
        let elsewhere = tempfile::tempdir().unwrap();
        let mut other = crate::model::Show::empty(elsewhere.path());
        let own = other.new_user_material().unwrap();
        let before = other.library.len();
        other.apply_user_materials(scan_user_shaders(&loaded));
        assert_eq!(other.library.len(), before);
        let kept = other.library.iter().find(|m| m.user_file() == Some(own.as_path())).unwrap();
        assert!(kept.error().is_none(), "its own material is not taken for a deleted one");
    }

    #[test]
    fn materials_go_on_while_their_folder_cannot_be_read() {
        let root = tempfile::tempdir().unwrap();
        let (dir, away) = (root.path().join("materiaux"), root.path().join("debranche"));
        std::fs::create_dir(&dir).unwrap();
        let (mut show, path, original, _) = material_and_variant(&dir);
        let playing = shader_of(&show, original);
        // The drive is unplugged, then plugged in again.
        std::fs::rename(&dir, &away).unwrap();
        show.reload_user_materials();
        assert!(Arc::ptr_eq(&shader_of(&show, original), &playing));
        assert!(show.library[original].error().is_none());
        std::fs::rename(&away, &dir).unwrap();
        show.reload_user_materials();
        assert!(show.library[original].error().is_none());
        // A file really deleted is still said to be gone.
        std::fs::remove_file(&path).unwrap();
        show.reload_user_materials();
        assert!(show.library[original].error().is_some());
    }

    #[test]
    fn a_material_file_that_comes_back_reloads_its_variants_too() {
        let dir = tempfile::tempdir().unwrap();
        let (mut show, path, original, variant) = material_and_variant(dir.path());
        std::fs::remove_file(&path).unwrap();
        show.reload_user_materials();
        assert!(show.library[variant].error().is_some(), "both entries say the file is gone");
        rewrite(&path);
        show.reload_user_materials();
        assert!(Arc::ptr_eq(&shader_of(&show, original), &shader_of(&show, variant)));
        assert!(show.library[variant].error().is_none());
    }
}
