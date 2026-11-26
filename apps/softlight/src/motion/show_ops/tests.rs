//! The movement rules on a show, read side: adapted cycles, limits by
//! type, the travel kept in the patch, the limits in the show file.

use std::path::Path;

use super::*;
use crate::fixtures::{SPOT, WASH};
use crate::motion::limits::AxisLimits;
use crate::motion::table::Source;
use crate::motion::testing::{hero_show, show_of, sine, sine_at};
use crate::state::Value;

/// Runs the show to `seconds` (one tick at 0, one then).
fn run_to(show: &mut Show, seconds: f64) {
    show.update(0.0);
    show.update(seconds);
}

#[test]
fn a_full_pan_on_one_beat_plays_on_sixteen_with_the_prudent_motor() {
    // 540° at 216 °/s: 7.85 s for a sine; at 120 BPM, 15.7 beats: 16.
    let mut show = show_of(&[SPOT]);
    show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(sine(1.0)));
    run_to(&mut show, 1.0);
    let fitted = show.effect_fit(0, Attribute::Pan, &show.output).unwrap();
    assert_eq!((fitted.chosen, fitted.beats), (1.0, 16.0));
    assert!(fitted.changed() && !fitted.too_fast());
    // Two beats in: an eighth of the 16-beat cycle, not a whole 1-beat one.
    let pan = show.output.number(Setting::Attr(0, Attribute::Pan), -1.0);
    assert!((pan - sine_at(2.0, 16.0)).abs() < 1e-3, "{pan}");
}

#[test]
fn adaptation_off_sends_the_effect_as_chosen() {
    let mut show = show_of(&[SPOT]);
    show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(AttributeEffect { adapt: false, ..sine(1.0) }));
    run_to(&mut show, 0.125);
    let fitted = show.effect_fit(0, Attribute::Pan, &show.output).unwrap();
    assert!(!fitted.changed() && fitted.too_fast(), "said too fast, played anyway");
    let pan = show.output.number(Setting::Attr(0, Attribute::Pan), -1.0);
    assert!((pan - sine_at(0.25, 1.0)).abs() < 1e-3, "{pan}");
}

#[test]
fn an_effect_the_motor_follows_is_left_alone() {
    let mut show = show_of(&[SPOT]);
    // A tenth of the tilt (27°) over 4 beats (2 s): 0.47 s needed.
    let small = AttributeEffect { size: 0.1, ..sine(4.0) };
    show.live.set(Setting::AttrFx(0, Attribute::Tilt), Value::Effect(small));
    run_to(&mut show, 0.5);
    assert!(!show.effect_fit(0, Attribute::Tilt, &show.output).unwrap().changed());
    let tilt = show.output.number(Setting::Attr(0, Attribute::Tilt), -1.0);
    assert!((tilt - small.apply(0.5, 1.0)).abs() < 1e-5, "{tilt}");
}

#[test]
fn each_fixture_adapts_to_its_own_type_and_keeps_its_phase() {
    let mut show = show_of(&[SPOT, WASH]);
    // The wash's type turns fast: 540° in 0.5 s.
    let mut fast = Limits::PRUDENT;
    fast.pan = AxisLimits { degrees: 540.0, speed: 1080.0 };
    show.motion.set("", WASH.name, fast);
    show.set_attr_effect(&[0, 1], Attribute::Pan, Some(sine(4.0)), 1.0);
    run_to(&mut show, 1.0);
    let spot = show.effect_fit(0, Attribute::Pan, &show.output).unwrap();
    let wash = show.effect_fit(1, Attribute::Pan, &show.output).unwrap();
    assert_eq!((spot.beats, wash.beats), (16.0, 4.0), "π × 0.5 s = 1.57 s = 3.1 beats: 4 is enough for the wash");
    // The wave's offsets stay: the wash is half a cycle on.
    let fx = show.output.effect(Setting::AttrFx(1, Attribute::Pan)).unwrap();
    assert!((fx.phase - 0.5).abs() < 1e-6);
    let pan = show.output.number(Setting::Attr(1, Attribute::Pan), -1.0);
    assert!((pan - sine_at(2.0 + 2.0, 4.0)).abs() < 1e-3, "{pan}");
}

#[test]
fn pan_and_tilt_of_a_fixture_keep_one_cycle() {
    let mut show = show_of(&[SPOT]);
    // A figure: the tilt alone (135°, 2.4 s) would play on 8 beats, the pan 16.
    show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(sine(1.0)));
    show.live.set(Setting::AttrFx(0, Attribute::Tilt), Value::Effect(AttributeEffect { phase: 0.25, size: 0.5, ..sine(1.0) }));
    run_to(&mut show, 0.5);
    let pan = show.effect_fit(0, Attribute::Pan, &show.output).unwrap();
    let tilt = show.effect_fit(0, Attribute::Tilt, &show.output).unwrap();
    assert_eq!((pan.beats, tilt.beats), (16.0, 16.0));
    // Chosen apart, each keeps its own.
    show.live.set(Setting::AttrFx(0, Attribute::Tilt), Value::Effect(AttributeEffect { phase: 0.25, size: 0.5, ..sine(2.0) }));
    run_to(&mut show, 0.5);
    assert_eq!(show.effect_fit(0, Attribute::Tilt, &show.output).unwrap().beats, 8.0);
}

