//! The canvas show (`Show`) and its playback, MadMapper-style: fixtures on
//! the plan, surfaces, outputs, the media library, scenes and cues. Every
//! show the window opens is one: a new empty one, the demonstration show,
//! or one read from a show file.
//! Settings live in a "live" state that the inspector edits; a scene stores
//! a copy of it and can carry a timeline; cues hold a few settings (or an
//! animation) and play on top. Geometry is shared by all scenes.
//!
//! Priority rule, strongest first: blackout and master, then what a MIDI
//! controller holds (`by_hand.rs`), then cues (most recent wins), then
//! the scene and its timeline. `Show::update` computes `Show::output`
//! (held settings over cues over the scene) every frame; blackout and master
//! are applied on the way out (`fixture_level`, `surface_draw`,
//! `patch_bridge::frames`, the DMX output's blackout), so they act at once.
//!
//! This is not the real patch. The window holds two shows: this one
//! (`DesignApp::show`) and `sl_show::Show` (`DesignApp::patch`: fixture
//! types, DMX addresses, destinations). A canvas fixture drives a patch
//! fixture by its number (`Element::fixture`), and `patch_bridge` turns
//! what the canvas gives it into DMX every frame.
//!
//! Everything here runs under the application's lock: `DesignApp::frame`
//! calls `Show::update` once per frame on the window's thread, the
//! playback thread calls it when the window is slow, hidden or held by a
//! file dialog (`tick.rs`), and the panels change the show in place on
//! user actions.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use egui::{Color32, Pos2, Vec2};

use crate::media::{self, Category, Media, Params};
use crate::outputs::{self, Output};
use crate::state::{EffectSlot, ParamKey, Setting, State, Value};
use crate::surfaces::{self, Surface};
use crate::timeline::Timeline;

// `Show`'s methods are split by job into the files of `model/`:
// `playback.rs` (scenes, cues, the beat clock and `update`), `settings.rs`
// (what the panels show of a setting, MIDI assignments) and
// `surface_ops.rs` (adding, swapping, deleting and duplicating surfaces),
// `fixture_ops.rs` (deleting fixtures, everything renumbered),
// `stage.rs` (the stage size and resizing it around a fixed point),
// `by_hand.rs` (what a controller holds over the cues), `tempo.rs` (tap
// tempo, typed BPM, downbeat), `noted.rs` and `renumber.rs` (what the
// undo history needs: what playing wrote, what plays following the
// lists), `bar.rs` (how a fixed fixture lies on the plan: angle, size,
// pixel order).
// This file keeps the types, building a show, groups and the selection,
// surface geometry, and the helpers that read a `Setting`.
mod auto_advance;
mod banks;
mod bar;
mod by_hand;
mod fixture_ops;
mod forget;
mod noted;
mod hand_state;
mod playback;
mod recording;
mod renumber;
mod settings;
mod stage;
mod surface_ops;
mod tempo;
mod timelines;
mod video;

pub use banks::{BankView, COLUMNS as BANK_COLUMNS, Cell, first_bank, is_first_bank};
pub use bar::{Bar, repair_bars, side_signs, snapped};
pub use crate::midi::MidiTarget;
pub use noted::Played;
pub use renumber::{Renumber, Renumbering};
pub use settings::ANIMATABLE_FIXTURES;
pub use stage::{Anchor, Stage, StageEdit};
pub use hand_state::HandState;
pub use auto_advance::{AutoAdvance, AutoSettings, BEATS_RANGE as AUTO_BEATS_RANGE, PAUSE_RANGE as AUTO_PAUSE_RANGE};
pub use tempo::{BPM_RANGE, Tempo};
pub use timelines::{Going, MAX_TIMELINES, Running};

/// Default fade time when a scene is launched, in seconds.
pub const DEFAULT_FADE: f32 = 1.5;

/// The kind of a canvas fixture: it decides its tab, what moves with it on
/// the plan and how it is drawn (a moving head or a bar). Saved by name in
/// the canvas (format 3: `MovingHead`, `LedBar`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    /// Lyres : toutes les lyres, spot, beam, wash, hybride (the "Lyres"
    /// tab). Canvases up to format 2 had a `Spot` and a `Wash` kind, one
    /// tab each: both are read as this one.
    #[serde(alias = "Spot", alias = "Wash")]
    MovingHead,
    /// A fixed fixture of the "Fixes" tab: LED bar, PAR, dimmer, blinder,
    /// strobe. Its saved name stays from when the tab was "Barres LED".
    LedBar,
}

/// Edit or Live: whether the layout may change (top bar, E and L keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Layout can be changed.
    Edit,
    /// Layout is locked; only playback and live controls react.
    Live,
}

