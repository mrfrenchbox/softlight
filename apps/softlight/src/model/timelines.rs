//! Playing a big timeline (`crate::show_timeline`): one at a time, on top
//! of the scene and under the cues and the hand (`Show::update` gives the
//! order).
//!
//! - It moves on at every tick by the beats or the seconds gone by, or
//!   follows a timecode (`crate::timecode`): it then goes wherever that
//!   goes, forwards or back, and stays where it is when that stops.
//! - On the tempo it starts on the beat of the bar its place asks: a
//!   timeline launched in the middle of a bar waits for the next one.
//! - A scene block launches its scene when the playhead enters it, and
//!   nothing more: a scene launched by hand meanwhile stays until the next
//!   block. A cue block holds its cue; it stops only the cues it started.
//!   A video block puts the video at the instant the playhead says.
//! - Paused, it keeps its curves and its cues on, its videos still. At its
//!   end, unless it goes on with the next one or loops, it stays on its
//!   last state until it is stopped, or a scene is launched by hand.
//! - Stopped, its curves and videos fade out to the scene.
//! - While one is in place, « Enchaînement auto » waits.
//!
//! Nothing here is saved, nor a step of the undo history. `advance_timeline`
//! and `apply_timeline` run in `Show::update`, on whichever thread ticks;
//! the rest on the user's actions.

use super::*;
use crate::show_timeline::{AtEnd, BAR, Clock, Plays, ShowTimeline, Song, Unit};
use crate::video_play::Viewer;
use sl_timecode::Heard;

/// Seconds the curves take to leave when a timeline is stopped.
const RELEASE: f32 = 1.0;
/// Further from its timecode than this, in seconds, a timeline jumps…
const FAR: f64 = 0.2;
/// … nearer, it catches up in about this long.
const CATCH_UP: f64 = 0.5;
/// A start this close to its beat does not wait.
const ON_THE_BAR: f64 = 1e-6;
/// A timeline and its song as long as each other, in seconds: it loops
/// without a gap.
const SAME_LENGTH: f64 = 1e-3;
/// The timelines a show can hold.
pub const MAX_TIMELINES: usize = 200;

/// How the timeline in place goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Going {
    /// It starts when the beat clock gets there.
    Waiting { until: f64 },
    Playing,
    Paused,
    /// At its end, on its last state.
    Ended,
}

/// The timeline in place (never saved).
#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    /// Its index into `Show::timelines`.
    pub index: usize,
    /// Where the playhead is, in the timeline's unit.
    pub at: f64,
    pub going: Going,
    /// It has been out: its curves and its cues are on.
    begun: bool,
    /// The furthest place whose blocks were entered: a tap that moves the
    /// beats a little back does not launch the scene before again.
    reached: f64,
    /// The block whose scene was launched last.
    scene: Option<u64>,
    /// The cue blocks entered: their number, their cue, and whether the
    /// timeline started it (then it stops it).
    cues: Vec<(u64, usize, bool)>,
    /// The video blocks whose video is at its place.
    clips: BTreeSet<u64>,
    /// The timecode it follows stands still, or is gone: its videos stand
    /// still too.
    halted: bool,
    /// The place it was brought to when the timecode stopped.
    halted_at: Option<f64>,
}

impl Running {
    const fn new(index: usize, at: f64, going: Going) -> Self {
        Self { index, at, going, begun: false, reached: at, scene: None, cues: Vec::new(), clips: BTreeSet::new(), halted: false, halted_at: None }
    }

    /// The playhead is put at `at`: what is there is entered again.
    fn jump(&mut self, at: f64) {
        self.at = at;
        self.reached = at;
        self.scene = None;
        self.clips.clear();
    }

    /// Whether its curves and its blocks are on.
    #[must_use]
    pub const fn is_out(&self) -> bool {
        self.begun
    }

    /// Whether the timecode it follows stands still, or is gone.
    #[must_use]
    pub const fn is_halted(&self) -> bool {
        self.halted
    }

    /// Goes where the timecode `heard` says, `offset` being its start. A
    /// small gap is made up for little by little, a large one at once. A
    /// timecode that stops leaves it where it is.
    fn follow(&mut self, heard: Option<Heard>, offset: f64, (seconds, length): (f64, f64)) {
        let Some(heard) = heard else {
            self.halted = true;
            return;
        };
        let place = heard.position - offset;
        self.halted = !heard.running || !(0.0..length).contains(&place);
        // Not there yet: the scene plays on.
        if !self.begun && place < 0.0 {
            return;
        }
        let place = place.clamp(0.0, length);
        if !self.begun {
            self.jump(place);
        } else if heard.running {
            let gap = place - (self.at + seconds);
            if gap.abs() > FAR {
                self.jump(place);
            } else {
                self.at = (self.at + (seconds + gap * (seconds / CATCH_UP).min(1.0)).max(0.0)).min(length);
            }
        } else if self.halted_at != Some(place) && (place - self.at).abs() > FAR {
            self.jump(place);
        }
        self.halted_at = (!heard.running).then_some(place);
        self.begun = true;
    }

