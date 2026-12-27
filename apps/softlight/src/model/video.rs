//! Videos in the canvas show: their playback settings as they are out now,
//! who looks at which video (the surfaces, the inspector's preview), and
//! the tick of their playheads (`video_play`).
//!
//! `advance_videos` ends `Show::update`, at every tick, under the
//! application's lock; the scene and cue methods tell the playheads what
//! they bring; the panels and `layers` read the rest on the window's
//! thread.

use super::*;
use crate::media::Source;
use crate::state::VideoKey;
use sl_video::Want;

use crate::video_play::{Asked, Moment, Viewer};
use crate::video_settings::VideoSettings;

/// Most videos of the next scene made ready at once (`videos_to_ready`):
/// each keeps a player with a few pictures decoded ahead (for `ffmpeg`, a
/// process waiting with up to 96 MB of pictures).
const READY_AT_ONCE: usize = 4;

impl Show {
    /// The file of a library entry that is a video.
    #[must_use]
    pub fn video_file(&self, media: usize) -> Option<&Path> {
        let entry = self.library.get(media)?;
        match &entry.source {
            Source::File(path) if entry.category == Category::Video => Some(path),
            _ => None,
        }
    }

    /// The number of a media's playback setting as it is out now.
    #[must_use]
    pub fn media_video(&self, media: usize, key: VideoKey) -> f32 {
        self.output.number(Setting::MediaVideo(media, key), key.default_unit())
    }

    /// The number of a surface's playback setting as it is out now: the
    /// media's own, unless this surface sets another.
    #[must_use]
    pub fn surface_video(&self, surface: usize, media: usize, key: VideoKey) -> f32 {
        self.output.number(Setting::SurfaceVideo(surface, key), self.media_video(media, key))
    }

    /// How a video plays for a viewer.
    #[must_use]
    pub fn video_settings(&self, viewer: Viewer, media: usize) -> VideoSettings {
        VideoSettings::read(|key| match viewer {
            Viewer::Surface(surface) | Viewer::Trial(surface) => self.surface_video(surface, media, key),
            Viewer::Preview => self.media_video(media, key),
        })
    }

    /// The videos that will start on new playheads at their in point, each
    /// with where it starts (`VideoPlay::starting`), at most
    /// `READY_AT_ONCE`: first those of the scene just launched that are
    /// not on their surfaces yet (they come half-way through its fade),
    /// then those of the scene Go launches next. Their players are made
    /// ready ahead (`layers.rs`), so the first picture is there the moment
    /// they come. Read from the scenes as they are stored: a cue playing
    /// over one may change what comes, and a player made ready for nothing
    /// stops like any other nobody asks for.
    #[must_use]
    pub fn videos_to_ready(&self) -> Vec<(&Path, Want)> {
        let state_of = |index: Option<usize>| index.and_then(|i| self.scenes.get(i)).map(|scene| &scene.state);
        let mut coming: Vec<(&State, usize, usize)> = Vec::new();
        if let Some(state) = state_of(self.current_scene) {
            let launched = self.videos.awaited().filter(|(surface, media)| state.media(Setting::SurfaceMedia(*surface)) == Some(*media));
            coming.extend(launched.map(|(surface, media)| (state, surface, media)));
        }
        if let Some(state) = state_of(self.next_scene()) {
            coming.extend(self.videos_in(state).into_iter().map(|(surface, media)| (state, surface, media)));
        }
        let mut ready: Vec<(&Path, Want)> = Vec::new();
        for (state, surface, media) in coming {
            let Some(path) = self.video_file(media).filter(|_| self.surfaces.get(surface).is_some_and(|s| !s.mask)) else { continue };
            let settings = VideoSettings::read(|key| state.number(Setting::SurfaceVideo(surface, key), state.number(Setting::MediaVideo(media, key), key.default_unit())));
            let Some(want) = self.videos.starting(Viewer::Surface(surface), media, path, &settings) else { continue };
            // Two surfaces that play it alike share a playhead, so a player.
            if !ready.iter().any(|(p, w)| *p == path && w.span == want.span) && ready.len() < READY_AT_ONCE {
                ready.push((path, want));
            }
        }
        ready
    }

    /// The videos a state puts on surfaces: (surface, library entry).
    pub(super) fn videos_in(&self, state: &State) -> Vec<(usize, usize)> {
        let video = |surface: usize| state.media(Setting::SurfaceMedia(surface)).filter(|m| self.video_file(*m).is_some());
        (0..self.surfaces.len()).filter_map(|s| video(s).map(|media| (s, media))).collect()
    }

