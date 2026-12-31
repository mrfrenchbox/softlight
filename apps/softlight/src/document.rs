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
/// 7 (26 December 2026): what December added as optional fields, which an
/// older softlight would drop on its next save: the shape of tubes
/// (`bar`), the banks (`banks`, `cell`), « Enchaînement auto » (`auto`,
/// `skip_auto`), held cues (`trigger`), game pads (`midi.pads`), lasers
/// (`laser`), cameras (`camera`), the sound of videos (`VideoKey::Volume`)
/// and the big timelines (`timelines`). The versions of December wrote them
/// under format 6: their shows open with everything.
/// 8 (27 December 2026): the angle of a surface turned by hand
/// (`Surface::turn`). An older softlight would show its picture straight,
/// then drop the angle on its next save.
/// 9 (31 December 2026): lasers as projection outputs (`OutputKind::Laser`,
/// `Output::laser`) and laser drawings (`SavedOrigin::Laser`), which an
/// older softlight cannot read. The same format adds how each fixture is
/// fixed (`Element::mount`; absent before: hung at 4 m).
pub const FORMAT: u32 = 9;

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
    /// Lines for a laser: a shape, a text, or an ILDA file by its path.
    Laser(crate::laser_media::Drawing),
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
    warnings.extend(document.surfaces.iter_mut().filter_map(Surface::repair_turn));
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
        Source::Laser(laser) => SavedOrigin::Laser(laser.drawing.clone()),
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
mod tests;
