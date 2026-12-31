//! Fixtures put in another mode, through the history: what the new mode
//! cannot do comes back with Ctrl+Z, and what played since stays on its
//! own channel, whatever was done in between.

use super::random::Dice;
use super::*;
use crate::fixture_change::{Wanted, change};
use crate::fixtures::{Attribute, AttributeEffect, Wave};
use crate::real_types::new_places::tests::two_modes;
use crate::state::State;

/// « Long » and « Court », the modes of « Lyre à modes » (`two_modes`).
const LONG: usize = 0;
const SHORT: usize = 1;

/// How many things the channels of « Lyre à modes » do (`channel`).
const CHANNELS: u16 = 9;

/// `count` « Lyre à modes » in « Long », numbered from 1, and a new history.
fn heads(count: usize) -> Bench {
    let ty = builtin::types().len();
    let (mut show, patch) = crate::real_types::tests::rig_of(vec![two_modes()], &vec![ty; count]);
    let history = History::new(&mut show, &patch, &[]);
    Bench { show, patch, history }
}

/// Puts these heads in `mode`.
fn put_in(bench: &mut Bench, heads: &[u32], mode: usize) {
    let wanted = Wanted { fixtures: heads.iter().copied().map(FixtureId).collect(), mode: Some(mode), start: None };
    assert_eq!(change(&mut bench.show, &mut bench.patch, &wanted), Ok(()));
}

/// What the channel of an attribute does in a mode, as a number: the same
/// one when two channels do the same thing.
fn channel(mode: usize, attribute: Attribute) -> Option<u16> {
    use Attribute as A;
    Some(match (mode, attribute) {
        (_, A::Pan) => 0,
        (_, A::Tilt) => 1,
        (_, A::Gobo1) => 2,
        (LONG, A::Gobo2) => 3,
        (SHORT, A::Gobo2) => 4,
        (LONG, A::Zoom) => 5,
        // The programme, the blade at its rank in each mode, the iris.
        (LONG, A::Extra1) => 6,
        (LONG, A::Extra2) | (SHORT, A::Extra1) => 7,
        (SHORT, A::Extra2) => 8,
        _ => return None,
    })
}

/// A value only the channel doing `what` is given.
fn value_for(what: u16, within: f32) -> f32 {
    (f32::from(what) + 0.1 + 0.8 * within) / f32::from(CHANNELS)
}

/// Every value kept or played on a fixture's attribute is one made for its
/// channel in the mode it is in now, and it still is once a tick has seen
/// the patch.
fn no_value_is_on_another_channel(bench: &mut Bench, when: &str) {
    crate::real_types::sync(&mut bench.show, &bench.patch);
    let show = &bench.show;
    let mode = |element: usize| {
        let id = show.elements.get(element).and_then(|e| e.fixture).map(FixtureId);
        id.and_then(|id| bench.patch.patch().fixture(id)).map(|f| f.mode)
    };
    let check = |place: &str, setting: Setting, value: &Value| {
        let (element, attribute, number) = match (setting, value) {
            (Setting::Attr(element, attribute), Value::Number(value)) => (element, attribute, *value),
            (Setting::AttrFx(element, attribute), Value::Effect(effect)) => (element, attribute, effect.size),
            _ => return,
        };
        let what = mode(element).and_then(|mode| channel(mode, attribute));
        let made_for = (number * f32::from(CHANNELS)).floor();
        assert_eq!(what.map(f32::from), Some(made_for), "{when}: {place}, {setting:?} = {number}");
    };
    let state = |place: &str, state: &State| state.iter().for_each(|(setting, value)| check(place, *setting, value));
    state("live", &show.live);
    for (setting, value) in show.output.iter() {
        // A tempo effect (a cue's too) or a fade moves the value for a while.
        let moving = show.fading() || matches!(setting, Setting::Attr(e, a) if show.output.contains(Setting::AttrFx(*e, *a)));
        if !moving {
            check("output", *setting, value);
        }
    }
    let clips = show.scenes.iter().map(|s| (&s.name, &s.state, &s.timeline)).chain(show.cues.iter().map(|c| (&c.name, &c.state, &c.timeline)));
    for (name, values, timeline) in clips {
        state(name, values);
        for (lane, key) in timeline.lanes.iter().flat_map(|lane| lane.keys.iter().map(move |key| (lane, key))) {
            check(name, lane.setting, &key.value);
        }
    }
}