/// What the central area of the window shows (top bar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The plan (`canvas.rs`).
    Canvas,
    /// The real patch (`patch_view.rs`).
    Patch,
    /// The Interfaces view: DMX output, screens, cards, nodes, USB boxes
    /// (`interfaces_view.rs`).
    Outputs,
}

/// Left column tabs: one per kind of thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// "Surfaces".
    Surfaces,
    /// "Lyres": every moving head (kind `MovingHead`), spot, wash or other.
    MovingHeads,
    /// "Fixes": fixed fixtures (kind `LedBar`): bars, PARs, dimmers…
    Fixed,
    /// "Sorties": the video outputs.
    Outputs,
    /// "Groupes".
    Groups,
    /// "Médias": the library.
    Media,
}

/// What the inspector shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// The selected fixtures (`Show::selection`).
    Fixtures,
    /// A library entry, by index into `Show::library`.
    Media(usize),
    /// By index into `Show::surfaces`.
    Surface(usize),
    /// By index into `Show::outputs`.
    Output(usize),
    /// By index into `Show::groups`.
    Group(usize),
    /// By index into `Show::scenes`.
    Scene(usize),
    /// By index into `Show::cues`.
    Cue(usize),
}

/// One object of a mixed group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Member {
    /// A canvas fixture, by index into `Show::elements`.
    Fixture(usize),
    /// By index into `Show::surfaces`.
    Surface(usize),
}

/// Scene or cue shown in the timeline editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clip {
    /// By index into `Show::scenes`.
    Scene(usize),
    /// By index into `Show::cues`.
    Cue(usize),
}

/// Where the value of a setting comes from, for the inspector chips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// As the running scene stores it.
    Scene,
    /// Changed by hand since the scene was launched or written.
    Modified,
    /// Animated by the running scene's timeline.
    Timeline,
    /// A big timeline's curve or video, over the scene.
    BigTimeline,
    /// Moved by a tempo effect.
    Effect,
    /// Set by a running cue, by its name.
    Cue(String),
    /// Held by a MIDI controller, over the cues and the scene.
    ByHand,
}

/// A group of any objects, in a chosen order (the order effects follow).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Group {
    /// As shown in the tabs. Typed freely in the inspector, so two groups
    /// may share a name; new groups get a free one (`unique_group_name`).
    pub name: String,
    /// Set for the groups made in one fixture tab (Lyres or Fixes); `None`
    /// for mixed groups.
    pub kind: Option<Kind>,
    /// Its fixtures and surfaces, in order.
    pub members: Vec<Member>,
    /// Locks every member in place on the plan.
    pub locked: bool,
}

/// A fixture on the canvas: what the plan and the inspector show, and the
/// patch fixture it drives, if any. Settings, groups and the selection
/// name it by its index in `Show::elements`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Element {
    /// As shown on the plan and in the tabs (a patched fixture's starts as
    /// its patch name).
    pub name: String,
    /// Its tab (Lyres or Fixes).
    pub kind: Kind,
    /// One of three typical profiles (`fixtures.rs`): the attributes the
    /// inspector, the plan and the timeline use when the patch has no
    /// readable type for it (`Show::fixture_attributes`). Chosen from the
    /// real mode when it is added.
    #[serde(with = "crate::fixtures::profile_by_name")]
    pub profile: crate::fixtures::Profile,
    /// Its own group: the one it was added with, or the first it joined if
    /// added « sans groupe ». A double-click on the plan selects it while
    /// the fixture is still in it. It may belong to other groups too: see
    /// `Group::members`.
    #[serde(default)]
    pub group: Option<usize>,
    /// Position on stage, in metres (shared by every scene).
    pub pos: Pos2,
    /// The DMX address shown ("U1.001"). For a patched fixture it follows
    /// the patch every frame (`patch_bridge::sync_addresses`); otherwise
    /// it is only a label.
    pub address: String,
    /// Fixed in place on the plan.
    pub locked: bool,
    /// The patch fixture this element drives (its number), if patched:
    /// what it is given on the canvas is sent to that fixture in DMX.
    #[serde(default)]
    pub fixture: Option<u32>,
    /// How a fixed fixture lies on the plan (`model/bar.rs`): angle, size,
    /// the end of its pixel 1. Absent from older canvases, and not written
    /// while it is the default (horizontal, 1.10 m, pixel 1 on the left).
    /// A moving head keeps the default.
    #[serde(default, skip_serializing_if = "Bar::is_default")]
    pub bar: Bar,
    /// Whether it is a laser, as the user said (the add dialog, the
    /// right-click menu); `None`, never said: guessed from its type's name
    /// (`laser.rs`). Absent from older shows, and not written while `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub laser: Option<bool>,
}

