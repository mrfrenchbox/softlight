//! What a MIDI control drives (`MidiTarget`): one setting, an attribute
//! of several fixtures, the master, the blackout, Go, Tap, the video, a
//! scene, a cue, a scene's fade time, the big timeline, or cutting the
//! lasers (only cutting: lighting them is for the screen's question,
//! `laser_ui.rs`). Each target has a key that does
//! not change when things are renamed, and can be read (its value from
//! 0 to 1, what its LED shows), set, switched and fired.
//!
//! Targets are kept in the show's assignments (`assignments.rs`, saved
//! with it). Read and set by the tick that applies MIDI input
//! (`input.rs`) and computes its feedback (`feedback.rs`); labelled by
//! the panels. A setting set here counts as set by hand
//! (`Show::set_from_controller`), and is never a step of the undo history.

use sl_midi::feedback::Led;

use crate::fixtures::Attribute;
use crate::model::{Show, TriggerMode, attr_setting};
use crate::state::{Setting, Value};

/// The longest fade a scene can have (the inspector's slider), in seconds.
pub const MAX_FADE: f32 = 10.0;
/// The share of a beat the Tap button's light stays on.
const TAP_LIGHT: f64 = 0.25;

/// What a target acts on.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Drives {
    /// One setting of the show (a number from 0 to 1).
    Setting(Setting),
    /// One attribute on several fixtures (the canvas' numbers).
    Attribute { attribute: Attribute, fixtures: Vec<usize> },
    /// The master (top bar).
    Master,
    /// The emergency blackout.
    Blackout,
    /// Go: the next scene.
    Go,
    /// Tap tempo.
    Tap,
    /// The "Vidéo" switch.
    Video,
    /// Launching a scene, by its index.
    Scene(usize),
    /// Starting and stopping a cue, by its index.
    Cue(usize),
    /// A scene's fade time, by its index.
    SceneFade(usize),
    /// The big timeline in place: play or pause.
    TimelinePlay,
    /// Taking it out.
    TimelineStop,
    /// Cutting the lasers' switch, at once. Never turning it on: only the
    /// operator does, on the screen, after its question.
    LaserCut,
}

/// What a MIDI control drives. The key stays the same when things are
/// renamed, so an assignment never gets lost; it is how assignments and
/// the buttons of the inspector find each other.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MidiTarget {
    /// What assignments are found by (`MidiMap::for_target`).
    pub key: String,
    /// Its name when it was assigned, for targets whose name does not
    /// follow renames.
    #[serde(default)]
    pub label: String,
    /// What it acts on.
    pub drives: Drives,
}

impl MidiTarget {
    /// The target of one setting, keyed by the setting itself.
    #[must_use]
    pub fn of(setting: Setting) -> Self {
        Self { key: format!("{setting:?}"), label: String::new(), drives: Drives::Setting(setting) }
    }

    /// The target of one attribute on `fixtures` (sorted canvas numbers),
    /// named `label` for the control list. Keyed by the attribute and the
    /// fixtures' numbers, not their names.
    #[must_use]
    pub fn attribute(attribute: Attribute, fixtures: Vec<usize>, label: &str) -> Self {
        Self { key: format!("{attribute:?}:{fixtures:?}"), label: label.to_owned(), drives: Drives::Attribute { attribute, fixtures } }
    }

    /// A target that is not a setting, keyed by its own name.
    fn named(key: &str, label: &str, drives: Drives) -> Self {
        Self { key: key.to_owned(), label: label.to_owned(), drives }
    }

    /// The master.
    #[must_use]
    pub fn master() -> Self {
        Self::named("master", "Master", Drives::Master)
    }

    /// The blackout.
    #[must_use]
    pub fn blackout() -> Self {
        Self::named("blackout", "Noir", Drives::Blackout)
    }

    /// Go.
    #[must_use]
    pub fn go() -> Self {
        Self::named("go", "Go", Drives::Go)
    }

