//! The playback settings of a video: speed, mode, in and out points, held
//! to the tempo, what happens at its end and when a scene brings it. Each
//! is one number from 0 to 1 in the show's state, like a material's
//! settings: a default on the media (`Setting::MediaVideo`), another value
//! on one surface (`Setting::SurfaceVideo`), so scenes store them,
//! timelines animate them and MIDI drives them like everything else. Here
//! is what each number means, its name, and its value when nothing sets it
//! (a loop of the whole video at its own speed, as videos always played).
//!
//! Pure tables and conversions. Read by `Show::update` at every tick
//! (`model/video.rs`) and by the inspector's rows (`inspector_video.rs`).

use sl_video::{MAX_SPEED, Mode, Pace};

/// One playback setting of a video. Saved by name in the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum VideoKey {
    /// 0 to 400 % of the video's own speed.
    Speed,
    /// Loop, once, there and back (`MODES`).
    Mode,
    /// Where it starts, as a share of its length.
    In,
    /// Where it ends, as a share of its length.
    Out,
    /// Whether the part that plays lasts a number of beats.
    TempoSync,
    /// That number of beats (`MAX_BEATS` at most).
    Beats,
    /// What a video played once leaves at its end (`ENDS`).
    End,
    /// Where a launched scene or cue finds it (`STARTS`).
    Start,
    /// How loud its sound is (`sound.rs`).
    Volume,
}

/// The modes, in the order of `VideoKey::Mode`'s number.
pub const MODES: [(Mode, &str); 3] = [(Mode::Loop, "Boucle"), (Mode::Once, "Une fois"), (Mode::PingPong, "Aller-retour")];
/// What stays at the end of a video played once, in the order of
/// `VideoKey::End`'s number.
pub const ENDS: [&str; 2] = ["Garder la dernière image", "Noir"];
/// What a scene or a cue does with a video it brings, in the order of
/// `VideoKey::Start`'s number.
pub const STARTS: [&str; 2] = ["Repartir du point d'entrée", "Reprendre où elle en était"];
/// Most beats a part can be held to.
pub const MAX_BEATS: f32 = 64.0;
/// Beats a part is held to when nothing says.
const USUAL_BEATS: f32 = 16.0;
/// Number of a switch from which it is on.
const ON: f32 = 0.5;

impl VideoKey {
    /// Every setting, in the inspector's order.
    pub const ALL: [Self; 9] = [Self::Speed, Self::Mode, Self::In, Self::Out, Self::TempoSync, Self::Beats, Self::End, Self::Start, Self::Volume];

    /// The name the inspector shows.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Speed => "Vitesse",
            Self::Mode => "Lecture",
            Self::In => "Entrée",
            Self::Out => "Sortie",
            Self::TempoSync => "Caler sur le tempo",
            Self::Beats => "Durée (temps)",
            Self::End => "À la fin",
            Self::Start => "Au lancement",
            Self::Volume => "Volume du son",
        }
    }

    /// Its number when nothing sets it.
    #[must_use]
    pub fn default_unit(self) -> f32 {
        match self {
            Self::Speed => unit_of_speed(1.0),
            Self::Beats => unit_of_beats(USUAL_BEATS),
            Self::Out | Self::Volume => 1.0,
            Self::Mode | Self::In | Self::TempoSync | Self::End | Self::Start => 0.0,
        }
    }

    /// Whether it glides during a fade between two scenes. The others
    /// switch: a mode half-way between a loop and a ping-pong would be
    /// something else, a point that slides would make the picture search.
    #[must_use]
    pub const fn glides(self) -> bool {
        matches!(self, Self::Speed | Self::Volume)
    }

    /// Whether it changes at once at a key of a timeline, instead of
    /// gliding to it. (A point that glides there was asked for: a scrub.)
    #[must_use]
    pub const fn steps(self) -> bool {
        !matches!(self, Self::Speed | Self::In | Self::Out | Self::Volume)
    }

    /// Whether a tempo effect can move it.
    #[must_use]
    pub const fn takes_tempo_effect(self) -> bool {
        matches!(self, Self::Speed | Self::In | Self::Out | Self::Volume)
    }

    /// The names of its choices, for a setting that is one.
    #[must_use]
    pub fn choices(self) -> Option<&'static [&'static str]> {
        const MODE_NAMES: [&str; 3] = [MODES[0].1, MODES[1].1, MODES[2].1];
        const SWITCH: [&str; 2] = ["Non", "Oui"];
        match self {
            Self::Mode => Some(&MODE_NAMES),
            Self::End => Some(&ENDS),
            Self::Start => Some(&STARTS),
            Self::TempoSync => Some(&SWITCH),
            Self::Speed | Self::In | Self::Out | Self::Beats | Self::Volume => None,
        }
    }
}

