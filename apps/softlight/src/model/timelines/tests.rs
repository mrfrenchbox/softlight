//! A big timeline played tick by tick: what it launches, holds and gives,
//! its transport, and how it follows the show's lists.

use super::*;
use crate::history::{Answer, History};

const LIGHT: Setting = Setting::FixtureIntensity(0);
const OTHER: Setting = Setting::FixtureIntensity(1);

/// Three scenes lighting fixture 0 at 10, 20 and 30 %, no fade, and a cue
/// lighting fixture 1; 120 BPM. One timeline of `length` seconds.
fn show(length: f64) -> Show {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let demo = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    (show.elements, show.groups) = (demo.elements, demo.groups);
    show.groups.iter_mut().for_each(|g| g.members.retain(|m| matches!(m, Member::Fixture(_))));
    show.bpm = 120.0;
    for level in [0.1, 0.2, 0.3] {
        show.live.set(LIGHT, Value::Number(level));
        show.store_scene();
        show.scenes.last_mut().unwrap().fade = 0.0;
    }
    show.live = State::default();
    show.current_scene = None;
    let mut state = State::default();
    state.set(OTHER, Value::Number(0.8));
    show.cues.push(Cue { name: "Flash".to_owned(), state, timeline: Timeline::default(), trigger: TriggerMode::default(), cell: None });
    show.new_timeline();
    show.timelines[0].set_clock(Clock::seconds(), 120.0);
    show.timelines[0].length = length;
    show.update(0.0);
    show
}

/// Ticks every 20 ms from the show's time to `to`.
fn play(show: &mut Show, to: f64) {
    while show.now + 0.02 < to {
        show.update(show.now + 0.02);
    }
    show.update(to);
}

fn number(show: &Show, setting: Setting) -> f32 {
    show.output.number(setting, 0.0)
}

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.02, "{a} instead of {b}");
}

fn at(show: &Show) -> f64 {
    show.running_timeline().unwrap().at
}

#[test]
fn nothing_plays_before_it_is_started() {
    let mut show = show(10.0);
    show.timelines[0].add_block(0.0, 4.0, 0, Plays::Scene(0));
    show.timelines[0].set_key(OTHER, 0.0, Value::Number(1.0));
    play(&mut show, 2.0);
    assert!(show.running_timeline().is_none() && show.current_scene.is_none());
    close(number(&show, OTHER), 0.0);
}

#[test]
fn scenes_start_with_their_block_and_go_on_after_it() {
    let mut show = show(10.0);
    show.timelines[0].add_block(0.0, 1.0, 0, Plays::Scene(0));
    show.timelines[0].add_block(4.0, 1.0, 0, Plays::Scene(2));
    show.start_timeline(0, 0.0);
    play(&mut show, 0.1);
    assert_eq!(show.current_scene, Some(0));
    play(&mut show, 3.9);
    assert_eq!(show.current_scene, Some(0));
    play(&mut show, 4.2);
    assert_eq!(show.current_scene, Some(2));
    close(number(&show, LIGHT), 0.3);
}

#[test]
fn a_scene_launched_by_hand_stays_until_the_next_block() {
    let mut show = show(10.0);
    show.timelines[0].add_block(0.0, 1.0, 0, Plays::Scene(0));
    show.timelines[0].add_block(4.0, 1.0, 0, Plays::Scene(2));
    show.start_timeline(0, 0.0);
    play(&mut show, 1.0);
    show.launch_scene(1);
    play(&mut show, 3.0);
    assert_eq!(show.current_scene, Some(1));
    play(&mut show, 4.2);
    assert_eq!(show.current_scene, Some(2));
}

#[test]
fn a_cue_is_held_from_the_start_to_the_end_of_its_block() {
    let mut show = show(10.0);
    show.timelines[0].add_block(2.0, 2.0, 0, Plays::Cue(0));
    show.start_timeline(0, 0.0);
    play(&mut show, 1.9);
    assert!(!show.cue_running(0));
    play(&mut show, 2.2);
    assert!(show.cue_running(0));
    close(number(&show, OTHER), 0.8);
    play(&mut show, 4.2);
    assert!(!show.cue_running(0));
}

