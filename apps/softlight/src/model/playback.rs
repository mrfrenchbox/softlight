//! Playback of the canvas show: scenes (launch, Go, store, update, revert,
//! delete), cues (made from the selection, started and stopped, deleted),
//! the clip shown in the timeline editor, the beat clock, and
//! `Show::update`, which computes each frame's output by the priority
//! rule (its doc gives the order).
//!
//! `update` runs at every tick, under the application's lock: once per
//! frame on the window's thread (`DesignApp::frame`), and on the playback
//! thread when the window is slow, hidden or held by a file dialog
//! (`tick.rs`); the rest runs on the window's thread, on the user's
//! actions.

use super::*;
use crate::show_timeline::Plays;

impl Show {
    // ------------------------------------------------------------ scenes

    /// Launches a scene by hand: fades from what is out now to the
    /// scene's state; the « Enchaînement auto » waits (`auto_advance.rs`).
    /// The big timeline it starts, if any, takes the place of the one there.
    pub fn launch_scene(&mut self, index: usize) {
        if self.launch_with_timeline(index) {
            self.auto_taken_over();
        }
    }

    /// Launches a scene, by hand or by the rotation; `false` when there is
    /// no such scene.
    pub(super) fn launch(&mut self, index: usize) -> bool {
        let Some(scene) = self.scenes.get(index) else {
            return false;
        };
        self.videos.scene_launched(self.videos_in(&scene.state));
        // From what is out before tempo effects: they keep running on top
        // of the fade instead of being counted twice.
        self.fade = Some((self.base_output.clone(), self.now, scene.fade));
        self.live = scene.state.clone();
        // What a controller held is let go: the scene takes over.
        self.release_by_hand(|_| true);
        self.current_scene = Some(index);
        self.note_launched();
        self.scene_started = self.beat_clock;
        self.clip = Some(Clip::Scene(index));
        // Playing, not a step of the undo history (`noted.rs`).
        self.note_launch();
        true
    }

    /// Go: the next scene of the bank (`playing_scenes`), back to its
    /// first after the last.
    pub fn go(&mut self) {
        if let Some(next) = self.next_scene() {
            self.launch_scene(next);
        }
    }

    /// The scene Go would launch.
    #[must_use]
    pub fn next_scene(&self) -> Option<usize> {
        let scenes = self.playing_scenes();
        let at = scenes.iter().position(|i| Some(*i) == self.scene_in_order());
        scenes.get(at.map_or(0, |at| (at + 1) % scenes.len())).copied()
    }

    /// Scène précédente de la banque.
    pub fn previous_scene(&mut self) {
        let scenes = self.playing_scenes();
        let at = scenes.iter().position(|i| Some(*i) == self.scene_in_order());
        if let Some(previous) = scenes.get(at.map_or(0, |at| (at + scenes.len() - 1) % scenes.len())) {
            self.launch_scene(*previous);
        }
    }

    /// Saves what is live as a new scene and makes it current.
    pub fn store_scene(&mut self) {
        let name = format!("Scène {}", self.scenes.len() + 1);
        self.scenes.push(Scene {
            name,
            state: self.live.clone(),
            timeline: Timeline::default(),
            fade: DEFAULT_FADE,
            skip_auto: false,
            cell: Some(self.new_scene_cell(self.viewed_bank())),
        });
        self.current_scene = Some(self.scenes.len() - 1);
        self.scene_started = self.beat_clock;
        self.clip = self.current_scene.map(Clip::Scene);
    }

    /// Writes what is live into the current scene.
    pub fn update_scene(&mut self) {
        if let Some(scene) = self.current_scene.and_then(|i| self.scenes.get_mut(i)) {
            scene.state = self.live.clone();
        }
    }

    /// Puts what the inspector shows (the selected fixtures, the focused
    /// surface, a media's own settings, or a group's fixtures and
    /// surfaces) back to what the current scene says, dropping changes
    /// made since and letting go of what is held by hand. With fixtures in
    /// focus and none selected, every fixture (the Palettes panel plays on
    /// all of them then).
    pub fn revert_selection(&mut self) {
        let (fixtures, surfaces, media): (BTreeSet<usize>, BTreeSet<usize>, Option<usize>) = match self.focus {
            Focus::Fixtures if self.selection.is_empty() => ((0..self.elements.len()).collect(), BTreeSet::new(), None),
            Focus::Fixtures => (self.selection.clone(), BTreeSet::new(), None),
            Focus::Surface(i) => (BTreeSet::new(), BTreeSet::from([i]), None),
            Focus::Media(m) => (BTreeSet::new(), BTreeSet::new(), Some(m)),
            Focus::Group(g) => (self.group_members(g).collect(), self.group_surfaces(g).collect(), None),
            _ => (BTreeSet::new(), BTreeSet::new(), None),
        };
        self.revert(&fixtures, &surfaces, media);
    }

