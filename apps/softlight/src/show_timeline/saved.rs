//! The big timelines as a show file gives them back: read one by one, and
//! put right before anything plays. The file may have been edited by hand
//! or damaged: a timeline that cannot be read is left out, a block that
//! plays nothing known goes, an impossible length or place is brought
//! within bounds, each with a warning.
//!
//! Called by `document::from_text_with` when a show is opened.

use super::{Block, Clock, MAX_LENGTH, MAX_TRACKS, MIN_BLOCK, MIN_LENGTH, Plays, ShowTimeline, place};
use crate::state::Setting;

/// Limits of what is read, far above any real show.
const MAX_TIMELINES: usize = 500;
const MAX_BLOCKS: usize = 5_000;
const MAX_LANES: usize = 1_000;
const MAX_KEYS: usize = 50_000;
const MAX_MARKERS: usize = 1_000;
const MAX_NAME: usize = 120;
/// Timecodes go up to 24 hours.
const MAX_OFFSET: f64 = 86_400.0;

/// How many of each thing a timeline points at the show has.
#[derive(Debug, Clone, Copy)]
pub struct Known {
    pub scenes: usize,
    pub cues: usize,
    pub surfaces: usize,
    pub fixtures: usize,
    pub media: usize,
}

impl Known {
    fn plays(&self, plays: Plays) -> bool {
        match plays {
            Plays::Scene(i) => i < self.scenes,
            Plays::Cue(i) => i < self.cues,
            Plays::Clip { surface, media } => surface < self.surfaces && media < self.media,
        }
    }

    fn setting(&self, setting: Setting) -> bool {
        crate::model::surface_of(setting).is_none_or(|i| i < self.surfaces) && crate::model::fixture_of(setting).is_none_or(|i| i < self.fixtures)
    }
}

/// The timelines of a show file; absent (a show from before): none.
pub fn read(saved: Option<serde_json::Value>, known: &Known, warnings: &mut Vec<String>) -> Vec<ShowTimeline> {
    let Some(serde_json::Value::Array(entries)) = saved else { return Vec::new() };
    let total = entries.len();
    let mut timelines: Vec<ShowTimeline> = entries.into_iter().take(MAX_TIMELINES).filter_map(|e| serde_json::from_value(e).ok()).collect();
    if timelines.len() < total {
        warnings.push(format!("{} grande(s) timeline(s) illisible(s) laissée(s) de côté", total - timelines.len()));
    }
    for timeline in &mut timelines {
        warnings.extend(repair(timeline, known));
    }
    timelines
}

/// Puts `timeline` right; one warning says what had to change.
fn repair(timeline: &mut ShowTimeline, known: &Known) -> Option<String> {
    timeline.name = timeline.name.chars().take(MAX_NAME).collect();
    let mut wrong = 0;
    if !(MIN_LENGTH..=MAX_LENGTH).contains(&timeline.length) {
        timeline.length = if timeline.length.is_finite() { timeline.length.clamp(MIN_LENGTH, MAX_LENGTH) } else { MIN_LENGTH };
        wrong += 1;
    }
    match &mut timeline.clock {
        Clock::Seconds { volume, song } => {
            *volume = sl_show::render::unit(*volume);
            if song.as_ref().is_some_and(|s| !(0.0..=MAX_LENGTH).contains(&s.seconds)) {
                *song = None;
                wrong += 1;
            }
        }
        Clock::Timecode { offset, .. } if !(0.0..=MAX_OFFSET).contains(offset) => *offset = 0.0,
        _ => {}
    }
    wrong += repair_blocks(timeline, known);
    wrong += repair_curves(timeline, known);
    if timeline.launched_by.is_some_and(|scene| scene >= known.scenes) {
        timeline.launched_by = None;
        wrong += 1;
    }
    let before = timeline.markers.len();
    timeline.markers.retain(|m| m.at.is_finite() && m.at >= 0.0);
    timeline.markers.truncate(MAX_MARKERS);
    timeline.sort_markers();
    wrong += before - timeline.markers.len();
    (wrong > 0).then(|| format!("grande timeline « {} » : {wrong} élément(s) impossible(s) corrigé(s) ou retiré(s)", timeline.name))
}

fn repair_blocks(timeline: &mut ShowTimeline, known: &Known) -> usize {
    let before = timeline.blocks.len();
    let possible = |b: &Block| b.start.is_finite() && b.length.is_finite() && (0.0..=MAX_LENGTH).contains(&b.start) && known.plays(b.plays);
    timeline.blocks.retain(possible);
    timeline.blocks.truncate(MAX_BLOCKS);
    let mut taken = std::collections::BTreeSet::new();
    for block in &mut timeline.blocks {
        block.length = block.length.clamp(MIN_BLOCK, MAX_LENGTH);
        block.track = block.track.min(MAX_TRACKS - 1);
        if !taken.insert(block.id) {
            // Two blocks of one number: this one takes a free one.
            block.id = (1..).find(|id| !taken.contains(id)).unwrap_or(0);
            taken.insert(block.id);
        }
    }
    before - timeline.blocks.len()
}

