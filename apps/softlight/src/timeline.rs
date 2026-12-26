//! Timelines inside scenes and cues: for each animated setting, a lane of
//! keyframes in beats. Between two keys the value glides; a looping
//! timeline starts again at the end, so a scene can live on its own.
//!
//! `Show::update` reads them every frame on the window's thread
//! (`position`, then `evaluate`); the timeline editor of the bottom panel
//! (`timeline_ui.rs`) changes them. Beats follow the show's tempo
//! (`Show::bpm`).

use crate::state::{Setting, State, Value, VideoKey};

/// Lengths offered for a timeline, in beats (1, 2, 4 and 8 bars).
pub const LENGTHS: [f32; 4] = [4.0, 8.0, 16.0, 32.0];
/// The shortest timeline, in beats: playback never loops faster.
pub const MIN_LENGTH: f32 = 0.25;
/// The longest timeline, in beats: the longest of `LENGTHS`. A show file
/// asking for more is put right when it is read (`document.rs`).
pub const MAX_LENGTH: f32 = LENGTHS[LENGTHS.len() - 1];

/// The allowed length nearest to `beats`: between `MIN_LENGTH` and
/// `MAX_LENGTH` (the shortest for a value that is not a number).
#[must_use]
pub fn allowed_length(beats: f32) -> f32 {
    if beats.is_nan() { MIN_LENGTH } else { beats.clamp(MIN_LENGTH, MAX_LENGTH) }
}

/// One keyframe: the value a setting has at a beat.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Key {
    /// Beats from the timeline's start.
    pub beat: f32,
    /// Numbers and colours glide from here to the next key; other values
    /// switch half-way (`Value::blend`).
    pub value: Value,
}

/// The keys of one animated setting.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Lane {
    /// The setting it animates.
    pub setting: Setting,
    /// Kept sorted by beat.
    pub keys: Vec<Key>,
    /// Gives nothing before its first key nor after its last one: the
    /// scene shows there (a big timeline's curve).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only_between: bool,
}

/// The animation of a scene or a cue.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Timeline {
    /// In beats, `MIN_LENGTH` to `MAX_LENGTH` (the editor offers `LENGTHS`).
    pub length_beats: f32,
    /// Starts again at the end; otherwise plays once and holds its last
    /// values (a cue with lanes then stops).
    pub looped: bool,
    /// One per animated setting.
    pub lanes: Vec<Lane>,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            length_beats: 16.0,
            looped: true,
            lanes: Vec::new(),
        }
    }
}

impl Timeline {
    /// Position in the timeline after `elapsed` beats, and whether a
    /// one-shot timeline has finished.
    #[must_use]
    pub fn position(&self, elapsed: f32) -> (f32, bool) {
        let length = self.length_beats.max(MIN_LENGTH);
        if self.looped {
            (elapsed.rem_euclid(length), false)
        } else {
            (elapsed.clamp(0.0, length), elapsed >= length)
        }
    }

    /// Values of every animated setting at a position.
    #[must_use]
    pub fn evaluate(&self, beat: f32) -> State {
        let mut state = State::default();
        for lane in &self.lanes {
            if let Some(value) = lane.value_at(beat) {
                state.set(lane.setting, value);
            }
        }
        state
    }

    /// Adds or replaces a key; creates the lane if needed. `beat` is kept
    /// within the timeline, and a key less than 0.05 beat away is replaced.
    pub fn set_key(&mut self, setting: Setting, beat: f32, value: Value) {
        set_key(&mut self.lanes, setting, beat.clamp(0.0, self.length_beats), value, 0.05);
    }

    /// Whether a setting is animated by this timeline.
    #[must_use]
    pub fn animates(&self, setting: Setting) -> bool {
        self.lanes
            .iter()
            .any(|l| l.setting == setting && !l.keys.is_empty())
    }
}

/// Adds a key to the lane of `setting`, made if needed; a key less than
/// `gap` away is replaced.
pub fn set_key(lanes: &mut Vec<Lane>, setting: Setting, beat: f32, value: Value, gap: f32) {
    let index = lanes.iter().position(|l| l.setting == setting).unwrap_or_else(|| {
        lanes.push(Lane { setting, keys: Vec::new(), only_between: false });
        lanes.len() - 1
    });
    let lane = &mut lanes[index];
    lane.keys.retain(|k| (k.beat - beat).abs() > gap);
    lane.keys.push(Key { beat, value });
    lane.sort();
}

impl Lane {
    /// Value at a position: held before the first and after the last key
    /// (nothing there with `only_between`), gliding in between.
    #[must_use]
    pub fn value_at(&self, beat: f32) -> Option<Value> {
        let (first, last) = (self.keys.first()?, self.keys.last()?);
        if self.only_between && !(first.beat..=last.beat).contains(&beat) {
            return None;
        }
        // The first key at `beat` or after.
        let next = self.keys.partition_point(|k| k.beat < beat);
        let (Some(a), Some(b)) = (next.checked_sub(1).and_then(|i| self.keys.get(i)), self.keys.get(next)) else {
            return Some(if next == 0 { first } else { last }.value.clone());
        };
        let t = (beat - a.beat) / (b.beat - a.beat).max(1e-3);
        // A choice (a video's mode…) changes at its key.
        let steps = self.setting.video_key().is_some_and(VideoKey::steps);
        Some(a.value.blend(&b.value, if steps { t.floor() } else { t }))
    }

    /// Keeps keys in time order after one was dragged.
    pub fn sort(&mut self) {
        self.keys.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> Timeline {
        let mut t = Timeline {
            length_beats: 8.0,
            looped: true,
            lanes: Vec::new(),
        };
        t.set_key(Setting::SurfaceOpacity(0), 0.0, Value::Number(0.0));
        t.set_key(Setting::SurfaceOpacity(0), 4.0, Value::Number(1.0));
        t
    }

    #[test]
    fn values_glide_between_keys_and_hold_outside() {
        let t = ramp();
        assert_eq!(
            t.evaluate(2.0).number(Setting::SurfaceOpacity(0), -1.0),
            0.5
        );
        assert_eq!(
            t.evaluate(6.0).number(Setting::SurfaceOpacity(0), -1.0),
            1.0
        );
    }

    #[test]
    fn looping_timelines_wrap_and_one_shots_finish() {
        let mut t = ramp();
        assert_eq!(t.position(10.0), (2.0, false));
        t.looped = false;
        assert_eq!(t.position(10.0), (8.0, true));
    }

    #[test]
    fn setting_a_key_at_the_same_time_replaces_it() {
        let mut t = ramp();
        t.set_key(Setting::SurfaceOpacity(0), 4.0, Value::Number(0.3));
        assert_eq!(t.lanes[0].keys.len(), 2);
        assert!(t.animates(Setting::SurfaceOpacity(0)));
        assert!(!t.animates(Setting::SurfaceOpacity(1)));
    }
}
