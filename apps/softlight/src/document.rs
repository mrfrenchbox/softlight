//! The canvas as saved in a show file: groups, fixtures of the canvas,
//! surfaces (with their cut-outs and warps), outputs, the media library,
//! the live state, scenes, cues, tempo and MIDI map, as versioned text.
//!
//! Two things are saved differently from how they live in memory:
//! - each output's screen, by its name and size, since the system numbers
//!   screens differently on each computer and after each plug-in;
//! - each media, by where it comes from (a file, a built-in material, a
//!   user material), since its compiled program cannot be saved. The
//!   library keeps its order, so scenes still point at the right media.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::media::{self, Media, Origin, Params, ShaderSource, Source};
use crate::model::{Cue, Element, Group, Member, MidiTarget, Scene, Show};
use crate::output_window::{self, Monitor, ScreenId};
use crate::outputs::{Destination, Output};
use crate::state::State;
use crate::surfaces::Surface;

/// Name of this part in the show file.
pub const PART: &str = "canevas";
/// Version of the canvas format this softlight writes and reads.
pub const FORMAT: u32 = 1;

/// The canvas as read back.
#[derive(Debug, Deserialize)]
struct Document {
    #[allow(dead_code)] // checked before the whole document is read
    format: u32,
    groups: Vec<Group>,
    elements: Vec<Element>,
    surfaces: Vec<Surface>,
    outputs: Vec<SavedOutput>,
    library: Vec<SavedMedia>,
    live: State,
    scenes: Vec<Scene>,
    cues: Vec<Cue>,
    bpm: f32,
    master: f32,
    midi_map: Vec<(MidiTarget, String)>,
}

/// The canvas as written: the same fields, borrowed from the show, so
/// saving (and checking for changes) copies nothing.
#[derive(Debug, Serialize)]
struct DocumentRef<'a> {
    format: u32,
    groups: &'a [Group],
    elements: &'a [Element],
    surfaces: &'a [Surface],
    outputs: Vec<SavedOutputRef<'a>>,
    library: Vec<SavedMedia>,
    live: &'a State,
    scenes: &'a [Scene],
    cues: &'a [Cue],
    bpm: f32,
    master: f32,
    midi_map: &'a [(MidiTarget, String)],
}

#[derive(Debug, Deserialize)]
struct SavedOutput {
    output: Output,
    screen: SavedScreen,
}

#[derive(Debug, Serialize)]
struct SavedOutputRef<'a> {
    output: &'a Output,
    screen: SavedScreen,
}

/// Where an output goes, independent of the system's screen numbering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum SavedScreen {
    Preview,
    Window,
    Screen(ScreenId),
}

#[derive(Debug, Serialize, Deserialize)]
struct SavedMedia {
    name: String,
    origin: SavedOrigin,
    defaults: Params,
}

#[derive(Debug, Serialize, Deserialize)]
enum SavedOrigin {
    BuiltIn(String),
    UserMaterial(PathBuf),
    File(PathBuf),
}

/// The show's canvas as text: to compare with what was saved.
pub fn to_text(show: &Show, monitors: &[Monitor]) -> Result<String, String> {
    let document = DocumentRef {
        format: FORMAT,
        groups: &show.groups,
        elements: &show.elements,
        surfaces: &show.surfaces,
        outputs: show.outputs.iter().map(|o| SavedOutputRef { output: o, screen: saved_screen(o, monitors) }).collect(),
        library: show.library.iter().map(saved_media).collect(),
        live: &show.live,
        scenes: &show.scenes,
        cues: &show.cues,
        bpm: show.bpm,
        master: show.master,
        midi_map: &show.midi_map,
    };
    serde_json::to_string(&document).map_err(|e| format!("canevas non enregistrable : {e}"))
}

/// The canvas as text, checked to read back: to write to a file. A value
/// that is not a number would be written as nothing and refuse to reopen;
/// it is caught here, before the file is touched.
pub fn to_saved_text(show: &Show, monitors: &[Monitor]) -> Result<String, String> {
    let text = to_text(show, monitors)?;
    serde_json::from_str::<Document>(&text).map_err(|e| format!("le show contient une valeur impossible à enregistrer ({e}) : rien n'a été écrit"))?;
    Ok(text)
}

