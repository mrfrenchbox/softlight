//! Tests of the playheads: who shares one, what starts one, what it is
//! held to. No file, no decoder.

use sl_video::{Pace, Rate, Reader};

use super::*;

/// A ten-second video, and another.
const CLIP: &str = "clip.mov";
const OTHER: &str = "autre.mov";
/// Two surfaces.
const A: Viewer = Viewer::Surface(0);
const B: Viewer = Viewer::Surface(1);

fn ten_seconds(reader: Reader) -> ClipInfo {
    ClipInfo {
        reader,
        codec: String::new(),
        size: (3840, 2160),
        duration: Some(10.0),
        frames: Some(600),
        rate: Rate { num: 60, den: 1 },
        missing_frames: 0,
        edit_list_ignored: false,
        alpha: false,
        rgba: false,
    }
}

/// Playheads whose files are known.
fn play() -> VideoPlay {
    let mut play = VideoPlay::default();
    play.note_clip(Path::new(CLIP), ten_seconds(Reader::Hap));
    play.note_clip(Path::new(OTHER), ten_seconds(Reader::Hap));
    play
}

fn moment(now: f64) -> Moment {
    // 120 BPM: two beats per second.
    Moment { now, beat: now * 2.0, bpm: 120.0, limit: (3840, 2160) }
}

/// A viewer of `path` (library entry 7 for `CLIP`, 8 for the other) with
/// these settings.
fn asks(viewer: Viewer, path: &'static str, settings: VideoSettings) -> Asked<'static> {
    Asked { viewer, media: if path == CLIP { 7 } else { 8 }, path: Path::new(path), settings }
}

fn usual(viewer: Viewer) -> Asked<'static> {
    asks(viewer, CLIP, VideoSettings::default())
}

fn with(change: impl FnOnce(&mut VideoSettings)) -> VideoSettings {
    let mut settings = VideoSettings::default();
    change(&mut settings);
    settings
}

fn at_speed(factor: f64) -> VideoSettings {
    with(|s| s.playback.pace = Pace::Speed(factor))
}

fn resuming() -> VideoSettings {
    with(|s| s.resume = true)
}

fn time(play: &VideoPlay, viewer: Viewer) -> f64 {
    play.showing(viewer).unwrap_or_else(|| panic!("{viewer:?} shows nothing")).want.head.time
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} instead of {b}");
}

#[test]
fn a_video_starts_at_its_in_point_and_goes_on_with_the_show() {
    let mut play = play();
    let part = with(|s| (s.playback.from, s.playback.to) = (0.2, 0.6));
    for (now, expected) in [(100.0, 2.0), (100.5, 2.5), (103.0, 5.0), (104.5, 2.5)] {
        play.tick(moment(now), &[asks(A, CLIP, part)]);
        close(time(&play, A), expected);
    }
    assert!(play.showing(B).is_none());
}

#[test]
fn speed_and_tempo_are_followed_as_they_are_at_each_moment() {
    let mut play = play();
    play.tick(moment(0.0), &[asks(A, CLIP, at_speed(2.0))]);
    // The interval that ends now was played at the speed it had.
    play.tick(moment(1.0), &[asks(A, CLIP, at_speed(0.0))]);
    close(time(&play, A), 2.0);
    play.tick(moment(2.0), &[asks(A, CLIP, at_speed(0.5))]);
    close(time(&play, A), 2.0);
    play.tick(moment(3.0), &[asks(A, CLIP, at_speed(0.5))]);
    close(time(&play, A), 2.5);
    // Ten seconds in ten beats: one second per beat, two beats per second.
    let synced = with(|s| s.playback.pace = Pace::Beats(10.0));
    play.tick(moment(4.0), &[asks(A, CLIP, synced)]);
    close(time(&play, A), 3.0);
    play.tick(moment(5.0), &[asks(A, CLIP, synced)]);
    close(time(&play, A), 5.0);
    close(play.showing(A).unwrap().want.rate, 2.0);
}