    /// Tap tempo.
    #[must_use]
    pub fn tap() -> Self {
        Self::named("tap", "Tap tempo", Drives::Tap)
    }

    /// The video switch.
    #[must_use]
    pub fn video() -> Self {
        Self::named("video", "Vidéo", Drives::Video)
    }

    /// Play or pause of the big timeline.
    #[must_use]
    pub fn timeline_play() -> Self {
        Self::named("timeline:play", "Grande timeline : lecture / pause", Drives::TimelinePlay)
    }

    /// Stopping it.
    #[must_use]
    pub fn timeline_stop() -> Self {
        Self::named("timeline:stop", "Grande timeline : arrêter", Drives::TimelineStop)
    }

    /// Cutting the lasers.
    #[must_use]
    pub fn laser_cut() -> Self {
        Self::named("laser:cut", "Couper les lasers", Drives::LaserCut)
    }

    /// Scene number `index`.
    #[must_use]
    pub fn scene(index: usize) -> Self {
        Self::named(&format!("scene:{index}"), "", Drives::Scene(index))
    }

    /// Cue number `index`.
    #[must_use]
    pub fn cue(index: usize) -> Self {
        Self::named(&format!("cue:{index}"), "", Drives::Cue(index))
    }

    /// The fade time of scene number `index`.
    #[must_use]
    pub fn scene_fade(index: usize) -> Self {
        Self::named(&format!("fade:{index}"), "", Drives::SceneFade(index))
    }

    /// The same target for another setting or scene: its key follows.
    #[must_use]
    pub fn with(mut self, drives: Drives) -> Self {
        self.key = match &drives {
            Drives::Setting(setting) => format!("{setting:?}"),
            Drives::Attribute { attribute, fixtures } => format!("{attribute:?}:{fixtures:?}"),
            Drives::Scene(index) => format!("scene:{index}"),
            Drives::Cue(index) => format!("cue:{index}"),
            Drives::SceneFade(index) => format!("fade:{index}"),
            Drives::Master | Drives::Blackout | Drives::Go | Drives::Tap | Drives::Video | Drives::TimelinePlay | Drives::TimelineStop | Drives::LaserCut => self.key,
        };
        self.drives = drives;
        self
    }

    /// What a saved target of an older show drives: the single setting
    /// it had, or the attribute of several fixtures its key spells
    /// (« Pan:[0, 1, 2] »), or the master. `None` for anything else.
    #[must_use]
    pub fn migrated(key: &str, label: &str, setting: Option<Setting>) -> Option<Self> {
        if let Some(setting) = setting {
            return Some(Self { key: key.to_owned(), label: label.to_owned(), drives: Drives::Setting(setting) });
        }
        if key == "master" {
            return Some(Self::master());
        }
        let (name, ids) = key.split_once(':')?;
        let attribute = Attribute::ALL.into_iter().find(|a| format!("{a:?}") == name)?;
        let inner = ids.strip_prefix('[')?.strip_suffix(']')?;
        let fixtures = inner.split(',').map(|id| id.trim().parse().ok()).collect::<Option<Vec<usize>>>()?;
        Some(Self::attribute(attribute, fixtures, label))
    }
}

impl Drives {
    /// Whether it is a moment (a scene, a cue, Go, Tap, a timeline,
    /// cutting the lasers) rather than a value that stays.
    #[must_use]
    pub const fn fires(&self) -> bool {
        matches!(self, Self::Go | Self::Tap | Self::Scene(_) | Self::Cue(_) | Self::TimelinePlay | Self::TimelineStop | Self::LaserCut)
    }

    /// Whether it is on or off, nothing between (the blackout, the
    /// video): not faded, so a fader is not picked up for it.
    #[must_use]
    pub const fn is_switch(&self) -> bool {
        matches!(self, Self::Blackout | Self::Video)
    }

