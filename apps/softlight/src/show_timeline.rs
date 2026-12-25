//! The big timelines: one per song, each a line of time on which the user
//! lays scenes, cues and videos as blocks, and draws curves of settings.
//! Not the small animation inside a scene or a cue (`timeline.rs`), whose
//! types (`Lane`, `Key`, `Value`) it uses.
//!
//! A timeline counts beats when it follows the show's tempo, seconds
//! otherwise (`Clock`): every place in it (blocks, keys, markers, length)
//! is in that unit.
//!
//! What is out at a place depends on that place alone, never on how one
//! got there: `scene_at`, `playing_at` and `evaluate` answer it, so moving
//! the playhead anywhere gives the right light. Playing one is in
//! `model/timelines.rs`, drawing one in `timelines_ui.rs`, reading them
//! back from a file in `show_timeline/saved.rs`.
//!
//! Pure data, used under the application's lock.

use std::path::PathBuf;

use crate::state::{Setting, State, Value};
use crate::timeline::{self, Lane};

mod saved;

pub use saved::{Known, read};

/// The shortest timeline, in seconds or beats.
pub const MIN_LENGTH: f64 = 1.0;
/// The longest one: four hours of seconds.
pub const MAX_LENGTH: f64 = 14_400.0;
/// The shortest block that can be made.
pub const MIN_BLOCK: f64 = 0.1;
/// The rows blocks can be laid on.
pub const MAX_TRACKS: usize = 8;
/// Beats in a bar.
pub const BAR: f64 = 4.0;
/// Two keys of a curve closer than this are one.
const KEY_GAP: f32 = 0.02;
/// The length of a new timeline: 32 bars, or two minutes.
const NEW_BEATS: f64 = 128.0;

/// What a timeline's places are counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Beats,
    Seconds,
}

/// Where a timecode comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TimecodeSource {
    /// MIDI timecode, from any controller port that is on.
    Midi,
    /// Art-Net timecode, from the network.
    ArtNet,
    /// The sound of a timecode (LTC), from the sound input.
    Sound,
}

/// What makes a timeline go on.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum Clock {
    /// The show's tempo, bar on bar.
    #[default]
    Tempo,
    /// Seconds, with the song it plays, if any.
    Seconds {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        song: Option<Song>,
        /// The song's volume, 0..1.
        #[serde(default = "full")]
        volume: f32,
    },
    /// Another machine's time.
    Timecode {
        source: TimecodeSource,
        /// The timecode at the start of the timeline, in seconds.
        #[serde(default)]
        offset: f64,
    },
}

const fn full() -> f32 {
    1.0
}

/// The sound file a timeline plays from its start.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Song {
    pub path: PathBuf,
    /// How long it is, measured when it was chosen.
    pub seconds: f64,
}

impl Clock {
    /// Seconds, without a song.
    #[must_use]
    pub const fn seconds() -> Self {
        Self::Seconds { song: None, volume: 1.0 }
    }

    /// Its song, if it plays one.
    #[must_use]
    pub const fn song(&self) -> Option<&Song> {
        if let Self::Seconds { song, .. } = self { song.as_ref() } else { None }
    }

    #[must_use]
    pub const fn unit(&self) -> Unit {
        match self {
            Self::Tempo => Unit::Beats,
            Self::Seconds { .. } | Self::Timecode { .. } => Unit::Seconds,
        }
    }
}

/// What a timeline does at its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum AtEnd {
    /// It stays on its last state.
    #[default]
    Stop,
    /// The next one of the list starts.
    Next,
    /// It starts again.
    Loop,
    /// Go: the bank's scene after the one that launched it, if there is
    /// one.
    Go,
}

/// What a block plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Plays {
    /// Launches a scene, with its fade; the scene goes on after the block
    /// (index into `Show::scenes`).
    Scene(usize),
    /// Holds a cue from its start to its end (index into `Show::cues`).
    Cue(usize),
    /// A video, or any media, on a surface from its start to its end
    /// (indices into `Show::surfaces` and `Show::library`).
    Clip { surface: usize, media: usize },
}