    /// Whether it goes on, or is about to.
    #[must_use]
    pub const fn plays(&self) -> bool {
        matches!(self.going, Going::Waiting { .. } | Going::Playing)
    }
}

impl Show {
    /// The timeline in place, playing or not.
    #[must_use]
    pub const fn running_timeline(&self) -> Option<&Running> {
        self.timeline_running.as_ref()
    }

    /// The timeline in place at `index`, if it is that one.
    #[must_use]
    pub fn running_at(&self, index: usize) -> Option<&Running> {
        self.timeline_running.as_ref().filter(|r| r.index == index)
    }

    /// Whether a big timeline's curves or videos give `setting` now.
    #[must_use]
    pub fn given_by_timeline(&self, setting: Setting) -> bool {
        self.timeline_out().is_some_and(|(timeline, at)| timeline.gives(setting, at))
    }

    /// The timeline whose curves are on, and where it is.
    pub(super) fn timeline_out(&self) -> Option<(&ShowTimeline, f64)> {
        let running = self.timeline_running.as_ref().filter(|r| r.begun)?;
        Some((self.timelines.get(running.index)?, running.at))
    }

    /// The song heard now: its file, its volume (0 to 1), where it is, and
    /// whether it goes round with its timeline.
    #[must_use]
    pub fn song_heard(&self) -> Option<(&Song, f32, f64, bool)> {
        let running = self.timeline_running.as_ref().filter(|r| r.begun && r.going == Going::Playing)?;
        let timeline = self.timelines.get(running.index)?;
        let Clock::Seconds { song: Some(song), volume } = &timeline.clock else { return None };
        let round = timeline.at_end == AtEnd::Loop && (timeline.length - song.seconds).abs() < SAME_LENGTH;
        (running.at < song.seconds).then_some((song, *volume, running.at, round))
    }

    // -------------------------------------------------------- transport

    /// Starts timeline `index` at `at`, in place of the one there.
    pub fn start_timeline(&mut self, index: usize, at: f64) {
        let Some(timeline) = self.timelines.get(index) else { return };
        let at = at.clamp(0.0, timeline.length);
        let going = self.start_going(timeline, at);
        self.stop_timeline();
        self.timeline_running = Some(Running::new(index, at, going));
    }

    /// Now, or on the beat of the bar that `at` is.
    fn start_going(&self, timeline: &ShowTimeline, at: f64) -> Going {
        if timeline.clock != Clock::Tempo {
            return Going::Playing;
        }
        let wait = (at - self.beat_clock).rem_euclid(BAR);
        if wait < ON_THE_BAR || BAR - wait < ON_THE_BAR { Going::Playing } else { Going::Waiting { until: self.beat_clock + wait } }
    }

    /// Play or pause timeline `index`: it goes on from where it was
    /// paused, from its start when it was over.
    pub fn toggle_timeline(&mut self, index: usize) {
        let Some(running) = self.running_at(index) else { return self.start_timeline(index, 0.0) };
        let at = running.at;
        let begun = running.begun;
        let going = match running.going {
            Going::Ended => return self.start_timeline(index, 0.0),
            // Never begun: nothing to keep in place.
            Going::Waiting { .. } if !begun => return self.stop_timeline(),
            Going::Waiting { .. } | Going::Playing => Going::Paused,
            Going::Paused => self.timelines.get(index).map_or(Going::Paused, |t| self.start_going(t, at)),
        };
        if let Some(running) = &mut self.timeline_running {
            running.going = going;
        }
    }

    /// Takes the timeline out: its cues stop, its curves fade out to the
    /// scene, which goes on.
    pub fn stop_timeline(&mut self) {
        if self.leave_timeline() {
            self.fade = Some((self.base_output.clone(), self.now, RELEASE));
        }
    }

    /// The timeline goes, with the cues it started; whether it was out.
    fn leave_timeline(&mut self) -> bool {
        let Some(running) = self.timeline_running.take() else { return false };
        for (_, cue, _) in running.cues.iter().filter(|(_, _, started)| *started) {
            self.stop_cue(*cue);
        }
        self.videos.hold(BTreeSet::new());
        running.begun
    }