#[test]
fn a_faster_tempo_lengthens_the_cycle_in_beats() {
    let mut show = show_of(&[SPOT]);
    show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(sine(1.0)));
    show.bpm = 240.0;
    run_to(&mut show, 0.5);
    assert_eq!(show.effect_fit(0, Attribute::Pan, &show.output).unwrap().beats, 32.0);
}

#[test]
fn an_effect_saved_before_adaptation_adapts() {
    let old = r#"{"wave":"Sine","bars":0.25,"size":1.0,"phase":0.0}"#;
    let fx: AttributeEffect = serde_json::from_str(old).unwrap();
    assert!(fx.adapt);
    assert_eq!(serde_json::to_string(&fx).unwrap(), old, "written as before while it adapts");
    let off = serde_json::to_string(&AttributeEffect { adapt: false, ..fx }).unwrap();
    assert!(off.ends_with(r#""adapt":false}"#), "{off}");
}

#[test]
fn the_limits_are_saved_with_the_show_and_older_shows_open_without() {
    let mut show = show_of(&[SPOT]);
    let before = crate::document::to_text(&show, &[]).unwrap();
    assert!(!before.contains("\"motion\""), "nothing to save: the file is as before");
    let mut mine = Limits::PRUDENT;
    mine.tilt = AxisLimits { degrees: 220.0, speed: 120.0 };
    show.motion.set("", SPOT.name, mine);
    let text = crate::document::to_text(&show, &[]).unwrap();
    assert!(text != before, "the unsaved-changes check compares this text: it must see the limits");
    let (back, warnings) = crate::document::from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.motion_limits(0), mine);
    // Damaged by hand: put back within range, with a warning.
    let broken = text.replace("\"speed\":120.0", "\"speed\":-5.0");
    let (back, warnings) = crate::document::from_text(&broken, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(back.motion_limits(0).tilt.speed, 1.0);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

#[test]
fn a_malformed_limits_entry_is_dropped_and_the_show_still_opens() {
    let mut show = show_of(&[SPOT, WASH]);
    let mut mine = Limits::PRUDENT;
    mine.pan.speed = 300.0;
    show.motion.set("", SPOT.name, mine);
    show.motion.set("", WASH.name, mine);
    let text = crate::document::to_text(&show, &[]).unwrap();
    let mut canvas: serde_json::Value = serde_json::from_str(&text).unwrap();
    canvas["motion"][0]["limits"] = "beaucoup".into();
    let (back, warnings) = crate::document::from_text(&canvas.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(back.motion_limits(0), Limits::PRUDENT, "the spot's entry is dropped");
    assert_eq!(back.motion_limits(1).pan.speed, 300.0, "the wash's is kept");
    // Not a list at all: one warning, the show opens.
    canvas["motion"] = serde_json::json!({ "pas": "une liste" });
    let (back, warnings) = crate::document::from_text(&canvas.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(back.motion.is_empty());
}

#[test]
fn a_patched_type_turns_over_its_files_travel_even_read_before() {
    // Read before softlight kept speeds: the travel is in the patch.
    let (show, _) = hero_show(false);
    assert_eq!(show.patch_travel(0, Attribute::Pan), Some(540.0));
    assert_eq!(show.patch_travel(0, Attribute::Tilt), Some(270.0));
    assert_eq!(show.motion_limits(0), Limits::PRUDENT, "540° and 270° at the prudent speeds");
    assert!(show.motion.is_empty());
    // Read in the add dialog, then fixtures added: the file's limits.
    let (learnt, _) = hero_show(true);
    assert_eq!(learnt.motion.source("Varytec", "Hero Spot 90"), Source::File);
    assert_eq!(learnt.motion_limits(0).tilt, AxisLimits { degrees: 270.0, speed: crate::motion::limits::DEFAULT_TILT_SPEED });
    assert!(learnt.motion_live.pending.is_empty(), "taken");
}

#[test]
fn a_file_only_browsed_in_the_dialog_leaves_the_show_alone() {
    let mut show = show_of(&[SPOT]);
    let read = crate::motion::testing::hero_description();
    show.motion_live.file_read(&read.fixture_type.manufacturer, &read.fixture_type.name, read.motion);
    let patch = sl_show::Show::new();
    crate::motion::adopt_pending(&mut show, patch.patch());
    assert!(show.motion.is_empty(), "no Hero Spot 90 added: nothing saved");
    assert_eq!(show.motion_live.pending.len(), 1, "still waiting");
}