    /// « Tout relâcher » of the Palettes panel: every fixture back to the
    /// current scene, nothing held by hand on any of them.
    pub fn revert_all_fixtures(&mut self) {
        let all: BTreeSet<usize> = (0..self.elements.len()).collect();
        self.revert(&all, &BTreeSet::new(), None);
    }

    /// Puts these fixtures, surfaces and media back to the current scene,
    /// letting go of what is held by hand on them.
    fn revert(&mut self, fixtures: &BTreeSet<usize>, surfaces: &BTreeSet<usize>, media: Option<usize>) {
        let concerned = |s: Setting| {
            fixture_of(s).is_some_and(|f| fixtures.contains(&f))
                || surface_of(s).is_some_and(|i| surfaces.contains(&i))
                || matches!(s, Setting::MediaParam(m, _) | Setting::MediaParamFx(m, _) | Setting::MediaVideo(m, _) | Setting::MediaVideoFx(m, _) if Some(m) == media)
        };
        // What is held by hand is let go, scene or not.
        self.release_by_hand(concerned);
        let Some(scene) = self.current_scene.and_then(|i| self.scenes.get(i)) else {
            return;
        };
        let saved = scene.state.subset(concerned);
        self.live = self.live.subset(|s| !concerned(s));
        self.live.apply(&saved);
    }

    /// Whether live settings differ from the saved current scene.
    #[must_use]
    pub fn scene_modified(&self) -> bool {
        self.current_scene
            .and_then(|i| self.scenes.get(i))
            .is_some_and(|s| s.state != self.live)
    }

    // ------------------------------------------------------------ cues

    /// A new cue holding the settings of what is selected. A fixture's
    /// setting for an attribute it does not have (a value stored before
    /// the inspector followed the real type) is left out.
    pub fn new_cue_from_selection(&mut self) {
        let fixtures = if self.focus == Focus::Fixtures { self.selection.clone() } else { BTreeSet::new() };
        let surface = match self.focus {
            Focus::Surface(i) => Some(i),
            _ => None,
        };
        let usable = |s: Setting| match s {
            Setting::Attr(i, a) | Setting::AttrFx(i, a) => self.has_attribute(i, a),
            _ => true,
        };
        let state = self.live.subset(|s| {
            fixture_of(s).is_some_and(|f| fixtures.contains(&f) && usable(s))
                || (surface.is_some() && surface_of(s) == surface)
        });
        let name = format!("Cue {}", self.cues.len() + 1);
        self.cues.push(Cue {
            name,
            state,
            trigger: Default::default(),
            cell: Some(self.new_cue_cell(self.viewed_bank())),
            timeline: Timeline {
                looped: false,
                length_beats: 4.0,
                lanes: Vec::new(),
            },
        });
        let index = self.cues.len() - 1;
        self.clip = Some(Clip::Cue(index));
        self.focus = Focus::Cue(index);
    }

    /// Lance la cue `index` si elle n'est pas déjà lancée (cue tenue).
    /// Rien si l'index n'existe pas. Elle prend la place de celle qui
    /// jouait dans sa colonne (`banks.rs`), d'où que vienne l'ordre.
    pub fn start_cue(&mut self, index: usize) {
        if self.cue_running(index) {
            return;
        }
        for replaced in self.running_in_column(index) {
            self.stop_cue(replaced);
        }
        let Some(cue) = self.cues.get(index) else { return };
        self.videos.cue_started(self.videos_in(&cue.state));
        self.active_cues.push((index, self.beat_clock));
    }

    /// Arrête les cues tenues à la souris sur leur carte (`scenes_ui.rs`) :
    /// appelé à chaque image quand le bouton de la souris n'est plus
    /// enfoncé, même si le panneau des cues n'est plus affiché.
    pub fn release_mouse_cues(&mut self) {
        for index in std::mem::take(&mut self.mouse_pressed_cues) {
            self.stop_cue(index);
        }
    }

    /// Arrête la cue `index` si elle est lancée. Rien sinon.
    pub fn stop_cue(&mut self, index: usize) {
        if let Some(pos) = self.active_cues.iter().position(|(i, _)| *i == index) {
            self.active_cues.remove(pos);
            self.videos.cue_ended();
        }
    }