/// A show from its saved canvas, with what the user should know (missing
/// screens, missing media files…).
pub fn from_text(text: &str, materials: &Path, monitors: &[Monitor]) -> Result<(Show, Vec<String>), String> {
    let format = serde_json::from_str::<serde_json::Value>(text)
        .map_err(|e| format!("canevas illisible : {e}"))?
        .get("format")
        .and_then(serde_json::Value::as_u64)
        .ok_or("canevas sans numéro de format")?;
    if format > u64::from(FORMAT) {
        return Err(format!("canevas d'une version plus récente de softlight (format {format}) : mets softlight à jour"));
    }
    let mut document: Document = serde_json::from_str(text).map_err(|e| format!("canevas endommagé : {e}"))?;
    let mut warnings = repair_indices(&mut document);
    let library = document.library.into_iter().map(|m| restored_media(m, &mut warnings)).collect();
    let outputs = restored_outputs(document.outputs, monitors, &mut warnings);
    let mut show = Show::with(document.groups, document.elements, document.surfaces, outputs, library, materials);
    show.live = document.live;
    show.scenes = document.scenes;
    show.cues = document.cues;
    show.bpm = document.bpm;
    show.master = document.master.clamp(0.0, 1.0);
    show.midi_map = document.midi_map;
    add_missing_built_ins(&mut show.library);
    // New user materials since the save join the library (at the end).
    show.reload_user_materials();
    Ok((show, warnings))
}

/// The screen an output goes to, or waits for while it is unplugged.
fn saved_screen(output: &Output, monitors: &[Monitor]) -> SavedScreen {
    match (output.destination, output_window::wanted_screen(output, monitors)) {
        (Destination::Window, _) => SavedScreen::Window,
        (_, Some(screen)) => SavedScreen::Screen(screen),
        (_, None) => SavedScreen::Preview,
    }
}

/// Each output back on its screen, found by name, size and rank, one
/// output per screen; an output whose screen is absent waits in preview.
fn restored_outputs(saved: Vec<SavedOutput>, monitors: &[Monitor], warnings: &mut Vec<String>) -> Vec<Output> {
    let wanted: Vec<Option<ScreenId>> = saved.iter().map(|s| if let SavedScreen::Screen(id) = &s.screen { Some(id.clone()) } else { None }).collect();
    let mut outputs: Vec<Output> = saved
        .into_iter()
        .map(|s| {
            let destination = if s.screen == SavedScreen::Window { Destination::Window } else { Destination::Preview };
            Output { destination, awaited_screen: None, ..s.output }
        })
        .collect();
    warnings.extend(output_window::place_outputs(&wanted, monitors, &mut outputs));
    outputs
}

/// Indices that point at nothing (a file edited by hand, or damaged) are
/// put right before the show is used: a fixture outside every group goes
/// to the first one, a group forgets members that do not exist.
fn repair_indices(document: &mut Document) -> Vec<String> {
    let mut warnings = Vec::new();
    let groups = document.groups.len();
    for element in &mut document.elements {
        if element.group >= groups {
            warnings.push(format!("« {} » rattaché à un groupe absent : remis dans le premier", element.name));
            element.group = 0;
        }
    }
    let (fixtures, surfaces) = (document.elements.len(), document.surfaces.len());
    for group in &mut document.groups {
        let before = group.members.len();
        group.members.retain(|m| match m {
            Member::Fixture(i) => *i < fixtures,
            Member::Surface(i) => *i < surfaces,
        });
        if group.members.len() != before {
            warnings.push(format!("groupe « {} » : {} membre(s) absent(s) retiré(s)", group.name, before - group.members.len()));
        }
    }
    warnings
}

fn saved_media(media: &Media) -> SavedMedia {
    let origin = match &media.source {
        Source::File(path) => SavedOrigin::File(path.clone()),
        Source::Shader(shader) => match &shader.origin {
            Origin::BuiltIn(name) => SavedOrigin::BuiltIn((*name).to_owned()),
            Origin::File(path) => SavedOrigin::UserMaterial(path.clone()),
        },
    };
    SavedMedia { name: media.name.clone(), origin, defaults: media.defaults }
}