/// Fixture `element`'s value of an attribute in the live state.
fn live(show: &Show, element: usize, attribute: Attribute) -> Option<f32> {
    match show.live.get(Setting::Attr(element, attribute)) {
        Some(Value::Number(value)) => Some(*value),
        _ => None,
    }
}

#[test]
fn a_mode_changed_is_one_step_that_gives_everything_back() {
    let mut bench = heads(3);
    for attribute in [Attribute::Pan, Attribute::Zoom, Attribute::Gobo2, Attribute::Extra1, Attribute::Extra2] {
        let value = value_for(channel(LONG, attribute).unwrap(), 0.5);
        for head in 0..3 {
            bench.show.set_by_hand(Setting::Attr(head, attribute), Value::Number(value));
        }
    }
    bench.show.store_scene();
    bench.look();
    let before = bench.saved();
    put_in(&mut bench, &[1, 2], SHORT);
    assert!(bench.look());
    assert_eq!(bench.history.next_undo(), Some("Mode des projecteurs"));
    let after = bench.saved();
    let blade = Some(value_for(7, 0.5));
    assert_eq!([0, 2].map(|head| live(&bench.show, head, Attribute::Extra1)), [blade, Some(value_for(6, 0.5))]);
    assert_eq!([0, 2].map(|head| live(&bench.show, head, Attribute::Zoom)), [None, Some(value_for(5, 0.5))]);
    for _ in 0..2 {
        assert!(done(&bench.undo()));
        assert_eq!(bench.saved(), before);
        assert!(bench.show.held_by_hand(Setting::Attr(0, Attribute::Zoom)));
        assert!(done(&bench.redo()));
        assert_eq!(bench.saved(), after);
        assert!(!bench.look(), "a tick after it is not a step");
    }
}

#[test]
fn a_scene_launched_since_the_change_stays_on_its_channels() {
    let mut bench = heads(1);
    for (attribute, within) in [(Attribute::Extra1, 0.1), (Attribute::Extra2, 0.2)] {
        bench.show.set_by_hand(Setting::Attr(0, attribute), Value::Number(value_for(channel(LONG, attribute).unwrap(), within)));
    }
    bench.show.store_scene();
    bench.look();
    put_in(&mut bench, &[1], SHORT);
    bench.look();
    bench.show.launch_scene(0);
    bench.show.update(0.1);
    bench.look();
    assert!(done(&bench.undo()));
    let (programme, blade) = (live(&bench.show, 0, Attribute::Extra1), live(&bench.show, 0, Attribute::Extra2));
    assert_eq!((programme, blade), (None, Some(value_for(7, 0.2))), "the blade the scene plays, not the programme it lost");
    assert!(bench.show.output.contains(Setting::Attr(0, Attribute::Extra2)) && !bench.show.output.contains(Setting::Attr(0, Attribute::Extra1)));
    no_value_is_on_another_channel(&mut bench, "undone");
    assert!(done(&bench.redo()));
    assert_eq!(live(&bench.show, 0, Attribute::Extra1), Some(value_for(7, 0.2)));
    no_value_is_on_another_channel(&mut bench, "redone");
}