#[test]
fn a_tap_that_moves_the_bar_line_neither_jumps_nor_freezes_a_video_on_the_tempo() {
    // Ten seconds in twenty beats: half a second per beat.
    let synced = with(|s| s.playback.pace = Pace::Beats(20.0));
    for shift in [1.5, -1.5] {
        let mut play = play();
        play.tick(moment(0.0), &[asks(A, CLIP, synced)]);
        play.tick(moment(1.0), &[asks(A, CLIP, synced)]);
        close(time(&play, A), 1.0);
        // The tap puts the beat clock on the bar line: it moves by `shift`.
        play.shift_beats(shift);
        let later = Moment { beat: moment(1.5).beat + shift, ..moment(1.5) };
        play.tick(later, &[asks(A, CLIP, synced)]);
        close(time(&play, A), 1.5);
    }
}

#[test]
fn two_surfaces_with_the_same_video_and_settings_share_one_playhead() {
    let mut play = play();
    play.tick(moment(0.0), &[usual(A)]);
    play.tick(moment(3.0), &[usual(A)]);
    // Put on the other by hand: it joins, where the first is.
    play.tick(moment(4.0), &[usual(A), usual(B)]);
    assert_eq!(play.showing(A), play.showing(B));
    close(time(&play, B), 4.0);
    // Another speed: its own playhead, from the same instant.
    play.tick(moment(5.0), &[usual(A), asks(B, CLIP, at_speed(2.0))]);
    let (a, b) = (play.showing(A).unwrap(), play.showing(B).unwrap());
    assert_ne!(a.head, b.head);
    close(b.want.head.time, 5.0);
    play.tick(moment(6.0), &[usual(A), asks(B, CLIP, at_speed(2.0))]);
    close(time(&play, A), 6.0);
    close(time(&play, B), 7.0);
    // Back to the same settings: back on the same instant, the older one.
    play.tick(moment(6.1), &[usual(A), usual(B)]);
    assert_eq!(play.showing(A), play.showing(B));
    close(time(&play, B), 6.1);
    // Another video is another playhead, whatever its settings.
    play.tick(moment(6.2), &[usual(A), asks(B, OTHER, VideoSettings::default())]);
    close(time(&play, B), 0.0);
}

#[test]
fn what_is_done_at_the_end_does_not_separate_two_surfaces() {
    let mut play = play();
    let black = with(|s| s.black_end = true);
    play.tick(moment(0.0), &[usual(A), asks(B, CLIP, black)]);
    assert_eq!(play.showing(A).unwrap().head, play.showing(B).unwrap().head);
}

#[test]
fn a_split_leaves_the_playhead_and_its_decoder_to_the_unchanged_surface() {
    let mut play = play();
    play.tick(moment(0.0), &[usual(A), usual(B)]);
    let shared = play.showing(A).unwrap().head;
    // The first one changes: the second keeps the decoder.
    play.tick(moment(1.0), &[asks(A, CLIP, at_speed(2.0)), usual(B)]);
    assert_eq!(play.showing(B).unwrap().head, shared);
    assert_ne!(play.showing(A).unwrap().head, shared);
    // Both change together: they keep it together.
    let mut play = super::tests::play();
    play.tick(moment(0.0), &[usual(A), usual(B)]);
    let shared = play.showing(A).unwrap().head;
    play.tick(moment(1.0), &[asks(A, CLIP, at_speed(2.0)), asks(B, CLIP, at_speed(2.0))]);
    assert_eq!((play.showing(A).unwrap().head, play.showing(B).unwrap().head), (shared, shared));
}

