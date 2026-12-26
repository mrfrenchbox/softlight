//! The show as the history last noted it (`Snapshot`), and the show as it
//! is now, borrowed (`Now`): a step is what differs between the two. Only
//! what is saved in the show and is not playing is here: master, tempo,
//! the blackout, the running scene's playback and the cues are not. The
//! live state is noted by the show itself (`model/noted.rs`), since what
//! plays writes it too.
//!
//! Made on the window's thread, under the application's lock: a whole
//! snapshot when a show is put in place, then only the parts a step
//! changed.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use crate::document::media_text;
use crate::media::Media;
use crate::midi::MidiMap;
use crate::model::{Cue, Element, Group, Scene, Show, Stage};
use crate::output_window::{Monitor, ScreenId, wanted_screen};
use crate::outputs::{Destination, Output};
use crate::state::{Setting, State};
use crate::show_timeline::ShowTimeline;
use crate::surfaces::Surface;

/// Where an output is sent, as the show file says it: by the screen's
/// name, never by the system's number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    /// In the inspector's preview only.
    Preview,
    /// A test window.
    Window,
    /// A screen, plugged in or waited for.
    Screen(ScreenId),
}

/// Where each output is sent, by its id (`Output::id`).
pub fn screens(outputs: &[Output], monitors: &[Monitor]) -> Vec<(u64, Wanted)> {
    outputs
        .iter()
        .map(|o| {
            let wanted = match (o.destination, wanted_screen(o, monitors)) {
                (Destination::Window, _) => Wanted::Window,
                (_, Some(screen)) => Wanted::Screen(screen),
                (_, None) => Wanted::Preview,
            };
            (o.id, wanted)
        })
        .collect()
}

/// The show as it is now, borrowed, for `step::diff`.
#[derive(Debug)]
pub struct Now<'a> {
    pub groups: &'a [Group],
    pub elements: &'a [Element],
    pub surfaces: &'a [Surface],
    pub outputs: &'a [Output],
    /// Where each output is sent (`screens`).
    pub screens: Vec<(u64, Wanted)>,
    pub library: &'a [Media],
    /// The materials folder, to tell a user's material by its place in it.
    pub materials: &'a Path,
    pub scenes: &'a [Scene],
    pub cues: &'a [Cue],
    pub timelines: &'a [ShowTimeline],
    pub banks: &'a [String],
    pub midi: &'a MidiMap,
    pub notes: &'a str,
    pub stage: Stage,
    pub palettes: &'a [crate::fixture_palettes::Palette],
    /// How fast each fixture type turns (« Vitesse des moteurs »).
    pub motion: &'a crate::motion::MotionTable,
    /// The running scene (only to put it back after « Enregistrer »).
    pub current: Option<usize>,
    pub live: &'a State,
    pub held: &'a BTreeSet<Setting>,
    pub patch: &'a Arc<sl_show::Show>,
}

impl<'a> Now<'a> {
    /// `show` and `patch` (a shared copy, `History::shared_patch`)
    /// as they are, `monitors` naming the screens.
    pub fn of(show: &'a Show, patch: &'a Arc<sl_show::Show>, monitors: &[Monitor]) -> Self {
        Self {
            groups: &show.groups,
            elements: &show.elements,
            surfaces: &show.surfaces,
            outputs: &show.outputs,
            screens: screens(&show.outputs, monitors),
            library: &show.library,
            materials: &show.materials_dir,
            scenes: &show.scenes,
            cues: &show.cues,
            timelines: &show.timelines,
            banks: &show.banks,
            midi: &show.midi_map,
            notes: &show.notes,
            stage: show.stage,
            palettes: &show.palettes,
            motion: &show.motion,
            current: show.current_scene,
            live: &show.live,
            held: show.held(),
            patch,
        }
    }

    /// What the show file keeps of each library entry, as text.
    pub fn media_texts(&self) -> Vec<String> {
        self.library.iter().map(|m| media_text(m, self.materials)).collect()
    }
}

/// The show as the history last noted it.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub groups: Vec<Group>,
    pub elements: Vec<Element>,
    pub surfaces: Vec<Surface>,
    pub outputs: Vec<Output>,
    pub screens: Vec<(u64, Wanted)>,
    pub library: Vec<Media>,
    /// What the show file keeps of each entry of `library`.
    pub media_texts: Vec<String>,
    pub scenes: Vec<Scene>,
    pub cues: Vec<Cue>,
    pub timelines: Vec<ShowTimeline>,
    /// The banks' names.
    pub banks: Vec<String>,
    pub midi: MidiMap,
    pub notes: String,
    pub stage: Stage,
    pub palettes: Vec<crate::fixture_palettes::Palette>,
    pub motion: crate::motion::MotionTable,
    pub current: Option<usize>,
    /// The live state and its holds (only for a field left while a new
    /// gesture began, `History::keep_candidate`; otherwise the show's own
    /// noted state is used).
    pub live: State,
    pub held: BTreeSet<Setting>,
    pub patch: Arc<sl_show::Show>,
}

impl Snapshot {
    /// All of `now`, copied.
    pub fn of(now: &Now<'_>) -> Self {
        Self {
            groups: now.groups.to_vec(),
            elements: now.elements.to_vec(),
            surfaces: now.surfaces.to_vec(),
            outputs: now.outputs.to_vec(),
            screens: now.screens.clone(),
            library: now.library.to_vec(),
            media_texts: now.media_texts(),
            scenes: now.scenes.to_vec(),
            cues: now.cues.to_vec(),
            timelines: now.timelines.to_vec(),
            banks: now.banks.to_vec(),
            midi: now.midi.clone(),
            notes: now.notes.to_owned(),
            stage: now.stage,
            palettes: now.palettes.to_vec(),
            motion: now.motion.clone(),
            current: now.current,
            live: now.live.clone(),
            held: now.held.clone(),
            patch: Arc::clone(now.patch),
        }
    }

    /// The snapshot as a `Now`, to compare it in its turn.
    pub fn now<'s>(&'s self, materials: &'s Path) -> Now<'s> {
        Now {
            groups: &self.groups,
            elements: &self.elements,
            surfaces: &self.surfaces,
            outputs: &self.outputs,
            screens: self.screens.clone(),
            library: &self.library,
            materials,
            scenes: &self.scenes,
            cues: &self.cues,
            timelines: &self.timelines,
            banks: &self.banks,
            midi: &self.midi,
            notes: &self.notes,
            stage: self.stage,
            palettes: &self.palettes,
            motion: &self.motion,
            current: self.current,
            live: &self.live,
            held: &self.held,
            patch: &self.patch,
        }
    }
}
