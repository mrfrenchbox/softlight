//! Recordings played tick by tick: what is written, and that playing it
//! again gives what was seen.

use super::*;
use crate::history::{Answer, History};
use crate::show_timeline::{AtEnd, Clock};

const LIGHT: Setting = Setting::FixtureIntensity(0);
const OTHER: Setting = Setting::FixtureIntensity(1);
const FLASH: Setting = Setting::FixtureIntensity(2);

/// Two scenes (fixture 0 at 10 and 20 %, no fade), a cue lighting fixture
/// 2, one empty timeline of 10 seconds; at 0.
fn show() -> Show {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.scenes.clear();
    show.cues.clear();
    show.active_cues.clear();
    for level in [0.1, 0.2] {
        show.live = State::default();
        show.live.set(LIGHT, Value::Number(level));
        show.store_scene();
        show.scenes.last_mut().unwrap().fade = 0.0;
    }
    show.live = State::default();
    show.current_scene = None;
    let mut state = State::default();
    state.set(FLASH, Value::Number(0.8));
    show.cues.push(Cue { name: "Flash".to_owned(), state, timeline: Timeline::default(), trigger: TriggerMode::default(), cell: None });
    show.new_timeline();
    show.timelines[0].set_clock(Clock::seconds(), 120.0);
    show.timelines[0].length = 10.0;
    show.update(0.0);
    show
}

/// Ticks every 20 ms up to `to`, `hand` acting before each.
fn play(show: &mut Show, to: f64, mut hand: impl FnMut(&mut Show, f64)) {
    while show.now + 0.02 < to {
        let now = show.now + 0.02;
        hand(show, now);
        show.update(now);
    }
    show.update(to);
}

fn still(_: &mut Show, _: f64) {}

fn number(show: &Show, setting: Setting) -> f32 {
    show.output.number(setting, 0.0)
}

#[allow(clippy::cast_possible_truncation)] // a level, 0..1
fn level(v: f64) -> f32 {
    v as f32
}

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.03, "{a} instead of {b}");
}

/// The blocks, in the order they were laid: what, from, how long.
fn blocks(show: &Show) -> Vec<(Plays, f64, f64)> {
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    show.timelines[0].blocks.iter().map(|b| (b.plays, tenth(b.start), tenth(b.length))).collect()
}

#[test]
fn scenes_and_cues_become_blocks() {
    let mut show = show();
    show.start_recording(0, 0.0);
    play(&mut show, 1.0, still);
    show.launch_scene(0);
    play(&mut show, 2.0, still);
    show.toggle_cue(0);
    play(&mut show, 3.5, still);
    show.toggle_cue(0);
    play(&mut show, 4.0, still);
    show.launch_scene(1);
    play(&mut show, 6.0, still);
    assert!(show.timelines[0].blocks.is_empty(), "written at the end");
    show.stop_recording();
    assert_eq!(blocks(&show), [(Plays::Scene(0), 1.0, 3.0), (Plays::Scene(1), 4.0, 2.0), (Plays::Cue(0), 2.0, 1.5)]);
    assert_eq!(show.timelines[0].blocks.iter().map(|b| b.track).collect::<Vec<_>>(), [0, 0, 1], "each where there is room");
    assert!(show.running_at(0).is_some_and(Running::plays), "it goes on");
}

#[test]
fn a_fader_becomes_a_curve_that_plays_the_same() {
    let mut show = show();
    show.launch_scene(0);
    show.set_by_hand(OTHER, Value::Number(0.5));
    show.start_recording(0, 0.0);
    play(&mut show, 2.0, still);
    // Up in a second, down in two, in a curve.
    let hand = |at: f64| level(if at < 3.0 { at - 2.0 } else { ((5.0 - at) / 2.0).powi(2) });
    play(&mut show, 5.0, |show, at| show.set_from_controller(LIGHT, Value::Number(hand(at))));
    play(&mut show, 6.0, still);
    show.stop_recording();
    assert_eq!(show.timelines[0].lanes.len(), 1, "what was held already and did not move is not played");
    let lane = &show.timelines[0].lanes[0];
    assert!(lane.only_between && lane.setting == LIGHT);
    assert!(lane.keys.len() < 40, "{} keys", lane.keys.len());
    assert!(!show.held_by_hand(LIGHT) && show.held_by_hand(OTHER), "let go of, to see the curve");
    show.stop_timeline();
    let begun = show.now;
    play(&mut show, begun + 2.0, still);
    close(number(&show, LIGHT), 0.1);
    let begun = show.now;
    show.start_timeline(0, 0.0);
    play(&mut show, begun + 1.0, still);
    close(number(&show, LIGHT), 0.1);
    for at in [2.5, 3.0, 3.4, 4.0, 4.8, 5.5] {
        play(&mut show, begun + at, still);
        close(number(&show, LIGHT), if at < 5.0 { hand(at) } else { 0.0 });
    }
    // Held until the end of the recording, at 6 s; then the scene.
    play(&mut show, begun + 7.0, still);
    close(number(&show, LIGHT), 0.1);
}