/// A stored look: every setting, an animation played while it runs, and
/// the time it takes to fade in.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Scene {
    /// As shown in the scene list ("Scène 1", "Scène 2"… until renamed).
    pub name: String,
    /// Its settings, copied into `Show::live` when it is launched.
    pub state: State,
    /// Played over `Show::live` while the scene runs.
    pub timeline: Timeline,
    /// Fade time from what is out to this scene, in seconds.
    pub fade: f32,
    /// Left out of the « Enchaînement auto » (`model/auto_advance.rs`).
    /// Absent from shows saved before, and when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_auto: bool,
    /// Its place and colour in the banks (`model/banks.rs`). Absent from
    /// shows saved before: given when they are opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<Cell>,
}

/// Comment une cue se lance et s'arrête : « bascule » (défaut) — un appui
/// lance ou arrête — ou « tenue » — jouée tant qu'on appuie, arrêtée au
/// relâché (manette, MIDI, carte de la cue).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum TriggerMode {
    #[default]
    #[serde(rename = "bascule")]
    Toggle,
    #[serde(rename = "tenue")]
    Held,
}

/// A few settings, and maybe an animation, played over the scene while it
/// runs (started and stopped by hand, `Show::toggle_cue`). En tenue, la cue
/// se lance à l'appui et s'arrête au relâché (`Show::start_cue`,
/// `Show::stop_cue`) ; `Show::toggle_cue` garde le basculement d'aujourd'hui.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Cue {
    /// As shown in the cue list and on the inspector's chips.
    pub name: String,
    /// The settings it holds, applied over the scene.
    pub state: State,
    /// Its animation. A one-shot timeline with lanes ends the cue when it
    /// ends; otherwise the cue runs until stopped.
    pub timeline: Timeline,
    /// Bascule par défaut : les shows enregistrés avant ce champ lisent
    /// `bascule` (`#[serde(default)]`) et se comportent comme avant.
    #[serde(default)]
    pub trigger: TriggerMode,
    /// Its place and colour in the banks (`model/banks.rs`): it takes the
    /// place of the cue playing in its column. With none, it plays with
    /// all the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<Cell>,
}

/// Drawing aids shared with the outputs: where the pointer is on the plan
/// and the outline being drawn, so they can be seen on the real projection.
#[derive(Debug, Default, Clone)]
pub struct EditAids {
    /// Pointer position on the plan, in stage metres, when over the canvas.
    pub pointer: Option<Pos2>,
    /// The point being placed (dragged, or moved with the arrow keys), in
    /// stage metres, written by the canvas each frame.
    pub placing: Option<Pos2>,
    /// Points placed so far with the drawing tool.
    pub draft: Vec<Pos2>,
    /// Whether the outputs show the cursor, the selection and the draft.
    pub on_outputs: bool,
    /// What the drawing tool makes, while it is active.
    pub pen: Option<PenTarget>,
    /// The middle of the plan's view, in stage metres, written by the
    /// canvas each frame: new surfaces, outputs and SVG drawings land there
    /// (`Show::new_item_center`).
    pub view_center: Option<Pos2>,
    /// How far the view must follow what a stage resize moved, in stage
    /// metres; the canvas takes it on its next frame (`Show::resize_stage`).
    pub view_shift: Vec2,
    /// The stage size and fixed point typed in the inspector's « Plateau »
    /// section, not applied yet (dashed on the plan); `None`: nothing typed.
    pub stage_edit: Option<StageEdit>,
    /// Control commands (reset…) being sent, a few seconds each, never
    /// saved (`patch_bridge::control_hold`).
    pub controls: crate::patch_bridge::control_hold::Holds,
}

/// What the point-by-point drawing tool makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenTarget {
    /// A quad from four clicks: it warps like any quad.
    Quad,
    /// A free shape, closed by clicking its first point again.
    Shape,
    /// A cut-out inside a surface.
    Cutout(usize),
}

impl EditAids {
    /// Starts the drawing tool, dropping any unfinished outline.
    pub fn start_pen(&mut self, target: PenTarget) {
        self.draft.clear();
        self.pen = Some(target);
    }

    /// Stops the drawing tool, dropping the unfinished outline.
    pub fn cancel_pen(&mut self) {
        self.draft.clear();
        self.pen = None;
    }
}

