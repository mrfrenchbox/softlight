//! « Enchaînement auto »: the scenes follow each other on the beat, every
//! N beats (32 unless set: the night of 13 December), in their bank's order,
//! leaving out those marked « hors de l'auto » (`Scene::skip_auto`).
//!
//! - A change falls on a whole beat of the show's beat clock, the one the
//!   tempo heard in the sound puts in place (`Show::follow_heard`), and
//!   the one a tap, a MIDI clock or a typed tempo drives otherwise.
//! - Switched on, or after a pause, the next scene comes on the next beat;
//!   then every N beats.
//! - A hand that takes over pauses it for `pause` seconds (30 unless set):
//!   a scene launched by hand (a click, Go, a key, MIDI, a pad, the AI
//!   bridge) or a setting held by a controller or the inspector
//!   (`by_hand.rs`), each new gesture starting the wait again. It then
//!   goes on from the scene the hand left. A big timeline in place
//!   (`timelines.rs`) keeps it waiting the same way.
//! - Always off when a show is opened (like the DMX output and the
//!   video): a show never starts changing scenes before the user asks.
//!   The number of beats and the pause are saved with the show (canvas
//!   field `auto`, absent when they are the defaults); « on » is not.
//!
//! `advance_auto` runs in `Show::update`, after the beat clock moved and
//! before the output is computed, on whichever thread ticks; everything
//! else on the window's thread. Never a step of the undo history: a
//! launch it makes is playing, like Go.

use std::ops::RangeInclusive;

use super::*;

/// Beats per scene unless set.
pub const DEFAULT_BEATS: u32 = 32;
/// Seconds the rotation waits after a hand took over, unless set.
pub const DEFAULT_PAUSE: f32 = 30.0;
/// The beats per scene that can be set.
pub const BEATS_RANGE: RangeInclusive<u32> = 1..=512;
/// The pauses that can be set, in seconds.
pub const PAUSE_RANGE: RangeInclusive<f32> = 0.0..=600.0;
/// A beat reached this close counts (the clock is a sum of small steps).
const ON_THE_BEAT: f64 = 1e-6;

/// What is saved of the rotation.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AutoSettings {
    /// Beats each scene plays.
    pub beats: u32,
    /// Seconds the rotation waits after a hand took over.
    pub pause: f32,
}

impl Default for AutoSettings {
    fn default() -> Self {
        Self { beats: DEFAULT_BEATS, pause: DEFAULT_PAUSE }
    }
}

impl AutoSettings {
    /// Whether these are the defaults (then not written in the file).
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The settings brought within bounds; a pause that is not a number
    /// takes its default.
    #[must_use]
    pub fn repaired(self) -> Self {
        let pause = if self.pause.is_finite() { self.pause.clamp(*PAUSE_RANGE.start(), *PAUSE_RANGE.end()) } else { DEFAULT_PAUSE };
        Self { beats: self.beats.clamp(*BEATS_RANGE.start(), *BEATS_RANGE.end()), pause }
    }

    /// The settings a show file holds: absent (a show from before), the
    /// defaults; unreadable, the defaults with a warning; impossible
    /// values brought within bounds.
    pub fn read(saved: Option<serde_json::Value>, warnings: &mut Vec<String>) -> Self {
        let Some(saved) = saved else { return Self::default() };
        serde_json::from_value::<Self>(saved).map_or_else(
            |_| {
                warnings.push("réglages de l'enchaînement auto illisibles : remis par défaut".to_owned());
                Self::default()
            },
            Self::repaired,
        )
    }
}

/// The rotation: its settings and where it is (never saved but them).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AutoAdvance {
    /// Switched on (top bar, « Auto »).
    pub on: bool,
    /// Waiting for user confirmation before switching on.
    pub confirm_pending: bool,
    pub settings: AutoSettings,
    /// The beat of the next change, on `Show::beat_clock`; `None`: the
    /// next whole beat.
    next: Option<f64>,
    /// Until when (seconds of `Show::now`) a hand that took over keeps the
    /// scenes.
    paused_until: Option<f64>,
}

impl Show {
    /// Switches the rotation on or off; on, the next scene comes on the
    /// next beat.
    pub fn set_auto(&mut self, on: bool) {
        self.auto.on = on;
        self.auto.confirm_pending = false;
        self.auto.next = None;
        self.auto.paused_until = None;
    }

    /// Seconds before the rotation goes on, while a hand holds it.
    #[must_use]
    pub fn auto_waits_for(&self) -> Option<f64> {
        let until = self.auto.paused_until.filter(|_| self.auto.on)?;
        (until > self.now).then_some(until - self.now)
    }