#[test]
fn a_launched_scene_starts_its_videos_at_their_in_point() {
    let mut play = play();
    play.tick(moment(0.0), &[usual(A), usual(B)]);
    play.tick(moment(4.0), &[usual(A), usual(B)]);
    let decoder = play.showing(A).unwrap().head;
    play.scene_launched([(0, 7), (1, 7)]);
    play.tick(moment(4.5), &[usual(A), usual(B)]);
    close(time(&play, A), 0.0);
    close(time(&play, B), 0.0);
    assert_eq!(play.showing(A).unwrap().head, decoder, "the same decoder");
    play.tick(moment(5.5), &[usual(A), usual(B)]);
    close(time(&play, A), 1.0);
    // Launched again: from the start again, also a video that was over.
    let once = with(|s| s.playback.mode = Mode::Once);
    play.tick(moment(60.0), &[asks(A, CLIP, once)]);
    play.tick(moment(90.0), &[asks(A, CLIP, once)]);
    close(time(&play, A), 10.0);
    play.scene_launched([(0, 7)]);
    play.tick(moment(91.0), &[asks(A, CLIP, once)]);
    close(time(&play, A), 0.0);
}

#[test]
fn a_video_a_scene_brings_later_starts_when_it_appears() {
    let mut play = play();
    play.tick(moment(0.0), &[usual(A)]);
    // Launched with a fade: the media changes half-way.
    play.scene_launched([(0, 8)]);
    play.tick(moment(1.0), &[usual(A)]);
    close(time(&play, A), 1.0);
    play.tick(moment(2.0), &[asks(A, OTHER, VideoSettings::default())]);
    close(time(&play, A), 0.0);
    // Another scene meanwhile: what the first brought is forgotten.
    play.scene_launched([(0, 7)]);
    play.scene_launched([]);
    play.tick(moment(3.0), &[asks(A, CLIP, resuming())]);
    close(time(&play, A), 2.0);
}

#[test]
fn a_media_that_resumes_is_found_where_it_was() {
    let mut play = play();
    play.tick(moment(0.0), &[asks(A, CLIP, resuming())]);
    play.tick(moment(3.0), &[asks(A, CLIP, resuming())]);
    // Still there when a scene brings it: it goes on.
    play.scene_launched([(0, 7)]);
    play.tick(moment(4.0), &[asks(A, CLIP, resuming())]);
    close(time(&play, A), 4.0);
    // Away for a while, then back: paused meanwhile.
    play.tick(moment(5.0), &[]);
    play.tick(moment(20.0), &[]);
    play.scene_launched([(0, 7)]);
    play.tick(moment(21.0), &[asks(A, CLIP, resuming())]);
    close(time(&play, A), 5.0);
    // Back on another surface: where it was left last.
    play.tick(moment(22.0), &[]);
    play.scene_launched([(1, 7)]);
    play.tick(moment(23.0), &[asks(B, CLIP, resuming())]);
    close(time(&play, B), 6.0);
}

#[test]
fn a_video_that_was_over_starts_again_even_when_it_resumes() {
    let mut play = play();
    let once = with(|s| (s.resume, s.playback.mode) = (true, Mode::Once));
    play.tick(moment(0.0), &[asks(A, CLIP, once)]);
    play.tick(moment(30.0), &[asks(A, CLIP, once)]);
    play.scene_launched([(0, 7)]);
    play.tick(moment(31.0), &[asks(A, CLIP, once)]);
    close(time(&play, A), 0.0);
    play.tick(moment(60.0), &[asks(A, CLIP, once)]);
    play.tick(moment(61.0), &[]);
    play.scene_launched([(0, 7)]);
    play.tick(moment(62.0), &[asks(A, CLIP, once)]);
    close(time(&play, A), 0.0);
}