#[test]
fn a_knob_turned_since_the_change_is_followed_to_the_same_channel() {
    let mut bench = heads(1);
    let (programme, blade) = (Setting::Attr(0, Attribute::Extra1), Setting::Attr(0, Attribute::Extra2));
    bench.show.set_by_hand(programme, Value::Number(value_for(6, 0.1)));
    bench.look();
    bench.show.set_by_hand(blade, Value::Number(value_for(7, 0.1)));
    bench.look();
    put_in(&mut bench, &[1], SHORT);
    bench.look();
    // The blade's knob: at the programme's old rank in this mode.
    bench.show.set_from_controller(Setting::Attr(0, Attribute::Extra1), Value::Number(value_for(7, 0.9)));
    assert!(done(&bench.undo()));
    assert_eq!(bench.show.live.get(blade), Some(&Value::Number(value_for(7, 0.9))), "where the knob left it");
    assert_eq!(bench.show.live.get(programme), Some(&Value::Number(value_for(6, 0.1))));
    assert!(bench.show.held_by_hand(blade) && bench.show.held_by_hand(programme));
    // The step that set the blade is gone, the programme's is not.
    assert!(done(&bench.undo()));
    assert_eq!(bench.show.live.get(programme), None);
    assert_eq!(bench.show.live.get(blade), Some(&Value::Number(value_for(7, 0.9))));
    assert_eq!(bench.undo(), Answer::Nothing);
}

/// One random edit on « Lyre à modes » fixtures; `next`: a number for a name.
fn edit(bench: &mut Bench, dice: &mut Dice) {
    let count = bench.show.elements.len();
    let head = dice.roll(count);
    let id = bench.show.elements[head].fixture.unwrap();
    let mode = bench.patch.patch().fixture(FixtureId(id)).unwrap().mode;
    let (attribute, value) = pick(mode, dice);
    let show = &mut bench.show;
    match dice.roll(12) {
        0..3 => show.set_by_hand(Setting::Attr(head, attribute), Value::Number(value)),
        3 => show.live.set(Setting::AttrFx(head, attribute), Value::Effect(AttributeEffect { wave: Wave::Sine, bars: 1.0, size: value, phase: 0.0, adapt: false })),
        4 => show.store_scene(),
        5 if !show.scenes.is_empty() => {
            let scene = dice.roll(show.scenes.len());
            show.scenes[scene].timeline.set_key(Setting::Attr(head, attribute), dice.unit() * 4.0, Value::Number(value));
        }
        6 => {
            show.focus = Focus::Fixtures;
            show.selection = [head].into_iter().collect();
            show.new_cue_from_selection();
        }
        7 if count > 2 => {
            let gone = crate::fixture_delete::Wanted::on_plan(show, [head]);
            crate::fixture_delete::delete_wanted(show, &mut bench.patch, &gone).unwrap();
        }
        8 => crate::fixture_change::rename(show, &mut bench.patch, head, &format!("Lyre {}", dice.roll(1000))),
        _ => {
            let others = [head, dice.roll(count)].map(|i| show.elements[i].fixture.unwrap());
            put_in(bench, &others, 1 - mode);
        }
    }
}

/// An attribute of a mode, and a value for its channel.
fn pick(mode: usize, dice: &mut Dice) -> (Attribute, f32) {
    let offered: Vec<(Attribute, u16)> = Attribute::ALL.into_iter().filter_map(|a| Some((a, channel(mode, a)?))).collect();
    let (attribute, what) = offered[dice.roll(offered.len())];
    (attribute, value_for(what, dice.unit()))
}

#[test]
fn random_edits_and_mode_changes_undone_to_the_exact_start_then_redone() {
    for seed in [11, 2027, 555_555] {
        let mut bench = heads(5);
        let mut dice = Dice(seed);
        let start = bench.saved();
        let mut steps = 0;
        for n in 0..120 {
            edit(&mut bench, &mut dice);
            steps += usize::from(bench.look());
            no_value_is_on_another_channel(&mut bench, &format!("seed {seed}, edit {n}"));
        }
        let end = bench.saved();
        for n in 0..steps {
            assert!(done(&bench.undo()), "seed {seed}: undo {n} of {steps}");
            no_value_is_on_another_channel(&mut bench, &format!("seed {seed}, undo {n}"));
        }
        assert_eq!(bench.undo(), Answer::Nothing);
        assert_eq!(bench.saved(), start, "seed {seed}: back to the exact start");
        for n in 0..steps {
            assert!(done(&bench.redo()), "seed {seed}: redo {n} of {steps}");
            no_value_is_on_another_channel(&mut bench, &format!("seed {seed}, redo {n}"));
        }
        assert_eq!(bench.saved(), end, "seed {seed}: forward to the exact end");
    }
}

