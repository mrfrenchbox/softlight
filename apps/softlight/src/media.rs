//! The media library, sorted like MadMapper: images, videos, materials,
//! live streams and effects. Materials, live inputs and effects are ISF
//! shaders (see `isf`): the built-in ones come with the program, and any
//! `.fs` file a user drops in the materials folder joins the library,
//! reloaded as soon as it is saved. Each shader's settings come from its
//! own header, so every material shows exactly its own values.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::isf::{self, Input, InputKind};

/// Library categories, in the order shown in the side bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Image,
    Video,
    Material,
    Live,
    Effect,
}

impl Category {
    pub const ALL: [Self; 5] = [Self::Image, Self::Video, Self::Material, Self::Live, Self::Effect];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Image => "Images",
            Self::Video => "Vidéos",
            Self::Material => "Matériaux",
            Self::Live => "Flux live",
            Self::Effect => "Effets",
        }
    }

    #[must_use]
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::Image => "Une image fixe (PNG, JPEG). Pratique pour un logo, un fond, un décor.",
            Self::Video => "Un fichier vidéo lu en boucle. Le contenu est figé, mais on peut lui ajouter des effets.",
            Self::Material => {
                "Un petit programme (format ISF, comme MadMapper) qui dessine l'image en direct sur la carte graphique. Chaque réglage change le résultat immédiatement et tout peut suivre le tempo. Tu peux écrire les tiens."
            }
            Self::Live => {
                "Une image qui arrive en direct : caméra USB, caméra réseau NDI, ou un autre logiciel par Spout (Windows) ou Syphon (Mac)."
            }
            Self::Effect => {
                "Un traitement posé par-dessus un média (format ISF) : couleur, miroir, kaléidoscope, stroboscope… On les empile sur une surface, dans l'ordre."
            }
        }
    }
}

/// Where a shader comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Origin {
    BuiltIn(&'static str),
    File(PathBuf),
}

/// A shader as loaded: its text, and what reading it gave.
#[derive(Debug)]
pub struct ShaderSource {
    pub origin: Origin,
    /// The parsed shader, or why it could not be read.
    pub parsed: Result<isf::Shader, String>,
    /// Changes each time the file is reloaded, so the graphics card
    /// rebuilds its program.
    pub version: u64,
    pub modified: Option<SystemTime>,
}

impl ShaderSource {
    #[must_use]
    pub fn new(origin: Origin, text: String, version: u64, modified: Option<SystemTime>) -> Self {
        let parsed = isf::Shader::parse(&text).map_err(|e| e.to_string());
        Self { origin, parsed, version, modified }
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

#[derive(Debug, Clone)]
pub enum Source {
    Shader(Arc<ShaderSource>),
    File(PathBuf),
}

/// The values of a media's settings, one per input of its shader, in the
/// shader's order. Numbers are stored between 0 and 1 (mapped to the
/// input's own range when sent to the graphics card); colours as RGBA.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Params {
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

#[derive(Debug, Clone)]
pub struct Media {
    pub name: String,
    pub category: Category,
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
            Source::File(_) => &[],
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
            Source::File(_) => self.category.explanation(),
        }
    }

    /// Something to know about this media's shader (unsupported parts).
    #[must_use]
    pub fn warning(&self) -> Option<&str> {
        match &self.source {
            Source::Shader(s) => s.parsed.as_ref().ok().and_then(|p| p.warning.as_deref()),
            Source::File(_) => None,
        }
    }

    /// Why this media cannot play, if it cannot.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        match &self.source {
            Source::Shader(s) => s.parsed.as_ref().err().map(String::as_str),
            Source::File(_) => None,
        }
    }

    /// The user's file behind this media, if it is one they can edit.
    #[must_use]
    pub fn user_file(&self) -> Option<&Path> {
        match &self.source {
            Source::Shader(s) => match &s.origin {
                Origin::File(path) => Some(path),
                Origin::BuiltIn(_) => None,
            },
            Source::File(_) => None,
        }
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
    list.extend(user_shaders(materials).into_iter().map(|path| load_user_shader(&path, 0)));
    list
}

/// A user's shader file as a library entry (named after the file).
#[must_use]
pub fn load_user_shader(path: &Path, version: u64) -> Media {
    let name = path.file_stem().map_or_else(|| "Matériau".to_owned(), |s| s.to_string_lossy().into_owned());
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| format!("// {e}"));
    Media::from_shader(&name, ShaderSource::new(Origin::File(path.to_path_buf()), text, version, modified))
}

/// The `.fs` files in the materials folder, sorted.
#[must_use]
pub fn user_shaders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fs")))
        .collect();
    files.sort();
    files
}

fn media(name: &str, category: Category, source: Source) -> Media {
    Media { name: name.to_owned(), category, source, defaults: Params::default() }
}

/// Classifies a file by extension, for the library and for dropped files.
#[must_use]
pub fn from_file(path: &Path) -> Option<Media> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let category = match ext.as_str() {
        "png" | "jpg" | "jpeg" => Category::Image,
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "m4v" => Category::Video,
        _ => return None,
    };
    let name = path.file_stem()?.to_string_lossy().into_owned();
    Some(media(&name, category, Source::File(path.to_path_buf())))
}

fn files_in(dir: &Path) -> Vec<Media> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    files.sort();
    files.iter().filter_map(|p| from_file(p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