    /// Lance ou arrête la cue (bascule, le comportement d'aujourd'hui).
    /// Une cue tenue se lance à l'appui (`start_cue`) et s'arrête au
    /// relâché (`stop_cue`) : ce basculement ne lui s'applique donc pas.
    pub fn toggle_cue(&mut self, index: usize) {
        if self.cue_running(index) {
            self.stop_cue(index);
        } else {
            self.start_cue(index);
        }
    }

    /// Deletes a cue; running cues and the timeline editor keep pointing
    /// at the same cues.
    pub fn delete_cue(&mut self, index: usize) {
        if index >= self.cues.len() {
            return;
        }
        self.stop_recording();
        self.cues.remove(index);
        self.midi_map.cue_deleted(index);
        self.videos.cue_ended();
        self.active_cues.retain(|(i, _)| *i != index);
        for (i, _) in &mut self.active_cues {
            if *i > index {
                *i -= 1;
            }
        }
        let place = |i: usize| (i != index).then(|| if i > index { i - 1 } else { i });
        self.move_timeline_cues(place);
        self.rebind_blocks(|plays| match plays {
            Plays::Cue(i) => place(i).map(Plays::Cue),
            other => Some(other),
        });
        self.clip = match self.clip {
            Some(Clip::Cue(i)) if i == index => None,
            Some(Clip::Cue(i)) if i > index => Some(Clip::Cue(i - 1)),
            other => other,
        };
        self.focus = Focus::Fixtures;
    }

    /// Deletes a scene; the running scene keeps running if it is another.
    pub fn delete_scene(&mut self, index: usize) {
        if index >= self.scenes.len() {
            return;
        }
        self.stop_recording();
        self.scenes.remove(index);
        self.midi_map.scene_deleted(index);
        self.move_timeline_scene(|i| (i != index).then(|| if i > index { i - 1 } else { i }));
        self.rebind_blocks(|plays| match plays {
            Plays::Scene(i) => (i != index).then(|| Plays::Scene(if i > index { i - 1 } else { i })),
            other => Some(other),
        });
        self.current_scene = match self.current_scene {
            Some(i) if i == index => None,
            Some(i) if i > index => Some(i - 1),
            other => other,
        };
        self.clip = match self.clip {
            Some(Clip::Scene(i)) if i == index => None,
            Some(Clip::Scene(i)) if i > index => Some(Clip::Scene(i - 1)),
            other => other,
        };
        self.focus = Focus::Fixtures;
    }

    /// Whether cue `index` is running.
    #[must_use]
    pub fn cue_running(&self, index: usize) -> bool {
        self.active_cues.iter().any(|(i, _)| *i == index)
    }

    /// The scene or cue shown in the timeline editor.
    pub fn clip_timeline_mut(&mut self) -> Option<&mut Timeline> {
        match self.clip? {
            Clip::Scene(i) => self.scenes.get_mut(i).map(|s| &mut s.timeline),
            Clip::Cue(i) => self.cues.get_mut(i).map(|c| &mut c.timeline),
        }
    }

    /// Beats since the clip in the editor started (scene or running cue).
    #[must_use]
    pub fn clip_elapsed_beats(&self) -> Option<f32> {
        let started = match self.clip? {
            Clip::Scene(i) if self.current_scene == Some(i) => self.scene_started,
            Clip::Cue(i) => self.active_cues.iter().find(|(c, _)| *c == i)?.1,
            Clip::Scene(_) => return None,
        };
        Some(self.beats_since(started))
    }

    /// Beats played since `start` (a reading of `beat_clock`), at the tempo
    /// of each moment in between.
    fn beats_since(&self, start: f64) -> f32 {
        #[allow(clippy::cast_possible_truncation)] // a timeline position: a few hundred beats
        let beats = (self.beat_clock - start).max(0.0) as f32;
        beats
    }

    /// Moves the beat clock on by the time since the previous frame, at the
    /// tempo now. A tempo that is not a number moves it no further.
    /// Returns the time gone by, in seconds and in beats.
    fn advance_beat_clock(&mut self, now: f64) -> (f64, f64) {
        let bpm = if self.bpm.is_finite() { f64::from(self.bpm.max(0.0)) } else { 0.0 };
        let seconds = self.clock_time.map_or(0.0, |before| (now - before).max(0.0));
        let beats = seconds * bpm / 60.0;
        self.beat_clock += beats;
        self.clock_time = Some(now);
        (seconds, beats)
    }

    // ------------------------------------------------------------ output