    /// Every video somebody looks at now.
    fn videos_asked(&self) -> Vec<Asked<'_>> {
        let on_surfaces = (0..self.surfaces.len()).filter(|s| !self.surfaces[*s].mask).filter_map(|s| {
            let media = self.output.media(Setting::SurfaceMedia(s))?;
            Some((Viewer::Surface(s), media))
        });
        let in_preview = match self.focus {
            Focus::Media(media) => Some((Viewer::Preview, media)),
            _ => None,
        };
        // After the surfaces: a trial joins them, never the other way round.
        let tried = self.tried().into_iter().filter_map(|(surface, media)| Some((Viewer::Trial(surface), media?)));
        on_surfaces
            .chain(in_preview)
            .chain(tried)
            .filter_map(|(viewer, media)| {
                let path = self.video_file(media)?;
                Some(Asked { viewer, media, path, settings: self.video_settings(viewer, media) })
            })
            .collect()
    }

    /// The playheads move on to now, for the output just computed.
    pub(super) fn advance_videos(&mut self) {
        let mut videos = std::mem::take(&mut self.videos);
        let moment = Moment { now: self.now, beat: self.beat_clock, bpm: f64::from(self.bpm), limit: self.render_quality.size() };
        videos.tick(moment, &self.videos_asked());
        self.videos = videos;
    }

    /// Puts the video of a surface (or of the preview) back to its in
    /// point, and every surface that plays along with it.
    pub fn restart_video(&mut self, viewer: Viewer) {
        self.videos.restart(viewer);
    }
}

