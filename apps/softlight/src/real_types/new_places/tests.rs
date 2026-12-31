//! A mode changed under a fixture that is in scenes, cues, curves and MIDI
//! assignments: what follows, what is forgotten, never a value on another
//! channel.

use super::super::tests::rig_of;
use super::super::{courses, sync};
use super::*;
use crate::midi::assignments::ControlRef;
use crate::model::{MidiTarget, Show};
use crate::state::Value;
use sl_show::fixture_type::{Home, Resolution, mode};
use sl_show::functions::{Function, Functions, NamedRange, Range, Unit};
use sl_show::{Attribute as Real, Command, FixtureId, FixtureType, builtin};

/// A function starting at the 8-bit value `from`, with its named ranges.
fn function(attribute: &str, from: u16, sets: &[(&str, u16)]) -> Function {
    let sets = sets.iter().map(|(name, from)| NamedRange { name: (*name).to_owned(), range: Range::new(from * 257, from * 257 + 256), physical: None, slot: None }).collect();
    Function { name: attribute.to_owned(), attribute: attribute.to_owned(), range: Range::new(from * 257, u16::MAX), default: 0, physical: None, unit: Unit::None, wheel: None, depends_on: None, sets }
}

/// « Lyre à modes »: « Long » (pan and tilt on 16 bits, zoom, two gobo
/// wheels, a programme, a blade) and « Court » (pan and tilt on 8 bits, the
/// blade first, its second gobo wheel with other gobos).
pub fn two_modes() -> FixtureType {
    let other = |name: &str| Real::Other(name.to_owned());
    let (fine, coarse) = (Resolution::Fine, Resolution::Coarse);
    let mut long = mode(
        "Long",
        &[(Real::Dimmer, coarse), (Real::Pan, fine), (Real::Tilt, fine), (Real::Zoom, coarse), (Real::Gobo1, coarse), (Real::Gobo2, coarse), (other("Effects1"), coarse), (other("Blade1A"), coarse)].map(|(a, r)| (a, r, Home::ZERO)),
    );
    let mut short = mode("Court", &[(Real::Dimmer, coarse), (Real::Pan, coarse), (Real::Tilt, coarse), (Real::Gobo1, coarse), (Real::Gobo2, coarse), (other("Blade1A"), coarse), (other("Iris2"), coarse)].map(|(a, r)| (a, r, Home::ZERO)));
    let gobos = |sets: &[(&str, u16)], attribute: &str| Functions::new(vec![function(attribute, 0, sets)]);
    for channel in long.channels.iter_mut().chain(&mut short.channels) {
        channel.functions = match channel.attribute {
            Real::Gobo1 => gobos(&[("Ouvert", 0), ("Étoile", 60)], "Gobo1"),
            Real::Gobo2 => gobos(&[("Ouvert", 0), ("Bulles", 60)], "Gobo2"),
            _ => continue,
        };
    }
    // The pan says it is a plain course in one mode, nothing in the other.
    long.channels[1].functions = Functions::new(vec![function("Pan", 0, &[])]);
    short.channels[4].functions = gobos(&[("Ouvert", 0), ("Lignes", 60)], "Gobo2");
    FixtureType { manufacturer: "Test".to_owned(), name: "Lyre à modes".to_owned(), modes: vec![long, short], wheels: Vec::new() }
}

/// Every attribute of « Long » at a value of its own, in a state's order.
const VALUES: [(Attribute, f32); 7] = [
    (Attribute::Pan, 0.1),
    (Attribute::Tilt, 0.2),
    (Attribute::Gobo1, 0.4),
    (Attribute::Gobo2, 0.5),
    (Attribute::Zoom, 0.3),
    (Attribute::Extra1, 0.6),
    (Attribute::Extra2, 0.7),
];

/// What is left of them in « Court »: the pan and the tilt, the first gobo
/// wheel, the blade at its new rank.
const LEFT: [(Attribute, f32); 4] = [(Attribute::Pan, 0.1), (Attribute::Tilt, 0.2), (Attribute::Gobo1, 0.4), (Attribute::Extra1, 0.7)];

/// The attributes' values of fixture 0 in a state, in order.
fn attributes(state: &crate::state::State) -> Vec<(Attribute, f32)> {
    state
        .iter()
        .filter_map(|(setting, value)| match (setting, value) {
            (Setting::Attr(0, a), Value::Number(v)) => Some((*a, *v)),
            _ => None,
        })
        .collect()
}