    /// Computes the output for this tick (priority rule of the spec).
    /// Called by the window's frame (`DesignApp::frame`) before the
    /// pictures and the DMX read `output`, and by the playback thread
    /// (`DesignApp::tick`) when the window has not for a while; always
    /// under the application's lock.
    /// In order, each over the one before: `live`; the current scene's
    /// timeline at its beat; the fade from what was out; the big timeline
    /// in place, its videos then its curves (`timelines.rs`); each running cue,
    /// oldest first (its state, then its timeline); what a controller
    /// holds (`by_hand.rs`); then tempo effects
    /// move their settings around the value found; the plan's simulated
    /// motors follow (`motion/motors.rs`); last, the videos'
    /// playheads move on (`video.rs`). A one-shot cue whose
    /// timeline is over stops here. Master and blackout are applied later,
    /// on the way out. `now` is in seconds; time never goes backwards here:
    /// an earlier `now` (two clocks a few milliseconds apart, or not a
    /// number) is taken as the previous one.
    pub fn update(&mut self, now: f64) {
        let now = now.max(self.now);
        let (seconds, beats) = self.advance_beat_clock(now);
        self.now = now;
        self.advance_timeline(seconds, beats);
        self.advance_auto();
        let mut out = self.live.clone();
        if let Some(scene) = self.current_scene.and_then(|i| self.scenes.get(i)) {
            let (beat, _) = scene
                .timeline
                .position(self.beats_since(self.scene_started));
            out.apply(&scene.timeline.evaluate(beat));
        }
        out = self.apply_fade(out);
        self.apply_timeline(&mut out);
        let mut finished = Vec::new();
        for (index, started) in &self.active_cues {
            let Some(cue) = self.cues.get(*index) else {
                continue;
            };
            out.apply(&cue.state);
            let (beat, done) = cue.timeline.position(self.beats_since(*started));
            out.apply(&cue.timeline.evaluate(beat));
            if done && !cue.timeline.lanes.is_empty() {
                finished.push(*index);
            }
        }
        self.active_cues.retain(|(i, _)| !finished.contains(i));
        self.apply_by_hand(&mut out);
        self.base_output = out.clone();
        self.output = self.apply_attribute_effects(out);
        self.advance_motors();
        self.advance_videos();
        if !finished.is_empty() {
            // Seen from the next tick on.
            self.videos.cue_ended();
        }
        self.record_tick();
    }

    /// Runs every attribute effect on top of its base value, on the show's
    /// beat clock so effects started at different times stay in sync, and a
    /// tempo change bends them without a jump. Pan and tilt effects play
    /// at what each fixture's motor follows, and keep its « Vitesse P/T »
    /// at its fastest (`motion/show_tick.rs`).
    fn apply_attribute_effects(&mut self, mut out: State) -> State {
        let beats = self.beat_clock;
        self.refresh_motion();
        // Movements growing, shrinking or blending (`motion/ramps.rs`): a
        // stopped one plays on until it has shrunk.
        let ramps = self.motion_live.ramps.tick(self.now, &out);
        for ramp in &ramps {
            if let Some(fx) = ramp.added {
                out.set(ramp.setting, Value::Effect(fx));
            }
        }
        let effects: Vec<(Setting, Setting, f32, crate::fixtures::AttributeEffect)> = out
            .iter()
            .filter_map(|(s, v)| match v {
                Value::Effect(fx) => self.effect_target(*s, &out).map(|(target, default)| (*s, target, default, *fx)),
                _ => None,
            })
            .collect();
        let asked: Vec<(Setting, crate::fixtures::AttributeEffect)> = effects.iter().map(|(s, _, _, fx)| (*s, *fx)).collect();
        let played = self.play_effects(&asked, &out);
        let mut remembered = Vec::with_capacity(effects.len());
        for ((fx_setting, setting, default, raw), fx) in effects.into_iter().zip(played) {
            let base = out.number(setting, default);
            out.set(setting, Value::Number(crate::motion::ramps::value_of(&ramps, fx_setting, fx, base, beats)));
            remembered.push((fx_setting, raw, fx));
        }
        self.motion_live.ramps.remember(remembered);
        self.hold_speed_fastest(&mut out);
        out
    }

