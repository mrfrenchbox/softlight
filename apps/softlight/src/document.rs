//! The canvas as saved in a show file: groups, fixtures of the canvas,
//! surfaces (with their cut-outs and warps), outputs, the media library,
//! the live state, scenes, cues, tempo, MIDI map and the show's notes, as
//! versioned text.
//!
//! Two things are saved differently from how they live in memory:
//! - each output's screen, by its name and size, since the system numbers
//!   screens differently on each computer and after each plug-in;
//! - each media, by where it comes from (a file, a built-in material, a
//!   user material), since its compiled program cannot be saved. The
//!   library keeps its order, so scenes still point at the right media.
//!   A user material is named by its path in the materials folder, so the
//!   show finds it on the other computer or after the project folder moves.
//!
//! Called by `files.rs`, on the window's thread: `to_text` every two
//! seconds (`check_file_state` compares it with the saved state) and for a
//! new show, an open or a save; `check` before each save and each recovery
//! copy; `from_text` when a show file or a recovery copy opens. Each turns
//! the whole canvas into JSON text or back, so the time grows with the
//! show, but for the scenes, whose text is kept (`document/scene_texts.rs`); `from_text` also reads the user's materials from disk.
//! The patch is saved apart, by `session.rs`.

mod media_restore;
mod scene_texts;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

pub use scene_texts::SceneTexts;

use media_restore::{Lost, restored_media};

use crate::camera::SavedCamera;
use crate::material_copies::Copies;
use crate::media::{Media, Origin, Params, ShaderSource, Source};
use crate::missing_files::Missing;
use crate::midi::MidiMap;
use crate::model::{Cue, Element, Group, Member, MidiTarget, Scene, Show, Stage};
use crate::output_window::{self, Monitor, ScreenId};
use crate::outputs::{Destination, Output};
use crate::state::State;
use crate::surfaces::Surface;
use crate::timeline::{MAX_LENGTH, MIN_LENGTH, allowed_length};

/// Name of this part in the show file.
pub const PART: &str = "canevas";
/// Version of the canvas format this softlight writes and reads.
/// 1: the first canvas.
/// 2: a fixture may have no group (`null`), a user material is saved by
/// its path in the materials folder, and the show's notes are kept.
/// 3: one fixture kind for every moving head, `MovingHead` (the single
/// Lyres tab); format 1 and 2 wrote `Spot` and `Wash`, which are read as
/// it (`model::Kind`), so old washes come back in Lyres with their wash
/// profile. Fixed fixtures keep `LedBar`. The same format 3 adds the size
/// of each show's stage (`stage`, width and depth in metres; absent before,
/// read as 20 × 12): the file changed once for both.
/// 4 (26 November 2026, lots A to E of `docs/fiche-suite-a-e.md`): MIDI
/// controllers and their assignments (`midi`, the old `midi_map` strings
/// still read), output calibration (`id`, soft edges on four sides,
/// keystone, black level, LED walls), video playback settings
/// (`Setting::MediaVideo` and `Setting::SurfaceVideo` with their tempo
/// effects). An older softlight would drop all of them on its next save,
/// so it refuses a format 4 canvas: the file changed once for the series.
/// 5 (26 November 2026, named ranges of GDTF files): the palettes
/// (`palettes`; absent before: none). An older softlight would drop them.
/// Older canvases still open (format 1: every fixture has a group,
/// materials have absolute paths, no notes); an older softlight refuses a
/// newer format instead of calling it damaged (it would not know
/// `MovingHead`), looking for the materials in the wrong folder or
/// dropping what it does not know on its next save.
/// 6 (27 November 2026): Palettes panel choices (`tiles`), waves `Double`
/// and `Drift` in saved effects, which an older softlight cannot read.
pub const FORMAT: u32 = 6;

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
    /// The banks' names; absent before the banks, and when there is only
    /// the first one, never renamed.
    #[serde(default = "crate::model::first_bank")]
    banks: Vec<String>,
    bpm: f32,
    master: f32,
    /// The assignments of shows saved before MIDI was real (made-up
    /// controls, « CC 7 »): read into `midi` (`MidiMap::read`), and
    /// written empty since. Kept as it is: whatever it holds never stops
    /// the show from opening.
    #[serde(default)]
    midi_map: serde_json::Value,
    /// The MIDI assignments and the controllers' settings, read entry by
    /// entry (`MidiMap::read`). Absent before MIDI was real.
    #[serde(default)]
    midi: Option<serde_json::Value>,
    /// Absent from canvases written before notes were kept.
    #[serde(default)]
    notes: String,
    /// Absent from canvases written before format 3: the old 20 × 12 m.
    #[serde(default)]
    stage: SavedStage,
    /// How far and how fast each fixture type turns; absent before, or
    /// when every type turns at the prudent defaults. Read entry by entry
    /// (`MotionTable::read`).
    #[serde(default)]
    motion: Option<serde_json::Value>,
    /// Read entry by entry (`fixture_palettes::read`); absent before format 5.
    #[serde(default)]
    palettes: Option<serde_json::Value>,
    /// The Palettes panel's choices; absent before: the defaults.
    #[serde(default)]
    tiles: Option<serde_json::Value>,
    /// The « Enchaînement auto »'s beats and pause; absent before, and
    /// when they are the defaults (`AutoSettings::read`).
    #[serde(default)]
    auto: Option<serde_json::Value>,
    /// The big timelines, read one by one (`show_timeline::read`); absent
    /// before, and when there is none.
    #[serde(default)]
    timelines: Option<serde_json::Value>,
}

