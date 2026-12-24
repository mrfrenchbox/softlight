//! Tests of the review's rules for the Palettes panel: asking before
//! playing risky tiles on every fixture, letting go of everything,
//! movements that never jump (switched, slowed, started over a cue,
//! stopped over a scene's timeline), a white emitter that never goes
//! black, names that cannot be told apart, the catalogue read once, and
//! the cost of a frame with 50 fixtures.

use super::tests::{HEROES, find, play, rig, rig_with};
use super::*;
use crate::fixtures::{AttributeEffect, Wave};
use crate::model::{Cue, Focus};
use crate::state::{Setting, State, Value};
use crate::timeline::Timeline;

/// Seconds between two ticks of the tests.
const TICK: f64 = 0.02;
/// The biggest step of a head between two ticks that is not a jump (a
/// sine of 60° over 8 beats at 120 BPM moves about 0.002 per tick).
const NO_JUMP: f32 = 0.01;

/// A type from a hand-written GDTF description of `channels`.
fn gdtf(name: &str, channels: &str) -> sl_show::FixtureType {
    let xml = format!(r#"<GDTF><FixtureType Name="{name}" Manufacturer="Test"><DMXModes><DMXMode Name="Standard"><DMXChannels>{channels}</DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#);
    sl_gdtf::description::parse(&xml).unwrap().fixture_type
}

/// One channel of a description.
fn channel(offset: u8, attribute: &str, functions: &str) -> String {
    format!(r#"<DMXChannel DMXBreak="1" Offset="{offset}"><LogicalChannel Attribute="{attribute}">{functions}</LogicalChannel></DMXChannel>"#)
}

/// Plays ticks from now for `seconds`; the biggest step of fixture 0's
/// pan between two ticks.
fn biggest_step(show: &mut Show, seconds: f64) -> f32 {
    let from = show.now;
    let pan = |show: &Show| show.output.number(Setting::Attr(0, Attribute::Pan), 0.5);
    let mut before = pan(show);
    let mut biggest = 0.0_f32;
    let mut now = from;
    while now < from + seconds {
        now += TICK;
        show.update(now);
        biggest = biggest.max((pan(show) - before).abs());
        before = pan(show);
    }
    biggest
}

#[test]
fn with_nothing_selected_risky_tiles_are_asked_first() {
    let ask = |action: Action| needs_confirmation(&action, true);
    assert!(ask(Action::Position(aim::Look::Audience)));
    assert!(ask(Action::Intensity(0.75)) && ask(Action::Intensity(1.0)));
    assert!(!ask(Action::Intensity(0.5)) && !ask(Action::Intensity(0.0)));
    assert!(ask(Action::Shutter(ShutterChoice::Strobe(catalog::STROBE_FAST))));
    assert!(!ask(Action::Shutter(ShutterChoice::Open)) && !ask(Action::Position(aim::Look::Center)));
    assert!(!needs_confirmation(&Action::Intensity(1.0), false), "a selection is never asked");
    assert!((catalog::STROBE_FAST - 10.0).abs() < f32::EPSILON, "strobe rapide: 10 Hz");
}

#[test]
fn tout_relacher_and_revenir_with_nothing_selected_let_go_of_every_fixture() {
    let (mut show, _) = rig();
    play(&mut show, &[], Family::Intensity, "50 %");
    assert!(show.held_by_hand(Setting::FixtureIntensity(1)));
    show.revert_all_fixtures();
    assert!(!(0..show.elements.len()).any(|i| show.held_by_hand(Setting::FixtureIntensity(i))));
    play(&mut show, &[], Family::Intensity, "50 %");
    show.focus = Focus::Fixtures;
    show.selection.clear();
    show.revert_selection();
    assert!(!(0..show.elements.len()).any(|i| show.held_by_hand(Setting::FixtureIntensity(i))), "« Revenir à la scène » with nothing selected");
}

#[test]
fn a_running_movement_changed_in_any_way_never_jumps() {
    let (mut show, _) = rig();
    play(&mut show, &HEROES, Family::Movement, "Cercle");
    let steady = biggest_step(&mut show, 3.0);
    assert!(steady > 0.0 && steady < NO_JUMP, "{steady}");
    // Another shape.
    play(&mut show, &HEROES, Family::Movement, "Ballyhoo");
    let switched = biggest_step(&mut show, 2.0);
    assert!(switched < NO_JUMP, "switching the shape: {switched}");
    // ÷2, a bigger size, another spread: what the panel's controls give.
    for choices in [Choices { beats: 4.0, ..Choices::default() }, Choices { beats: 4.0, degrees: 120.0, ..Choices::default() }, Choices { beats: 4.0, degrees: 120.0, spread: moves::Spread::Together, ..Choices::default() }] {
        show.selection = HEROES.into_iter().collect();
        let changes = changes(&show, &HEROES, &Action::Move(moves::Pattern::Ballyhoo), choices);
        give(&mut show, changes);
        let step = biggest_step(&mut show, 2.0);
        assert!(step < NO_JUMP, "{choices:?}: {step}");
    }
}

#[test]
fn starting_a_movement_a_cue_already_plays_does_not_dip() {
    let (mut show, _) = rig();
    let mut state = State::default();
    let fx = AttributeEffect { wave: Wave::Sine, bars: 2.0, size: 0.1, phase: 0.0, adapt: true };
    state.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(fx));
    state.set(Setting::AttrFx(1, Attribute::Pan), Value::Effect(fx));
    show.cues.push(Cue { name: "Balayage".to_owned(), state, timeline: Timeline::default(), trigger: Default::default(), cell: None });
    show.toggle_cue(0);
    biggest_step(&mut show, 2.0);
    play(&mut show, &HEROES, Family::Movement, "Vague pan");
    let step = biggest_step(&mut show, 1.0);
    assert!(step < NO_JUMP, "{step}");
}

#[test]
fn stop_holds_still_a_movement_the_scenes_timeline_plays() {
    let (mut show, _) = rig();
    let fx = AttributeEffect { wave: Wave::Sine, bars: 2.0, size: 0.1, phase: 0.0, adapt: true };
    let mut timeline = Timeline { looped: true, length_beats: 8.0, ..Timeline::default() };
    timeline.set_key(Setting::AttrFx(0, Attribute::Pan), 0.0, Value::Effect(fx));
    show.scenes.push(crate::model::Scene { name: "Avec timeline".to_owned(), state: State::default(), timeline, fade: 0.0, skip_auto: false, cell: None });
    show.launch_scene(show.scenes.len() - 1);
    biggest_step(&mut show, 1.0);
    assert!(show.output.effect(Setting::AttrFx(0, Attribute::Pan)).is_some_and(|fx| fx.size > 0.0), "the timeline plays it");
    let stops = stop_moves(&show, &[0]);
    assert!(!stops.is_empty());
    give(&mut show, stops);
    biggest_step(&mut show, 2.0);
    let rest = show.attr_default(0, Attribute::Pan);
    assert!((show.output.number(Setting::Attr(0, Attribute::Pan), rest) - rest).abs() < 1e-5, "held still over the timeline");
}

#[test]
fn a_white_only_fixture_takes_the_colours_brightness() {
    let white = gdtf("Blanc seul", &[channel(1, "Dimmer", r#"<ChannelFunction Name="Dimmer" Attribute="Dimmer" DMXFrom="0/1"/>"#), channel(2, "ColorAdd_W", r#"<ChannelFunction Name="Blanc" Attribute="ColorAdd_W" DMXFrom="0/1"/>"#)].concat());
    let (mut show, _) = rig_with(vec![white]);
    let lamp = show.elements.len() - 1;
    play(&mut show, &[lamp], Family::Color, "Jaune");
    let shown = show.live.color(Setting::FixtureColor(lamp), Color32::BLACK);
    assert!(shown.r() == shown.g() && shown.g() == shown.b() && shown.r() > 150, "a bright grey, never black: {shown:?}");
}

#[test]
fn a_name_twice_in_one_function_is_never_guessed_on_another_type() {
    let gobos = r#"<ChannelFunction Name="Gobo tournant" Attribute="Gobo1" DMXFrom="0/1"><ChannelSet DMXFrom="0/1" Name="Ouvert"/><ChannelSet DMXFrom="50/1" Name="Gobo 3"/><ChannelSet DMXFrom="100/1" Name="Gobo 3"/><ChannelSet DMXFrom="150/1" Name="Gobo 4"/></ChannelFunction>"#;
    let twice = gdtf("Gobos en double", &channel(1, "Gobo1", gobos));
    let (mut show, _) = rig_with(vec![twice]);
    let other = show.elements.len() - 1;
    let three = tiles(&show).into_iter().find(|t| t.family == Family::Gobo && t.label == "Gobo 3" && t.row.contains("Hero")).unwrap();
    super::tests::click(&mut show, &[0, other], &three);
    assert!(show.live.contains(Setting::Attr(0, Attribute::Gobo1)), "the Hero takes its own");
    assert!(!show.live.contains(Setting::Attr(other, Attribute::Gobo1)), "two « Gobo 3 »: left alone");
    let four = tiles(&show).into_iter().find(|t| t.family == Family::Gobo && t.label == "Gobo 4" && t.row.contains("Hero")).unwrap();
    super::tests::click(&mut show, &[0, other], &four);
    assert!(show.live.contains(Setting::Attr(other, Attribute::Gobo1)), "one « Gobo 4 »: its own");
}

#[test]
fn the_catalogue_is_read_again_only_when_types_or_palettes_change() {
    let (mut show, _) = rig();
    let mut catalogue = Catalogue::default();
    let first = catalogue.tiles(&show);
    show.update(1.0);
    assert!(std::sync::Arc::ptr_eq(&first, &catalogue.tiles(&show)), "nothing changed: not read again");
    show.palettes.push(crate::fixture_palettes::Palette { name: "Chant".to_owned(), pool: crate::fixture_palettes::Pool::Position, color: None, values: Vec::new() });
    let again = catalogue.tiles(&show);
    assert!(!std::sync::Arc::ptr_eq(&first, &again) && again.len() == first.len() + 1);
}

#[test]
fn a_frame_of_the_panel_with_fifty_fixtures_stays_cheap() {
    let fifty: Vec<sl_show::FixtureType> = (0..44).map(|_| crate::real_types::courses::tests::hero_spot()).collect();
    let (show, _) = rig_with(fifty);
    assert!(show.elements.len() >= 49, "{}", show.elements.len());
    let started = std::time::Instant::now();
    let rounds = 10;
    for _ in 0..rounds {
        let all = tiles(&show);
        let targets = targets(&show);
        let active = all.iter().filter(|t| is_active(&show, &changes(&show, &targets, &t.action, show.tile_choices))).count();
        assert!(active < all.len());
    }
    let per_frame = started.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds);
    println!("panneau Palettes, {} projecteurs, tout visible, rien de sélectionné : {per_frame:.2} ms par image", show.elements.len());
    assert!(per_frame < 250.0, "{per_frame} ms");
}

/// Keeps `find` used here too (it reads tiles the way the panel does).
#[test]
fn every_family_has_its_tiles_in_the_rig() {
    let (show, _) = rig();
    for (family, label) in [(Family::Color, "Rouge"), (Family::Position, "Public"), (Family::Movement, "Cercle"), (Family::Intensity, "Plein feu")] {
        assert_eq!(find(&show, family, label).label, label);
    }
}