/// The canvas show: what is drawn and played, and its playback state.
/// The window holds it as `DesignApp::show`, next to the real patch
/// (`DesignApp::patch`); the canvas part of the show file is this, as text
/// (`document.rs`).
#[derive(Debug)]
pub struct Show {
    /// Patch groups (one fixture kind) and mixed groups.
    pub groups: Vec<Group>,
    /// The canvas fixtures. Settings, groups and the selection point at
    /// them by index.
    pub elements: Vec<Element>,
    /// Projection surfaces, bottom layer first.
    pub surfaces: Vec<Surface>,
    /// The video outputs, each broadcasting a zone of the canvas.
    pub outputs: Vec<Output>,
    /// The media library. Entries are only added, at the end: scenes and
    /// surfaces point at them by index (a deleted user file stays, marked).
    pub library: Vec<Media>,
    /// Folder of the user's own ISF shaders (materials and effects).
    pub materials_dir: std::path::PathBuf,
    /// What the inspector edits: the running scene plus changes made since.
    pub live: State,
    /// What is sent out this frame (`update`): `live`, the scene's
    /// timeline, the fade, the cues, then tempo effects. Master and
    /// blackout are not in it: they are applied on the way out.
    pub output: State,
    /// The output before tempo effects, which fades start from.
    base_output: State,
    /// Stored scenes. Go plays those of a bank, from top to bottom
    /// (`playing_scenes`).
    pub scenes: Vec<Scene>,
    /// Cues, started and stopped by hand: `active_cues` lists those running.
    pub cues: Vec<Cue>,
    /// The big timelines, one per song (`crate::show_timeline`).
    pub timelines: Vec<crate::show_timeline::ShowTimeline>,
    /// The one in place, playing or not (`model/timelines.rs`, never
    /// saved).
    timeline_running: Option<Running>,
    /// What is being recorded into it (`model/recording.rs`, never saved).
    recording: Option<recording::Recording>,
    /// Where the timecodes received are, told at each tick
    /// (`crate::timecode`).
    pub timecode: crate::timecode::Current,
    /// The banks' names, at least one: scenes and cues say which is theirs
    /// (`Cell::bank`).
    pub banks: Vec<String>,
    /// The bank looked at, or the timeline (never saved).
    pub bank_view: BankView,
    /// Quelles cartes de cue sont pressees par la souris cette frame (etat UI,
    /// pas sauvegarde) : une carte tenue lance au clic-enfonce et arrete au relache.
    pub mouse_pressed_cues: HashSet<usize>,
    /// « Choisir un média », while it is open (never saved).
    pub media_grid: Option<crate::media_grid::MediaGrid>,
    /// « Essayer »: media seen on the plan only, until they are sent
    /// (`media_trial`, never saved).
    pub media_trial: crate::media_trial::MediaTrial,
    /// The favourite media and the last ones played: preferences of this
    /// computer (`media_marks`), never saved in the show.
    pub media_marks: crate::media_marks::MediaMarks,
    /// The running scene, by index into `scenes`: its timeline plays.
    pub current_scene: Option<usize>,
    /// When the current scene was launched or stored, on `beat_clock`: its
    /// timeline counts beats from here.
    scene_started: f64,
    /// The fade in progress: the output it starts from, when it started
    /// (seconds of `now`) and how long it lasts (seconds).
    fade: Option<(State, f64, f32)>,
    /// Running cues with their start, oldest first: (index into `cues`,
    /// `beat_clock` when it started). The latest one wins.
    pub active_cues: Vec<(usize, f64)>,
    /// Beats played since the show started, at the tempo of each moment:
    /// `update` advances it by the time since the previous frame, so a
    /// tempo change bends the speed of timelines and effects without making
    /// them jump. f64: exact for years of running.
    pub beat_clock: f64,
    /// When `update` last ran (seconds of `now`); `None` before the first.
    clock_time: Option<f64>,
    /// The scene or cue shown in the timeline editor.
    pub clip: Option<Clip>,
    /// The selected fixtures, by index into `elements`.
    pub selection: BTreeSet<usize>,
    /// What the inspector shows.
    pub focus: Focus,
    /// The left column's open tab; it also decides what may be moved on
    /// the plan (`edit_rules.rs`).
    pub tab: Tab,
    /// Tempo, in beats per minute: timelines and tempo effects count beats.
    pub bpm: f32,
    /// Master level, 0..1: scales fixture intensities and surface pictures
    /// on the way out. The DMX uses this one, not the patch's own master.
    pub master: f32,
    /// Emergency blackout (Ctrl+B, answered in every window): intensities
    /// and pictures at zero on the way out; moving heads keep their place.
    pub blackout: bool,
    /// The "Vidéo" button: whether outputs are shown on their screens.
    /// Off at launch and for every show opened, like the DMX output, so a
    /// show never takes over the projectors before the user asks.
    pub video_on: bool,
    /// The « Laser » switch: whether the lasers may light up (`laser.rs`).
    /// Off at launch, for every show opened and once the show has no laser
    /// left; only the top bar turns it on, after a question. Never saved.
    pub laser_on: bool,
    /// Mode invité activé (préférences, onglet Manettes/Interfaces) : en
    /// mode invité, la manette ne peut pas lever le noir, changer de show,
    /// toucher au patch ni quitter. Quand l'invité lâche, le show reprend
    /// seul après le délai de reprise.
    pub guest_mode: bool,
    /// Délai avant que le show ne reprenne seul après que l'invité a lâché,
    /// en secondes (préférences, 30 par défaut).
    pub guest_auto_resume_seconds: f64,
    /// Edit or Live: Live locks the layout during a show.
    pub mode: Mode,
    /// What the central area shows: the plan, the patch or Interfaces.
    pub view: View,
    /// The target waiting for a MIDI control to be moved (MIDI learn),
    /// taken by the tick that reads the controllers (`crate::midi`).
    pub midi_learn: Option<MidiTarget>,
    /// The controls assigned, and the controllers' settings.
    pub midi_map: crate::midi::MidiMap,
    /// The settings a controller holds over the cues (`by_hand.rs`).
    by_hand: BTreeSet<Setting>,
    /// What the undo history last noted of the live state, and what
    /// playing wrote since (`noted.rs`).
    noted: noted::Noted,
    /// Tap tempo, and whether a MIDI clock or the sound sets the tempo.
    pub tempo: Tempo,
    /// « Enchaînement auto »: the scenes on the beat, every N beats.
    pub auto: AutoAdvance,
    /// The playheads of the videos, moved at every tick (never saved).
    pub videos: crate::video_play::VideoPlay,
    /// Current time, kept so scene and cue actions can be called anywhere.
    /// In seconds: egui's clock at the last frame, carried on by the real
    /// time since (`DesignApp::clock`); it never goes backwards.
    pub now: f64,
    /// Drawing aids: the pointer and the outline being drawn.
    pub aids: EditAids,
    /// How finely the mock-up computes surface pictures.
    pub render_quality: crate::render::Quality,
    /// The Notes panel's text (running order, contacts, the venue's
    /// settings): part of the show, so it is saved and opened with it.
    pub notes: String,
    /// The stage's size (shared by every scene, saved with the show): the
    /// plan's coordinates run from its lointain-jardin corner.
    pub stage: Stage,
    /// The palettes (colour, gobo, position, beam), saved with the show.
    pub palettes: Vec<crate::fixture_palettes::Palette>,
    /// The Palettes panel's choices (how heads hang, movements), saved.
    pub tile_choices: crate::tiles::Choices,
    /// What the patch says each fixture really is (maker, model, mode, plan
    /// look, attributes, resting values, colour system, other channels): a
    /// mirror of the patch, never saved, kept up to date at the start of
    /// each frame (`real_types::sync`).
    pub real_types: crate::real_types::RealTypes,
    /// How far and how fast each fixture type turns (saved with the show).
    pub motion: crate::motion::MotionTable,
    /// Where each head is on the plan, the cycles effects play (`motion`,
    /// never saved).
    pub motion_live: crate::motion::live::Runtime,
}