fn repair_curves(timeline: &mut ShowTimeline, known: &Known) -> usize {
    let count = |t: &ShowTimeline| t.lanes.iter().map(|l| l.keys.len()).sum::<usize>();
    let before = count(timeline);
    timeline.lanes.retain(|l| known.setting(l.setting));
    timeline.lanes.truncate(MAX_LANES);
    let last = place(MAX_LENGTH);
    for lane in &mut timeline.lanes {
        lane.keys.retain(|k| (0.0..=last).contains(&k.beat));
        lane.keys.truncate(MAX_KEYS);
        lane.sort();
    }
    before - count(timeline)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show_timeline::{AtEnd, Song, TimecodeSource};
    use crate::state::Value;

    const KNOWN: Known = Known { scenes: 2, cues: 1, surfaces: 1, fixtures: 1, media: 3 };

    fn back(timelines: &[ShowTimeline]) -> (Vec<ShowTimeline>, Vec<String>) {
        let mut warnings = Vec::new();
        let read = read(Some(serde_json::to_value(timelines).unwrap()), &KNOWN, &mut warnings);
        (read, warnings)
    }

    #[test]
    fn a_timeline_comes_back_the_same() {
        let mut t = ShowTimeline::new("Morceau 1".to_owned());
        t.add_block(0.0, 8.0, 0, Plays::Scene(1));
        t.add_block(4.0, 2.0, 1, Plays::Clip { surface: 0, media: 2 });
        t.set_key(Setting::FixtureIntensity(0), 3.0, Value::Number(0.5));
        t.add_marker(8.0, "Drop".to_owned());
        t.at_end = AtEnd::Loop;
        let mut other = t.clone();
        other.set_clock(Clock::Timecode { source: TimecodeSource::ArtNet, offset: 3600.0 }, 120.0);
        let mut song = t.clone();
        song.set_clock(Clock::Seconds { song: Some(Song { path: "morceau.mp3".into(), seconds: 200.0 }), volume: 0.5 }, 120.0);
        let all = [t, other, song];
        assert_eq!(back(&all), (all.to_vec(), Vec::new()));
        assert_eq!(read(None, &KNOWN, &mut Vec::new()), Vec::new(), "a show from before");
    }

    #[test]
    fn what_plays_nothing_known_is_taken_out_and_said() {
        let mut t = ShowTimeline::new("Morceau".to_owned());
        t.add_block(0.0, 1.0, 0, Plays::Scene(2));
        t.add_block(0.0, 1.0, 0, Plays::Clip { surface: 0, media: 3 });
        let kept = t.add_block(0.0, 1.0, 0, Plays::Cue(0));
        t.set_key(Setting::FixtureIntensity(4), 1.0, Value::Number(1.0));
        let (read, warnings) = back(&[t]);
        assert_eq!(read[0].blocks.iter().map(|b| b.id).collect::<Vec<_>>(), [kept]);
        assert!(read[0].lanes.is_empty());
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn impossible_values_are_brought_within_bounds() {
        let mut t = ShowTimeline::new("Morceau".to_owned());
        let first = t.add_block(0.0, 1.0, 0, Plays::Cue(0));
        t.add_block(0.0, 1.0, 0, Plays::Cue(0));
        t.blocks[1].id = first;
        t.blocks[1].track = 400;
        t.length = -3.0;
        t.markers.push(crate::show_timeline::Marker { at: -1.0, name: String::new() });
        let (read, _) = back(&[t]);
        assert_eq!(read[0].length, MIN_LENGTH);
        assert_ne!(read[0].blocks[0].id, read[0].blocks[1].id);
        assert_eq!(read[0].blocks[1].track, MAX_TRACKS - 1);
        assert!(read[0].markers.is_empty());
    }

    #[test]
    fn an_unreadable_timeline_leaves_the_others() {
        let good = serde_json::to_value(ShowTimeline::new("Bon".to_owned())).unwrap();
        let saved = serde_json::Value::Array(vec![serde_json::json!({"name": 3}), good]);
        let mut warnings = Vec::new();
        assert_eq!(read(Some(saved), &KNOWN, &mut warnings).len(), 1);
        assert_eq!(warnings.len(), 1);
    }
}