    /// The setting a tempo effect moves, with that setting's default value
    /// (a fixture attribute's resting value: `Show::attr_default`).
    fn effect_target(&self, fx: Setting, out: &State) -> Option<(Setting, f32)> {
        match fx {
            Setting::AttrFx(i, a) => Some((attr_setting(i, a), self.attr_default(i, a))),
            Setting::SurfaceParamFx(i, key) => {
                let media = out.media(Setting::SurfaceMedia(i)).unwrap_or(0);
                Some((Setting::SurfaceParam(i, key), self.media_params(media).number(key.index())))
            }
            Setting::MediaParamFx(m, key) => {
                let base = self.library.get(m).map(|media| media.defaults).unwrap_or_default();
                Some((Setting::MediaParam(m, key), base.number(key.index())))
            }
            Setting::MediaVideoFx(m, key) => Some((Setting::MediaVideo(m, key), key.default_unit())),
            Setting::SurfaceVideoFx(i, key) => {
                let default = out.media(Setting::SurfaceMedia(i)).map_or_else(|| key.default_unit(), |m| self.media_video(m, key));
                Some((Setting::SurfaceVideo(i, key), default))
            }
            Setting::SurfaceOpacityFx(i) => Some((Setting::SurfaceOpacity(i), 1.0)),
            Setting::SurfaceAdjustFx(i, a) => Some((Setting::SurfaceAdjust(i, a), a.neutral())),
            _ => None,
        }
    }

    /// `target` mixed with the output the fade started from, as far as the
    /// fade has gone; the fade ends once its time is over.
    fn apply_fade(&mut self, target: State) -> State {
        let Some((from, started, duration)) = &self.fade else {
            return target;
        };
        #[allow(clippy::cast_possible_truncation)] // a fade fraction
        let t = ((self.now - started) as f32 / duration.max(0.01)).clamp(0.0, 1.0);
        if t >= 1.0 {
            self.fade = None;
            return target;
        }
        // A setting set on one side only fades from or to its resting value
        // (an intensity missing from the new scene fades to 0, not at once).
        // A tempo effect has none: it grows from, or shrinks to, the same
        // effect with no swing, instead of starting or stopping at once.
        let mut from = from.clone();
        let mut target = target;
        let missing_in_target: Vec<Setting> = from.iter().map(|(s, _)| *s).filter(|s| !target.contains(*s)).collect();
        let missing_in_from: Vec<Setting> = target.iter().map(|(s, _)| *s).filter(|s| !from.contains(*s)).collect();
        for setting in missing_in_target {
            let from_there = setting.place().map(|place| Value::Number(place.rest_near(from.number(setting, 0.0))));
            if let Some(rest) = from_there.or_else(|| self.resting_value(setting)).or_else(|| silent(from.get(setting))) {
                target.set(setting, rest);
            }
        }
        for setting in missing_in_from {
            if let Some(rest) = self.resting_value(setting).or_else(|| silent(target.get(setting))) {
                from.set(setting, rest);
            }
        }
        let mut out = from.blend(&target, t);
        super::video::settings_of_videos_that_stay(&mut out, &from, &target);
        out
    }

    /// The value a setting has when nothing sets it, for settings that can
    /// fade; `None` for the others (media, lists), which switch. A fixture
    /// attribute rests where its real channel does (`Show::attr_default`),
    /// so a fade to nothing ends where the DMX then stays.
    pub(super) fn resting_value(&self, setting: Setting) -> Option<Value> {
        let number = |v: f32| Some(Value::Number(v));
        match setting {
            Setting::FixtureIntensity(_) => number(0.0),
            Setting::FixtureColor(_) => Some(Value::Color(Color32::WHITE)),
            Setting::SurfaceOpacity(_) => number(1.0),
            Setting::SurfaceAdjust(_, a) => number(a.neutral()),
            Setting::Attr(i, a) => number(self.attr_default(i, a)),
            Setting::SurfacePlace(_, place) | Setting::FixturePlace(_, place) => number(place.rest()),
            Setting::MediaParam(m, key) => self.library.get(m).map(|m| Value::Number(m.defaults.number(key.index()))),
            Setting::MediaVideo(_, key) => number(key.default_unit()),
            Setting::SurfaceVideo(s, key) => number(self.base_output.media(Setting::SurfaceMedia(s)).map_or_else(|| key.default_unit(), |m| self.media_video(m, key))),
            Setting::SurfaceParam(s, key) => {
                let media = self.base_output.media(Setting::SurfaceMedia(s))?;
                number(self.media_params(media).number(key.index()))
            }
            _ => None,
        }
    }
}

/// The same tempo effect with no swing: what an effect fades from when it
/// appears in a scene, and to when it leaves one. `None` for anything else.
fn silent(value: Option<&Value>) -> Option<Value> {
    match value {
        Some(Value::Effect(fx)) => Some(Value::Effect(crate::fixtures::AttributeEffect { size: 0.0, ..*fx })),
        _ => None,
    }
}