#[test]
fn a_cue_stopped_by_hand_is_not_started_again_and_one_started_by_hand_is_left() {
    let mut show = show(10.0);
    show.timelines[0].add_block(0.0, 4.0, 0, Plays::Cue(0));
    show.start_timeline(0, 0.0);
    play(&mut show, 1.0);
    show.stop_cue(0);
    play(&mut show, 2.0);
    assert!(!show.cue_running(0), "the hand wins");
    show.stop_timeline();
    show.start_cue(0);
    show.start_timeline(0, 0.0);
    play(&mut show, 7.0);
    assert!(show.cue_running(0), "not the timeline's to stop");
}

#[test]
fn two_blocks_of_one_cue_that_overlap_hold_it_to_the_end_of_the_second() {
    let mut show = show(10.0);
    show.timelines[0].add_block(0.0, 2.0, 0, Plays::Cue(0));
    show.timelines[0].add_block(1.0, 3.0, 1, Plays::Cue(0));
    show.start_timeline(0, 0.0);
    play(&mut show, 3.0);
    assert!(show.cue_running(0));
    play(&mut show, 4.2);
    assert!(!show.cue_running(0));
}

#[test]
fn curves_pass_over_the_scene_and_under_the_cues_and_the_hand() {
    let mut show = show(10.0);
    show.timelines[0].add_block(0.0, 10.0, 0, Plays::Scene(0));
    show.timelines[0].set_key(LIGHT, 0.0, Value::Number(0.0));
    show.timelines[0].set_key(LIGHT, 10.0, Value::Number(1.0));
    show.timelines[0].set_key(OTHER, 0.0, Value::Number(0.4));
    show.start_timeline(0, 0.0);
    play(&mut show, 5.0);
    close(number(&show, LIGHT), 0.5);
    assert_eq!(show.origin(LIGHT), Origin::BigTimeline);
    close(show.number_beneath(LIGHT, None), 0.5);
    close(number(&show, OTHER), 0.4);
    show.start_cue(0);
    play(&mut show, 5.1);
    close(number(&show, OTHER), 0.8);
    show.set_by_hand(LIGHT, Value::Number(0.9));
    play(&mut show, 5.2);
    close(number(&show, LIGHT), 0.9);
}

#[test]
fn paused_it_stays_where_it_is_and_goes_on_from_there() {
    let mut show = show(10.0);
    show.timelines[0].set_key(LIGHT, 0.0, Value::Number(0.0));
    show.timelines[0].set_key(LIGHT, 10.0, Value::Number(1.0));
    show.timelines[0].add_block(0.0, 10.0, 0, Plays::Cue(0));
    show.toggle_timeline(0);
    play(&mut show, 5.0);
    show.toggle_timeline(0);
    play(&mut show, 8.0);
    close(number(&show, LIGHT), 0.5);
    assert!(show.cue_running(0));
    show.toggle_timeline(0);
    play(&mut show, 9.0);
    close(number(&show, LIGHT), 0.6);
}

#[test]
fn stopped_it_leaves_the_scene_with_a_fade_and_its_cues_stop() {
    let mut show = show(10.0);
    show.timelines[0].add_block(0.0, 1.0, 0, Plays::Scene(0));
    show.timelines[0].add_block(0.0, 9.0, 0, Plays::Cue(0));
    show.timelines[0].set_key(LIGHT, 0.0, Value::Number(1.0));
    show.start_timeline(0, 0.0);
    play(&mut show, 2.0);
    close(number(&show, LIGHT), 1.0);
    show.stop_timeline();
    assert!(!show.cue_running(0) && show.running_timeline().is_none());
    play(&mut show, 2.5);
    close(number(&show, LIGHT), 0.55);
    play(&mut show, 3.2);
    close(number(&show, LIGHT), 0.1);
}