/// Something laid on a timeline.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Block {
    /// Its own number in its timeline: it keeps it wherever it is moved.
    pub id: u64,
    pub start: f64,
    pub length: f64,
    /// The row it is drawn on.
    #[serde(default)]
    pub track: usize,
    pub plays: Plays,
}

impl Block {
    #[must_use]
    pub fn end(&self) -> f64 {
        self.start + self.length
    }

    /// Whether `at` is in it.
    #[must_use]
    pub fn covers(&self, at: f64) -> bool {
        self.start <= at && at < self.end()
    }
}

/// A named place (« Refrain », « Drop »).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Marker {
    pub at: f64,
    pub name: String,
}

/// One big timeline.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ShowTimeline {
    pub name: String,
    #[serde(default)]
    pub clock: Clock,
    pub length: f64,
    #[serde(default)]
    pub at_end: AtEnd,
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// The curves; a key's `beat` is in the timeline's unit.
    #[serde(default)]
    pub lanes: Vec<Lane>,
    /// In order of time.
    #[serde(default)]
    pub markers: Vec<Marker>,
    /// The scene that starts it when it is launched (Go, a click, MIDI, a
    /// pad, a phone), by index into `Show::scenes`: its place in the
    /// running order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launched_by: Option<usize>,
}

impl ShowTimeline {
    /// An empty one that follows the tempo.
    #[must_use]
    pub fn new(name: String) -> Self {
        Self { name, clock: Clock::default(), length: NEW_BEATS, at_end: AtEnd::default(), blocks: Vec::new(), lanes: Vec::new(), markers: Vec::new(), launched_by: None }
    }

    /// The first row from `track` on where nothing is during (start, length).
    #[must_use]
    pub fn free_track(&self, (start, length): (f64, f64), track: usize) -> usize {
        let busy = |row: usize| self.blocks.iter().any(|b| b.track == row && b.start < start + length && start < b.end());
        (track..MAX_TRACKS).find(|row| !busy(*row)).unwrap_or(track)
    }

    /// Lays a block, and returns its number.
    pub fn add_block(&mut self, start: f64, length: f64, track: usize, plays: Plays) -> u64 {
        let id = self.blocks.iter().map(|b| b.id).max().map_or(1, |last| last.saturating_add(1));
        self.blocks.push(Block { id, start: start.clamp(0.0, self.length), length: length.max(MIN_BLOCK), track: track.min(MAX_TRACKS - 1), plays });
        id
    }

    #[cfg(test)]
    pub fn block(&self, id: u64) -> Option<&Block> {
        self.blocks.iter().find(|b| b.id == id)
    }

    pub fn block_mut(&mut self, id: u64) -> Option<&mut Block> {
        self.blocks.iter_mut().find(|b| b.id == id)
    }