    /// Whether what it names exists in `show` (imported assignments may
    /// name a scene or surface of another show).
    #[must_use]
    pub fn exists(&self, show: &Show) -> bool {
        match self {
            Self::Setting(setting) => setting_exists(show, *setting),
            Self::Attribute { fixtures, .. } => !fixtures.is_empty() && fixtures.iter().all(|f| *f < show.elements.len()),
            Self::Master | Self::Blackout | Self::Go | Self::Tap | Self::Video | Self::TimelinePlay | Self::TimelineStop | Self::LaserCut => true,
            Self::Scene(index) | Self::SceneFade(index) => *index < show.scenes.len(),
            Self::Cue(index) => *index < show.cues.len(),
        }
    }

    /// Its value from 0 to 1 as it is out now, for a target that has one
    /// (scenes, cues, Go and Tap are moments, the rest is).
    #[must_use]
    pub fn unit(&self, show: &Show) -> Option<f32> {
        match self {
            Self::Setting(setting) => number(show, *setting),
            Self::Attribute { attribute, fixtures } => fixtures.first().map(|f| show.attr(*f, *attribute)),
            Self::Master => Some(show.master),
            Self::Blackout => Some(f32::from(u8::from(show.blackout))),
            Self::Video => Some(f32::from(u8::from(show.video_on))),
            Self::SceneFade(index) => show.scenes.get(*index).map(|s| (s.fade / MAX_FADE).clamp(0.0, 1.0)),
            Self::Go | Self::Tap | Self::Scene(_) | Self::Cue(_) | Self::TimelinePlay | Self::TimelineStop | Self::LaserCut => None,
        }
    }

    /// Its value from 0 to 1 before tempo effects move it: what a fader
    /// must pass to pick it up, and an encoder steps from. The value set
    /// by the same tick's previous message is seen at once.
    #[must_use]
    pub fn base(&self, show: &Show) -> Option<f32> {
        match self {
            Self::Setting(setting) => show.base_number(*setting),
            Self::Attribute { attribute, fixtures } => fixtures.first().and_then(|first| show.base_number(attr_setting(*first, *attribute))),
            other => other.unit(show),
        }
    }

    /// Sets its value (0 to 1), as a control's position or an encoder's
    /// step does. Nothing for a target that only fires.
    pub fn set_unit(&self, show: &mut Show, unit: f32) {
        let unit = if unit.is_finite() { unit.clamp(0.0, 1.0) } else { return };
        match self {
            Self::Setting(setting) => show.set_from_controller(*setting, Value::Number(unit)),
            Self::Attribute { attribute, fixtures } => {
                for fixture in fixtures {
                    show.set_from_controller(attr_setting(*fixture, *attribute), Value::Number(unit));
                }
            }
            Self::Master => show.master = unit,
            Self::Blackout => show.blackout = unit >= 0.5,
            Self::Video => show.video_on = unit >= 0.5,
            Self::SceneFade(index) => show.set_fade_from_controller(*index, unit * MAX_FADE),
            Self::Go | Self::Tap | Self::Scene(_) | Self::Cue(_) | Self::TimelinePlay | Self::TimelineStop | Self::LaserCut => {}
        }
    }

    /// Whether it counts as on: a number at half or more (before tempo
    /// effects, so a light in the middle of a sine does not flicker), a
    /// switch on.
    #[must_use]
    pub fn is_on(&self, show: &Show) -> bool {
        self.base(show).is_some_and(|unit| unit >= 0.5)
    }

    /// Fires a moment at `at` (the show's seconds): launches the scene,
    /// starts or stops the cue, Go, Tap, cuts the lasers. Nothing for a
    /// target that stays.
    pub fn fire(&self, show: &mut Show, at: f64) {
        match self {
            Self::Scene(index) => show.launch_scene(*index),
            Self::Cue(index) => {
                // Une cue tenue se lance a l'appui ; elle ne bascule pas.
                if show.cues.get(*index).is_some_and(|cue| cue.trigger == TriggerMode::Held) {
                    show.start_cue(*index);
                } else {
                    show.toggle_cue(*index);
                }
            }
            Self::Go if !show.scenes.is_empty() => show.go(),
            Self::Tap => show.tap(at),
            Self::TimelinePlay => show.play_or_pause(),
            Self::TimelineStop => show.stop_timeline(),
            Self::LaserCut => show.cut_lasers(),
            _ => {}
        }
    }