#[test]
fn moving_the_playhead_gives_the_light_of_that_place() {
    let mut show = show(10.0);
    show.timelines[0].add_block(0.0, 1.0, 0, Plays::Scene(0));
    show.timelines[0].add_block(4.0, 2.0, 0, Plays::Scene(1));
    show.timelines[0].add_block(4.0, 2.0, 1, Plays::Cue(0));
    show.start_timeline(0, 0.0);
    play(&mut show, 1.0);
    show.seek_timeline(5.0);
    play(&mut show, 1.1);
    assert_eq!(show.current_scene, Some(1));
    assert!(show.cue_running(0));
    show.seek_timeline(0.5);
    play(&mut show, 1.2);
    assert_eq!(show.current_scene, Some(0));
    assert!(!show.cue_running(0));
}

#[test]
fn at_its_end_it_stays_on_its_last_state_until_a_scene_is_launched() {
    let mut show = show(4.0);
    show.timelines[0].set_key(LIGHT, 0.0, Value::Number(0.0));
    show.timelines[0].set_key(LIGHT, 4.0, Value::Number(1.0));
    show.timelines[0].add_block(3.0, 1.0, 0, Plays::Cue(0));
    show.start_timeline(0, 0.0);
    play(&mut show, 6.0);
    assert_eq!(show.running_timeline().unwrap().going, Going::Ended);
    close(number(&show, LIGHT), 1.0);
    assert!(!show.cue_running(0), "its last cue ends with it");
    show.launch_scene(1);
    play(&mut show, 6.1);
    assert!(show.running_timeline().is_none());
    close(number(&show, LIGHT), 0.2);
}

#[test]
fn it_loops_or_goes_on_with_the_next_one() {
    let mut show = show(2.0);
    show.timelines[0].add_block(0.0, 0.5, 0, Plays::Scene(0));
    show.timelines[0].at_end = AtEnd::Loop;
    show.start_timeline(0, 0.0);
    play(&mut show, 1.0);
    show.launch_scene(1);
    play(&mut show, 3.0);
    assert_eq!((show.current_scene, show.running_timeline().unwrap().index), (Some(0), 0), "its first scene again");
    assert!((at(&show) - 1.0).abs() < 0.03, "{}", at(&show));
    show.duplicate_timeline(0);
    show.timelines[0].at_end = AtEnd::Next;
    show.timelines[1].blocks[0].plays = Plays::Scene(2);
    play(&mut show, 4.5);
    assert_eq!((show.current_scene, show.running_timeline().unwrap().index), (Some(2), 1));
}

#[test]
fn on_the_tempo_it_starts_with_the_bar_and_follows_a_tap() {
    let mut show = show(10.0);
    show.timelines[0] = ShowTimeline::new("Tempo".to_owned());
    show.timelines[0].add_block(0.0, 4.0, 0, Plays::Scene(0));
    show.timelines[0].add_block(8.0, 4.0, 0, Plays::Scene(1));
    // 1.5 beats in the bar: 2.5 beats to wait, 1.25 s.
    play(&mut show, 0.75);
    show.start_timeline(0, 0.0);
    play(&mut show, 1.9);
    assert!(matches!(show.running_timeline().unwrap().going, Going::Waiting { .. }) && show.current_scene.is_none());
    play(&mut show, 3.0);
    assert!((at(&show) - 2.0).abs() < 1e-6, "{}", at(&show));
    assert!(((show.beat_clock - at(&show)).rem_euclid(4.0)).abs() < 1e-6, "bar on bar");
    // Just after the second scene, the music turns out to be behind.
    play(&mut show, 6.1);
    assert_eq!(show.current_scene, Some(1));
    show.current_scene = None;
    show.tempo.clock_followed = true;
    show.tap(6.2);
    play(&mut show, 6.2);
    assert!(((show.beat_clock - at(&show)).rem_euclid(4.0)).abs() < 1e-6, "still bar on bar");
    assert_eq!(show.current_scene, None, "no scene again for a tap");
}

#[test]
fn on_the_tempo_a_jump_stays_on_the_beat() {
    let mut show = show(10.0);
    show.timelines[0] = ShowTimeline::new("Tempo".to_owned());
    show.start_timeline(0, 0.0);
    play(&mut show, 1.2);
    show.seek_timeline(64.0);
    assert!((at(&show) - 66.4).abs() < 1e-6, "{}", at(&show));
}