    /// The scene block that decides the scene at `at`: the last one begun.
    #[must_use]
    pub fn scene_at(&self, at: f64) -> Option<(u64, usize)> {
        let scenes = self.blocks.iter().filter_map(|b| match b.plays {
            Plays::Scene(scene) if b.start <= at => Some((b.start, b.id, scene)),
            _ => None,
        });
        scenes.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id, scene)| (id, scene))
    }

    /// The blocks `at` is in, the first begun first.
    #[must_use]
    pub fn playing_at(&self, at: f64) -> Vec<&Block> {
        let mut playing: Vec<&Block> = self.blocks.iter().filter(|b| b.covers(at)).collect();
        playing.sort_by(|a, b| a.start.total_cmp(&b.start));
        playing
    }

    /// What the videos' blocks, then the curves, give at `at`. The last
    /// block begun wins on its surface.
    #[must_use]
    pub fn evaluate(&self, at: f64) -> State {
        let mut state = State::default();
        for block in self.playing_at(at) {
            if let Plays::Clip { surface, media } = block.plays {
                state.set(Setting::SurfaceMedia(surface), Value::Media(Some(media)));
            }
        }
        for lane in &self.lanes {
            if let Some(value) = lane.value_at(place(at)) {
                state.set(lane.setting, value);
            }
        }
        state
    }

    /// Whether a curve or a video's block gives `setting` at `at`.
    #[must_use]
    pub fn gives(&self, setting: Setting, at: f64) -> bool {
        self.lanes.iter().any(|l| l.setting == setting && l.value_at(place(at)).is_some())
            || self.blocks.iter().any(|b| b.covers(at) && matches!(b.plays, Plays::Clip { surface, .. } if setting == Setting::SurfaceMedia(surface)))
    }

    /// Adds or replaces a key of a curve, made if needed.
    pub fn set_key(&mut self, setting: Setting, at: f64, value: Value) {
        timeline::set_key(&mut self.lanes, setting, place(at.clamp(0.0, self.length)), value, KEY_GAP);
    }

    /// Adds a marker, in its place.
    pub fn add_marker(&mut self, at: f64, name: String) {
        self.markers.push(Marker { at: at.clamp(0.0, self.length), name });
        self.sort_markers();
    }

    pub fn sort_markers(&mut self) {
        self.markers.sort_by(|a, b| a.at.total_cmp(&b.at));
    }

    /// Another clock: when the unit changes, everything keeps its moment
    /// at `bpm`.
    pub fn set_clock(&mut self, clock: Clock, bpm: f32) {
        let beat = 60.0 / f64::from(bpm.max(1.0));
        let factor = match (self.clock.unit(), clock.unit()) {
            (Unit::Beats, Unit::Seconds) => beat,
            (Unit::Seconds, Unit::Beats) => 1.0 / beat,
            _ => 1.0,
        };
        self.clock = clock;
        if (factor - 1.0).abs() < f64::EPSILON {
            return;
        }
        self.length = (self.length * factor).clamp(MIN_LENGTH, MAX_LENGTH);
        for block in &mut self.blocks {
            block.start *= factor;
            block.length = (block.length * factor).max(MIN_BLOCK);
        }
        for marker in &mut self.markers {
            marker.at *= factor;
        }
        for key in self.lanes.iter_mut().flat_map(|l| &mut l.keys) {
            key.beat = place(f64::from(key.beat) * factor);
        }
    }

    /// Plays `song`, in seconds from now on, and lasts as long as it, or as
    /// its last block.
    pub fn set_song(&mut self, song: Song, bpm: f32) {
        let volume = if let Clock::Seconds { volume, .. } = self.clock { volume } else { full() };
        let seconds = song.seconds;
        self.set_clock(Clock::Seconds { song: Some(song), volume }, bpm);
        let last = self.blocks.iter().map(Block::end).fold(seconds, f64::max);
        self.length = last.clamp(MIN_LENGTH, MAX_LENGTH);
    }

    /// The blocks follow the lists they point into: `plays` says where each
    /// goes, `None` when what it plays is gone.
    pub fn rebind_blocks(&mut self, plays: impl Fn(Plays) -> Option<Plays>) {
        self.blocks.retain_mut(|b| plays(b.plays).map(|to| b.plays = to).is_some());
        self.launched_by = self.launched_by.and_then(|scene| match plays(Plays::Scene(scene)) {
            Some(Plays::Scene(to)) => Some(to),
            _ => None,
        });
    }
}