    /// What its button or pad shows, as the show is now.
    #[must_use]
    pub fn led(&self, show: &Show) -> Led {
        match self {
            Self::Scene(index) => {
                if *index >= show.scenes.len() {
                    Led::Off
                } else if show.current_scene == Some(*index) {
                    if show.fading() { Led::Fading } else { Led::Running }
                } else {
                    Led::Available
                }
            }
            Self::Cue(index) => {
                if *index >= show.cues.len() {
                    Led::Off
                } else if show.cue_running(*index) {
                    Led::Running
                } else {
                    Led::Available
                }
            }
            Self::Go => match (show.scenes.is_empty(), show.fading()) {
                (true, _) => Led::Off,
                (false, true) => Led::Fading,
                (false, false) => Led::Available,
            },
            Self::TimelinePlay => match show.running_timeline() {
                Some(running) if running.plays() => Led::Running,
                _ if show.timelines.is_empty() => Led::Off,
                _ => Led::Available,
            },
            Self::TimelineStop => {
                if show.running_timeline().is_some() { Led::Available } else { Led::Off }
            }
            Self::Tap => {
                if show.beat_clock.rem_euclid(1.0) < TAP_LIGHT { Led::On } else { Led::Off }
            }
            // Lit while the lasers may shine: what a press would cut.
            Self::LaserCut => {
                if show.has_laser() && show.laser_on { Led::On } else { Led::Off }
            }
            _ => {
                if self.is_on(show) { Led::On } else { Led::Off }
            }
        }
    }
}

/// The number a setting has now (0 to 1); `None` for settings that are
/// not one number (a colour, a media, a switch…).
fn number(show: &Show, setting: Setting) -> Option<f32> {
    match show.current_value(setting) {
        Value::Number(value) => Some(value),
        Value::Flag(on) => Some(f32::from(u8::from(on))),
        _ => None,
    }
}