    /// Puts the playhead of the timeline in place at `at`. A finished one
    /// is paused there. Playing on the tempo, it goes on at once in the bar
    /// of `at`, on the beat the music is on.
    pub fn seek_timeline(&mut self, at: f64) {
        let Some(running) = &self.timeline_running else { return };
        let Some(timeline) = self.timelines.get(running.index) else { return };
        let at = at.clamp(0.0, timeline.length);
        let (at, going) = match running.going {
            Going::Ended => (at, Going::Paused),
            Going::Waiting { .. } => (at, self.start_going(timeline, at)),
            Going::Playing if timeline.clock == Clock::Tempo => ((at / BAR).floor() * BAR + self.beat_clock.rem_euclid(BAR), Going::Playing),
            going => (at, going),
        };
        if let Some(running) = &mut self.timeline_running {
            running.jump(at);
            running.going = going;
        }
    }

    /// A scene was launched by hand: a timeline that is over leaves it the
    /// stage. The fade of the scene takes its curves out.
    pub(super) fn timeline_gives_way(&mut self) {
        if self.timeline_running.as_ref().is_some_and(|r| r.going == Going::Ended) {
            self.leave_timeline();
        }
    }

    // ------------------------------------------------------------- tick

    /// Moves the timeline in place on by the time gone by, and plays the
    /// blocks it enters. Called by `update`, once the clocks moved.
    pub(super) fn advance_timeline(&mut self, seconds: f64, beats: f64) {
        let Some(mut running) = self.timeline_running.take() else { return };
        let Some(timeline) = self.timelines.get(running.index) else { return };
        let (unit, length, at_end) = (timeline.clock.unit(), timeline.length, timeline.at_end);
        let timecode = if let Clock::Timecode { source, offset } = &timeline.clock { Some((self.timecode.of(*source), *offset)) } else { None };
        match running.going {
            Going::Waiting { until } if self.beat_clock + ON_THE_BAR >= until => {
                running.going = Going::Playing;
                running.at += (self.beat_clock - until).max(0.0);
                running.begun = true;
            }
            Going::Playing if let Some((heard, offset)) = timecode => running.follow(heard, offset, (seconds, length)),
            Going::Playing => {
                // Just started: exactly where it was asked.
                if running.begun {
                    running.at += if unit == Unit::Beats { beats } else { seconds };
                }
                running.begun = true;
            }
            Going::Waiting { .. } | Going::Paused | Going::Ended => {}
        }
        // A timecode may come back from the end: only the next timeline
        // takes the place.
        let stays = timecode.is_some() && !(at_end == AtEnd::Next && running.index + 1 < self.timelines.len());
        if running.going == Going::Playing && running.at >= length && !stays {
            running = self.at_the_end(running, length, at_end);
        }
        running.reached = running.reached.max(running.at);
        if running.begun {
            self.enter_blocks(&mut running);
        }
        self.timeline_running = Some(running);
    }

    /// What comes after the last instant.
    fn at_the_end(&mut self, mut running: Running, length: f64, at_end: AtEnd) -> Running {
        let next = running.index + 1;
        match at_end {
            AtEnd::Loop => {
                let at = (running.at - length).rem_euclid(length);
                // Its cues of the end stop, those of the start begin again.
                running.reached = length;
                self.end_cues(&mut running, &[]);
                running.jump(at);
            }
            AtEnd::Next if next < self.timelines.len() => {
                self.end_cues(&mut running, &[]);
                self.fade = Some((self.base_output.clone(), self.now, RELEASE));
                running = Running { begun: true, ..Running::new(next, 0.0, Going::Playing) };
            }
            AtEnd::Next | AtEnd::Stop => {
                running.at = length;
                running.going = Going::Ended;
            }
        }
        running
    }

    /// Launches the scene, starts and stops the cues and places the videos
    /// of where the timeline is.
    fn enter_blocks(&mut self, running: &mut Running) {
        let Some(timeline) = self.timelines.get(running.index) else { return };
        let scene = timeline.scene_at(running.reached);
        let unit = timeline.clock.unit();
        let mut cues = Vec::new();
        let mut clips = Vec::new();
        for block in timeline.playing_at(running.reached) {
            match block.plays {
                Plays::Cue(cue) => cues.push((block.id, cue)),
                Plays::Clip { surface, media } => clips.push((block.id, surface, media, running.reached - block.start)),
                Plays::Scene(_) => {}
            }
        }
        if let Some((id, index)) = scene.filter(|(id, _)| running.scene != Some(*id)) {
            running.scene = Some(id);
            self.launch(index);
        }
        self.end_cues(running, &cues);
        for (id, cue) in cues {
            if running.cues.iter().any(|(known, ..)| *known == id) {
                continue;
            }
            let started = !self.cue_running(cue);
            self.start_cue(cue);
            running.cues.push((id, cue, started));
        }
        self.place_clips(running, &clips, unit);
    }