#[test]
fn the_rotation_waits_while_a_timeline_is_in_place() {
    let mut show = show(4.0);
    show.auto.settings.beats = 1;
    show.auto.settings.pause = 2.0;
    show.start_timeline(0, 0.0);
    show.set_auto(true);
    play(&mut show, 5.0);
    assert_eq!(show.current_scene, None);
    show.stop_timeline();
    play(&mut show, 6.5);
    assert_eq!(show.current_scene, None, "then the usual pause");
    play(&mut show, 8.0);
    assert!(show.current_scene.is_some());
}

#[test]
fn a_video_is_put_at_the_instant_of_the_playhead_and_stands_still_in_pause() {
    let mut show = show(20.0);
    let quad = crate::surfaces::Shape::Quad([Pos2::ZERO, Pos2::new(4.0, 0.0), Pos2::new(4.0, 3.0), Pos2::new(0.0, 3.0)]);
    show.add_surface(Surface::new("Mur", quad));
    show.library.push(media::from_file(Path::new("un.mov")).unwrap());
    let media = show.library.len() - 1;
    show.timelines[0].add_block(2.0, 10.0, 0, Plays::Clip { surface: 0, media });
    let time = |show: &Show| show.videos.showing(Viewer::Surface(0)).map(|s| s.want.head.time);
    show.start_timeline(0, 0.0);
    play(&mut show, 1.0);
    assert_eq!(time(&show), None);
    play(&mut show, 5.0);
    assert!((time(&show).unwrap() - (at(&show) - 2.0)).abs() < 1e-6, "{:?}", time(&show));
    assert!((at(&show) - 5.0).abs() < 0.03);
    show.seek_timeline(9.0);
    play(&mut show, 6.0);
    assert!((time(&show).unwrap() - (at(&show) - 2.0)).abs() < 1e-6, "{:?}", time(&show));
    show.toggle_timeline(0);
    let before = time(&show).unwrap();
    play(&mut show, 9.0);
    assert!((time(&show).unwrap() - before).abs() < 0.03, "still");
    assert!(show.videos.showing(Viewer::Surface(0)).unwrap().still);
    show.toggle_timeline(0);
    play(&mut show, 10.0);
    assert!((time(&show).unwrap() - before - 1.0).abs() < 0.05);
    show.seek_timeline(13.0);
    play(&mut show, 10.1);
    assert_eq!(time(&show), None, "the surface goes back to its scene");
}

#[test]
fn blocks_and_the_timeline_in_place_follow_the_lists() {
    let mut show = show(10.0);
    show.cues.push(Cue { name: "Autre".to_owned(), ..show.cues[0].clone() });
    show.timelines[0].add_block(0.0, 9.0, 0, Plays::Scene(0));
    show.timelines[0].add_block(5.0, 9.0, 0, Plays::Scene(2));
    show.timelines[0].add_block(0.0, 9.0, 0, Plays::Cue(1));
    show.start_timeline(0, 0.0);
    play(&mut show, 1.0);
    show.delete_scene(0);
    show.delete_cue(0);
    assert_eq!(show.timelines[0].blocks.iter().map(|b| b.plays).collect::<Vec<_>>(), [Plays::Scene(1), Plays::Cue(0)]);
    play(&mut show, 2.0);
    assert!(show.cue_running(0), "the same cue goes on");
    show.stop_timeline();
    assert!(!show.cue_running(0), "and it is still the timeline's");
    show.duplicate_timeline(0);
    show.start_timeline(1, 0.0);
    show.delete_timeline(0);
    assert_eq!(show.running_timeline().map(|r| r.index), Some(0));
    show.delete_timeline(0);
    assert!(show.running_timeline().is_none() && show.timelines.is_empty());
}

