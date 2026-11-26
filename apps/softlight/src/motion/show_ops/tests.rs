//! The movement rules on a show: adapted cycles, the speed channel, the
//! simulated motors.

use std::path::Path;

use super::*;
use crate::fixtures::{SPOT, WASH, Wave};
use crate::model::{Element, Kind};
use crate::motion::limits::AxisLimits;

/// A show with fixtures « hors patch » of these profiles, at 120 BPM.
fn show_of(profiles: &[crate::fixtures::Profile]) -> Show {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    for (i, profile) in profiles.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)] // a few fixtures
        let x = i as f32;
        show.elements.push(Element { name: format!("Lyre {}", i + 1), kind: Kind::MovingHead, profile: *profile, group: None, pos: egui::Pos2::new(x, 1.0), address: String::new(), locked: false, fixture: None });
    }
    show.bpm = 120.0;
    show
}

/// A sine over `beats`, full travel, from the start of its cycle.
fn sine(beats: f32) -> AttributeEffect {
    AttributeEffect { wave: Wave::Sine, bars: beats / BEATS_PER_BAR, size: 1.0, phase: 0.0, adapt: true }
}

/// Runs the show to `seconds` (one tick at 0, one then).
fn run_to(show: &mut Show, seconds: f64) {
    show.update(0.0);
    show.update(seconds);
}

/// What a sine of `beats` per cycle around the middle gives at `beat`.
fn sine_at(beat: f32, beats: f32) -> f32 {
    0.5 + (beat / beats * std::f32::consts::TAU).sin() * 0.5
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
    assert_eq!(show.fitted_effect(Setting::AttrFx(0, Attribute::Tilt), small, &show.output), small);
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
fn the_speed_channel_is_at_its_fastest_during_an_effect_unless_set() {
    let mut show = show_of(&[SPOT, SPOT]);
    let speed = |show: &Show, i: usize| show.output.get(Setting::Attr(i, Attribute::PanTiltSpeed)).cloned();
    run_to(&mut show, 0.1);
    assert_eq!(speed(&show, 0), None, "no effect: nothing held");
    show.set_attr_effect(&[0, 1], Attribute::Tilt, Some(sine(4.0)), 0.0);
    show.live.set(Setting::Attr(1, Attribute::PanTiltSpeed), Value::Number(0.6));
    run_to(&mut show, 0.1);
    assert_eq!(speed(&show, 0), Some(Value::Number(0.0)), "fastest: 0 on most moving heads");
    assert_eq!(speed(&show, 1), Some(Value::Number(0.6)), "the user's value stays");
    // A type whose speed channel is fastest at the top.
    let mut upside = Limits::PRUDENT;
    upside.speed_fast_end = 1.0;
    show.motion.set("", SPOT.name, upside);
    run_to(&mut show, 0.1);
    assert_eq!(speed(&show, 0), Some(Value::Number(1.0)));
    // An effect with no swing does not move: nothing held.
    show.set_attr_effect(&[0], Attribute::Tilt, Some(AttributeEffect { size: 0.0, ..sine(4.0) }), 0.0);
    run_to(&mut show, 0.1);
    assert_eq!(speed(&show, 0), None);
}

#[test]
fn the_plan_shows_the_head_on_its_way_after_a_jump() {
    let mut show = show_of(&[SPOT]);
    show.live.set(Setting::Attr(0, Attribute::Pan), Value::Number(0.0));
    show.update(0.0);
    assert_eq!(show.drawn_attr(0, Attribute::Pan), 0.0, "opened where it is");
    // A jump to the other end: the prudent pan crosses in 2.5 s.
    show.live.set(Setting::Attr(0, Attribute::Pan), Value::Number(1.0));
    show.update(1.0);
    assert_eq!(show.attr(0, Attribute::Pan), 1.0, "the DMX asks for the end at once");
    assert!((show.drawn_attr(0, Attribute::Pan) - 0.4).abs() < 1e-4, "{}", show.drawn_attr(0, Attribute::Pan));
    show.update(3.0);
    assert_eq!(show.drawn_attr(0, Attribute::Pan), 1.0);
    // Not a pan or tilt: drawn as sent.
    assert_eq!(show.drawn_attr(0, Attribute::Zoom), show.attr(0, Attribute::Zoom));
}

#[test]
fn a_too_fast_effect_shows_a_smaller_swing_on_the_plan() {
    let mut show = show_of(&[SPOT]);
    let fast = AttributeEffect { adapt: false, ..sine(1.0) };
    show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(fast));
    let (mut lowest, mut highest) = (1.0_f32, 0.0_f32);
    for tick in 0..200 {
        show.update(f64::from(tick) * 0.02);
        lowest = lowest.min(show.drawn_attr(0, Attribute::Pan));
        highest = highest.max(show.drawn_attr(0, Attribute::Pan));
    }
    // A 0.5 s cycle at 40 % a second: a fifth of the travel at most.
    assert!(highest - lowest < 0.25, "{lowest}..{highest}");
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

/// A show with one Hero Spot 90 of the hand-written description in its
/// 16-channel mode, patched, its type read with or without its speeds
/// learnt; `None` when the description is not there.
fn hero_show(learn: bool) -> Option<Show> {
    use crate::patch_bridge::{GroupChoice, add};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gdtf-a-tester/Varytec@Hero_Spot_90@softlight/description.xml");
    let read = sl_gdtf::description::parse(&std::fs::read_to_string(path).ok()?).ok()?;
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    if learn {
        show.motion.learn_file(&read.fixture_type.manufacturer, &read.fixture_type.name, &read.motion);
    }
    let mut patch = sl_show::Show::new();
    patch.apply(sl_show::Command::AddType(read.fixture_type)).ok()?;
    let index = patch.patch().types.len() - 1;
    let fixture = sl_show::Fixture { id: sl_show::FixtureId(1), name: "Hero".to_owned(), fixture_type: index, mode: 0, address: None, position: sl_show::Position::default() };
    add(&mut show, &mut patch, vec![fixture], Kind::MovingHead, &GroupChoice::Without).ok()?;
    crate::real_types::sync(&mut show, &patch);
    Some(show)
}

#[test]
fn a_patched_type_turns_over_its_files_travel_even_read_before() {
    let Some(show) = hero_show(false) else { return };
    // Read before softlight kept speeds: the travel is in the patch.
    assert_eq!(show.patch_travel(0, Attribute::Pan), Some(540.0));
    assert_eq!(show.patch_travel(0, Attribute::Tilt), Some(270.0));
    assert_eq!(show.motion_limits(0), Limits::PRUDENT, "540° and 270° at the prudent speeds");
    let Some(learnt) = hero_show(true) else { return };
    assert_eq!(learnt.motion.source("Varytec", "Hero Spot 90"), crate::motion::table::Source::File);
    assert_eq!(learnt.motion_limits(0).tilt, AxisLimits { degrees: 270.0, speed: crate::motion::limits::DEFAULT_TILT_SPEED });
}