fn restored_media(saved: SavedMedia, warnings: &mut Vec<String>) -> Media {
    let mut media = match &saved.origin {
        SavedOrigin::BuiltIn(name) => crate::builtin_shaders::BUILTIN.iter().find(|(n, _)| n == name).map_or_else(
            || {
                warnings.push(format!("matériau intégré « {name} » inconnu de cette version"));
                Media::from_shader(name, ShaderSource::new(Origin::File(PathBuf::from(name)), String::new(), 0, None))
            },
            |(n, text)| Media::from_shader(n, ShaderSource::new(Origin::BuiltIn(n), (*text).to_owned(), 0, None)),
        ),
        SavedOrigin::UserMaterial(path) => {
            if !path.exists() {
                warnings.push(format!("matériau introuvable : {}", path.display()));
            }
            media::load_user_shader(path, 0)
        }
        SavedOrigin::File(path) => {
            if !path.exists() {
                warnings.push(format!("média introuvable : {}", path.display()));
            }
            media::from_file(path).unwrap_or_else(|| Media::from_shader(&saved.name, ShaderSource::new(Origin::File(path.clone()), String::new(), 0, None)))
        }
    };
    media.name = saved.name;
    media.defaults = saved.defaults;
    media
}

/// Built-in materials added to softlight after the show was saved.
fn add_missing_built_ins(library: &mut Vec<Media>) {
    for (name, text) in crate::builtin_shaders::BUILTIN {
        let present = library.iter().any(|m| matches!(&m.source, Source::Shader(s) if s.origin == Origin::BuiltIn(name)));
        if !present {
            library.push(Media::from_shader(name, ShaderSource::new(Origin::BuiltIn(name), text.to_owned(), 0, None)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens() -> Vec<Monitor> {
        vec![
            Monitor { name: "Écran portable".to_owned(), width: 1920, height: 1200, primary: true, refresh_hz: 60.0 },
            Monitor { name: "EPSON PJ".to_owned(), width: 1920, height: 1080, primary: false, refresh_hz: 60.0 },
        ]
    }

    #[test]
    fn the_demo_show_comes_back_the_same() {
        let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let text = to_text(&show, &screens()).unwrap();
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &screens()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(to_text(&back, &screens()).unwrap(), text, "saving the reopened show gives the same text");
        assert_eq!(back.surfaces.len(), show.surfaces.len());
        assert_eq!(back.scenes.len(), show.scenes.len());
        assert_eq!(back.library.len(), show.library.len());
    }

    #[test]
    fn an_output_finds_its_screen_by_name_wherever_the_system_puts_it() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.outputs = crate::outputs::demo();
        show.outputs[0].destination = Destination::Monitor(1);
        let text = to_text(&show, &screens()).unwrap();
        // Another computer: the projector is now the first screen.
        let elsewhere: Vec<Monitor> = screens().into_iter().rev().collect();
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &elsewhere).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(back.outputs[0].destination, Destination::Monitor(0));
        // No projector at all: preview, and the user is told.
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &screens()[..1]).unwrap();
        assert_eq!(back.outputs[0].destination, Destination::Preview);
        assert_eq!(warnings.len(), 1);
        // Saved again meanwhile: the projector is still the one wanted.
        let resaved = to_text(&back, &screens()[..1]).unwrap();
        let (again, _) = from_text(&resaved, Path::new("pas-de-materiaux"), &screens()).unwrap();
        assert_eq!(again.outputs[0].destination, Destination::Monitor(1));
    }

    #[test]
    fn a_newer_or_broken_canvas_is_refused_with_a_reason() {
        let newer = format!(r#"{{"format":{}}}"#, FORMAT + 1);
        assert!(from_text(&newer, Path::new("x"), &[]).unwrap_err().contains("plus récente"));
        assert!(from_text("pas du json", Path::new("x"), &[]).is_err());
        assert!(from_text(r#"{"format":1,"groups":"oups"}"#, Path::new("x"), &[]).is_err());
    }

    #[test]
    fn indices_pointing_at_nothing_are_put_right() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        show.elements[0].group = 99;
        show.groups[0].members.push(Member::Fixture(999));
        let text = to_text(&show, &[]).unwrap();
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert_eq!(back.elements[0].group, 0);
        assert!(!back.groups[0].members.contains(&Member::Fixture(999)));
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn a_value_that_is_not_a_number_is_caught_before_writing() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.bpm = f32::NAN;
        assert!(to_saved_text(&show, &[]).is_err());
        show.bpm = 120.0;
        assert!(to_saved_text(&show, &[]).is_ok());
    }

    #[test]
    fn a_missing_media_file_keeps_its_place_and_is_reported() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.library.insert(0, media::from_file(Path::new("disparu/clip.mp4")).unwrap());
        let text = to_text(&show, &[]).unwrap();
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert_eq!(back.library[0].name, "clip");
        assert_eq!(warnings.len(), 1);
    }
}