/// Whether a setting names something of the show: its surface, its
/// fixture, its media.
fn setting_exists(show: &Show, setting: Setting) -> bool {
    use crate::model::{fixture_of, surface_of};
    if let Some(surface) = surface_of(setting) {
        return surface < show.surfaces.len();
    }
    if let Some(fixture) = fixture_of(setting) {
        return fixture < show.elements.len();
    }
    match setting {
        Setting::MediaParam(media, _) | Setting::MediaParamFx(media, _) => media < show.library.len(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn show() -> Show {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        show.update(0.0);
        show
    }

    #[test]
    fn keys_do_not_change_when_things_are_renamed() {
        assert_eq!(MidiTarget::of(Setting::SurfaceOpacity(2)).key, "SurfaceOpacity(2)");
        assert_eq!(MidiTarget::attribute(Attribute::Pan, vec![0, 1, 2], "").key, "Pan:[0, 1, 2]");
        assert_eq!(MidiTarget::scene(3).key, "scene:3");
        assert_eq!(MidiTarget::scene(3).with(Drives::Scene(2)).key, "scene:2");
        assert_eq!(MidiTarget::master().with(Drives::Master).key, "master");
    }

    #[test]
    fn a_setting_counts_as_set_by_hand_and_is_read_back() {
        let mut show = show();
        let target = MidiTarget::of(Setting::FixtureIntensity(0));
        target.drives.set_unit(&mut show, 0.75);
        show.update(0.02);
        assert_eq!(target.drives.unit(&show).map(|v| (v * 100.0).round()), Some(75.0));
        assert!(show.held_by_hand(Setting::FixtureIntensity(0)));
        target.drives.set_unit(&mut show, f32::NAN);
        show.update(0.04);
        assert_eq!(target.drives.unit(&show).map(|v| (v * 100.0).round()), Some(75.0), "not a number changes nothing");
    }

    #[test]
    fn an_attribute_of_several_fixtures_sets_each_of_them() {
        let mut show = show();
        let target = MidiTarget::attribute(Attribute::Dimmer, vec![0, 1], "Face");
        target.drives.set_unit(&mut show, 0.5);
        show.update(0.02);
        assert_eq!(show.output.number(Setting::FixtureIntensity(1), 0.0), 0.5);
        assert_eq!(target.drives.unit(&show), Some(0.5), "the first fixture's value is shown");
    }

    fn empty() -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.update(0.0);
        show
    }

    #[test]
    fn moments_fire_and_switches_switch() {
        let mut show = empty();
        let video = MidiTarget::video();
        assert!(!video.drives.is_on(&show));
        video.drives.set_unit(&mut show, 1.0);
        assert!(show.video_on && video.drives.is_on(&show));
        MidiTarget::go().drives.fire(&mut show, 0.0);
        assert_eq!(show.current_scene, None, "no scene, nothing to go to");
        show.store_scene();
        show.store_scene();
        MidiTarget::go().drives.fire(&mut show, 0.0);
        assert!(show.current_scene.is_some());
        MidiTarget::cue(0).drives.fire(&mut show, 0.0);
        show.new_cue_from_selection();
        MidiTarget::cue(0).drives.fire(&mut show, 0.0);
        assert!(show.cue_running(0));
        assert!(Drives::Tap.fires() && !Drives::Master.fires() && Drives::Blackout.is_switch());
    }

    #[test]
    fn leds_say_what_can_be_played_and_what_plays() {
        let mut show = empty();
        show.store_scene();
        show.update(1.0);
        let scene = MidiTarget::scene(0);
        assert_eq!(scene.drives.led(&show), Led::Running);
        assert_eq!(MidiTarget::scene(99).drives.led(&show), Led::Off);
        show.scenes[0].fade = 5.0;
        show.launch_scene(0);
        show.update(1.1);
        assert_eq!(scene.drives.led(&show), Led::Fading);
        assert_eq!(MidiTarget::master().drives.led(&show), Led::On);
        show.master = 0.1;
        assert_eq!(MidiTarget::master().drives.led(&show), Led::Off);
        show.blackout = true;
        assert_eq!(MidiTarget::blackout().drives.led(&show), Led::On);
    }

    #[test]
    fn older_shows_targets_are_understood() {
        let setting = Setting::FixtureIntensity(0);
        let kept = MidiTarget::migrated("FixtureIntensity(0)", "Intensité", Some(setting)).unwrap();
        assert_eq!(kept.drives, Drives::Setting(setting));
        let mixed = MidiTarget::migrated("Pan:[0, 3, 12]", "Spots · pan", None).unwrap();
        assert_eq!(mixed.drives, Drives::Attribute { attribute: Attribute::Pan, fixtures: vec![0, 3, 12] });
        assert_eq!(MidiTarget::migrated("master", "Master", None).unwrap().drives, Drives::Master);
        assert!(MidiTarget::migrated("inconnu", "", None).is_none());
        assert!(MidiTarget::migrated("Nope:[0]", "", None).is_none());
        assert!(MidiTarget::migrated("Pan:[0, x]", "", None).is_none());
    }

    #[test]
    fn what_no_longer_exists_is_known() {
        let show = show();
        assert!(MidiTarget::of(Setting::SurfaceOpacity(0)).drives.exists(&show));
        assert!(!MidiTarget::of(Setting::SurfaceOpacity(99)).drives.exists(&show));
        assert!(!MidiTarget::scene(99).drives.exists(&show));
        assert!(!MidiTarget::attribute(Attribute::Pan, vec![0, 999], "").drives.exists(&show));
        assert!(MidiTarget::blackout().drives.exists(&show));
    }
}