#[test]
fn a_surface_deleted_or_moved_takes_its_blocks_and_curves_along() {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.new_timeline();
    show.timelines[0].add_block(0.0, 4.0, 0, Plays::Clip { surface: 0, media: 0 });
    show.timelines[0].add_block(0.0, 4.0, 0, Plays::Clip { surface: 1, media: 0 });
    show.timelines[0].set_key(Setting::SurfaceOpacity(1), 0.0, Value::Number(1.0));
    show.delete_surface(0);
    assert_eq!(show.timelines[0].blocks.iter().map(|b| b.plays).collect::<Vec<_>>(), [Plays::Clip { surface: 0, media: 0 }]);
    assert_eq!(show.timelines[0].lanes[0].setting, Setting::SurfaceOpacity(0));
}

#[test]
fn changes_are_undone_and_the_one_in_place_is_kept() {
    let mut show = show(10.0);
    let mut patch = sl_show::Show::default();
    let mut history = History::new(&mut show, &patch, &[]);
    show.new_timeline();
    history.look(&mut show, &mut patch, &[]);
    show.timelines[1].add_block(0.0, 4.0, 0, Plays::Scene(0));
    history.look(&mut show, &mut patch, &[]);
    show.start_timeline(1, 0.0);
    play(&mut show, 0.5);
    show.mode = Mode::Live;
    assert!(matches!(history.undo(&mut show, &mut patch, &[]), Answer::Refused(_)), "it plays");
    show.mode = Mode::Edit;
    assert!(matches!(history.undo(&mut show, &mut patch, &[]), Answer::Done { .. }));
    assert!(show.timelines[1].blocks.is_empty());
    assert!(matches!(history.undo(&mut show, &mut patch, &[]), Answer::Refused(_)), "it would go");
    show.stop_timeline();
    assert!(matches!(history.undo(&mut show, &mut patch, &[]), Answer::Done { .. }));
    assert_eq!(show.timelines.len(), 1);
    assert!(matches!(history.redo(&mut show, &mut patch, &[]), Answer::Done { .. }));
    assert_eq!(show.timelines.len(), 2);
}

#[test]
fn timelines_are_saved_with_the_show_but_not_what_plays() {
    let mut show = show(10.0);
    show.timelines[0].add_block(0.0, 4.0, 0, Plays::Scene(0));
    show.start_timeline(0, 0.0);
    let text = crate::document::to_text(&show, &[]).unwrap();
    let (back, warnings) = crate::document::from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.timelines, show.timelines);
    assert!(back.running_timeline().is_none());
}

/// Ticks every 20 ms for `seconds`, the timecode going on from `from` (or
/// standing there).
fn follow(show: &mut Show, from: f64, seconds: f64, running: bool) {
    let end = show.now + seconds - 0.01;
    let start = show.now;
    while show.now < end {
        let since = if running { show.now + 0.02 - start } else { 0.0 };
        show.timecode = crate::timecode::Current::midi_at(from + since, running);
        show.update(show.now + 0.02);
    }
}

/// A timeline of ten seconds that starts at 1:00:00 of the MIDI timecode.
fn on_timecode() -> Show {
    let mut show = show(10.0);
    show.timelines[0].set_clock(Clock::Timecode { source: crate::show_timeline::TimecodeSource::Midi, offset: 3600.0 }, 120.0);
    show.timelines[0].add_block(0.0, 2.0, 0, Plays::Scene(0));
    show.timelines[0].add_block(4.0, 2.0, 0, Plays::Scene(1));
    show.timelines[0].add_block(6.0, 1.0, 1, Plays::Cue(0));
    show.start_timeline(0, 0.0);
    show
}

#[test]
fn a_timecode_leads_its_timeline_wherever_it_goes() {
    let mut show = on_timecode();
    play(&mut show, 1.0);
    assert!(!show.running_timeline().unwrap().is_out() && show.current_scene.is_none(), "nothing received");
    follow(&mut show, 3598.0, 1.5, true);
    assert!(!show.running_timeline().unwrap().is_out(), "before its start");
    follow(&mut show, 3599.5, 2.0, true);
    assert!((at(&show) - 1.5).abs() < 0.03, "{}", at(&show));
    assert_eq!(show.current_scene, Some(0));
    // Sent to the middle, then back.
    follow(&mut show, 3606.2, 0.5, true);
    close(number(&show, OTHER), 0.8);
    assert_eq!(show.current_scene, Some(1));
    follow(&mut show, 3601.0, 0.5, true);
    close(number(&show, OTHER), 0.0);
    assert_eq!(show.current_scene, Some(0));
}

