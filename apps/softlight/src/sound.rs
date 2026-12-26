//! The videos' sound and the big timelines' songs: `Sound`, owned by `DesignApp`, between the show and
//! the speaker (`sl_audio::Speaker`, threads of its own).
//!
//! `follow` runs at the end of every tick, right after the show was played
//! (`tick.rs`, `DesignApp::prepare_frame`), so the sound goes on with the
//! window hidden. It says what is to be heard: for each video sent to the
//! outputs, where its playhead is and how loud (`voices`). No video is
//! heard:
//! - while « Son » is off: a preference of this computer, off until the
//!   user switches it on, so a show from before plays as it did;
//! - while « Vidéo » is off, as it is at launch and whenever a show is
//!   opened;
//! - from a video not at its normal speed, or there and back;
//! - from a video that stands still, its big timeline paused;
//! - from a surface hidden or see-through: its opacity counts too.
//!
//! The same file on several surfaces is heard once, where it is loudest.
//! The blackout cuts the light and the pictures, not the sound.
//!
//! The song of the big timeline in place is heard while it plays, whatever
//! « Son » and « Vidéo » say: it is the timeline's clock. The general
//! volume and the output are the same.
//!
//! The menu of the top bar (`sound_menu.rs`) switches it, chooses the
//! output and the general volume, and shows what the speaker says.

use std::path::Path;
use std::time::Instant;

use sl_audio::{FileSound, Said, Speaker, Voice, Wanted};
use sl_video::Mode;

use crate::layers::surface_visible;
use crate::model::Show;
use crate::state::{Setting, VideoKey};
use crate::video_play::Viewer;

/// How far from its normal speed a video still has its sound: what a
/// tempo close to the video's own asks, which nobody hears.
const NORMAL_SPEED: f64 = 0.002;
/// Below this volume, nothing is worth decoding.
const SILENT: f32 = 0.001;
/// The song's number among the voices; the videos count from 1.
const SONG: u64 = u64::MAX;

/// What the user chose for this computer (`preferences.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub on: bool,
    /// The output, by the system's name; `None`: its default.
    pub device: Option<String>,
    /// The general volume, 0 to 100.
    pub volume: u8,
}

impl Default for Choice {
    fn default() -> Self {
        Self { on: false, device: None, volume: 100 }
    }
}

/// The sound's state (see the module's header).
#[derive(Debug, Default)]
pub struct Sound {
    /// Started the first time the sound is switched on.
    speaker: Option<Speaker>,
    choice: Choice,
    /// Why there is no speaker, in French.
    failed: Option<String>,
    /// The speaker was last told that nothing is to be heard.
    quiet: bool,
}

impl Sound {
    /// The sound as this computer's preferences want it.
    #[must_use]
    pub fn start(choice: Choice) -> Self {
        let mut sound = Self::default();
        sound.choose(choice);
        sound
    }

    #[must_use]
    pub const fn choice(&self) -> &Choice {
        &self.choice
    }

    /// Changes the switch, the output or the volume.
    pub fn choose(&mut self, choice: Choice) {
        self.choice = choice;
        self.failed = None;
        if self.choice.on {
            self.begin();
        }
    }

    /// Starts the speaker, once.
    fn begin(&mut self) {
        if self.speaker.is_some() || self.failed.is_some() {
            return;
        }
        match Speaker::start(crate::assets::ffmpeg().map(Path::to_path_buf)) {
            Ok(speaker) => self.speaker = Some(speaker),
            Err(e) => self.failed = Some(format!("son impossible à démarrer ({e})")),
        }
    }

    /// Says what is to be heard of `show`, just played for the instant
    /// `at`. Never waits.
    pub fn follow(&mut self, show: &Show, at: Instant) {
        let volume = f32::from(self.choice.volume) / 100.0;
        let song = song(show, volume);
        if song.is_some() {
            self.begin();
        }
        let Some(speaker) = &self.speaker else { return };
        let videos = if self.choice.on && show.video_on { voices(show, volume) } else { Vec::new() };
        // The song first: were there too many sounds, a video goes.
        let voices: Vec<Voice> = song.into_iter().chain(videos).collect();
        if voices.is_empty() && self.quiet {
            return;
        }
        self.quiet = voices.is_empty();
        speaker.play(Wanted { device: self.choice.device.clone(), voices }, at);
    }

    /// What the speaker is doing, and why there is no sound if there
    /// should be.
    #[must_use]
    pub fn said(&self) -> Said {
        let said = self.speaker.as_ref().map(Speaker::said).unwrap_or_default();
        Said { trouble: self.failed.clone().or(said.trouble), ..said }
    }