    /// A hand took over (a scene launched, a setting held): the rotation
    /// waits `pause` seconds from now.
    pub(super) fn auto_taken_over(&mut self) {
        if self.auto.on {
            self.auto.paused_until = Some(self.now + f64::from(self.auto.settings.pause));
            self.auto.next = None;
        }
    }

    /// Takes this computer's guest settings (preferences, not the show
    /// file): called at launch and whenever another show is put in place.
    pub fn take_guest_preferences(&mut self, on: bool, delay_seconds: u32) {
        self.guest_mode = on;
        self.guest_auto_resume_seconds = f64::from(delay_seconds);
    }

    /// The guest let go: the rotation waits `delay` seconds from now, then
    /// goes on from the scene the guest left.
    pub fn guest_taken_over(&mut self, delay: f64) {
        if self.auto.on {
            self.auto.paused_until = Some(self.now + delay.max(0.0));
            self.auto.next = None;
        }
    }

    /// Launches the next scene when its beat has come. Called by `update`.
    pub(super) fn advance_auto(&mut self) {
        if !self.auto.on {
            return;
        }
        if self.running_timeline().is_some_and(|r| r.going != Going::Ended || r.launched_by().is_none()) {
            // A big timeline leads: the scenes wait for its end, then for
            // the pause. One that a scene started does not keep the stage
            // once it is over.
            self.auto_taken_over();
            return;
        }
        if let Some(until) = self.auto.paused_until {
            if self.now < until {
                return;
            }
            self.auto.paused_until = None;
        }
        let next = *self.auto.next.get_or_insert_with(|| self.beat_clock.ceil());
        if self.beat_clock + ON_THE_BEAT < next {
            return;
        }
        if let Some(index) = self.next_auto_scene() {
            self.launch_with_timeline(index);
        }
        // The following change, N beats on; after a long stall (a sleeping
        // computer) the first whole N beats still to come.
        let beats = f64::from(self.auto.settings.beats.max(1));
        let behind = ((self.beat_clock + ON_THE_BEAT - next) / beats).floor().max(0.0);
        self.auto.next = Some(next + (behind + 1.0) * beats);
    }

    /// The scene after the current one in its bank (`playing_scenes`),
    /// leaving out those marked out of the rotation; `None` when there is
    /// none, or only the one playing.
    fn next_auto_scene(&self) -> Option<usize> {
        let scenes = self.playing_scenes();
        let at = scenes.iter().position(|i| Some(*i) == self.scene_in_order()).unwrap_or(scenes.len().saturating_sub(1));
        (1..=scenes.len()).map(|step| scenes[(at + step) % scenes.len()]).find(|&index| !self.scenes[index].skip_auto && Some(index) != self.scene_in_order())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A show with `count` scenes at 120 BPM (a beat every half second),
    /// the rotation on, ticked at `0.0`.
    fn rotating(count: usize) -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.bpm = 120.0;
        for _ in 0..count {
            show.store_scene();
        }
        show.current_scene = None;
        show.update(0.0);
        show.set_auto(true);
        show
    }

    /// Ticks from `from` to `to` seconds every 20 ms; the scenes launched
    /// on the way, with the beat clock at each launch.
    fn play(show: &mut Show, from: f64, to: f64) -> Vec<(usize, f64)> {
        let mut launched = Vec::new();
        let mut at = from;
        while at <= to + 1e-9 {
            let before = show.current_scene;
            show.update(at);
            if show.current_scene != before
                && let Some(scene) = show.current_scene
            {
                launched.push((scene, show.beat_clock));
            }
            at += 0.02;
        }
        launched
    }

    fn on_a_beat(beats: f64) -> bool {
        // A tick every 20 ms is 0.04 beat at 120 BPM; the clock is a sum of
        // small steps, a whole beat may read 32.999999.
        (beats - beats.round()).abs() < 0.05
    }

    #[test]
    fn the_scenes_follow_each_other_on_the_beat_every_32_beats_by_default() {
        let mut show = rotating(3);
        // On the first whole beat to come (beat 1, at 0.5 s), then every 32
        // beats (16 s at 120 BPM): at 0.5, 16.5 and 32.5 s.
        let launched = play(&mut show, 0.02, 40.0);
        let order: Vec<usize> = launched.iter().map(|(s, _)| *s).collect();
        assert_eq!(order, vec![0, 1, 2], "{launched:?}");
        assert!(launched.iter().all(|(_, beat)| on_a_beat(*beat)), "{launched:?}");
        assert!((launched[1].1 - launched[0].1 - 32.0).abs() < 0.05, "{launched:?}");
        let more = play(&mut show, 40.02, 49.0);
        assert_eq!(more.first().map(|(s, _)| *s), Some(0), "back to the first after the last");
    }