/// Two « Lyre à modes » in « Long », the first one set everywhere.
fn rig() -> (Show, sl_show::Show) {
    let ty = builtin::types().len();
    let (mut show, patch) = rig_of(vec![two_modes()], &[ty, ty]);
    for (attribute, value) in VALUES {
        show.set_by_hand(Setting::Attr(0, attribute), Value::Number(value));
    }
    show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.9));
    show.set_by_hand(Setting::FixtureColor(0), Value::Color(egui::Color32::RED));
    show.set_by_hand(Setting::Attr(1, Attribute::Extra1), Value::Number(0.8));
    show.update(1.0);
    show.store_scene();
    show.focus = crate::model::Focus::Fixtures;
    show.selection = [0].into_iter().collect();
    show.new_cue_from_selection();
    (show, patch)
}

#[test]
fn a_mode_changed_keeps_what_both_modes_do_and_forgets_the_rest_everywhere() {
    let (mut show, mut patch) = rig();
    assert_eq!(attributes(&show.live), VALUES);
    patch.apply(Command::SetMode(FixtureId(1), 1)).unwrap();
    sync(&mut show, &patch);
    for state in [&show.live, &show.output, &show.scenes[0].state, &show.cues[0].state] {
        assert_eq!(attributes(state), LEFT);
        assert!(state.contains(Setting::FixtureIntensity(0)) && state.contains(Setting::FixtureColor(0)));
    }
    assert!(show.live.contains(Setting::Attr(1, Attribute::Extra1)), "the other one is still in its mode");
    // Nothing moves again as long as the mode stays.
    sync(&mut show, &patch);
    assert_eq!(attributes(&show.live), LEFT);
}

#[test]
fn a_tempo_effect_a_curve_and_a_knob_follow_their_channel() {
    let (mut show, mut patch) = rig();
    let effect = Value::Effect(crate::fixtures::AttributeEffect { wave: crate::fixtures::Wave::Sine, bars: 1.0, size: 0.5, phase: 0.0, adapt: true });
    for attribute in [Attribute::Extra1, Attribute::Extra2, Attribute::Dimmer] {
        show.live.set(Setting::AttrFx(0, attribute), effect.clone());
    }
    for (attribute, value) in VALUES {
        show.scenes[0].timeline.set_key(Setting::Attr(0, attribute), 1.0, Value::Number(value));
    }
    let knob = |number| ControlRef { device: None, channel: 1, kind: sl_midi::control::ControlKind::Cc, number };
    let (blade, programme) = (MidiTarget::of(Setting::Attr(0, Attribute::Extra2)), MidiTarget::of(Setting::Attr(0, Attribute::Extra1)));
    for (number, target) in [(1, blade), (2, programme), (3, MidiTarget::attribute(Attribute::Extra2, vec![0, 1], "Lame"))] {
        show.midi_map.assign(target, knob(number), sl_midi::behaviour::Behaviour::Pickup, |_| String::new());
    }
    patch.apply(Command::SetMode(FixtureId(1), 1)).unwrap();
    sync(&mut show, &patch);
    let fx: Vec<Setting> = show.live.iter().map(|(s, _)| *s).filter(|s| matches!(s, Setting::AttrFx(..))).collect();
    assert_eq!(fx, [Setting::AttrFx(0, Attribute::Dimmer), Setting::AttrFx(0, Attribute::Extra1)]);
    let curves: Vec<Setting> = show.scenes[0].timeline.lanes.iter().map(|lane| lane.setting).collect();
    assert_eq!(curves, LEFT.map(|(a, _)| Setting::Attr(0, a)));
    let knobs: Vec<(u16, &str)> = show.midi_map.assignments.iter().map(|a| (a.control.number, a.target.key.as_str())).collect();
    assert_eq!(knobs, [(1, "Attr(0, Extra1)"), (3, "Extra2:[1]")]);
}