#[test]
fn a_cue_starts_its_video_and_gives_back_the_one_it_covered() {
    let mut play = play();
    play.tick(moment(0.0), &[usual(A)]);
    play.tick(moment(3.0), &[usual(A)]);
    play.cue_started([(0, 8)]);
    play.tick(moment(4.0), &[asks(A, OTHER, VideoSettings::default())]);
    close(time(&play, A), 0.0);
    play.tick(moment(6.0), &[asks(A, OTHER, VideoSettings::default())]);
    // The cue ends: the scene's video goes on from where it was covered.
    play.cue_ended();
    play.tick(moment(6.5), &[usual(A)]);
    close(time(&play, A), 4.0);
    // Put there by hand instead, it starts.
    play.tick(moment(7.0), &[asks(A, OTHER, VideoSettings::default())]);
    play.tick(moment(8.0), &[usual(A)]);
    close(time(&play, A), 0.0);
    // Covered on one surface only: it joins the other again.
    play.tick(moment(9.0), &[usual(A), usual(B)]);
    play.tick(moment(10.0), &[asks(A, OTHER, VideoSettings::default()), usual(B)]);
    play.cue_ended();
    play.tick(moment(12.0), &[usual(A), usual(B)]);
    assert_eq!(play.showing(A), play.showing(B));
    close(time(&play, A), 4.0);
}

#[test]
fn a_cue_that_brings_a_video_already_playing_starts_it_everywhere() {
    let mut play = play();
    play.tick(moment(0.0), &[usual(A)]);
    play.tick(moment(3.0), &[usual(A)]);
    play.cue_started([(1, 7)]);
    play.tick(moment(4.0), &[usual(A), usual(B)]);
    close(time(&play, A), 0.0);
    assert_eq!(play.showing(A), play.showing(B), "started, and on the same instant");
}

#[test]
fn a_video_played_once_stays_on_its_last_picture_or_goes_black() {
    for black_end in [false, true] {
        let mut play = play();
        let once = with(|s| (s.black_end, s.playback.mode) = (black_end, Mode::Once));
        play.tick(moment(0.0), &[asks(A, CLIP, once)]);
        play.tick(moment(9.0), &[asks(A, CLIP, once)]);
        assert!(!play.showing(A).unwrap().black);
        play.tick(moment(12.0), &[asks(A, CLIP, once)]);
        let over = play.showing(A).unwrap();
        assert_eq!(over.black, black_end);
        assert!(over.want.is_still() && over.want.time() < 10.0);
    }
}

#[test]
fn a_video_put_back_to_its_start_by_hand_takes_its_sharers_along() {
    let mut play = play();
    let late = with(|s| s.playback.from = 0.5);
    play.tick(moment(0.0), &[asks(A, CLIP, late), asks(B, CLIP, late)]);
    play.tick(moment(2.0), &[asks(A, CLIP, late), asks(B, CLIP, late)]);
    play.restart(B);
    close(time(&play, A), 5.0);
    close(time(&play, B), 5.0);
    play.restart(Viewer::Preview);
    play.tick(moment(3.0), &[asks(A, CLIP, late), asks(B, CLIP, late)]);
    close(time(&play, A), 6.0);
}

#[test]
fn playheads_follow_their_surfaces_when_layers_are_exchanged() {
    let mut play = play();
    play.tick(moment(0.0), &[usual(A), asks(B, OTHER, at_speed(0.5))]);
    play.tick(moment(4.0), &[usual(A), asks(B, OTHER, at_speed(0.5))]);
    play.swap_surfaces(0, 1);
    play.tick(moment(5.0), &[asks(A, OTHER, at_speed(0.5)), usual(B)]);
    close(time(&play, A), 2.5);
    close(time(&play, B), 5.0);
}

#[test]
fn the_preview_plays_along_with_the_surfaces_that_play_alike() {
    let mut play = play();
    play.tick(moment(0.0), &[usual(A)]);
    play.tick(moment(2.0), &[usual(A), usual(Viewer::Preview)]);
    assert_eq!(play.showing(Viewer::Preview), play.showing(A));
    let other = asks(Viewer::Preview, OTHER, VideoSettings::default());
    play.tick(moment(3.0), &[usual(A), other]);
    close(time(&play, Viewer::Preview), 0.0);
}