    #[test]
    fn the_number_of_beats_is_a_setting() {
        let mut show = rotating(4);
        show.auto.settings.beats = 4;
        let launched = play(&mut show, 0.02, 7.0);
        // A change every 2 s: at 0.5, 2.5, 4.5 and 6.5 s.
        assert_eq!(launched.iter().map(|(s, _)| *s).collect::<Vec<_>>(), vec![0, 1, 2, 3], "{launched:?}");
    }

    #[test]
    fn scenes_out_of_the_rotation_are_left_out() {
        let mut show = rotating(4);
        show.auto.settings.beats = 4;
        show.scenes[1].skip_auto = true;
        show.scenes[2].skip_auto = true;
        let launched = play(&mut show, 0.02, 8.1);
        assert_eq!(launched.iter().map(|(s, _)| *s).collect::<Vec<_>>(), vec![0, 3, 0, 3], "{launched:?}");
    }

    #[test]
    fn with_one_scene_or_none_in_the_rotation_nothing_is_relaunched() {
        let mut show = rotating(2);
        show.auto.settings.beats = 4;
        show.scenes[1].skip_auto = true;
        let launched = play(&mut show, 0.02, 10.0);
        assert_eq!(launched.iter().map(|(s, _)| *s).collect::<Vec<_>>(), vec![0], "{launched:?}");
        let mut empty = rotating(0);
        assert!(play(&mut empty, 0.02, 10.0).is_empty());
    }

    #[test]
    fn a_scene_launched_by_hand_pauses_the_rotation_then_it_goes_on_from_there() {
        let mut show = rotating(4);
        show.auto.settings.beats = 4;
        play(&mut show, 0.02, 1.0);
        assert_eq!(show.current_scene, Some(0));
        show.launch_scene(2);
        assert!(show.auto_waits_for().is_some_and(|s| (s - 30.0).abs() < 0.05));
        // Nothing changes for 30 s, then the scene after the one chosen.
        let launched = play(&mut show, 1.02, 30.9);
        assert!(launched.is_empty(), "{launched:?}");
        let launched = play(&mut show, 30.92, 31.6);
        assert_eq!(launched.first().map(|(s, _)| *s), Some(3), "{launched:?}");
        assert!(launched.iter().all(|(_, beat)| on_a_beat(*beat)));
        assert_eq!(show.auto_waits_for(), None);
    }

    #[test]
    fn a_setting_held_by_hand_pauses_the_rotation_for_the_time_set() {
        let mut show = rotating(3);
        show.auto.settings = AutoSettings { beats: 4, pause: 5.0 };
        play(&mut show, 0.02, 1.0);
        show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.5));
        assert!(play(&mut show, 1.02, 5.9).is_empty());
        assert_eq!(play(&mut show, 5.92, 6.6).first().map(|(s, _)| *s), Some(1));
    }

    #[test]
    fn off_nothing_moves_and_a_hand_does_not_arm_a_pause() {
        let mut show = rotating(3);
        show.set_auto(false);
        show.launch_scene(1);
        assert_eq!(show.auto_waits_for(), None);
        assert!(play(&mut show, 0.02, 40.0).is_empty());
    }

    #[test]
    fn after_a_stall_the_next_change_is_still_on_the_grid() {
        let mut show = rotating(3);
        show.auto.settings.beats = 4;
        play(&mut show, 0.02, 1.0);
        assert_eq!(show.current_scene, Some(0), "launched on beat 1");
        // The computer slept 20.4 s (40.8 beats, beat 42.8): one change at
        // once, then back on the grid of 4 beats from beat 1 (beat 45).
        show.update(21.4);
        assert_eq!(show.current_scene, Some(1));
        let launched = play(&mut show, 21.42, 23.0);
        assert_eq!(launched.len(), 1, "{launched:?}");
        assert!((launched[0].1 - 45.0).abs() < 0.05, "{launched:?}");
    }

    #[test]
    fn saved_settings_are_read_back_brought_within_bounds() {
        let mut warnings = Vec::new();
        assert_eq!(AutoSettings::read(None, &mut warnings), AutoSettings::default());
        let read = AutoSettings::read(Some(serde_json::json!({ "beats": 0, "pause": 9999.0 })), &mut warnings);
        assert_eq!(read, AutoSettings { beats: 1, pause: 600.0 });
        let read = AutoSettings::read(Some(serde_json::json!({ "beats": 16 })), &mut warnings);
        assert_eq!(read, AutoSettings { beats: 16, pause: DEFAULT_PAUSE });
        assert!(warnings.is_empty());
        assert_eq!(AutoSettings::read(Some(serde_json::json!("n'importe quoi")), &mut warnings), AutoSettings::default());
        assert_eq!(warnings.len(), 1);
    }
}
