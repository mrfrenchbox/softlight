//! Timelines inside scenes and cues: for each animated setting, a lane of
//! keyframes in beats. Between two keys the value glides; a looping
//! timeline starts again at the end, so a scene can live on its own.

use crate::state::{Setting, State, Value};

/// Lengths offered for a timeline, in beats (1, 2, 4 and 8 bars).
pub const LENGTHS: [f32; 4] = [4.0, 8.0, 16.0, 32.0];

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Key {
    pub beat: f32,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Lane {
    pub setting: Setting,
    /// Kept sorted by beat.
    pub keys: Vec<Key>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Timeline {
    pub length_beats: f32,
    pub looped: bool,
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
        let length = self.length_beats.max(0.25);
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

    /// Adds or replaces a key; creates the lane if needed.
    pub fn set_key(&mut self, setting: Setting, beat: f32, value: Value) {
        let beat = beat.clamp(0.0, self.length_beats);
        let lane = match self.lanes.iter().position(|l| l.setting == setting) {
            Some(index) => &mut self.lanes[index],
            None => {
                self.lanes.push(Lane {
                    setting,
                    keys: Vec::new(),
                });
                let last = self.lanes.len() - 1;
                &mut self.lanes[last]
            }
        };
        lane.keys.retain(|k| (k.beat - beat).abs() > 0.05);
        lane.keys.push(Key { beat, value });
        lane.keys.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    }

    /// Whether a setting is animated by this timeline.
    #[must_use]
    pub fn animates(&self, setting: Setting) -> bool {
        self.lanes
            .iter()
            .any(|l| l.setting == setting && !l.keys.is_empty())
    }
}

impl Lane {
    /// Value at a position: held before the first and after the last key,
    /// gliding in between.
    #[must_use]
    pub fn value_at(&self, beat: f32) -> Option<Value> {
        let first = self.keys.first()?;
        if beat <= first.beat {
            return Some(first.value.clone());
        }
        for pair in self.keys.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if beat <= b.beat {
                let span = (b.beat - a.beat).max(1e-3);
                return Some(a.value.blend(&b.value, (beat - a.beat) / span));
            }
        }
        self.keys.last().map(|k| k.value.clone())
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