    /// Why the song in place is not heard, if it should be.
    #[must_use]
    pub fn song_trouble(&self, show: &Show) -> Option<String> {
        let (song, ..) = show.song_heard()?;
        let said = self.said();
        said.trouble.or_else(|| match said.files.get(&song.path) {
            Some(FileSound::Unreadable(why)) => Some(why.clone()),
            Some(FileSound::None) => Some("pas de son dans ce fichier".to_owned()),
            Some(FileSound::Playing) | None => None,
        })
    }

    /// Asks for this computer's outputs; they come in a moment (`said`).
    pub fn list_devices(&mut self) {
        self.begin();
        if let Some(speaker) = &self.speaker {
            speaker.list_devices();
        }
    }
}

/// The song of the big timeline in place.
fn song(show: &Show, volume: f32) -> Option<Voice> {
    let (song, own, position, looped) = show.song_heard()?;
    // Silent, it still plays: its volume may come back.
    Some(Voice { id: SONG, path: song.path.clone(), start: 0.0, end: song.seconds, looped, position, gain: volume * loudness(own) })
}

/// The sounds of the videos on the surfaces, the loudest first, one per
/// file, at `volume` in all.
fn voices(show: &Show, volume: f32) -> Vec<Voice> {
    let mut voices: Vec<Voice> = Vec::new();
    for surface in 0..show.surfaces.len() {
        let Some(voice) = voice(show, surface, volume) else { continue };
        match voices.iter_mut().find(|v| v.path == voice.path) {
            Some(known) if known.gain < voice.gain => *known = voice,
            Some(_) => {}
            None => voices.push(voice),
        }
    }
    voices.sort_by(|a, b| b.gain.total_cmp(&a.gain));
    voices
}

/// The sound of the video a surface shows, if it is heard.
fn voice(show: &Show, surface: usize, volume: f32) -> Option<Voice> {
    let showing = show.videos.showing(Viewer::Surface(surface))?;
    let want = showing.want;
    let normal = want.mode != Mode::PingPong && (want.rate - 1.0).abs() < NORMAL_SPEED;
    if !normal || showing.still || want.head.ended(want.span, want.mode) || !surface_visible(show, surface) {
        return None;
    }
    let media = show.output.media(Setting::SurfaceMedia(surface))?;
    // Before tempo effects: a picture that beats must not chop its sound.
    let opacity = show.base_number(Setting::SurfaceOpacity(surface)).unwrap_or(1.0);
    let gain = volume * opacity.clamp(0.0, 1.0) * loudness(show.surface_video(surface, media, VideoKey::Volume));
    (gain > SILENT).then(|| Voice {
        id: showing.head.number(),
        path: showing.path.to_path_buf(),
        start: want.span.start(),
        end: want.span.end(),
        looped: want.mode == Mode::Loop,
        position: want.head.time,
        gain,
    })
}

/// What a volume slider at `unit` multiplies a sound by: the ear hears
/// half as loud around the middle, as on a mixing desk.
fn loudness(unit: f32) -> f32 {
    let unit = if unit.is_finite() { unit.clamp(0.0, 1.0) } else { 0.0 };
    unit * unit
}