#[test]
fn a_file_not_known_yet_plays_from_its_start_until_it_is() {
    let mut play = VideoPlay::default();
    let part = with(|s| (s.playback.from, s.playback.to) = (0.2, 0.6));
    play.tick(moment(0.0), &[asks(A, CLIP, part)]);
    play.tick(moment(1.0), &[asks(A, CLIP, part)]);
    close(time(&play, A), 1.0);
    assert!(play.clip(Path::new(CLIP)).is_none());
    play.note_clip(Path::new(CLIP), ten_seconds(Reader::Hap));
    play.tick(moment(1.5), &[asks(A, CLIP, part)]);
    close(time(&play, A), 2.5);
}

#[test]
fn a_ping_pong_too_heavy_for_ffmpeg_is_looped_and_said() {
    let ping_pong = with(|s| s.playback.mode = Mode::PingPong);
    let mut play = play();
    play.tick(moment(0.0), &[asks(A, CLIP, ping_pong)]);
    play.tick(moment(9.0), &[asks(A, CLIP, ping_pong)]);
    assert!(!play.loops_instead(Path::new(CLIP), &ping_pong.playback), "HAP plays both ways");
    play.tick(moment(12.0), &[asks(A, CLIP, ping_pong)]);
    close(time(&play, A), 8.0);
    // Four thousand pixels wide, sixty pictures per second, by ffmpeg.
    play.note_clip(Path::new(CLIP), ten_seconds(Reader::Ffmpeg));
    assert!(play.loops_instead(Path::new(CLIP), &ping_pong.playback));
    assert!(!play.loops_instead(Path::new(CLIP), &VideoSettings::default().playback));
    play.tick(moment(13.0), &[asks(A, CLIP, ping_pong)]);
    close(time(&play, A), 9.0);
    play.tick(moment(15.0), &[asks(A, CLIP, ping_pong)]);
    close(time(&play, A), 1.0);
}

#[test]
fn time_that_goes_back_or_jumps_moves_nothing_backwards() {
    let mut play = play();
    play.tick(moment(10.0), &[usual(A)]);
    play.tick(moment(12.0), &[usual(A)]);
    play.tick(moment(5.0), &[usual(A)]);
    close(time(&play, A), 2.0);
    play.tick(moment(6.0), &[usual(A)]);
    close(time(&play, A), 3.0);
}

#[test]
fn where_the_next_scene_starts_a_video_is_what_its_new_playhead_wants() {
    let mut play = play();
    let part = with(|s| (s.playback.from, s.playback.to) = (0.2, 0.6));
    play.tick(moment(0.0), &[usual(A)]);
    let coming = play.starting(B, 8, Path::new(OTHER), &part).unwrap_or_else(|| panic!("a new playhead"));
    close(coming.head.time, 2.0);
    play.scene_launched([(1, 8)]);
    play.tick(moment(0.5), &[usual(A), asks(B, OTHER, part)]);
    let showing = play.showing(B).unwrap();
    assert_eq!(showing.want, coming, "the player made ready serves it as it is");
    assert_ne!(showing.head, play.showing(A).unwrap().head, "a playhead of its own");
}

#[test]
fn a_video_that_goes_on_or_back_where_it_was_needs_no_player_made_ready() {
    let mut play = play();
    assert!(play.starting(A, 7, Path::new(CLIP), &VideoSettings::default()).is_none(), "before the first tick");
    play.tick(moment(0.0), &[usual(A)]);
    play.tick(moment(3.0), &[usual(A)]);
    // Started again on its own playhead, or on that of a surface that
    // plays it alike: their player.
    assert!(play.starting(A, 7, Path::new(CLIP), &VideoSettings::default()).is_none());
    assert!(play.starting(B, 7, Path::new(CLIP), &VideoSettings::default()).is_none());
    assert!(play.starting(B, 7, Path::new(CLIP), &at_speed(2.0)).is_some(), "played otherwise: a playhead of its own");
    // Left at 4 s: found there again, or started from its in point.
    play.tick(moment(4.0), &[asks(A, OTHER, VideoSettings::default())]);
    assert!(play.starting(A, 7, Path::new(CLIP), &resuming()).is_none());
    assert!(play.starting(A, 7, Path::new(CLIP), &VideoSettings::default()).is_some());
}
