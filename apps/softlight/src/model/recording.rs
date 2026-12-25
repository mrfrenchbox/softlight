//! Recording into a big timeline what is played by hand while it goes on:
//! - a scene launched becomes a block, until the next one;
//! - a cue started, a block as long as it ran;
//! - a media put on a surface, a block until the next one or the next
//!   scene;
//! - a setting moved (a fader, the inspector, a gamepad, a phone), a curve
//!   from its first move to the moment it is let go of, or the end.
//!
//! What the timeline had stays: the blocks are laid on free rows, and a
//! curve only takes the place of the part played again. All of it is
//! written at once when the recording ends, so it is one step to undo. The
//! settings recorded are then let go of and put back as the scene had them:
//! held, they would hide their curves.
//!
//! It ends when it is asked, when the timeline ends or leaves, when the
//! playhead jumps (a loop, a click on the ruler, another timecode), and
//! before anything it names is renumbered.
//!
//! `record_tick` runs at the end of `Show::update`, on whichever thread
//! ticks: a value costs a few comparisons, as the curves are made simpler
//! while they come (`Trace`).

use std::collections::BTreeMap;

use super::*;
use crate::show_timeline::{MIN_BLOCK, Plays, ShowTimeline, place};
use crate::timeline::{Key, Lane};

/// How far a simplified curve may be from what was played: less than one
/// step of a DMX channel.
const CLOSE: f32 = 0.003;
/// The keys one curve may take: an hour of constant wobble.
const MOST_KEYS: usize = 20_000;

/// What is being recorded (never saved).
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// Into which timeline, by index.
    timeline: usize,
    /// What was there at its first tick; `None` before.
    known: Option<Known>,
    /// Where the timeline was at the last tick.
    at: f64,
    scenes: Vec<(f64, usize)>,
    cues: Vec<Held>,
    videos: Vec<Video>,
    curves: BTreeMap<Setting, Trace>,
}

/// What played already, and does not count as played by hand now.
#[derive(Debug, Clone, PartialEq)]
struct Known {
    /// How many times the playhead had jumped.
    jumps: u32,
    /// Each held setting not moved since, with its value.
    held: BTreeMap<Setting, Value>,
    /// Each cue running, and since which beat.
    cues: Vec<(usize, f64)>,
    /// What each surface plays in the live state, since which launch.
    media: Vec<Option<usize>>,
    launch: (Option<usize>, f64),
    /// The live state then, or as the last scene launched brought it.
    live: State,
}

/// A cue running, started by hand.
#[derive(Debug, Clone, PartialEq)]
struct Held {
    cue: usize,
    /// The beat it started at: what tells it from the next time.
    beat: f64,
    from: f64,
    to: Option<f64>,
}

/// A media put on a surface.
#[derive(Debug, Clone, PartialEq)]
struct Video {
    surface: usize,
    media: usize,
    from: f64,
    to: Option<f64>,
}

impl Show {
    /// Whether timeline `index` is being recorded into.
    #[must_use]
    pub fn records(&self, index: usize) -> bool {
        self.recording.as_ref().is_some_and(|r| r.timeline == index)
    }

    /// Records what is played by hand into timeline `index`, which starts at
    /// `at` unless it is in place already. In Edit mode only.
    pub fn start_recording(&mut self, index: usize, at: f64) {
        if !self.layout_editable() || index >= self.timelines.len() {
            return;
        }
        self.stop_recording();
        match self.running_at(index).map(|r| r.going) {
            None | Some(Going::Ended) => self.start_timeline(index, at),
            Some(Going::Paused) => self.toggle_timeline(index),
            Some(Going::Waiting { .. } | Going::Playing) => {}
        }
        self.recording = Some(Recording { timeline: index, known: None, at: 0.0, scenes: Vec::new(), cues: Vec::new(), videos: Vec::new(), curves: BTreeMap::new() });
    }

    /// Ends the recording and writes it; the timeline goes on.
    pub fn stop_recording(&mut self) {
        let Some(recording) = self.recording.take() else { return };
        let moved: Vec<Setting> = recording.curves.keys().copied().collect();
        // The scene as it was before the hand: it shows around the curves.
        for setting in &moved {
            match recording.known.as_ref().and_then(|known| known.live.get(*setting)) {
                Some(value) => self.live.set(*setting, value.clone()),
                None => self.live.remove(*setting),
            }
        }
        self.release_by_hand(|s| moved.contains(&s));
        moved.iter().for_each(|setting| self.note_given_back(*setting));
        if let Some(timeline) = self.timelines.get_mut(recording.timeline) {
            recording.write(timeline);
        }
    }

    /// Scene `index` is launched by hand: while recording, it is noted and
    /// the timeline stays, whatever the scene would start.
    pub(super) fn record_scene(&mut self, index: usize) -> bool {
        let Some(recording) = &mut self.recording else { return false };
        if recording.known.is_some() {
            recording.scenes.push((recording.at, index));
        }
        true
    }