#[test]
fn a_curve_stops_where_the_hand_let_go() {
    let mut show = show();
    show.launch_scene(0);
    show.start_recording(0, 0.0);
    play(&mut show, 1.0, still);
    show.set_from_controller(LIGHT, Value::Number(0.9));
    play(&mut show, 2.0, still);
    show.launch_scene(1);
    play(&mut show, 4.0, still);
    show.stop_recording();
    let keys = &show.timelines[0].lanes[0].keys;
    assert!((keys.last().unwrap().beat - 2.0).abs() < 0.05, "{keys:?}");
    // Taken again later: what showed in between is in the curve.
    let mut show = self::show();
    show.launch_scene(0);
    show.start_recording(0, 0.0);
    play(&mut show, 1.0, still);
    show.set_from_controller(LIGHT, Value::Number(0.9));
    play(&mut show, 2.0, still);
    show.launch_scene(1);
    play(&mut show, 3.0, still);
    show.set_from_controller(LIGHT, Value::Number(0.6));
    play(&mut show, 4.0, still);
    show.stop_recording();
    let value = |at: f32| show.timelines[0].lanes[0].value_at(at);
    let level = |at: f32| if let Some(Value::Number(v)) = value(at) { v } else { -1.0 };
    close(level(1.5), 0.9);
    close(level(2.5), 0.2);
    close(level(3.5), 0.6);
    assert_eq!(value(4.5), None);
}

#[test]
fn a_part_played_again_takes_the_place_of_the_old_one() {
    let mut show = show();
    for (at, v) in [(0.0, 0.0), (2.0, 0.2), (4.0, 0.4), (8.0, 0.8)] {
        show.timelines[0].set_key(LIGHT, at, Value::Number(v));
    }
    show.start_recording(0, 0.0);
    play(&mut show, 3.0, still);
    play(&mut show, 5.0, |show, _| show.set_from_controller(LIGHT, Value::Number(1.0)));
    show.stop_recording();
    let lane = &show.timelines[0].lanes[0];
    assert!(!lane.only_between, "its option stays");
    let level = |at: f32| if let Some(Value::Number(v)) = lane.value_at(at) { v } else { -1.0 };
    for (at, v) in [(1.0, 0.1), (4.0, 1.0), (8.0, 0.8)] {
        close(level(at), v);
    }
    assert!(lane.keys.is_sorted_by(|a, b| a.beat < b.beat));
}

#[test]
fn a_media_put_on_a_surface_becomes_a_block_but_not_a_scene_s() {
    let mut show = show();
    show.scenes[1].state.set(Setting::SurfaceMedia(1), Value::Media(Some(2)));
    show.start_recording(0, 0.0);
    play(&mut show, 1.0, still);
    show.set_surface_media(1, 3);
    play(&mut show, 2.0, still);
    show.set_surface_media(1, 4);
    play(&mut show, 3.0, still);
    show.launch_scene(1);
    play(&mut show, 4.0, still);
    show.stop_recording();
    let clips: Vec<_> = blocks(&show).into_iter().filter(|(p, ..)| matches!(p, Plays::Clip { .. })).collect();
    assert_eq!(clips, [(Plays::Clip { surface: 1, media: 3 }, 1.0, 1.0), (Plays::Clip { surface: 1, media: 4 }, 2.0, 1.0)]);
}

#[test]
fn it_ends_by_itself_at_the_end_at_a_jump_and_when_the_timeline_leaves() {
    for (length, ends) in [(4.0, "the end"), (100.0, "a jump"), (100.0, "stopped")] {
        let mut show = show();
        show.timelines[0].length = length;
        show.timelines[0].at_end = AtEnd::Loop;
        show.start_recording(0, 0.0);
        play(&mut show, 3.0, still);
        show.launch_scene(0);
        play(&mut show, 3.5, still);
        match ends {
            "a jump" => show.seek_timeline(1.0),
            "stopped" => show.stop_timeline(),
            _ => {}
        }
        play(&mut show, 5.0, still);
        assert!(!show.records(0), "{ends}");
        assert_eq!(blocks(&show).len(), 1, "{ends}");
        assert!(blocks(&show)[0].2 <= 1.0);
    }
}