/// Whether the video of a surface is mute because of how it plays, as the
/// inspector says it.
#[must_use]
pub fn mute_by_playback(show: &Show, viewer: Viewer) -> bool {
    show.videos.showing(viewer).is_some_and(|s| s.want.mode == Mode::PingPong || (s.want.rate - 1.0).abs() >= NORMAL_SPEED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Value;
    use crate::surfaces::{Shape, Surface};
    use crate::video_settings::{unit_of_choice, unit_of_speed};
    use egui::Pos2;

    /// Two surfaces on the video "un" (ten seconds), which is also in the
    /// library as "deux", unused.
    fn show() -> (Show, usize, usize) {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let quad = Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(4.0, 0.0), Pos2::new(4.0, 3.0), Pos2::new(0.0, 3.0)]);
        show.add_surface(Surface::new("Mur", quad.clone()));
        show.add_surface(Surface::new("Sol", quad));
        for name in ["un.mov", "deux.mov"] {
            show.library.push(crate::media::from_file(Path::new(name)).unwrap());
            let clip = sl_video::ClipInfo {
                reader: sl_video::Reader::Hap,
                codec: "HAP".to_owned(),
                size: (64, 48),
                duration: Some(10.0),
                frames: Some(250),
                rate: sl_video::Rate::USUAL,
                missing_frames: 0,
                edit_list_ignored: false,
                alpha: false,
                rgba: false,
            };
            show.videos.note_clip(Path::new(name), clip);
        }
        let (one, two) = (show.library.len() - 2, show.library.len() - 1);
        show.set_surface_media(0, one);
        show.set_surface_media(1, one);
        show.video_on = true;
        show.update(0.0);
        show.update(2.0);
        (show, one, two)
    }

    fn set(show: &mut Show, setting: Setting, value: f32) {
        show.live.set(setting, Value::Number(value));
        show.update(show.now);
    }

    #[test]
    fn a_video_on_two_surfaces_is_heard_once_where_its_playhead_is() {
        let (mut show, _, two) = show();
        let heard = voices(&show, 1.0);
        assert_eq!(heard.len(), 1, "no echo");
        assert!((heard[0].position - 2.0).abs() < 1e-6 && heard[0].looped);
        assert_eq!((heard[0].start, heard[0].end, heard[0].gain), (0.0, 10.0, 1.0));
        show.set_surface_media(1, two);
        show.update(3.0);
        assert_eq!(voices(&show, 1.0).len(), 2, "another video, another sound");
    }

    #[test]
    fn the_loudest_surface_of_a_video_is_the_one_heard() {
        let (mut show, _, _) = show();
        set(&mut show, Setting::SurfaceVideo(0, VideoKey::Volume), 0.5);
        assert_eq!(voices(&show, 1.0)[0].gain, 1.0, "the other surface");
        set(&mut show, Setting::SurfaceVideo(1, VideoKey::Volume), 0.0);
        assert_eq!(voices(&show, 1.0)[0].gain, 0.25);
        assert_eq!(voices(&show, 0.5)[0].gain, 0.125, "the general volume");
        assert!(voices(&show, 0.0).is_empty());
    }

    #[test]
    fn a_media_s_volume_counts_for_every_surface_without_its_own() {
        let (mut show, one, _) = show();
        set(&mut show, Setting::MediaVideo(one, VideoKey::Volume), 0.0);
        assert!(voices(&show, 1.0).is_empty());
        set(&mut show, Setting::SurfaceVideo(1, VideoKey::Volume), 1.0);
        assert_eq!(voices(&show, 1.0).len(), 1);
    }

    #[test]
    fn a_surface_hidden_or_see_through_is_not_heard() {
        let (mut show, _, two) = show();
        show.set_surface_media(1, two);
        set(&mut show, Setting::SurfaceOpacity(0), 0.0);
        assert_eq!(voices(&show, 1.0).len(), 1);
        show.live.set(Setting::SurfaceVisible(1), Value::Flag(false));
        show.update(show.now);
        assert!(voices(&show, 1.0).is_empty());
    }

    #[test]
    fn another_speed_and_there_and_back_are_mute() {
        for (key, unit) in [(VideoKey::Speed, unit_of_speed(0.5)), (VideoKey::Speed, 0.0), (VideoKey::Mode, unit_of_choice(2, 3))] {
            let (mut show, one, _) = show();
            set(&mut show, Setting::MediaVideo(one, key), unit);
            show.update(2.1);
            assert!(voices(&show, 1.0).is_empty(), "{key:?}");
            assert!(mute_by_playback(&show, Viewer::Surface(0)));
        }
    }

    #[test]
    fn a_video_played_once_is_silent_once_over() {
        let (mut show, one, _) = show();
        set(&mut show, Setting::MediaVideo(one, VideoKey::Mode), unit_of_choice(1, 3));
        show.update(5.0);
        assert!(!voices(&show, 1.0)[0].looped);
        show.update(30.0);
        assert!(voices(&show, 1.0).is_empty());
    }

    #[test]
    fn a_video_standing_still_is_silent() {
        let (mut show, _, _) = show();
        show.videos.hold([0, 1].map(Viewer::Surface).into());
        assert!(voices(&show, 1.0).is_empty());
        show.videos.hold([0].map(Viewer::Surface).into());
        assert_eq!(voices(&show, 1.0).len(), 1, "the other surface still plays it");
    }

    #[test]
    fn a_song_is_heard_where_its_timeline_is_while_it_plays() {
        let (mut show, _, _) = show();
        show.new_timeline();
        show.timelines[0].set_song(crate::show_timeline::Song { path: "tube.mp3".into(), seconds: 60.0 }, 120.0);
        assert!(song(&show, 1.0).is_none());
        show.start_timeline(0, 5.0);
        show.update(10.0);
        show.update(12.0);
        let heard = song(&show, 0.5).unwrap();
        assert!((heard.position - 7.0).abs() < 1e-6);
        assert_eq!((heard.start, heard.end, heard.gain, heard.looped), (0.0, 60.0, 0.5, false));
        show.toggle_timeline(0);
        assert!(song(&show, 1.0).is_none(), "paused");
        show.toggle_timeline(0);
        show.timelines[0].at_end = crate::show_timeline::AtEnd::Loop;
        show.update(13.0);
        assert!(song(&show, 1.0).unwrap().looped, "as long as its timeline: no gap");
        show.timelines[0].length = 100.0;
        show.seek_timeline(80.0);
        show.update(14.0);
        assert!(song(&show, 1.0).is_none(), "over before its timeline");
    }

    #[test]
    fn off_nothing_is_started() {
        let (show, _, _) = show();
        let mut sound = Sound::start(Choice::default());
        sound.follow(&show, Instant::now());
        assert!(sound.speaker.is_none() && sound.said() == Said::default());
    }
}