#[test]
fn a_timecode_that_stops_leaves_everything_in_place() {
    let mut show = on_timecode();
    follow(&mut show, 3606.0, 0.5, true);
    follow(&mut show, 3606.55, 3.0, false);
    assert!((at(&show) - 6.5).abs() < 0.03, "{}", at(&show));
    assert!(show.running_timeline().unwrap().is_halted());
    close(number(&show, OTHER), 0.8);
    // Looked at elsewhere by hand meanwhile, it goes back when it plays.
    show.seek_timeline(1.0);
    follow(&mut show, 3606.55, 0.1, false);
    assert!((at(&show) - 1.0).abs() < 1e-6);
    follow(&mut show, 3606.6, 0.2, true);
    assert!((at(&show) - 6.8).abs() < 0.03, "{}", at(&show));
}

#[test]
fn given_back_a_clock_of_its_own_nothing_holds_it_any_more() {
    let mut show = on_timecode();
    follow(&mut show, 3606.0, 0.5, false);
    assert!(show.running_timeline().unwrap().is_halted());
    // What an undo does while it plays.
    let before = at(&show);
    show.timelines[0].set_clock(Clock::seconds(), 120.0);
    let now = show.now;
    play(&mut show, now + 1.0);
    assert!((at(&show) - before - 1.0).abs() < 0.03, "{}", at(&show));
    assert!(!show.running_timeline().unwrap().is_halted());
}

#[test]
fn a_small_gap_is_made_up_for_without_a_jump() {
    let mut show = on_timecode();
    follow(&mut show, 3600.0, 1.0, true);
    let mut before = at(&show);
    // The sender is a tenth of a second ahead from now on.
    for tick in 1..=100_u32 {
        show.timecode = crate::timecode::Current::midi_at(3601.1 + f64::from(tick) * 0.02, true);
        show.update(show.now + 0.02);
        let step = at(&show) - before;
        assert!((0.0..0.03).contains(&step), "{step}");
        before = at(&show);
    }
    assert!((before - 3.1).abs() < 0.005, "{before}");
}

#[test]
fn at_the_end_of_its_song_a_timecode_goes_to_the_next_timeline_or_may_come_back() {
    let mut show = on_timecode();
    follow(&mut show, 3609.0, 2.0, true);
    assert_eq!((show.running_timeline().unwrap().index, at(&show)), (0, 10.0));
    follow(&mut show, 3605.0, 0.2, true);
    assert_eq!(show.current_scene, Some(1), "wound back");
    show.timelines.push(show.timelines[0].clone());
    show.timelines[0].at_end = AtEnd::Next;
    if let Clock::Timecode { offset, .. } = &mut show.timelines[1].clock {
        *offset = 3700.0;
    }
    follow(&mut show, 3609.5, 1.0, true);
    assert_eq!(show.running_timeline().unwrap().index, 1);
    follow(&mut show, 3701.0, 1.0, true);
    assert!((at(&show) - 2.0).abs() < 0.03, "{}", at(&show));
}

/// Three songs, each started by a scene, the bank in their order; the
/// first one plays the scene `Plus tard` as a block.
fn running_order() -> Show {
    let mut show = show(4.0);
    show.new_timeline();
    show.timelines[1].set_clock(Clock::seconds(), 120.0);
    show.timelines[1].length = 4.0;
    show.set_timeline_of_scene(0, Some(0));
    show.set_timeline_of_scene(1, Some(1));
    show.timelines[0].add_block(1.0, 2.0, 0, Plays::Scene(2));
    show.timelines[0].set_key(OTHER, 0.0, Value::Number(0.6));
    show
}