/// The speed a number stands for, as a factor (0 to 4).
#[must_use]
pub fn speed_of(unit: f32) -> f64 {
    let unit = if unit.is_finite() { unit.clamp(0.0, 1.0) } else { VideoKey::Speed.default_unit() };
    f64::from(unit) * MAX_SPEED
}

/// The number of a speed.
#[must_use]
pub fn unit_of_speed(factor: f32) -> f32 {
    #[allow(clippy::cast_possible_truncation)] // 4
    let most = MAX_SPEED as f32;
    (factor / most).clamp(0.0, 1.0)
}

/// The whole number of beats a number stands for, 1 to `MAX_BEATS`.
#[must_use]
pub fn beats_of(unit: f32) -> f32 {
    let unit = if unit.is_finite() { unit.clamp(0.0, 1.0) } else { VideoKey::Beats.default_unit() };
    1.0 + (unit * (MAX_BEATS - 1.0)).round()
}

/// The number of a count of beats.
#[must_use]
pub fn unit_of_beats(beats: f32) -> f32 {
    ((beats - 1.0) / (MAX_BEATS - 1.0)).clamp(0.0, 1.0)
}

/// Which of `count` choices a number stands for: the first 0, the last 1,
/// the others evenly between.
#[must_use]
pub fn choice_of(unit: f32, count: usize) -> usize {
    let last = count.saturating_sub(1);
    let unit = if unit.is_finite() { unit.clamp(0.0, 1.0) } else { 0.0 };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // a short list
    let chosen = (unit * last as f32).round() as usize;
    chosen.min(last)
}

/// The number of choice `chosen` among `count`.
#[must_use]
pub fn unit_of_choice(chosen: usize, count: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)] // a short list
    let unit = if count > 1 { chosen as f32 / (count - 1) as f32 } else { 0.0 };
    unit.clamp(0.0, 1.0)
}

/// How a video plays: what two surfaces must share to stay on the same
/// instant of the same video.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Playback {
    /// Its speed, or the beats it is held to.
    pub pace: Pace,
    /// What happens at its out point.
    pub mode: Mode,
    /// The in point, as a share of the video's length.
    pub from: f64,
    /// The out point, as a share of the video's length.
    pub to: f64,
}

/// Every playback setting, as it is out now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoSettings {
    /// How it plays.
    pub playback: Playback,
    /// Black at the end of a video played once, instead of its last
    /// picture.
    pub black_end: bool,
    /// A launched scene or cue finds the video where it was, instead of
    /// starting it at its in point.
    pub resume: bool,
}

impl VideoSettings {
    /// The settings whose numbers `unit` gives.
    #[must_use]
    pub fn read(unit: impl Fn(VideoKey) -> f32) -> Self {
        let on = |key: VideoKey| unit(key) >= ON;
        let share = |key: VideoKey| {
            let share = unit(key);
            f64::from(if share.is_finite() { share.clamp(0.0, 1.0) } else { key.default_unit() })
        };
        let pace = if on(VideoKey::TempoSync) { Pace::Beats(f64::from(beats_of(unit(VideoKey::Beats)))) } else { Pace::Speed(speed_of(unit(VideoKey::Speed))) };
        let mode = MODES.get(choice_of(unit(VideoKey::Mode), MODES.len())).map_or(Mode::Loop, |(mode, _)| *mode);
        Self {
            playback: Playback { pace, mode, from: share(VideoKey::In), to: share(VideoKey::Out) },
            black_end: on(VideoKey::End),
            resume: on(VideoKey::Start),
        }
    }
}