impl Show {
    /// A new show: nothing patched, no surface, no output; the built-in
    /// materials and the user's own are in the library.
    #[must_use]
    pub fn empty(materials: &Path) -> Self {
        Self::with(Vec::new(), Vec::new(), Vec::new(), Vec::new(), media::built_in_library(materials), materials)
    }

    /// The demonstration show: a rig, surfaces, outputs, sample media,
    /// scenes and cues, to try everything out.
    #[must_use]
    pub fn demo(samples: &Path, materials: &Path) -> Self {
        use crate::fixtures::{BAR, SPOT, WASH};
        let mut elements = row("Spot", (Kind::MovingHead, SPOT), 0, 8, (3.0, 17.0), 9.5, 1);
        elements.extend(row("Wash", (Kind::MovingHead, WASH), 1, 6, (4.0, 16.0), 5.0, 3));
        elements.extend(row("Barre", (Kind::LedBar, BAR), 2, 12, (2.0, 18.0), 7.2, 10));
        let groups = crate::demo::groups(&elements);
        let mut show = Self::with(groups, elements, surfaces::demo(), outputs::demo(), media::library(samples, materials), materials);
        crate::demo::build(&mut show);
        show
    }

    /// A show from its parts, with nothing stored or playing yet: the base
    /// of `empty`, `demo` and a show read from a file (`document.rs`).
    pub(crate) fn with(groups: Vec<Group>, elements: Vec<Element>, surfaces: Vec<Surface>, outputs: Vec<Output>, library: Vec<Media>, materials: &Path) -> Self {
        Self {
            groups,
            elements,
            surfaces,
            outputs: outputs::with_own_ids(outputs),
            library,
            materials_dir: materials.to_path_buf(),
            live: State::default(),
            output: State::default(),
            base_output: State::default(),
            scenes: Vec::new(),
            cues: Vec::new(),
            timelines: Vec::new(),
            timeline_running: None,
            recording: None,
            timecode: crate::timecode::Current::default(),
            banks: banks::first_bank(),
            bank_view: BankView::default(),
            mouse_pressed_cues: HashSet::new(),
            media_grid: None,
            media_trial: crate::media_trial::MediaTrial::default(),
            media_marks: crate::media_marks::MediaMarks::default(),
            current_scene: None,
            scene_started: 0.0,
            fade: None,
            active_cues: Vec::new(),
            beat_clock: 0.0,
            clock_time: None,
            clip: None,
            selection: BTreeSet::new(),
            focus: Focus::Fixtures,
            tab: Tab::Surfaces,
            bpm: 128.0,
            master: 1.0,
            blackout: false,
            video_on: false,
            laser_on: false,
            guest_mode: false,
            guest_auto_resume_seconds: 30.0,
            mode: Mode::Edit,
            view: View::Canvas,
            midi_learn: None,
            midi_map: crate::midi::MidiMap::default(),
            by_hand: BTreeSet::new(),
            noted: noted::Noted::default(),
            tempo: Tempo::default(),
            auto: AutoAdvance::default(),
            videos: crate::video_play::VideoPlay::default(),
            now: 0.0,
            aids: EditAids::default(),
            render_quality: crate::render::Quality::Sharp,
            notes: String::new(),
            stage: Stage::default(),
            palettes: Vec::new(),
            tile_choices: crate::tiles::Choices::default(),
            real_types: crate::real_types::RealTypes::default(),
            motion: crate::motion::MotionTable::default(),
            motion_live: crate::motion::live::Runtime::default(),
        }
    }