#[test]
fn a_scene_starts_its_timeline_and_go_takes_the_next_one() {
    let mut show = running_order();
    show.go();
    play(&mut show, 0.5);
    assert_eq!(show.running_timeline().map(|r| (r.index, r.launched_by())), Some((0, Some(0))));
    close(number(&show, OTHER), 0.6);
    // The timeline plays another scene: the order stays where it was.
    play(&mut show, 2.0);
    assert_eq!((show.current_scene, show.scene_in_order(), show.next_scene()), (Some(2), Some(0), Some(1)));
    show.go();
    play(&mut show, 2.5);
    assert_eq!(show.running_timeline().map(|r| (r.index, r.launched_by())), Some((1, Some(1))));
    // The third scene has none: it plays alone, the curves gone.
    show.go();
    play(&mut show, 3.0);
    assert_eq!((show.current_scene, show.running_timeline()), (Some(2), None));
    close(number(&show, LIGHT), 0.3);
}

#[test]
fn a_timeline_started_by_hand_stays_under_the_scenes_launched() {
    let mut show = running_order();
    show.set_timeline_of_scene(0, None);
    show.start_timeline(0, 0.0);
    play(&mut show, 0.5);
    show.launch_scene(2);
    play(&mut show, 0.7);
    assert!(show.running_at(0).is_some(), "as before");
    show.launch_scene(1);
    assert!(show.running_at(1).is_some(), "the scene brings its own");
}

#[test]
fn go_at_its_end_launches_the_next_scene_but_never_starts_the_show_again() {
    let mut show = running_order();
    show.timelines.iter_mut().for_each(|t| t.at_end = AtEnd::Go);
    show.launch_scene(0);
    play(&mut show, 4.1);
    assert_eq!(show.running_timeline().map(|r| r.index), Some(1), "the second song");
    play(&mut show, 8.3);
    assert_eq!((show.current_scene, show.running_timeline()), (Some(2), None), "the last scene, alone");
    // Its own scene the last one: it stays at its end.
    show.set_timeline_of_scene(2, Some(1));
    show.launch_scene(2);
    play(&mut show, 14.0);
    assert_eq!(show.running_timeline().map(|r| r.going), Some(Going::Ended));
}

#[test]
fn the_rotation_goes_on_after_the_timeline_of_a_scene() {
    let mut show = running_order();
    show.auto.settings.pause = 1.0;
    show.set_auto(true);
    show.launch_scene(0);
    play(&mut show, 4.5);
    assert_eq!(show.running_timeline().map(|r| r.index), Some(0), "waiting for the pause");
    play(&mut show, 6.0);
    assert_eq!(show.running_timeline().map(|r| (r.index, r.launched_by())), Some((1, Some(1))), "the scene after the one that started it");
}

#[test]
fn the_scene_that_starts_a_timeline_follows_the_list_and_the_file() {
    let mut show = running_order();
    show.go();
    show.go();
    show.delete_scene(0);
    assert_eq!((show.timelines[0].launched_by, show.timelines[1].launched_by), (None, Some(0)));
    assert_eq!(show.running_timeline().and_then(Running::launched_by), Some(0));
    show.new_scene_for_timeline(0);
    let scene = show.timelines[0].launched_by.unwrap();
    assert_eq!(show.scenes[scene].name, show.timelines[0].name);
    assert_eq!(show.timeline_of_scene(scene), Some(0));
    show.duplicate_timeline(0);
    assert_eq!(show.timelines[1].launched_by, None, "a scene starts one");
}

#[test]
fn played_again_from_its_end_it_is_still_the_show_of_its_scene() {
    let mut show = running_order();
    show.launch_scene(0);
    play(&mut show, 4.5);
    assert_eq!(show.running_timeline().map(|r| r.going), Some(Going::Ended));
    show.toggle_timeline(0);
    play(&mut show, 5.0);
    assert_eq!(show.running_timeline().map(|r| (r.going, r.launched_by())), Some((Going::Playing, Some(0))));
    show.launch_scene(2);
    assert!(show.running_timeline().is_none(), "another scene takes it out");
}