/// During a fade, puts back in `out` the playback settings of videos that
/// are not replaced by the scene coming in (`target`), or that it brings on
/// an empty surface: they change at once,
/// so a scene launched on the video already there starts it at its own in
/// point and speed mode. (The others switch half-way, with their media.)
pub(super) fn settings_of_videos_that_stay(out: &mut State, from: &State, target: &State) {
    let stays = |surface: usize| {
        let media = Setting::SurfaceMedia(surface);
        target.media(media).is_some() && from.media(media).is_none_or(|before| Some(before) == target.media(media))
    };
    let stays_somewhere = |media: usize| {
        target.iter().any(|(setting, value)| match setting {
            Setting::SurfaceMedia(surface) => *value == Value::Media(Some(media)) && stays(*surface),
            _ => false,
        })
    };
    for (setting, value) in target.iter() {
        let at_once = match setting {
            Setting::SurfaceVideo(surface, key) => !key.glides() && stays(*surface),
            Setting::MediaVideo(media, key) => !key.glides() && stays_somewhere(*media),
            _ => false,
        };
        if at_once {
            out.set(*setting, value.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video_settings::{unit_of_choice, unit_of_speed};

    /// A show with two surfaces and the videos "un" and "deux" (library
    /// entries), of ten seconds each. The first plays "un".
    fn show() -> (Show, usize, usize) {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let quad = crate::surfaces::Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(4.0, 0.0), Pos2::new(4.0, 3.0), Pos2::new(0.0, 3.0)]);
        show.add_surface(Surface::new("Mur", quad.clone()));
        show.add_surface(Surface::new("Sol", quad));
        for name in ["un.mov", "deux.mov"] {
            show.library.push(media::from_file(Path::new(name)).unwrap());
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
        show.update(0.0);
        (show, one, two)
    }

    fn time(show: &Show, surface: usize) -> f64 {
        show.videos.showing(Viewer::Surface(surface)).unwrap().want.head.time
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} instead of {b}");
    }

    #[test]
    fn the_videos_of_the_next_scene_are_made_ready_at_their_in_point() {
        let (mut show, one, two) = show();
        show.set_surface_media(1, one);
        show.store_scene();
        show.set_surface_media(1, two);
        show.store_scene();
        show.launch_scene(0);
        show.update(10.0);
        // The next scene plays « un » on as it is, and brings « deux ».
        let ready = show.videos_to_ready();
        assert_eq!(ready.len(), 1, "{ready:?}");
        assert_eq!(ready[0].0, Path::new("deux.mov"));
        close(ready[0].1.head.time, 0.0);
        // Its fade puts « deux » in place of « un » half-way: made ready
        // meanwhile. Once there, the next scene brings nothing new.
        let path_on = |show: &Show| show.videos.showing(Viewer::Surface(1)).map(|s| s.path.to_path_buf());
        show.go();
        show.update(10.1);
        assert_eq!(path_on(&show).as_deref(), Some(Path::new("un.mov")), "not there yet");
        let ready = show.videos_to_ready();
        assert_eq!(ready.len(), 1, "{ready:?}");
        assert_eq!(ready[0].0, Path::new("deux.mov"));
        show.update(12.0);
        assert_eq!(path_on(&show).as_deref(), Some(Path::new("deux.mov")));
        assert!(show.videos_to_ready().is_empty(), "{:?}", show.videos_to_ready());
        show.surfaces[1].mask = true;
        show.launch_scene(0);
        show.update(20.0);
        assert!(show.videos_to_ready().is_empty(), "a mask plays nothing");
    }

    #[test]
    fn the_show_s_tick_moves_its_videos() {
        let (mut show, _, _) = show();
        show.update(2.0);
        close(time(&show, 0), 2.0);
        assert!(show.videos.showing(Viewer::Surface(1)).is_none());
        // Hidden or not, with or without pictures: time goes on.
        show.live.set(Setting::SurfaceVisible(0), Value::Flag(false));
        show.update(3.0);
        close(time(&show, 0), 3.0);
        show.surfaces[0].mask = true;
        show.update(4.0);
        assert!(show.videos.showing(Viewer::Surface(0)).is_none(), "a mask plays nothing");
    }

    #[test]
    fn a_tap_on_the_tempo_neither_jumps_nor_freezes_a_video_held_to_it() {
        let (mut show, one, _) = show();
        show.bpm = 120.0;
        // A MIDI clock sets the tempo: a tap only puts the bar line.
        show.tempo.clock_followed = true;
        // Ten seconds in twenty beats: at 120 BPM, as fast as it is.
        show.live.set(Setting::MediaVideo(one, VideoKey::TempoSync), Value::Number(1.0));
        show.live.set(Setting::MediaVideo(one, VideoKey::Beats), Value::Number(crate::video_settings::unit_of_beats(20.0)));
        show.update(0.5);
        show.update(3.3); // 6.6 beats since 0: the bar line moves 1.4 on.
        let before = time(&show, 0);
        show.tap(3.3);
        show.update(3.4);
        close(time(&show, 0), before + 0.1);
        show.update(5.6); // 12.6 beats: the bar line moves 0.6 back.
        show.tap(5.6);
        show.update(6.1);
        close(time(&show, 0), before + 2.8);
    }

    #[test]
    fn a_surface_overrides_the_media_s_settings() {
        let (mut show, one, _) = show();
        show.set_surface_media(1, one);
        show.live.set(Setting::MediaVideo(one, VideoKey::Speed), Value::Number(unit_of_speed(2.0)));
        show.live.set(Setting::SurfaceVideo(1, VideoKey::Speed), Value::Number(unit_of_speed(0.5)));
        show.update(0.0);
        show.update(2.0);
        close(time(&show, 0), 4.0);
        close(time(&show, 1), 1.0);
        show.live.remove(Setting::SurfaceVideo(1, VideoKey::Speed));
        show.update(2.1);
        close(time(&show, 1), time(&show, 0));
    }

    #[test]
    fn a_launched_scene_starts_its_videos_and_one_that_resumes_goes_on() {
        let (mut show, one, two) = show();
        show.store_scene();
        show.scenes[0].fade = 0.0;
        show.update(5.0);
        show.launch_scene(0);
        show.update(6.0);
        close(time(&show, 0), 0.0);
        // Another scene, another video, then back, with « Reprendre ».
        show.live.set(Setting::MediaVideo(one, VideoKey::Start), Value::Number(unit_of_choice(1, 2)));
        show.update_scene();
        show.set_surface_media(0, two);
        show.store_scene();
        show.scenes[1].fade = 0.0;
        show.launch_scene(0);
        show.update(7.0);
        show.update(9.0);
        let before = time(&show, 0);
        show.launch_scene(1);
        show.update(10.0);
        close(time(&show, 0), 0.0);
        show.update(15.0);
        show.launch_scene(0);
        show.update(16.0);
        close(time(&show, 0), before + 1.0);
    }

    #[test]
    fn a_scene_that_fades_in_starts_its_own_video_when_it_appears() {
        let (mut show, _, two) = show();
        show.store_scene();
        show.set_surface_media(0, two);
        show.store_scene();
        show.scenes[1].fade = 2.0;
        show.launch_scene(0);
        show.update(10.0);
        show.launch_scene(1);
        show.update(10.5);
        assert_eq!(show.videos.showing(Viewer::Surface(0)).unwrap().path, Path::new("un.mov"), "the one before, half of the fade");
        show.update(11.1);
        close(time(&show, 0), 0.0);
        show.update(11.6);
        close(time(&show, 0), 0.5);
    }

    #[test]
    fn a_scene_on_the_video_already_there_starts_it_at_once_at_its_own_in_point() {
        let (mut show, _, _) = show();
        show.store_scene();
        show.live.set(Setting::SurfaceVideo(0, VideoKey::In), Value::Number(0.5));
        show.store_scene();
        show.scenes[0].fade = 0.0;
        show.scenes[1].fade = 4.0;
        show.launch_scene(0);
        show.update(1.0);
        show.update(3.0);
        show.launch_scene(1);
        show.update(3.1);
        close(time(&show, 0), 5.0);
        show.update(4.1);
        close(time(&show, 0), 6.0);
        // And back: no wait for half of the fade either.
        show.scenes[0].fade = 4.0;
        show.launch_scene(0);
        show.update(4.2);
        close(time(&show, 0), 0.0);
        show.update(5.2);
        close(time(&show, 0), 1.0);
    }

    #[test]
    fn a_cue_starts_its_video_and_the_scene_s_comes_back_where_it_was() {
        let (mut show, _, two) = show();
        show.focus = Focus::Surface(0);
        show.new_cue_from_selection();
        show.cues[0].state = State::default();
        show.cues[0].state.set(Setting::SurfaceMedia(0), Value::Media(Some(two)));
        show.update(3.0);
        show.toggle_cue(0);
        show.update(4.0);
        assert_eq!(show.videos.showing(Viewer::Surface(0)).unwrap().path, Path::new("deux.mov"));
        close(time(&show, 0), 0.0);
        show.update(6.0);
        show.toggle_cue(0);
        show.update(6.5);
        close(time(&show, 0), 4.0);
    }

    #[test]
    fn deleting_or_moving_a_layer_does_not_start_the_others_videos_again() {
        let (mut show, one, two) = show();
        show.set_surface_media(1, two);
        show.update(0.0);
        show.update(4.0);
        show.swap_surfaces(0, 1);
        show.update(5.0);
        close(time(&show, 1), 5.0);
        show.delete_surface(0);
        show.update(6.0);
        close(time(&show, 0), 6.0);
        assert_eq!(show.output.media(Setting::SurfaceMedia(0)), Some(one));
    }

    #[test]
    fn the_preview_of_a_video_plays_with_the_media_s_settings() {
        let (mut show, one, _) = show();
        show.focus = Focus::Media(one);
        show.update(1.0);
        assert_eq!(show.videos.showing(Viewer::Preview), show.videos.showing(Viewer::Surface(0)));
        show.live.set(Setting::SurfaceVideo(0, VideoKey::Speed), Value::Number(0.0));
        show.update(2.0);
        show.update(3.0);
        close(time(&show, 0), 2.0);
        assert!(show.videos.showing(Viewer::Preview).is_some_and(|s| (s.want.head.time - 3.0).abs() < 1e-6));
        show.focus = Focus::Fixtures;
        show.update(4.0);
        assert!(show.videos.showing(Viewer::Preview).is_none());
    }

    #[test]
    fn playback_settings_are_stored_in_scenes_and_driven_like_the_others() {
        let (mut show, one, _) = show();
        let speed = Setting::SurfaceVideo(0, VideoKey::Speed);
        show.focus = Focus::Surface(0);
        assert!(show.animatable_settings().contains(&speed));
        assert_eq!(show.setting_label(speed), "Mur · vitesse");
        assert_eq!(show.setting_label(Setting::MediaVideo(one, VideoKey::Mode)), "un · lecture");
        assert_eq!(show.current_value(speed), Value::Number(unit_of_speed(1.0)), "from the media's default");
        show.live.set(Setting::MediaVideo(one, VideoKey::Speed), Value::Number(0.5));
        show.update(0.1);
        assert_eq!(show.current_value(speed), Value::Number(0.5));
        // A tempo effect moves it, a cue and a scene hold it.
        let fx = effect_setting(speed).unwrap();
        let swing = crate::fixtures::AttributeEffect { wave: crate::fixtures::Wave::Square, bars: 1.0, size: 1.0, phase: 0.0, adapt: true };
        show.live.set(fx, Value::Effect(swing));
        show.update(0.2);
        assert_ne!(show.output.number(speed, -1.0), 0.5);
        assert_eq!(effect_setting(Setting::SurfaceVideo(0, VideoKey::Mode)), None, "a choice does not swing");
        assert_eq!((surface_of(speed), surface_of(fx)), (Some(0), Some(0)));
        // A controller sets it by its key.
        let target = MidiTarget::of(speed);
        assert_eq!(target.key, "SurfaceVideo(0, Speed)");
        show.live.remove(fx);
        target.drives.set_unit(&mut show, 1.0);
        show.update(0.3);
        assert_eq!(target.drives.unit(&show), Some(1.0));
    }
}