#[test]
fn what_the_timeline_plays_itself_is_not_recorded_again() {
    let mut show = show();
    show.scenes[0].state.set(Setting::SurfaceMedia(1), Value::Media(Some(2)));
    show.timelines[0].add_block(1.0, 2.0, 0, Plays::Scene(0));
    show.timelines[0].add_block(1.0, 2.0, 1, Plays::Cue(0));
    show.timelines[0].set_key(OTHER, 1.0, Value::Number(1.0));
    let before = show.timelines.clone();
    show.start_recording(0, 0.0);
    play(&mut show, 9.0, still);
    show.stop_recording();
    assert_eq!(show.timelines, before);
}

#[test]
fn it_starts_in_edit_only_and_what_it_names_cannot_move_under_it() {
    let mut show = show();
    show.mode = Mode::Live;
    show.start_recording(0, 0.0);
    assert!(!show.records(0) && show.running_timeline().is_none());
    show.mode = Mode::Edit;
    show.start_recording(0, 0.0);
    play(&mut show, 1.0, still);
    show.launch_scene(1);
    play(&mut show, 2.0, still);
    show.delete_scene(0);
    assert!(!show.records(0), "written before the scenes move");
    assert_eq!(blocks(&show)[0].0, Plays::Scene(0), "the same scene, at its new place");
}

#[test]
fn a_timeline_deleted_meanwhile_does_not_get_the_recording_of_another() {
    let mut show = show();
    show.new_timeline();
    show.start_recording(1, 0.0);
    play(&mut show, 1.0, still);
    show.launch_scene(1);
    play(&mut show, 2.0, still);
    show.new_timeline();
    show.delete_timeline(0);
    assert_eq!(show.timelines.iter().map(|t| t.blocks.len()).collect::<Vec<_>>(), [1, 0]);
    assert!(show.running_at(0).is_some(), "it goes on");
}

#[test]
fn a_recording_is_one_step_to_undo() {
    let mut show = show();
    let mut patch = sl_show::Show::new();
    let mut history = History::new(&mut show, &patch, &[]);
    show.start_recording(0, 0.0);
    play(&mut show, 1.0, still);
    show.launch_scene(1);
    play(&mut show, 3.0, |show, at| show.set_from_controller(OTHER, Value::Number(level((at - 1.0) / 2.0))));
    show.stop_recording();
    assert!(history.look(&mut show, &mut patch, &[]));
    assert_eq!((show.timelines[0].blocks.len(), show.timelines[0].lanes.len()), (1, 1));
    show.stop_timeline();
    assert!(matches!(history.undo(&mut show, &mut patch, &[]), Answer::Done { .. }));
    assert!(show.timelines[0].blocks.is_empty() && show.timelines[0].lanes.is_empty());
}

#[test]
fn a_curve_is_never_further_than_close_from_what_was_played() {
    let played = |i: u16| {
        let t = f32::from(i) * 0.02;
        (t * 1.3).sin().mul_add(0.3, 0.5) + if i.is_multiple_of(97) { 0.15 } else { 0.0 }
    };
    let mut trace = Trace::default();
    for i in 0..3000 {
        trace.add(f32::from(i) * 0.02, Value::Number(played(i)));
    }
    let lane = Lane { setting: LIGHT, keys: trace.keys(), only_between: true };
    assert!(lane.keys.len() < 900, "{} keys for 3000 values", lane.keys.len());
    for i in 0..3000 {
        let Some(Value::Number(v)) = lane.value_at(f32::from(i) * 0.02) else { panic!("nothing at {i}") };
        assert!((v - played(i)).abs() <= CLOSE * 1.5, "{v} instead of {} at {i}", played(i));
    }
}

#[test]
fn a_choice_changes_at_once_and_colours_glide() {
    let mut trace = Trace::default();
    for i in 0..100_u8 {
        trace.add(f32::from(i) * 0.02, Value::Flag(i >= 50));
    }
    let lane = Lane { setting: Setting::FixturePixelMap(0), keys: trace.keys(), only_between: true };
    assert_eq!([0.9, 1.0].map(|at| lane.value_at(at)), [Some(Value::Flag(false)), Some(Value::Flag(true))]);
    assert!(lane.keys.len() <= 4);
    let mut trace = Trace::default();
    for i in 0..=200_u8 {
        trace.add(f32::from(i) * 0.02, Value::Color(egui::Color32::from_rgb(i, 200 - i, 0)));
    }
    assert!(trace.keys().len() <= 4, "a straight line");
}
