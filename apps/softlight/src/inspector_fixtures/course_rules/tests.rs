//! Tests of the named buttons on mixed selections (`course_rules.rs`):
//! the user's Hero Spot 90, a built-in Lyre basique (no course) and, when
//! the samples are there, the BeskydBeam.

use super::*;
use crate::inspector_fixtures::rules::rows;
use crate::model::Kind;
use crate::patch_bridge::{GroupChoice, add};
use crate::real_types::courses::tests::{beskyd_beam, hero_spot};
use sl_show::{Address, Command, Fixture, FixtureId, Position, builtin};

/// A Hero Spot 90 (0), a Lyre basique (1) and, when there, a BeskydBeam (2).
fn rig() -> (Show, bool) {
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    patch.apply(Command::AddType(hero_spot())).unwrap();
    let hero = patch.patch().types.len() - 1;
    let fixture = |id: u32, ty: usize| Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode: 0, address: Some(Address { universe: 1, channel: 1 + u16::try_from(id).unwrap() * 40 }), position: Position::default() };
    let mut fixtures = vec![fixture(1, hero), fixture(2, builtin::MOVING_HEAD)];
    let beam = beskyd_beam();
    let has_beam = beam.is_some();
    if let Some(beam) = beam {
        patch.apply(Command::AddType(beam)).unwrap();
        fixtures.push(fixture(3, patch.patch().types.len() - 1));
    }
    add(&mut show, &mut patch, fixtures, Kind::MovingHead, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    (show, has_beam)
}

/// The row of `attribute` for the whole selection.
fn row_of(show: &Show, attribute: Attribute) -> Row {
    let all: Vec<usize> = (0..show.elements.len()).collect();
    rows(show, &all).into_iter().find(|r| r.attribute == attribute).unwrap()
}

/// The DMX value (0..255) a fixture's channel takes for `value`.
fn dmx(show: &Show, index: usize, attribute: Attribute, value: f32) -> u16 {
    course_of(show, index, attribute).unwrap().dmx(value)
}

/// The value given to fixture `index`, if any.
fn given(values: &Values, index: usize) -> Option<f32> {
    values.iter().find(|(i, _)| *i == index).map(|(_, v)| *v)
}

#[test]
fn a_gobo_by_name_gives_each_model_its_own_and_leaves_the_others() {
    let (show, has_beam) = rig();
    let row = row_of(&show, Attribute::Gobo1);
    let values = named_range(&show, &row, "Gobo tournant", "Gobo 3");
    assert_eq!(dmx(&show, 0, Attribute::Gobo1, given(&values, 0).unwrap()), 60, "the Hero's 50-70");
    assert_eq!(given(&values, 1), None, "the Lyre basique has no named gobos: left alone");
    if has_beam {
        assert_eq!(dmx(&show, 2, Attribute::Gobo1, given(&values, 2).unwrap()), 37, "the BeskydBeam's own « Gobo 3 », 32-42");
    }
}

#[test]
fn a_strobe_in_hertz_is_the_same_speed_on_every_model() {
    let (show, has_beam) = rig();
    let row = row_of(&show, Attribute::Strobe);
    let values = shutter(&show, &row, &ShutterChoice::Strobe(10.0));
    let hero = course_of(&show, 0, Attribute::Strobe).unwrap();
    let hz = |i: usize, course: &Course| course.functions.at(crate::real_types::courses::raw(given(&values, i).unwrap())).and_then(|(_, f)| f.physical_at(crate::real_types::courses::raw(given(&values, i).unwrap())));
    assert!((hz(0, hero).unwrap() - 10.0).abs() < 0.1);
    if has_beam {
        let beam = course_of(&show, 2, Attribute::Strobe).unwrap();
        assert!((hz(2, beam).unwrap() - 10.0).abs() < 0.1);
    }
    let open = shutter(&show, &row, &ShutterChoice::Open);
    assert_eq!(dmx(&show, 0, Attribute::Strobe, given(&open, 0).unwrap()), 253);
    let closed = shutter(&show, &row, &ShutterChoice::Closed);
    assert_eq!(dmx(&show, 0, Attribute::Strobe, given(&closed, 0).unwrap()), 2);
}

#[test]
fn a_rotation_turns_each_way_at_a_speed() {
    let (show, _) = rig();
    let row = row_of(&show, Attribute::Gobo1Rotation);
    let right = rotation(&show, &row, Way::Right, 1.0);
    assert_eq!(dmx(&show, 0, Attribute::Gobo1Rotation, given(&right, 0).unwrap()), 10, "fastest clockwise");
    let stop = rotation(&show, &row, Way::Stop, 0.0);
    assert_eq!(dmx(&show, 0, Attribute::Gobo1Rotation, given(&stop, 0).unwrap()), 4);
}

#[test]
fn a_plain_channel_follows_a_described_slider() {
    let (show, _) = rig();
    let pan = row_of(&show, Attribute::Pan);
    let values = within(&show, &pan, &hero_function(&show, Attribute::Pan, "Pan"), Within::Physical(0.0));
    let hero = given(&values, 0).unwrap();
    assert!((hero - 0.5).abs() < 1e-3, "0° is the middle of -270..270");
    assert_eq!(given(&values, 1), Some(hero), "the Lyre basique's pan moves with it");
}

#[test]
fn a_function_and_a_place_within_it() {
    let (show, _) = rig();
    let row = row_of(&show, Attribute::Gobo1);
    let scroll = function(&show, &row, &hero_function(&show, Attribute::Gobo1, "Défilement horaire"));
    assert_eq!(dmx(&show, 0, Attribute::Gobo1, given(&scroll, 0).unwrap()), 134, "its default");
    let prism = row_of(&show, Attribute::Prism);
    let turning = within(&show, &prism, &hero_function(&show, Attribute::Prism, "Prisme tournant"), Within::Fraction(1.0));
    assert_eq!(dmx(&show, 0, Attribute::Prism, given(&turning, 0).unwrap()), 255);
    let half = within(&show, &prism, &hero_function(&show, Attribute::Prism, "Prisme tournant"), Within::Physical(183.0));
    assert!((194..=196).contains(&dmx(&show, 0, Attribute::Prism, given(&half, 0).unwrap())));
}

/// The Hero Spot's (fixture 0's) function `name` of `attribute`.
fn hero_function(show: &Show, attribute: Attribute, name: &str) -> Function {
    course_of(show, 0, attribute).unwrap().functions.all().iter().find(|f| f.name == name).unwrap().clone()
}

#[test]
fn another_model_s_function_of_another_name_moves_too_and_is_counted() {
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    for ty in [hero_spot(), crate::real_types::courses::tests::other_head()] {
        patch.apply(Command::AddType(ty)).unwrap();
    }
    let count = patch.patch().types.len();
    let fixture = |id: u32, ty: usize| Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode: 0, address: None, position: Position::default() };
    add(&mut show, &mut patch, vec![fixture(1, count - 2), fixture(2, count - 1)], Kind::MovingHead, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    let tilt = row_of(&show, Attribute::Tilt);
    let like = hero_function(&show, Attribute::Tilt, "Tilt");
    let values = within(&show, &tilt, &like, Within::Physical(45.0));
    let other = given(&values, 1).expect("« Tilt 1 » does the same thing: it moves");
    assert!((other - 0.75).abs() < 0.01, "45° of -90..90: {other}");
    assert_eq!(reach(&show, &tilt, &like), 2);
    let gobo = row_of(&show, Attribute::Gobo1);
    assert_eq!(reach(&show, &gobo, &hero_function(&show, Attribute::Gobo1, "Défilement horaire")), 1, "the other model cannot scroll its wheel");
}