    /// Reloads the user's shaders whose file changed (every library entry
    /// of the file, variants included), adds new ones and marks deleted
    /// ones, keeping every library index in place. It lists the folder and
    /// reads files: for a show being opened or a material just made. Every
    /// second the window does the same in three steps, the disk part
    /// without the application's lock (`user_materials_loaded`,
    /// `media::scan_user_shaders`, `apply_user_materials`).
    pub fn reload_user_materials(&mut self) {
        media::reload_user_shaders(&mut self.library, &self.materials_dir);
    }

    /// What the library holds of the user's materials: all that reading
    /// their folder again needs (`media::scan_user_shaders`). Cheap.
    #[must_use]
    pub fn user_materials_loaded(&self) -> media::LoadedShaders {
        media::loaded_user_shaders(&self.library, &self.materials_dir)
    }

    /// Puts in the library what reading the materials folder found.
    pub fn apply_user_materials(&mut self, scan: media::ShaderScan) {
        media::apply_user_shaders(&mut self.library, &self.materials_dir, scan);
    }

    /// Writes a new material from the template in the user's folder and
    /// selects it. Returns its path.
    pub fn new_user_material(&mut self) -> std::io::Result<std::path::PathBuf> {
        std::fs::create_dir_all(&self.materials_dir)?;
        let path = (1..)
            .map(|n| self.materials_dir.join(format!("mon-materiau-{n}.fs")))
            .find(|p| !p.exists())
            .unwrap_or_else(|| self.materials_dir.join("mon-materiau.fs"));
        std::fs::write(&path, crate::builtin_shaders::TEMPLATE)?;
        self.reload_user_materials();
        if let Some(index) = self.library.iter().position(|m| m.user_file() == Some(path.as_path())) {
            self.focus = Focus::Media(index);
        }
        Ok(path)
    }

    /// Index of a library entry by name.
    #[must_use]
    pub fn find_media(&self, name: &str) -> Option<usize> {
        self.library.iter().position(|m| m.name == name)
    }

    /// Fixtures of a group, in the group's order.
    pub fn group_members(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        self.groups.get(group).into_iter().flat_map(|g| g.members.iter()).filter_map(|m| match m {
            Member::Fixture(i) => Some(*i),
            Member::Surface(_) => None,
        })
    }

    /// Surfaces of a group, in the group's order.
    pub fn group_surfaces(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        self.groups.get(group).into_iter().flat_map(|g| g.members.iter()).filter_map(|m| match m {
            Member::Surface(i) => Some(*i),
            Member::Fixture(_) => None,
        })
    }

    /// Area covered by a group's surfaces, for a picture spread over them.
    #[must_use]
    pub fn group_bounds(&self, group: usize) -> Option<egui::Rect> {
        let points: Vec<Pos2> = self.group_surfaces(group).filter_map(|s| self.surfaces.get(s)).flat_map(|s| s.shape.outline()).collect();
        (!points.is_empty()).then(|| egui::Rect::from_points(&points))
    }