/// The stage size as read back, before it is checked (`Stage::repaired`):
/// plain numbers, since a file edited by hand may hold anything.
#[derive(Debug, Deserialize)]
struct SavedStage {
    width: f32,
    depth: f32,
}

impl Default for SavedStage {
    /// The stage of every show saved before its size was kept.
    fn default() -> Self {
        let stage = Stage::default();
        Self { width: stage.width(), depth: stage.depth() }
    }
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
    scenes: Vec<&'a RawValue>,
    cues: &'a [Cue],
    #[serde(skip_serializing_if = "crate::model::is_first_bank")]
    banks: &'a [String],
    bpm: f32,
    master: f32,
    midi_map: &'a [(MidiTarget, String)],
    midi: &'a MidiMap,
    notes: &'a str,
    stage: Stage,
    #[serde(skip_serializing_if = "crate::motion::table::nothing_to_save")]
    motion: &'a crate::motion::MotionTable,
    palettes: &'a [crate::fixture_palettes::Palette],
    tiles: crate::tiles::Choices,
    #[serde(skip_serializing_if = "crate::model::AutoSettings::is_default")]
    auto: crate::model::AutoSettings,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    timelines: &'a [crate::show_timeline::ShowTimeline],
}

/// An output as read back. Where it goes is not part of `Output` (the
/// system numbers screens differently): `screen` says it.
#[derive(Debug, Deserialize)]
struct SavedOutput {
    output: Output,
    screen: SavedScreen,
}

/// An output as written.
#[derive(Debug, Serialize)]
struct SavedOutputRef<'a> {
    output: &'a Output,
    screen: SavedScreen,
}

/// Where an output goes, independent of the system's screen numbering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum SavedScreen {
    /// Shown only in the preview: no screen wanted.
    Preview,
    /// A normal window, to test on one screen.
    Window,
    /// A screen, by its name, size and rank (`output_window::ScreenId`).
    Screen(ScreenId),
}

/// A library entry as saved: where it comes from, and its settings.
#[derive(Debug, Serialize, Deserialize)]
struct SavedMedia {
    name: String,
    origin: SavedOrigin,
    /// Its default settings, as set in the inspector.
    defaults: Params,
    /// The camera it shows; `origin` is then for older softlights only
    /// (`camera::stand_in`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    camera: Option<SavedCamera>,
}

#[derive(Debug, Serialize, Deserialize)]
enum SavedOrigin {
    /// A material that comes with softlight, by name.
    BuiltIn(String),
    /// A user's material: its path inside the materials folder (format 1:
    /// the absolute path on the computer that wrote it).
    UserMaterial(PathBuf),
    /// An image or video file, by its path.
    File(PathBuf),
}

/// The show's canvas as text: to compare with what was saved. `scenes`
/// keeps the scenes' texts from one call to the next.
pub fn to_text_with(show: &Show, monitors: &[Monitor], scenes: &mut SceneTexts) -> Result<String, String> {
    scenes.of(&show.scenes).and_then(|texts| text_of(show, monitors, texts)).map_err(|e| format!("canevas non enregistrable : {e}"))
}

/// As `to_text_with`, every scene turned into text.
#[cfg(test)]
pub fn to_text(show: &Show, monitors: &[Monitor]) -> Result<String, String> {
    to_text_with(show, monitors, &mut SceneTexts::default())
}