/// A place as the curves' keys count it: exact to a millisecond over the
/// longest timeline.
#[allow(clippy::cast_possible_truncation)] // see above
#[must_use]
pub const fn place(at: f64) -> f32 {
    at as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT: Setting = Setting::FixtureIntensity(0);

    fn timeline() -> ShowTimeline {
        ShowTimeline::new("Morceau".to_owned())
    }

    #[test]
    fn the_scene_is_the_last_one_begun_even_after_its_block() {
        let mut t = timeline();
        let intro = t.add_block(0.0, 4.0, 0, Plays::Scene(2));
        let drop = t.add_block(16.0, 4.0, 0, Plays::Scene(5));
        assert_eq!(t.scene_at(0.0), Some((intro, 2)));
        assert_eq!(t.scene_at(15.9), Some((intro, 2)), "it goes on after its block");
        assert_eq!(t.scene_at(16.0), Some((drop, 5)));
    }

    #[test]
    fn a_block_covers_its_start_and_not_its_end() {
        let mut t = timeline();
        t.add_block(4.0, 4.0, 0, Plays::Cue(0));
        let playing = |at| t.playing_at(at).len();
        assert_eq!([3.99, 4.0, 7.99, 8.0].map(playing), [0, 1, 1, 0]);
    }

    #[test]
    fn a_video_plays_on_its_surface_and_curves_glide() {
        let mut t = timeline();
        t.add_block(2.0, 4.0, 0, Plays::Clip { surface: 1, media: 7 });
        t.add_block(4.0, 4.0, 1, Plays::Clip { surface: 1, media: 9 });
        t.set_key(LIGHT, 0.0, Value::Number(0.0));
        t.set_key(LIGHT, 8.0, Value::Number(1.0));
        assert_eq!(t.evaluate(1.0).media(Setting::SurfaceMedia(1)), None);
        assert_eq!(t.evaluate(3.0).media(Setting::SurfaceMedia(1)), Some(7));
        assert_eq!(t.evaluate(5.0).media(Setting::SurfaceMedia(1)), Some(9), "the last one begun");
        assert!((t.evaluate(2.0).number(LIGHT, -1.0) - 0.25).abs() < 1e-6);
        assert!(t.gives(LIGHT, 100.0) && t.gives(Setting::SurfaceMedia(1), 3.0) && !t.gives(Setting::SurfaceMedia(1), 1.0));
    }

    #[test]
    fn a_block_keeps_its_number_whatever_happens_to_the_others() {
        let mut t = timeline();
        let first = t.add_block(0.0, 1.0, 0, Plays::Cue(0));
        let second = t.add_block(1.0, 1.0, 0, Plays::Cue(1));
        t.blocks.remove(0);
        let third = t.add_block(2.0, 1.0, 99, Plays::Cue(2));
        assert!(first != second && second != third && first != third);
        assert_eq!(t.block(second).map(|b| b.plays), Some(Plays::Cue(1)));
        assert_eq!(t.block(third).map(|b| b.track), Some(MAX_TRACKS - 1));
    }

    #[test]
    fn everything_keeps_its_moment_when_the_clock_changes() {
        let mut t = timeline();
        t.add_block(8.0, 4.0, 0, Plays::Scene(0));
        t.add_marker(16.0, "Refrain".to_owned());
        t.set_key(LIGHT, 32.0, Value::Number(1.0));
        t.set_clock(Clock::seconds(), 120.0);
        assert_eq!((t.blocks[0].start, t.blocks[0].length, t.markers[0].at, t.length), (4.0, 2.0, 8.0, 64.0));
        assert!((t.lanes[0].keys[0].beat - 16.0).abs() < 1e-6);
        t.set_clock(Clock::Timecode { source: TimecodeSource::Midi, offset: 0.0 }, 90.0);
        assert_eq!(t.blocks[0].start, 4.0, "seconds stay seconds");
        t.set_clock(Clock::Tempo, 120.0);
        assert_eq!((t.blocks[0].start, t.length), (8.0, 128.0));
    }

    #[test]
    fn a_timeline_lasts_as_long_as_its_song_or_as_its_last_block() {
        let song = |seconds| Song { path: "morceau.mp3".into(), seconds };
        let mut t = timeline();
        t.set_song(song(205.5), 120.0);
        assert_eq!((t.length, t.clock.unit()), (205.5, Unit::Seconds));
        t.add_block(200.0, 30.0, 0, Plays::Scene(0));
        t.set_song(song(180.0), 120.0);
        assert_eq!((t.length, t.clock.song().map(|s| s.seconds)), (230.0, Some(180.0)));
    }

    #[test]
    fn blocks_follow_what_they_play_or_go_with_it() {
        let mut t = timeline();
        t.add_block(0.0, 1.0, 0, Plays::Scene(0));
        t.add_block(1.0, 1.0, 0, Plays::Scene(2));
        t.launched_by = Some(3);
        t.rebind_blocks(|p| match p {
            Plays::Scene(0) => None,
            Plays::Scene(i) => Some(Plays::Scene(i - 1)),
            other => Some(other),
        });
        assert_eq!(t.blocks.iter().map(|b| b.plays).collect::<Vec<_>>(), [Plays::Scene(1)]);
        assert_eq!(t.launched_by, Some(2));
        t.rebind_blocks(|_| None);
        assert_eq!(t.launched_by, None, "gone with its scene");
    }
}