    /// Area a surface's picture is stretched over: the group's when the
    /// picture is spread, otherwise the surface's own bounds.
    #[must_use]
    pub fn picture_bounds(&self, surface: usize) -> egui::Rect {
        let own = || self.surfaces.get(surface).map_or(egui::Rect::NOTHING, |s| egui::Rect::from_points(&s.shape.outline()));
        self.output.index(Setting::SurfaceSpan(surface)).and_then(|g| self.group_bounds(g)).unwrap_or_else(own)
    }

    /// Real width per height of what a surface's picture covers: the group's
    /// area when the picture is spread, otherwise the surface itself.
    #[must_use]
    pub fn surface_aspect(&self, surface: usize) -> f32 {
        if self.output.index(Setting::SurfaceSpan(surface)).is_some() {
            let bounds = self.picture_bounds(surface);
            return (bounds.width() / bounds.height().max(1e-3)).max(1e-3);
        }
        self.surfaces.get(surface).map_or(1.0, |s| s.shape.physical_aspect())
    }

    /// Makes a surface cover an output's zone exactly. A locked shape (its
    /// padlock or its group's) is left as it is, like a drag on the plan.
    pub fn fit_surface_to_output(&mut self, surface: usize, output: usize) {
        if self.is_locked(crate::edit_rules::PlanItem::Surface(surface)) {
            return;
        }
        let Some(zone) = self.outputs.get(output).map(|o| o.region) else { return };
        if let Some(s) = self.surfaces.get_mut(surface) {
            s.shape.fit_into(zone);
        }
    }

    /// Gives a surface the media's proportions: a straight rectangle with
    /// the same centre and width. A locked shape is left as it is.
    pub fn shape_surface_like_media(&mut self, surface: usize, media_aspect: f32) {
        if self.is_locked(crate::edit_rules::PlanItem::Surface(surface)) {
            return;
        }
        let Some(s) = self.surfaces.get_mut(surface) else { return };
        let bounds = egui::Rect::from_points(&s.shape.outline());
        let width = bounds.width();
        s.shape.fit_into(egui::Rect::from_center_size(bounds.center(), Vec2::new(width, width / media_aspect.max(1e-3))));
    }

    /// Straightens a surface into the rectangle around it. A locked shape
    /// is left as it is.
    pub fn straighten_surface(&mut self, surface: usize) {
        if self.is_locked(crate::edit_rules::PlanItem::Surface(surface)) {
            return;
        }
        if let Some(s) = self.surfaces.get_mut(surface) {
            let bounds = egui::Rect::from_points(&s.shape.outline());
            s.shape.fit_into(bounds);
        }
    }

    /// The output whose zone holds most of a surface, if any.
    #[must_use]
    pub fn output_of_surface(&self, surface: usize) -> Option<usize> {
        let center = self.surfaces.get(surface).map(|s| egui::Rect::from_points(&s.shape.outline()).center())?;
        self.outputs.iter().position(|o| o.region.contains(center))
    }

    /// Value of a fixture attribute as sent out (before master and
    /// blackout); when nothing sets it, its resting value (`attr_default`:
    /// the real channel's home for a patched fixture).
    #[must_use]
    pub fn attr(&self, fixture: usize, attribute: crate::fixtures::Attribute) -> f32 {
        self.output.number(attr_setting(fixture, attribute), self.attr_default(fixture, attribute))
    }

    /// A copy of a library entry, to use the same media with other settings.
    pub fn duplicate_media(&mut self, media: usize) {
        let Some(mut copy) = self.library.get(media).cloned() else { return };
        copy.name = format!("{} (variante)", copy.name);
        self.library.push(copy);
        self.focus = Focus::Media(self.library.len() - 1);
    }

    /// Writes an effect on one attribute of every given fixture, offset
    /// along their order by `spread` of a cycle.
    pub fn set_attr_effect(&mut self, fixtures: &[usize], attribute: crate::fixtures::Attribute, effect: Option<crate::fixtures::AttributeEffect>, spread: f32) {
        #[allow(clippy::cast_precision_loss)] // small counts
        let count = fixtures.len().max(1) as f32;
        for (position, fixture) in fixtures.iter().enumerate() {
            let setting = Setting::AttrFx(*fixture, attribute);
            match effect {
                Some(fx) => {
                    #[allow(clippy::cast_precision_loss)] // small counts
                    let phase = spread * position as f32 / count;
                    self.live.set(setting, Value::Effect(crate::fixtures::AttributeEffect { phase, ..fx }));
                }
                None => self.live.remove(setting),
            }
        }
    }