/// The canvas as text, its scenes given as text.
fn text_of(show: &Show, monitors: &[Monitor], scenes: Vec<&RawValue>) -> Result<String, serde_json::Error> {
    let document = DocumentRef {
        format: FORMAT,
        groups: &show.groups,
        elements: &show.elements,
        surfaces: &show.surfaces,
        outputs: show.outputs.iter().map(|o| SavedOutputRef { output: o, screen: saved_screen(o, monitors) }).collect(),
        library: show.library.iter().map(|m| saved_media(m, &show.materials_dir)).collect(),
        live: &show.live,
        scenes,
        cues: &show.cues,
        banks: &show.banks,
        bpm: show.bpm,
        master: show.master,
        midi_map: &[],
        midi: &show.midi_map,
        notes: &show.notes,
        stage: show.stage,
        motion: &show.motion,
        palettes: &show.palettes,
        tiles: show.tile_choices,
        auto: show.auto.settings,
        timelines: &show.timelines,
    };
    serde_json::to_string(&document)
}

/// Checks that the canvas' text reads back. A value that is not a number
/// would be written as nothing and refuse to reopen; it is caught here,
/// before the file is touched. A scene is read back once, until it changes.
pub fn check(show: &Show, monitors: &[Monitor], scenes: &mut SceneTexts) -> Result<(), String> {
    let rest = text_of(show, monitors, Vec::new()).and_then(|text| serde_json::from_str::<Document>(&text).map(drop));
    rest.and_then(|()| scenes.check(&show.scenes)).map_err(|e| format!("le show contient une valeur impossible à enregistrer ({e}) : rien n'a été écrit"))
}

/// The canvas as text, checked to read back (`check`): to write to a file.
pub fn to_saved_text_with(show: &Show, monitors: &[Monitor], scenes: &mut SceneTexts) -> Result<String, String> {
    check(show, monitors, scenes)?;
    to_text_with(show, monitors, scenes)
}

/// `from_text_with` without any copy of the user's materials.
#[cfg(test)]
pub fn from_text(text: &str, materials: &Path, monitors: &[Monitor]) -> Result<(Show, Vec<String>), String> {
    from_text_with(text, materials, monitors, None).map(|opened| (opened.show, opened.warnings))
}

/// A show as `from_text` rebuilds it, with what is missing for the alert.
pub struct Opened {
    pub show: Show,
    pub warnings: Vec<String>,
    /// What neither the disk nor the show file's copies could give.
    pub missing: Missing,
}