impl Default for VideoSettings {
    /// As videos always played: a loop of the whole file at its own speed.
    fn default() -> Self {
        Self::read(VideoKey::default_unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_set_plays_as_videos_always_did() {
        let usual = VideoSettings::default();
        assert_eq!(usual.playback, Playback { pace: Pace::Speed(1.0), mode: Mode::Loop, from: 0.0, to: 1.0 });
        assert!(!usual.black_end && !usual.resume);
    }

    #[test]
    fn numbers_stand_for_speeds_beats_and_choices_and_back() {
        for factor in [0.0, 0.5, 1.0, 2.0, 4.0] {
            assert!((speed_of(unit_of_speed(factor)) - f64::from(factor)).abs() < 1e-6, "{factor}");
        }
        for beats in [1.0, 2.0, 4.0, 8.0, 16.0, 33.0, 64.0] {
            assert!((beats_of(unit_of_beats(beats)) - beats).abs() < 1e-6, "{beats}");
        }
        for count in [2, 3] {
            for chosen in 0..count {
                assert_eq!(choice_of(unit_of_choice(chosen, count), count), chosen);
            }
        }
        assert_eq!(choice_of(0.3, 3), 1, "a fader in the middle third");
        assert_eq!(choice_of(0.5, 0), 0);
    }

    #[test]
    fn settings_are_read_from_their_numbers() {
        let with = |changed: &[(VideoKey, f32)]| {
            VideoSettings::read(|key| changed.iter().find(|(k, _)| *k == key).map_or_else(|| key.default_unit(), |(_, v)| *v))
        };
        assert_eq!(with(&[(VideoKey::Mode, 1.0)]).playback.mode, Mode::PingPong);
        assert_eq!(with(&[(VideoKey::Mode, 0.5)]).playback.mode, Mode::Once);
        assert_eq!(with(&[(VideoKey::Speed, 0.5)]).playback.pace, Pace::Speed(2.0));
        let synced = with(&[(VideoKey::TempoSync, 1.0), (VideoKey::Beats, unit_of_beats(8.0)), (VideoKey::Speed, 0.9)]);
        assert_eq!(synced.playback.pace, Pace::Beats(8.0), "the tempo decides, not the speed");
        assert_eq!(with(&[(VideoKey::Beats, 0.0)]).playback.pace, Pace::Speed(1.0), "not held to the tempo");
        assert!(with(&[(VideoKey::End, 1.0)]).black_end);
        assert!(with(&[(VideoKey::Start, 1.0)]).resume);
        let part = with(&[(VideoKey::In, 0.25), (VideoKey::Out, 0.5)]).playback;
        assert_eq!((part.from, part.to), (0.25, 0.5));
    }

    #[test]
    fn numbers_of_a_damaged_file_are_put_within_bounds() {
        for wrong in [f32::NAN, f32::INFINITY, -3.0, 99.0] {
            let settings = VideoSettings::read(|_| wrong);
            let Playback { pace, from, to, .. } = settings.playback;
            assert!((0.0..=1.0).contains(&from) && (0.0..=1.0).contains(&to), "{wrong}");
            match pace {
                Pace::Speed(speed) => assert!((0.0..=4.0).contains(&speed)),
                Pace::Beats(beats) => assert!((1.0..=64.0).contains(&beats)),
            }
        }
    }

    #[test]
    fn every_choice_has_its_names_and_only_the_speed_and_the_volume_glide() {
        for key in VideoKey::ALL {
            assert!(!key.label().is_empty());
            assert_eq!(key.glides(), matches!(key, VideoKey::Speed | VideoKey::Volume));
            if let Some(names) = key.choices() {
                assert!(names.len() >= 2 && !key.takes_tempo_effect());
            }
        }
        assert_eq!(VideoKey::Mode.choices().map(<[&str]>::len), Some(MODES.len()));
    }

    #[test]
    fn keys_keep_their_names_in_show_files() {
        let names: Vec<String> = VideoKey::ALL.iter().map(|k| serde_json::to_string(k).unwrap()).collect();
        assert_eq!(names, ["\"Speed\"", "\"Mode\"", "\"In\"", "\"Out\"", "\"TempoSync\"", "\"Beats\"", "\"End\"", "\"Start\"", "\"Volume\""]);
    }
}