/// Something that plays: a scene launched, a knob turned, a cue started.
fn play(bench: &mut Bench, dice: &mut Dice) {
    let head = dice.roll(bench.show.elements.len());
    let mode = bench.show.elements[head].fixture.and_then(|id| bench.patch.patch().fixture(FixtureId(id))).unwrap().mode;
    let (attribute, value) = pick(mode, dice);
    let show = &mut bench.show;
    match dice.roll(3) {
        0 if !show.scenes.is_empty() => show.launch_scene(dice.roll(show.scenes.len())),
        1 if !show.cues.is_empty() => show.toggle_cue(dice.roll(show.cues.len())),
        _ => show.set_from_controller(Setting::Attr(head, attribute), Value::Number(value)),
    }
}

#[test]
fn whatever_plays_in_between_no_value_ever_reaches_another_channel() {
    for seed in [5, 909, 31_337, 808_080] {
        let mut bench = heads(4);
        let mut dice = Dice(seed);
        let mut now = 0.0;
        let mut tick = |bench: &mut Bench, when: &str| {
            now += 0.4;
            no_value_is_on_another_channel(bench, when);
            bench.show.update(now);
            no_value_is_on_another_channel(bench, when);
        };
        for n in 0..150 {
            let when = format!("seed {seed}, action {n}");
            match dice.roll(6) {
                0..3 => {
                    edit(&mut bench, &mut dice);
                    bench.look();
                }
                3 => play(&mut bench, &mut dice),
                4 => for _ in 0..=dice.roll(4) {
                    // Refused when a cue it made plays: then nothing moved.
                    bench.undo();
                    tick(&mut bench, &format!("{when}, undone"));
                },
                _ => for _ in 0..=dice.roll(3) {
                    bench.redo();
                    tick(&mut bench, &format!("{when}, redone"));
                },
            }
            tick(&mut bench, &when);
        }
    }
}

#[test]
fn a_forbidden_zone_undone_cuts_the_lasers() {
    use crate::outputs::{OutputKind, Zone, ops};
    let mut bench = Bench::demo();
    ops::run(&egui::Context::default(), &mut bench.show, ops::OutputAction::SetKind(1, OutputKind::Laser));
    assert!(bench.look());
    let mut laser = bench.show.outputs[1].laser_box();
    laser.zones.push(Zone::LOW);
    bench.show.outputs[1].laser = Some(laser);
    assert!(bench.look());
    bench.show.light_lasers();
    assert!(bench.show.laser_on);
    let zones = bench.show.outputs[1].laser_box().zones.len();
    bench.undo();
    assert!(bench.show.outputs[1].laser_box().zones.len() < zones);
    assert!(!bench.show.laser_on);
}

#[test]
fn the_words_of_a_laser_text_and_a_laser_output_are_undone_and_redone() {
    use crate::laser_media::{Drawing, media_of};
    use crate::outputs::{OutputKind, ops};
    let mut bench = Bench::demo();
    let kind = bench.show.outputs[1].kind;
    ops::run(&egui::Context::default(), &mut bench.show, ops::OutputAction::SetKind(1, OutputKind::Laser));
    assert!(bench.look());
    bench.show.library.push(media_of("Texte", Drawing::Text("AVANT".to_owned())));
    let index = bench.show.library.len() - 1;
    assert!(bench.look());
    bench.show.library[index].source = media_of("Texte", Drawing::Text("APRÈS".to_owned())).source;
    assert!(bench.look());
    let words = |bench: &Bench| bench.show.library[index].laser().map(|l| l.drawing.clone());
    bench.undo();
    assert_eq!(words(&bench), Some(Drawing::Text("AVANT".to_owned())));
    bench.redo();
    assert_eq!(words(&bench), Some(Drawing::Text("APRÈS".to_owned())));
    bench.undo();
    bench.undo();
    bench.undo();
    assert_eq!(bench.show.outputs[1].kind, kind);
    assert!(bench.show.library.iter().all(|m| m.laser().is_none()), "the drawings go with the output that brought them");
}