    /// Notes what was played by hand since the last tick.
    pub(super) fn record_tick(&mut self) {
        let Some(mut recording) = self.recording.take() else { return };
        let Some(running) = self.timeline_running.as_ref().filter(|r| r.index == recording.timeline) else {
            self.recording = Some(recording);
            return self.stop_recording();
        };
        if !running.is_out() {
            self.recording = Some(recording);
            return;
        }
        let (at, jumps, over) = (running.at, running.jumps(), running.going == Going::Ended);
        let known = match recording.known.take() {
            Some(known) if known.jumps != jumps => {
                recording.known = Some(known);
                self.recording = Some(recording);
                return self.stop_recording();
            }
            Some(known) => known,
            None => self.already_there(jumps),
        };
        recording.at = at;
        recording.known = Some(self.note(&mut recording, known));
        self.recording = Some(recording);
        if over {
            self.stop_recording();
        }
    }

    fn already_there(&self, jumps: u32) -> Known {
        Known {
            jumps,
            held: self.held().iter().filter_map(|s| Some((*s, self.live.get(*s)?.clone()))).collect(),
            cues: self.active_cues.clone(),
            media: self.media_live(),
            launch: (self.current_scene, self.scene_started),
            live: self.live.clone(),
        }
    }

    fn media_live(&self) -> Vec<Option<usize>> {
        (0..self.surfaces.len()).map(|i| self.live.media(Setting::SurfaceMedia(i))).collect()
    }

    /// Compares what plays with what was known, and says what is known now.
    fn note(&self, recording: &mut Recording, mut known: Known) -> Known {
        let at = recording.at;
        // The cues the timeline does not hold itself.
        for (cue, beat) in &self.active_cues {
            let its_own = self.running_timeline().is_some_and(|r| r.holds(*cue));
            let noted = recording.cues.iter().any(|h| h.cue == *cue && same(h.beat, *beat));
            if !its_own && !noted && !known.cues.iter().any(|(c, b)| c == cue && same(*b, *beat)) {
                recording.cues.push(Held { cue: *cue, beat: *beat, from: at, to: None });
            }
        }
        for held in recording.cues.iter_mut().filter(|h| h.to.is_none()) {
            if !self.active_cues.iter().any(|(c, b)| *c == held.cue && same(*b, held.beat)) {
                held.to = Some(at);
            }
        }
        self.note_media(recording, &mut known);
        known.held.retain(|setting, _| self.held_by_hand(*setting));
        for setting in self.held() {
            let Some(value) = self.live.get(*setting) else { continue };
            if !recording.curves.contains_key(setting) && known.held.get(setting) != Some(value) {
                recording.curves.insert(*setting, Trace::default());
            }
        }
        for (setting, trace) in &mut recording.curves {
            let held = self.held_by_hand(*setting);
            // Let go of: what shows there is noted, in case it is taken again.
            let value = if held { self.live.get(*setting) } else { self.base_output.get(*setting) };
            if let Some(value) = value.cloned().or_else(|| self.resting_value(*setting)) {
                trace.add(place(at), value);
            }
            trace.held(held);
        }
        known
    }

    fn note_media(&self, recording: &mut Recording, known: &mut Known) {
        let at = recording.at;
        let (media, launch) = (self.media_live(), (self.current_scene, self.scene_started));
        // A scene brings its own media: nobody put them there.
        let launched = known.launch.0 != launch.0 || !same(known.launch.1, launch.1);
        for (surface, now) in media.iter().enumerate() {
            let changed = known.media.get(surface).is_none_or(|before| before != now);
            if !launched && !changed {
                continue;
            }
            for open in recording.videos.iter_mut().filter(|v| v.surface == surface && v.to.is_none()) {
                open.to = Some(at);
            }
            if let Some(media) = now.filter(|_| !launched) {
                recording.videos.push(Video { surface, media, from: at, to: None });
            }
        }
        (known.media, known.launch) = (media, launch);
        if launched {
            known.live = self.current_scene.and_then(|i| self.scenes.get(i)).map_or_else(State::default, |s| s.state.clone());
        }
    }
}

/// Two readings of the beat clock for one start.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

impl Recording {
    /// Lays everything on `timeline`.
    fn write(self, timeline: &mut ShowTimeline) {
        let end = self.at;
        let until = self.scenes.iter().skip(1).map(|(at, _)| *at).chain([end]);
        let scenes = self.scenes.iter().zip(until).map(|((at, scene), to)| (*at, to, Plays::Scene(*scene)));
        let cues = self.cues.iter().map(|h| (h.from, h.to.unwrap_or(end), Plays::Cue(h.cue)));
        let videos = self.videos.iter().map(|v| (v.from, v.to.unwrap_or(end), Plays::Clip { surface: v.surface, media: v.media }));
        for (from, to, plays) in scenes.chain(cues).chain(videos) {
            let length = (to - from).max(MIN_BLOCK);
            let track = timeline.free_track((from, length), 0);
            timeline.add_block(from, length, track, plays);
        }
        for (setting, trace) in self.curves {
            replace(&mut timeline.lanes, setting, trace.keys());
        }
    }
}