/// A show from its saved canvas, with what the user should know (missing
/// screens, missing media files…). Indices that point at nothing,
/// impossible timelines, fixtures at no position and an impossible stage
/// size are put right first, each with a warning. A user material whose
/// file is missing is read from the copy in `copies` (the show file's
/// `materiaux` part, if it has one) before it is counted missing.
pub fn from_text_with(text: &str, materials: &Path, monitors: &[Monitor], copies: Option<&str>) -> Result<Opened, String> {
    let raw = serde_json::from_str::<serde_json::Value>(text).map_err(|e| format!("canevas illisible : {e}"))?;
    let format = raw.get("format").and_then(serde_json::Value::as_u64).ok_or("canevas sans numéro de format")?;
    if format > u64::from(FORMAT) {
        return Err(format!("canevas d'une version plus récente de softlight (format {format}) : mets softlight à jour"));
    }
    // Read as the spot by `profile_by_name`, which cannot say so itself.
    let unknown_profiles = unknown_profiles(&raw);
    drop(raw);
    let mut document: Document = serde_json::from_str(text).map_err(|e| format!("canevas endommagé : {e}"))?;
    let mut warnings: Vec<String> = unknown_profiles.into_iter().collect();
    warnings.extend(repair_indices(&mut document));
    warnings.extend(repair_timelines(&mut document));
    warnings.extend(repair_positions(&mut document.elements));
    warnings.extend(crate::model::repair_bars(&mut document.elements));
    let (stage, stage_warning) = Stage::repaired(document.stage.width, document.stage.depth);
    warnings.extend(stage_warning);
    let copies = Copies::read(copies, &mut warnings);
    let mut missing = Missing::default();
    let library = document.library.into_iter().map(|m| restored_media(m, materials, &copies, &mut Lost { warnings: &mut warnings, missing: &mut missing })).collect();
    let outputs = restored_outputs(document.outputs, monitors, &mut warnings);
    let mut show = Show::with(document.groups, document.elements, document.surfaces, outputs, library, materials);
    show.live = document.live;
    show.scenes = document.scenes;
    show.cues = document.cues;
    show.banks = document.banks;
    show.settle_cells();
    show.bpm = document.bpm;
    show.master = document.master.clamp(0.0, 1.0);
    show.midi_map = MidiMap::read(document.midi, document.midi_map, &mut warnings);
    show.notes = document.notes;
    show.stage = stage;
    show.motion = crate::motion::MotionTable::read(document.motion, &mut warnings);
    show.palettes = crate::fixture_palettes::read(document.palettes, &mut warnings);
    show.tile_choices = crate::tiles::Choices::read(document.tiles, &mut warnings);
    show.auto.settings = crate::model::AutoSettings::read(document.auto, &mut warnings);
    let known = crate::show_timeline::Known { scenes: show.scenes.len(), cues: show.cues.len(), surfaces: show.surfaces.len(), fixtures: show.elements.len(), media: show.library.len() };
    show.timelines = crate::show_timeline::read(document.timelines, &known, &mut warnings);
    for song in show.timelines.iter().filter_map(|t| t.clock.song()).filter(|s| !s.path.exists()) {
        warnings.push(format!("morceau introuvable : {}", song.path.display()));
        missing.add_media(&song.path);
    }
    add_missing_built_ins(&mut show.library);
    // New user materials since the save join the library (at the end).
    show.reload_user_materials();
    Ok(Opened { show, warnings, missing })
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
/// Values that cannot be drawn are put right first (`Output::repair`).
fn restored_outputs(saved: Vec<SavedOutput>, monitors: &[Monitor], warnings: &mut Vec<String>) -> Vec<Output> {
    let wanted: Vec<Option<ScreenId>> = saved.iter().map(|s| if let SavedScreen::Screen(id) = &s.screen { Some(id.clone()) } else { None }).collect();
    let mut outputs: Vec<Output> = saved
        .into_iter()
        .map(|s| {
            let destination = if s.screen == SavedScreen::Window { Destination::Window } else { Destination::Preview };
            Output { destination, awaited_screen: None, ..s.output }
        })
        .collect();
    warnings.extend(outputs.iter_mut().filter_map(Output::repair));
    warnings.extend(output_window::place_outputs(&wanted, monitors, &mut outputs));
    outputs
}

/// One warning when fixtures of the saved canvas have a profile name this
/// softlight does not know (a file edited by hand, or written by another
/// version): they are read as the spot (`fixtures::profile_by_name`).
fn unknown_profiles(raw: &serde_json::Value) -> Option<String> {
    let elements = raw.get("elements").and_then(serde_json::Value::as_array)?;
    let unknown: Vec<&str> = elements
        .iter()
        .filter(|e| e.get("profile").and_then(serde_json::Value::as_str).is_some_and(|name| crate::fixtures::profile_by_name::known(name).is_none()))
        .map(|e| e.get("name").and_then(serde_json::Value::as_str).unwrap_or("?"))
        .collect();
    match unknown.as_slice() {
        [] => None,
        [one] => Some(format!("« {one} » : profil inconnu, lu comme spot hybride")),
        [first, rest @ ..] => Some(format!("« {first} » et {} autre(s) projecteur(s) : profil inconnu, lus comme spot hybride", rest.len())),
    }
}

/// Indices that point at nothing (a file edited by hand, or damaged) are
/// put right before the show is used: a fixture whose group is missing
/// stays without one, a group forgets members that do not exist.
fn repair_indices(document: &mut Document) -> Vec<String> {
    let mut warnings = Vec::new();
    let groups = document.groups.len();
    for element in &mut document.elements {
        if element.group.is_some_and(|g| g >= groups) {
            warnings.push(format!("« {} » rattaché à un groupe absent : laissé sans groupe", element.name));
            element.group = None;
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

/// Timelines of a file edited by hand or damaged are put right before the
/// show plays: with a length out of range the editor's ruler would draw a
/// line per beat, millions of them, and a key whose beat is too large to
/// read (infinite) has no place on it.
fn repair_timelines(document: &mut Document) -> Vec<String> {
    let scenes = document.scenes.iter_mut().map(|s| (format!("scène « {} »", s.name), &mut s.timeline));
    let cues = document.cues.iter_mut().map(|c| (format!("cue « {} »", c.name), &mut c.timeline));
    let mut warnings = Vec::new();
    for (owner, timeline) in scenes.chain(cues) {
        if !(MIN_LENGTH..=MAX_LENGTH).contains(&timeline.length_beats) {
            timeline.length_beats = allowed_length(timeline.length_beats);
            warnings.push(format!("{owner} : longueur de timeline impossible, ramenée à {} temps", timeline.length_beats));
        }
        let mut dropped = 0;
        for lane in &mut timeline.lanes {
            let before = lane.keys.len();
            lane.keys.retain(|k| k.beat.is_finite());
            dropped += before - lane.keys.len();
        }
        if dropped > 0 {
            warnings.push(format!("{owner} : {dropped} clé(s) de timeline à une position impossible retirée(s)"));
        }
    }
    warnings
}

/// A fixture whose position is too large to read (infinite, from a file
/// edited by hand or damaged) is put back at 0 on that axis: « Tout voir »
/// would skip it, and a drag would turn it into a value that cannot be
/// saved. One warning for all of them.
fn repair_positions(elements: &mut [Element]) -> Vec<String> {
    let finite_or_zero = |v: f32| if v.is_finite() { v } else { 0.0 };
    let mut repaired: Vec<String> = Vec::new();
    for element in elements.iter_mut().filter(|e| !(e.pos.x.is_finite() && e.pos.y.is_finite())) {
        element.pos = egui::Pos2::new(finite_or_zero(element.pos.x), finite_or_zero(element.pos.y));
        repaired.push(element.name.clone());
    }
    match repaired.as_slice() {
        [] => Vec::new(),
        [one] => vec![format!("« {one} » à une position impossible : ramené à 0 m")],
        [first, rest @ ..] => vec![format!("« {first} » et {} autre(s) projecteur(s) à une position impossible : ramenés à 0 m", rest.len())],
    }
}

/// What the show file keeps of one library entry, as text: the undo
/// history compares it to see a media's settings change.
#[must_use]
pub fn media_text(media: &Media, materials: &Path) -> String {
    serde_json::to_string(&saved_media(media, materials)).unwrap_or_default()
}

/// A library entry as written: where it comes from, its name and settings.
fn saved_media(media: &Media, materials: &Path) -> SavedMedia {
    let origin = match &media.source {
        Source::File(path) => SavedOrigin::File(path.clone()),
        Source::Camera(input) => SavedOrigin::File(crate::camera::stand_in(input)),
        Source::Shader(shader) => match &shader.origin {
            Origin::BuiltIn(name) => SavedOrigin::BuiltIn((*name).to_owned()),
            // By its path in the materials folder: the show then finds it
            // on the other computer, or after the project folder moves.
            Origin::File(path) => SavedOrigin::UserMaterial(path.strip_prefix(materials).unwrap_or(path.as_path()).to_path_buf()),
        },
    };
    SavedMedia { name: media.name.clone(), origin, defaults: media.defaults, camera: media.camera().map(SavedCamera::from) }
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
    use crate::media;
    use crate::model::Kind;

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

    /// The demo canvas as a format `format` softlight wrote it: spots and
    /// washes under their old kinds, `Spot` and `Wash`, in the elements and
    /// in their groups.
    fn with_old_kinds(format: u32) -> serde_json::Value {
        let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
        canvas["format"] = format.into();
        let old = |profile: &crate::fixtures::Profile| if *profile == crate::fixtures::WASH { "Wash" } else { "Spot" };
        for (index, element) in show.elements.iter().enumerate() {
            if element.kind == Kind::MovingHead {
                canvas["elements"][index]["kind"] = old(&element.profile).into();
            }
        }
        canvas["groups"][0]["kind"] = "Spot".into();
        canvas["groups"][1]["kind"] = "Wash".into();
        canvas
    }

    #[test]
    fn a_show_saved_with_a_wash_tab_opens_with_its_washes_in_lyres() {
        for format in [1, 2] {
            let text = with_old_kinds(format).to_string();
            assert!(text.contains(r#""kind":"Wash""#) && text.contains(r#""profile":"Wash LED motorisé · 19 canaux (type Martin MAC Aura)""#));
            let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
            assert!(warnings.is_empty(), "format {format}: {warnings:?}");
            assert_eq!(back.kind_members(Kind::MovingHead).count(), 14, "every spot and wash in Lyres");
            let washes: Vec<usize> = back.group_members(1).collect();
            assert!(washes.iter().all(|i| back.elements[*i].profile == crate::fixtures::WASH), "washes keep their list");
            assert_eq!(back.groups[1].kind, Some(Kind::MovingHead));
            let listed = crate::patch_bridge::groups_in_tab(&back, Kind::MovingHead);
            assert!(listed.contains(&0) && listed.contains(&1), "the old wash group is in the Lyres tab: {listed:?}");
            // Saved again: the new format and the new kind.
            let resaved = to_text(&back, &[]).unwrap();
            assert!(resaved.starts_with(&format!(r#"{{"format":{FORMAT},"#)), "{}", &resaved[..20]);
            assert!(resaved.contains(r#""kind":"MovingHead""#) && !resaved.contains(r#""kind":"Wash""#) && !resaved.contains(r#""kind":"Spot""#));
        }
    }

    #[test]
    fn indices_pointing_at_nothing_are_put_right() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        show.elements[0].group = Some(99);
        show.groups[0].members.push(Member::Fixture(999));
        let text = to_text(&show, &[]).unwrap();
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert_eq!(back.elements[0].group, None);
        assert!(!back.groups[0].members.contains(&Member::Fixture(999)));
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn an_unknown_profile_is_read_as_the_spot_with_one_warning() {
        let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
        canvas["elements"][8]["profile"] = "Profil d'une autre version".into();
        canvas["elements"][9]["profile"] = "Autre profil".into();
        let (back, warnings) = from_text(&canvas.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
        assert_eq!(back.elements[8].profile, crate::fixtures::SPOT);
        assert_eq!(back.elements[9].profile, crate::fixtures::SPOT);
        assert_eq!(warnings.len(), 1, "one warning for both: {warnings:?}");
        assert!(warnings[0].contains(&show.elements[8].name) && warnings[0].contains("1 autre(s)"), "{warnings:?}");
    }

    #[test]
    fn a_value_that_is_not_a_number_is_caught_before_writing() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.bpm = f32::NAN;
        assert!(to_saved_text_with(&show, &[], &mut SceneTexts::default()).is_err());
        show.bpm = 120.0;
        assert!(to_saved_text_with(&show, &[], &mut SceneTexts::default()).is_ok());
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

    /// A materials folder holding one user material, `vague.fs`.
    fn materials_with_one_file() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("vague.fs"), crate::builtin_shaders::TEMPLATE).unwrap();
        dir
    }

    /// The library index of the show's only user material.
    fn user_material(show: &Show) -> usize {
        show.library.iter().position(|m| m.user_file().is_some()).unwrap()
    }

    #[test]
    fn a_user_material_saved_with_one_materials_folder_reopens_from_another() {
        // The PC's folder, then the Mac's (or the project moved): the same file.
        let (pc, mac) = (materials_with_one_file(), materials_with_one_file());
        let show = Show::empty(pc.path());
        let index = user_material(&show);
        let (back, warnings) = from_text(&to_text(&show, &[]).unwrap(), mac.path(), &[]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.library.len(), show.library.len(), "no second copy at the end");
        assert_eq!(back.library[index].user_file(), Some(mac.path().join("vague.fs").as_path()));
        assert!(back.library[index].error().is_none());
    }

    #[test]
    fn an_older_show_finds_its_user_materials_by_name_in_the_materials_folder() {
        let (old, here) = (materials_with_one_file(), materials_with_one_file());
        let show = Show::empty(here.path());
        let index = user_material(&show);
        // Format 1 saved the absolute path on the computer that wrote it.
        let elsewhere = [old.path().join("vague.fs"), PathBuf::from(r"C:\ancien\materiaux\vague.fs"), PathBuf::from("/Users/ancien/materiaux/vague.fs")];
        for path in elsewhere {
            let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
            canvas["format"] = 1.into();
            canvas["library"][index]["origin"] = serde_json::json!({ "UserMaterial": path });
            let (back, warnings) = from_text(&canvas.to_string(), here.path(), &[]).unwrap();
            assert!(warnings.is_empty(), "{path:?}: {warnings:?}");
            assert_eq!(back.library.len(), show.library.len(), "{path:?}: no second copy");
            assert_eq!(back.library[index].user_file(), Some(here.path().join("vague.fs").as_path()), "{path:?}");
        }
    }

    #[test]
    fn a_user_material_path_leading_out_of_the_folder_is_looked_for_inside_it() {
        let (old, here) = (materials_with_one_file(), materials_with_one_file());
        let show = Show::empty(here.path());
        let index = user_material(&show);
        // Edited by hand: relative, but climbing out to another folder's copy.
        let climbing = Path::new("..").join(old.path().file_name().unwrap()).join("vague.fs");
        assert!(here.path().join(&climbing).is_file(), "the test needs a real file out there");
        let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
        canvas["library"][index]["origin"] = serde_json::json!({ "UserMaterial": climbing });
        let (back, warnings) = from_text(&canvas.to_string(), here.path(), &[]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.library.len(), show.library.len(), "no second copy");
        assert_eq!(back.library[index].user_file(), Some(here.path().join("vague.fs").as_path()));
    }

    #[test]
    fn the_notes_are_saved_with_the_show() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let empty = to_text(&show, &[]).unwrap();
        show.notes = "Conduite : noir salle à 20 h 58.\nRégie lumière : interphone canal 2".to_owned();
        let text = to_text(&show, &[]).unwrap();
        assert!(text != empty, "the unsaved-changes check compares this text: it must see the notes");
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.notes, show.notes);
        // A canvas from before notes were saved opens, with none.
        let mut older: serde_json::Value = serde_json::from_str(&text).unwrap();
        older["format"] = 1.into();
        older.as_object_mut().unwrap().remove("notes");
        let (back, _) = from_text(&older.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
        assert!(back.notes.is_empty());
    }

    #[test]
    fn midi_assignments_are_saved_and_an_older_show_keeps_its_own() {
        use crate::midi::{MidiTarget, assignments::ControlRef};
        use sl_midi::behaviour::Behaviour;
        use sl_midi::control::ControlKind;
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let before = to_text(&show, &[]).unwrap();
        let fader = ControlRef { device: Some("X-Touch".to_owned()), channel: 9, kind: ControlKind::PitchBend, number: 0 };
        show.midi_map.assign(MidiTarget::master(), fader, Behaviour::Direct, |_| String::new());
        show.midi_map.follow_clock = true;
        let text = to_text(&show, &[]).unwrap();
        assert!(text != before, "the unsaved-changes check compares this text: it must see the assignments");
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.midi_map, show.midi_map);
        // A show saved before MIDI was real: « CC 20 », on any device; its
        // default master on « CC 7 » of every controller is left out, and
        // said.
        let mut older: serde_json::Value = serde_json::from_str(&before).unwrap();
        older["midi_map"] = serde_json::json!([
            [{ "key": "master", "label": "Master", "setting": null }, "CC 7"],
            [{ "key": "FixtureIntensity(0)", "label": "", "setting": { "FixtureIntensity": 0 } }, "CC 20"]
        ]);
        older.as_object_mut().unwrap().remove("midi");
        let (back, warnings) = from_text(&older.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(back.midi_map.for_target("master").is_none());
        assert_eq!(back.midi_map.for_target("FixtureIntensity(0)").map(|a| a.control.label()), Some("Tout contrôleur · CC 20 · canal 1".to_owned()));
        // Whatever the old list holds, the show opens.
        older["midi_map"] = serde_json::json!({ "pas": "une liste" });
        assert!(from_text(&older.to_string(), Path::new("pas-de-materiaux"), &[]).is_ok());
    }

    #[test]
    fn the_rotation_s_settings_and_scenes_left_out_are_saved_but_not_its_switch() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let before = to_text(&show, &[]).unwrap();
        assert!(!before.contains(r#""auto""#) && !before.contains("skip_auto"), "nothing written while untouched");
        show.auto.settings = crate::model::AutoSettings { beats: 16, pause: 12.0 };
        show.scenes[1].skip_auto = true;
        show.set_auto(true);
        let text = to_text(&show, &[]).unwrap();
        assert!(text != before, "the unsaved-changes check compares this text: it must see them");
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.auto.settings, show.auto.settings);
        assert!(back.scenes[1].skip_auto && !back.scenes[0].skip_auto);
        assert!(!back.auto.on, "a show opens with the rotation off");
        // An older show has neither: the defaults.
        let (back, warnings) = from_text(&before, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.auto.settings, crate::model::AutoSettings::default());
        assert!(back.scenes.iter().all(|s| !s.skip_auto));
    }

    #[test]
    fn the_stage_size_is_saved_with_the_show() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let before = to_text(&show, &[]).unwrap();
        show.stage = Stage::new(60.0, 40.0);
        let text = to_text(&show, &[]).unwrap();
        assert!(text != before, "the unsaved-changes check compares this text: it must see the stage");
        assert!(text.contains(r#""stage":{"width":60.0,"depth":40.0}"#), "{}", &text[text.len() - 80..]);
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.stage, Stage::new(60.0, 40.0));
        assert_eq!(to_text(&back, &[]).unwrap(), text);
    }

    #[test]
    fn a_canvas_from_before_the_stage_size_opens_on_20_by_12_with_nothing_moved() {
        let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        for format in [1, 2] {
            let mut older = with_old_kinds(format);
            older.as_object_mut().unwrap().remove("stage");
            let (back, warnings) = from_text(&older.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
            assert!(warnings.is_empty(), "format {format}: {warnings:?}");
            assert_eq!(back.stage, Stage::default());
            assert!(back.elements.iter().zip(&show.elements).all(|(b, s)| b.pos == s.pos), "nothing moved");
            assert!(back.outputs.iter().zip(&show.outputs).all(|(b, s)| b.region == s.region));
            assert!(back.surfaces.iter().zip(&show.surfaces).all(|(b, s)| b.shape == s.shape));
        }
    }

    #[test]
    fn an_impossible_stage_size_comes_back_bounded_with_a_warning() {
        let show = Show::empty(Path::new("pas-de-materiaux"));
        let text = to_text(&show, &[]).unwrap();
        for (size, expected) in [("0.0,\"depth\":12.0", (1.0, 12.0)), ("-3.0,\"depth\":12.0", (1.0, 12.0)), ("5000.0,\"depth\":12.0", (1000.0, 12.0)), ("1e39,\"depth\":1e39", (20.0, 12.0))] {
            let broken = text.replace(r#""stage":{"width":20.0,"depth":12.0}"#, &format!(r#""stage":{{"width":{size}}}"#));
            assert!(broken != text);
            let (back, warnings) = from_text(&broken, Path::new("pas-de-materiaux"), &[]).unwrap();
            assert_eq!(back.stage.size(), egui::Vec2::new(expected.0, expected.1), "{size}");
            assert_eq!(warnings.len(), 1, "{size}: {warnings:?}");
            assert!(warnings[0].starts_with("taille du plateau impossible"));
        }
    }

    #[test]
    fn a_fixture_at_no_position_is_put_back_at_0_with_a_warning() {
        let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
        canvas["elements"][2]["pos"]["x"] = serde_json::json!(1e39);
        canvas["elements"][5]["pos"] = serde_json::json!({ "x": -1e39, "y": 1e39 });
        // Too large for the file's numbers: read back as infinite.
        let (back, warnings) = from_text(&canvas.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
        assert_eq!(back.elements[2].pos, egui::Pos2::new(0.0, show.elements[2].pos.y), "the readable axis stays");
        assert_eq!(back.elements[5].pos, egui::Pos2::ZERO);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(to_saved_text_with(&back, &[], &mut SceneTexts::default()).is_ok(), "the show can be saved again");
    }

    #[test]
    fn a_user_material_missing_from_the_materials_folder_is_reported_and_waits_there() {
        let (pc, empty) = (materials_with_one_file(), tempfile::tempdir().unwrap());
        let show = Show::empty(pc.path());
        let index = user_material(&show);
        let (back, warnings) = from_text(&to_text(&show, &[]).unwrap(), empty.path(), &[]).unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(back.library.len(), show.library.len());
        // Where the file belongs: once dropped there, it fills this entry.
        assert_eq!(back.library[index].user_file(), Some(empty.path().join("vague.fs").as_path()));
    }

    #[test]
    fn a_timeline_too_long_to_draw_comes_back_bounded_with_a_warning() {
        use crate::state::{Setting, Value};
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.store_scene();
        show.new_cue_from_selection();
        show.cues[0].timeline.length_beats = -4.0;
        let timeline = &mut show.scenes[0].timeline;
        timeline.length_beats = 1e9;
        timeline.set_key(Setting::SurfaceOpacity(0), 1.0, Value::Number(1.0));
        timeline.set_key(Setting::SurfaceOpacity(0), 3.0, Value::Number(0.0));
        // Too large for the file's numbers: read back as infinite.
        let text = to_text(&show, &[]).unwrap().replace(r#""beat":3.0"#, r#""beat":1e39"#);
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert_eq!(back.scenes[0].timeline.length_beats, crate::timeline::MAX_LENGTH);
        assert_eq!(back.cues[0].timeline.length_beats, crate::timeline::MIN_LENGTH);
        assert_eq!(back.scenes[0].timeline.lanes[0].keys.len(), 1, "the key at no beat is dropped");
        assert_eq!(warnings.len(), 3, "{warnings:?}");
    }
}
