//! The user's Varytec Hero Spot 90, patched in 16 channels at address 1:
//! what the canvas gives it reaches the right DMX values, its shutter is
//! held open, a reset is held then let go, and the plan strobes at the
//! real speed.
//!
//! The values checked come from the hand-written file of
//! `gdtf-a-tester/Varytec@Hero_Spot_90@softlight` (written from the
//! manual, sections 7.3 and 7.4; the zip next to it is what is read): a
//! change to that file changes them. The filter colours and rotation
//! speeds in it are approximations; the DMX ranges are the manual's.

use super::*;
use crate::real_types::Flash;
use crate::real_types::courses::unit;
use crate::state::{Setting, Value};
use sl_show::Position;

/// A show with one Hero Spot 90 (16 channels) at U1.001, synced.
fn rig() -> (Show, sl_show::Show) {
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    patch.apply(Command::AddType(crate::real_types::courses::tests::hero_spot())).unwrap();
    let ty = patch.patch().types.len() - 1;
    let hero = Fixture { id: FixtureId(5), name: "Hero".to_owned(), fixture_type: ty, mode: 0, address: Some(Address { universe: 1, channel: 1 }), position: Position::default() };
    add(&mut show, &mut patch, vec![hero], Kind::MovingHead, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    (show, patch)
}

/// The DMX value of channel `n` (1-based) of the universe.
fn channel(show: &Show, patch: &sl_show::Show, n: u16) -> u8 {
    let frames = frames(show, patch, &crate::pixel_map::Sampled::default(), &mut Buffers::default());
    frames.universe(1).and_then(|u| u.levels.get(n).ok()).unwrap_or(0)
}

#[test]
fn its_shutter_is_held_open_without_touching_anything() {
    let (show, patch) = rig();
    assert_eq!(channel(&show, &patch, 7), 253, "the middle of « Ouvert », 251-255");
    assert_eq!(channel(&show, &patch, 6), 0, "dark until the intensity rises");
}

#[test]
fn a_strobe_in_hertz_and_a_gobo_by_name_reach_their_channels() {
    let (mut show, patch) = rig();
    let real = show.real_types.of(0).unwrap().clone();
    let course = real.courses.get(crate::fixtures::Attribute::Strobe).unwrap();
    let ten = course.shutter.as_ref().unwrap().strobe_value(course, 10.0).unwrap();
    show.output.set(Setting::Attr(0, crate::fixtures::Attribute::Strobe), Value::Number(ten));
    let gobo = real.courses.get(crate::fixtures::Attribute::Gobo1).unwrap();
    let three = gobo.functions.all()[0].sets.iter().find(|s| s.name == "Gobo 3").unwrap();
    show.output.set(Setting::Attr(0, crate::fixtures::Attribute::Gobo1), Value::Number(unit(three.range.middle())));
    assert!((126..=129).contains(&channel(&show, &patch, 7)), "10 Hz in 5-250");
    assert_eq!(channel(&show, &patch, 10), 60, "the middle of 50-70");
    assert!(matches!(show.plan_strobe(0), Flash::Rate(hz) if (hz - 10.0).abs() < 0.1), "the plan flashes at the real speed");
}

#[test]
fn a_reset_is_held_then_let_go() {
    let (mut show, patch) = rig();
    let control = show.real_types.of(0).unwrap().courses.controls[0].clone();
    show.now = 50.0;
    show.aids.controls.start(5, &control.attribute, unit(control.commands[0].1), show.now);
    assert_eq!(channel(&show, &patch, 16), 252);
    show.now = 50.0 + control_hold::HOLD + 0.5;
    assert_eq!(channel(&show, &patch, 16), 0, "back to rest");
}

#[test]
fn its_automatic_programmes_get_rows_of_their_own() {
    use crate::fixtures::Attribute;
    let (mut show, patch) = rig();
    let real = show.real_types.of(0).unwrap().clone();
    assert!(real.attributes.has(Attribute::Extra1) && real.attributes.has(Attribute::Extra2) && !real.attributes.has(Attribute::Extra3));
    assert_eq!((real.extra_label(0).as_deref(), real.extra_label(1).as_deref()), (Some("Programmes"), Some("Programmes PT")));
    assert!(real.others.is_empty(), "nothing left read only: {:?}", real.others);
    let programme = real.courses.get(Attribute::Extra2).unwrap().functions.all()[0].sets.iter().find(|s| s.name == "Programme PT 3").unwrap().range.middle();
    assert_eq!(channel(&show, &patch, 15), 0, "« Aucun » at rest");
    show.output.set(Setting::Attr(0, Attribute::Extra2), Value::Number(unit(programme)));
    assert_eq!(channel(&show, &patch, 15), 71, "the middle of 59-84");
}

#[test]
fn a_closed_shutter_darkens_the_plan() {
    let (mut show, _) = rig();
    show.output.set(Setting::Attr(0, crate::fixtures::Attribute::Strobe), Value::Number(0.0));
    assert_eq!(show.plan_strobe(0), Flash::Dark);
    show.output.remove(Setting::Attr(0, crate::fixtures::Attribute::Strobe));
    assert_eq!(show.plan_strobe(0), Flash::Steady, "held open");
}