/// Puts `keys` in the curve of `setting`, in place of what it had there.
fn replace(lanes: &mut Vec<Lane>, setting: Setting, keys: Vec<Key>) {
    let (Some(from), Some(to)) = (keys.first().map(|k| k.beat), keys.last().map(|k| k.beat)) else { return };
    let index = lanes.iter().position(|l| l.setting == setting).unwrap_or_else(|| {
        lanes.push(Lane { setting, keys: Vec::new(), only_between: true });
        lanes.len() - 1
    });
    let lane = &mut lanes[index];
    lane.keys.retain(|k| !(from..=to).contains(&k.beat));
    lane.keys.extend(keys);
    lane.sort();
}

/// A curve as it is played, made simple as it comes: from its last key, a
/// straight line goes on as long as every value since is close to one
/// (`doors`: the slopes that still pass by all of them); a value no such
/// line reaches makes the one before a key.
#[derive(Debug, Clone, PartialEq, Default)]
struct Trace {
    keys: Vec<Key>,
    /// The last value, not a key yet.
    last: Option<Key>,
    doors: [Option<(f32, f32)>; 3],
    /// How many keys there were when it was let go of.
    let_go: Option<usize>,
}

impl Trace {
    fn add(&mut self, beat: f32, value: Value) {
        let now = Key { beat, value };
        let Some(key) = self.keys.last() else {
            self.keys.push(now);
            return;
        };
        let before = self.last.as_ref().unwrap_or(key);
        if beat <= before.beat || self.keys.len() >= MOST_KEYS {
            return;
        }
        let (Some(from), Some(to)) = (parts(&before.value, &now.value), parts(&now.value, &before.value)) else {
            // Nothing between two choices: it changes at once.
            if before.value != now.value {
                let before = before.clone();
                self.key(before);
                self.key(now.clone());
            }
            self.last = Some(now);
            return;
        };
        let slopes = |key: &Key| parts(&key.value, &now.value).map(|start| std::array::from_fn(|i| (to[i] - start[i]) / (beat - key.beat)));
        let passes = |slopes: &[f32; 3], doors: &[Option<(f32, f32)>; 3]| slopes.iter().zip(doors).all(|(s, door)| door.is_none_or(|(low, high)| (low..=high).contains(s)));
        let mut from_key = slopes(key);
        let mut since = key.beat;
        if !from_key.is_some_and(|s| passes(&s, &self.doors)) {
            let before = before.clone();
            since = before.beat;
            from_key = Some(std::array::from_fn(|i| (to[i] - from[i]) / (beat - since)));
            self.key(before);
        }
        if let Some(slopes) = from_key {
            let reach = CLOSE / (beat - since);
            for (door, slope) in self.doors.iter_mut().zip(slopes) {
                let (low, high) = door.unwrap_or((f32::NEG_INFINITY, f32::INFINITY));
                *door = Some((low.max(slope - reach), high.min(slope + reach)));
            }
        }
        self.last = Some(now);
    }

    fn key(&mut self, key: Key) {
        self.doors = [None; 3];
        if self.keys.last().is_none_or(|last| last.beat < key.beat) {
            self.keys.push(key);
        }
    }

    /// Whether a hand holds it: what comes after it was let go of only
    /// counts if it is taken again.
    fn held(&mut self, held: bool) {
        if held {
            self.let_go = None;
        } else if self.let_go.is_none() {
            if let Some(last) = self.last.clone() {
                self.key(last);
            }
            self.let_go = Some(self.keys.len());
        }
    }

    fn keys(mut self) -> Vec<Key> {
        match self.let_go {
            Some(count) => self.keys.truncate(count),
            None => {
                if let Some(last) = self.last.take() {
                    self.key(last);
                }
            }
        }
        self.keys
    }
}

/// `value` in numbers a line can go through, when `other` is of the same
/// kind: a number, a colour, or the same tempo effect more or less strong.
fn parts(value: &Value, other: &Value) -> Option<[f32; 3]> {
    match (value, other) {
        (Value::Number(v), Value::Number(_)) => Some([*v, 0.0, 0.0]),
        (Value::Color(c), Value::Color(_)) => Some([c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.0)),
        (Value::Effect(a), Value::Effect(b)) if crate::fixtures::AttributeEffect { size: b.size, ..*a } == *b => Some([a.size, 0.0, 0.0]),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