    /// Canvas fixtures of a kind, by index into `elements`.
    pub fn kind_members(&self, kind: Kind) -> impl Iterator<Item = usize> + '_ {
        self.elements
            .iter()
            .enumerate()
            .filter(move |(_, e)| e.kind == kind)
            .map(|(i, _)| i)
    }

    /// Selects a group's fixtures (its surfaces aside) for the inspector.
    pub fn select_group(&mut self, group: usize) {
        self.selection = self.group_members(group).collect();
        self.focus = Focus::Fixtures;
    }

    /// The fixtures selected, in group order when a group was picked.
    #[must_use]
    pub fn selection_in_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = Vec::with_capacity(self.selection.len());
        let in_groups = (0..self.groups.len()).flat_map(|g| self.group_members(g).collect::<Vec<_>>());
        for i in in_groups.chain(self.selection.iter().copied()) {
            if self.selection.contains(&i) && !order.contains(&i) {
                order.push(i);
            }
        }
        order
    }

    /// Whether shapes, cut-outs, outputs and the patch may be changed
    /// (Edit mode); Live mode locks them during a show.
    #[must_use]
    pub fn layout_editable(&self) -> bool {
        self.mode == Mode::Edit
    }
}

/// The surface a setting belongs to, if any.
#[must_use]
pub const fn surface_of(setting: Setting) -> Option<usize> {
    match setting {
        Setting::SurfaceMedia(i)
        | Setting::SurfaceEffects(i)
        | Setting::SurfaceOpacity(i)
        | Setting::SurfaceVisible(i)
        | Setting::SurfaceParam(i, _)
        | Setting::SurfaceParamFx(i, _)
        | Setting::SurfaceSpan(i)
        | Setting::SurfaceAdjust(i, _)
        | Setting::SurfaceBlend(i)
        | Setting::SurfaceOpacityFx(i)
        | Setting::SurfaceAdjustFx(i, _)
        | Setting::SurfaceVideo(i, _)
        | Setting::SurfaceVideoFx(i, _)
        | Setting::SurfacePlace(i, _) => Some(i),
        _ => None,
    }
}

/// The fixture a setting belongs to, if any.
#[must_use]
pub const fn fixture_of(setting: Setting) -> Option<usize> {
    match setting {
        Setting::FixtureIntensity(i) | Setting::FixtureColor(i) | Setting::FixturePixelMap(i) | Setting::Attr(i, _) | Setting::AttrFx(i, _) | Setting::FixturePlace(i, _) => Some(i),
        _ => None,
    }
}

/// Where an attribute's value is stored (the dimmer is the intensity).
#[must_use]
pub const fn attr_setting(fixture: usize, attribute: crate::fixtures::Attribute) -> Setting {
    match attribute {
        crate::fixtures::Attribute::Dimmer => Setting::FixtureIntensity(fixture),
        other => Setting::Attr(fixture, other),
    }
}

/// The effect setting that can modulate a setting, if any.
#[must_use]
pub const fn effect_setting(setting: Setting) -> Option<Setting> {
    match setting {
        Setting::FixtureIntensity(i) => Some(Setting::AttrFx(i, crate::fixtures::Attribute::Dimmer)),
        Setting::Attr(i, a) => Some(Setting::AttrFx(i, a)),
        Setting::SurfaceParam(i, key) => Some(Setting::SurfaceParamFx(i, key)),
        Setting::SurfaceOpacity(i) => Some(Setting::SurfaceOpacityFx(i)),
        Setting::SurfaceAdjust(i, a) => Some(Setting::SurfaceAdjustFx(i, a)),
        Setting::MediaParam(m, key) => Some(Setting::MediaParamFx(m, key)),
        Setting::SurfaceVideo(i, key) if key.takes_tempo_effect() => Some(Setting::SurfaceVideoFx(i, key)),
        Setting::MediaVideo(m, key) if key.takes_tempo_effect() => Some(Setting::MediaVideoFx(m, key)),
        _ => None,
    }
}

/// A row of `count` demonstration fixtures of a kind and profile across the
/// stage, from `x.0` to `x.1` metres at depth `y`, in group `group`, with
/// address labels 16 channels apart in `universe` (not patched).
fn row(
    prefix: &str,
    (kind, profile): (Kind, crate::fixtures::Profile),
    group: usize,
    count: usize,
    x: (f32, f32),
    y: f32,
    universe: usize,
) -> Vec<Element> {
    (0..count)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)] // tiny counts
            let px = x.0 + (x.1 - x.0) * i as f32 / (count.max(2) - 1) as f32;
            Element {
                name: format!("{prefix} {}", i + 1),
                kind,
                profile,
                group: Some(group),
                pos: Pos2::new(px, y),
                address: format!("U{universe}.{:03}", 1 + i * 16),
                locked: false,
                fixture: None,
                bar: Bar::DEFAULT,
                laser: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