    /// Stops the cues of the blocks left. A cue another block still holds
    /// becomes that one's.
    fn end_cues(&mut self, running: &mut Running, playing: &[(u64, usize)]) {
        let (stay, left): (Vec<_>, Vec<_>) = std::mem::take(&mut running.cues).into_iter().partition(|(id, ..)| playing.iter().any(|(p, _)| p == id));
        running.cues = stay;
        for (_, cue, started) in left {
            match running.cues.iter_mut().find(|(_, other, _)| *other == cue) {
                Some(heir) => heir.2 |= started,
                None if started => self.stop_cue(cue),
                None => {}
            }
        }
    }

    /// Puts each video that has just begun, or was jumped into, at its
    /// instant; they stand still while the timeline is paused.
    fn place_clips(&mut self, running: &mut Running, clips: &[(u64, usize, usize, f64)], unit: Unit) {
        let beat = 60.0 / f64::from(self.bpm.max(1.0));
        for (id, surface, media, since) in clips {
            if running.clips.contains(id) {
                continue;
            }
            let (seconds, beats) = if unit == Unit::Beats { (since * beat, *since) } else { (*since, since / beat) };
            self.videos.place(Viewer::Surface(*surface), *media, (seconds, beats));
        }
        running.clips = clips.iter().map(|(id, ..)| *id).collect();
        let still = if running.going == Going::Playing && !running.halted { BTreeSet::new() } else { clips.iter().map(|(_, surface, ..)| Viewer::Surface(*surface)).collect() };
        self.videos.hold(still);
    }

    /// Writes what the timeline in place gives, over the scene.
    pub(super) fn apply_timeline(&self, out: &mut State) {
        if let Some((timeline, at)) = self.timeline_out() {
            out.apply(&timeline.evaluate(at));
        }
    }

    /// The beat clock was moved without time going by (a tap): a timeline
    /// on the tempo stays on the bar with it.
    pub(super) fn shift_timeline(&mut self, shift: f64) {
        let Some(running) = &mut self.timeline_running else { return };
        match (&mut running.going, self.timelines.get(running.index).map(|t| &t.clock)) {
            (Going::Waiting { until }, _) => *until += shift,
            (Going::Playing, Some(Clock::Tempo)) => running.at = (running.at + shift).max(0.0),
            _ => {}
        }
    }

    // ------------------------------------------------------------- list

    /// A new timeline, empty, at the end of the list; its index.
    pub fn new_timeline(&mut self) -> Option<usize> {
        if self.timelines.len() >= MAX_TIMELINES {
            return None;
        }
        let name = (1..).map(|n| format!("Morceau {n}")).find(|name| !self.timelines.iter().any(|t| t.name == *name));
        self.timelines.push(ShowTimeline::new(name.unwrap_or_default()));
        Some(self.timelines.len() - 1)
    }

    /// Copies a timeline, right after it.
    pub fn duplicate_timeline(&mut self, index: usize) {
        let Some(mut copy) = self.timelines.get(index).filter(|_| self.timelines.len() < MAX_TIMELINES).cloned() else { return };
        copy.name = format!("{} (copie)", copy.name);
        self.timelines.insert(index + 1, copy);
        self.move_running(|i| Some(if i > index { i + 1 } else { i }));
    }

    pub fn delete_timeline(&mut self, index: usize) {
        if index >= self.timelines.len() {
            return;
        }
        if self.running_at(index).is_some() {
            self.stop_timeline();
        }
        self.timelines.remove(index);
        self.move_running(|i| (i != index).then(|| if i > index { i - 1 } else { i }));
    }

    /// The timeline in place follows the list; it goes when it is no
    /// longer there.
    pub(super) fn move_running(&mut self, to: impl Fn(usize) -> Option<usize>) {
        let Some(running) = &mut self.timeline_running else { return };
        match to(running.index) {
            Some(index) => running.index = index,
            None => self.stop_timeline(),
        }
    }

    /// The cues held by the timeline in place follow the list of cues.
    pub(super) fn move_timeline_cues(&mut self, to: impl Fn(usize) -> Option<usize>) {
        if let Some(running) = &mut self.timeline_running {
            running.cues = running.cues.iter().filter_map(|(id, cue, started)| to(*cue).map(|cue| (*id, cue, *started))).collect();
        }
    }

    /// Every timeline's blocks follow the lists they point into.
    pub(super) fn rebind_blocks(&mut self, plays: impl Fn(Plays) -> Option<Plays>) {
        for timeline in &mut self.timelines {
            timeline.rebind_blocks(&plays);
        }
    }

    /// Every curve of the show: of its scenes, its cues and its timelines.
    pub(super) fn all_lanes_mut(&mut self) -> impl Iterator<Item = &mut Vec<crate::timeline::Lane>> {
        let small = self.scenes.iter_mut().map(|s| &mut s.timeline.lanes).chain(self.cues.iter_mut().map(|c| &mut c.timeline.lanes));
        small.chain(self.timelines.iter_mut().map(|t| &mut t.lanes))
    }
}

#[cfg(test)]
mod tests;