#[test]
fn the_hero_spot_put_in_6_channels_keeps_its_aim_and_its_strobe() {
    let ty = builtin::types().len();
    let (mut show, mut patch) = rig_of(vec![courses::tests::hero_spot()], &[ty]);
    let all: Vec<Attribute> = show.fixture_attributes(0).iter().filter(|a| *a != Attribute::Dimmer).collect();
    for attribute in &all {
        show.live.set(Setting::Attr(0, *attribute), Value::Number(0.5));
    }
    patch.apply(Command::SetMode(FixtureId(1), 1)).unwrap();
    sync(&mut show, &patch);
    use Attribute as A;
    let left: Vec<Attribute> = attributes(&show.live).into_iter().map(|(a, _)| a).collect();
    assert_eq!(left, [A::Strobe, A::Pan, A::Tilt, A::Extra1, A::Extra2]);
    assert_eq!(all.len(), 12, "of the 16 channels: {all:?}");
}

#[test]
fn a_fixture_marked_a_laser_forgets_nothing() {
    let (mut show, patch) = rig();
    show.set_by_hand(Setting::Attr(0, Attribute::Strobe), Value::Number(0.5));
    let before = attributes(&show.live);
    show.set_laser(&[0], true);
    sync(&mut show, &patch);
    assert!(show.real_types.of(0).is_some_and(|t| t.laser));
    assert_eq!(attributes(&show.live), before);
}

#[test]
fn ranges_that_start_elsewhere_or_are_named_otherwise_are_another_use() {
    let ty = two_modes();
    let of = |mode: usize, attribute: Attribute| RealType::of(&ty, &ty.modes[mode], false).courses.get(attribute).cloned();
    let (long, short) = (of(0, Attribute::Gobo2), of(1, Attribute::Gobo2));
    assert!(same_use(long.as_ref(), long.as_ref()));
    assert!(!same_use(long.as_ref(), short.as_ref()), "« Bulles » is not « Lignes »");
    assert!(!same_use(long.as_ref(), None), "named gobos against a plain channel");
    assert!(same_use(of(0, Attribute::Pan).as_ref(), None), "one function from end to end is a plain channel");
    let mut later = long.clone().unwrap();
    later.functions = Functions::new(vec![function("Gobo2", 0, &[("Ouvert", 0), ("Bulles", 61)])]);
    assert!(!same_use(long.as_ref(), Some(&later)));
    // The same start said on 16 bits.
    let mut fine = long.clone().unwrap();
    let mut functions = fine.functions.all().to_vec();
    functions[0].sets[1].range = Range::new(60 * 256, 60 * 256 + 100);
    fine.functions = Functions::new(functions);
    assert!(same_use(long.as_ref(), Some(&fine)));
}

/// Replaces the type of `rig` with `corrected`, and says what is left of
/// fixture 0's values, by the mirror then by the undo history's way.
fn corrected(fixture_type: FixtureType) -> Vec<(Attribute, f32)> {
    let (mut show, mut patch) = rig();
    let before = patch.patch().clone();
    patch.apply(Command::ReplaceType { index: builtin::types().len(), fixture_type, modes: Vec::new() }).unwrap();
    let places = NewPlaces::between(&show.elements, &before, patch.patch());
    let kept: Vec<Attribute> = VALUES.iter().filter_map(|(a, _)| places.setting(Setting::Attr(0, *a))).filter_map(|s| if let Setting::Attr(_, a) = s { Some(a) } else { None }).collect();
    sync(&mut show, &patch);
    let mut left = attributes(&show.live);
    assert_eq!(kept.iter().copied().collect::<std::collections::BTreeSet<_>>(), left.iter().map(|(a, _)| *a).collect(), "undone the same way");
    left.sort_by_key(|(a, _)| a.index());
    left
}

fn sorted(mut values: Vec<(Attribute, f32)>) -> Vec<(Attribute, f32)> {
    values.sort_by_key(|(a, _)| a.index());
    values
}

#[test]
fn a_corrected_type_keeps_the_values_of_the_channels_still_in_their_place() {
    // A gobo's name corrected: the same channel.
    let mut ty = two_modes();
    ty.modes[0].channels[4].functions = Functions::new(vec![function("Gobo1", 0, &[("Ouvert", 0), ("Étoiles", 61)])]);
    assert_eq!(corrected(ty), sorted(VALUES.to_vec()));
    // The zoom was a focus, in truth: its value is for another thing.
    let mut ty = two_modes();
    ty.modes[0].channels[3].attribute = Real::Focus;
    assert_eq!(corrected(ty), sorted(VALUES.iter().copied().filter(|(a, _)| *a != Attribute::Zoom).collect()));
}
