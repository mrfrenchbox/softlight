//! Tests of the inspector's rules for mixed selections (`rules.rs`).

use super::*;
use crate::fixtures::Wave;
use crate::model::Kind;
use crate::patch_bridge::{GroupChoice, add};
use sl_show::fixture_type::{Home, Resolution, mode};
use sl_show::{Address, Attribute as Real, Command, Fixture, FixtureId, FixtureType, Position, builtin};
use std::path::Path;

fn fixture(id: u32, ty: usize) -> Fixture {
    Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode: 0, address: Some(Address { universe: 1, channel: 1 + u16::try_from(id).unwrap() * 20 }), position: Position::default() }
}

/// A moving wash without gobo: pan, tilt, dimmer, zoom.
fn aura() -> FixtureType {
    let layout = [Real::Pan, Real::Tilt, Real::Dimmer, Real::Zoom].map(|a| (a, Resolution::Coarse, Home::HALF));
    FixtureType { manufacturer: "Martin".to_owned(), name: "MAC Aura XB".to_owned(), modes: vec![mode("Standard", &layout)], wheels: Vec::new() }
}

/// Two Lyre basique (0, 1), a MAC Aura XB (2) and a LED RGB (3), patched.
fn rig() -> Show {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    patch.apply(Command::AddType(aura())).unwrap();
    let wash = patch.patch().types.len() - 1;
    let heads = vec![fixture(1, builtin::MOVING_HEAD), fixture(2, builtin::MOVING_HEAD), fixture(3, wash)];
    add(&mut show, &mut patch, heads, Kind::MovingHead, &GroupChoice::Without).unwrap();
    add(&mut show, &mut patch, vec![fixture(4, builtin::RGB)], Kind::LedBar, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    show
}

fn row(rows: &[Row], attribute: Attribute) -> Row {
    rows.iter().find(|r| r.attribute == attribute).cloned().unwrap_or(Row { attribute, having: Vec::new() })
}

const SPOTS_AND_WASH: [usize; 3] = [0, 1, 2];

#[test]
fn two_spots_and_a_wash_show_every_attribute_with_its_coverage() {
    let show = rig();
    let rows = rows(&show, &SPOTS_AND_WASH);
    let gobo = row(&rows, Attribute::Gobo1);
    assert_eq!((gobo.having.as_slice(), gobo.coverage(3).as_deref()), (&[0, 1][..], Some("2/3")));
    let pan = row(&rows, Attribute::Pan);
    assert_eq!((pan.having.len(), pan.coverage(3)), (3, None), "all three: no count");
    assert_eq!(row(&rows, Attribute::Zoom).having.len(), 3);
    assert_eq!(row(&rows, Attribute::Strobe).having, [0, 1], "the shutter of the two spots; the wash has none");
    assert!(rows.iter().all(|r| r.attribute != Attribute::Prism), "nobody has it");
    // In the inspector's order.
    let order: Vec<usize> = rows.iter().map(|r| r.attribute.index()).collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn a_row_shows_the_first_fixture_that_has_it() {
    let show = rig();
    let rows = rows(&show, &[2, 0, 1]);
    assert_eq!(row(&rows, Attribute::Gobo1).first(), Some(0), "the wash comes first but has no gobo");
    assert_eq!(row(&rows, Attribute::Pan).first(), Some(2));
}

#[test]
fn a_gobo_value_reaches_only_the_spots() {
    let mut show = rig();
    let gobo = row(&rows(&show, &SPOTS_AND_WASH), Attribute::Gobo1);
    set_value(&mut show, &gobo, 0.7);
    assert!(show.live.contains(Setting::Attr(0, Attribute::Gobo1)) && show.live.contains(Setting::Attr(1, Attribute::Gobo1)));
    assert!(!show.live.contains(Setting::Attr(2, Attribute::Gobo1)), "the wash has no gobo");
}

#[test]
fn a_tempo_effect_on_gobo_spreads_over_the_two_spots_only() {
    let mut show = rig();
    let gobo = row(&rows(&show, &SPOTS_AND_WASH), Attribute::Gobo1);
    let fx = AttributeEffect { wave: Wave::Sine, bars: 1.0, size: 0.5, phase: 0.0, adapt: true };
    set_effect(&mut show, &gobo, Some(fx), 1.0);
    let phase = |i: usize| show.live.effect(Setting::AttrFx(i, Attribute::Gobo1)).map(|fx| fx.phase);
    assert_eq!((phase(0), phase(1), phase(2)), (Some(0.0), Some(0.5), None), "a full wave over two, not three");
    assert!((current_spread(&show, &gobo) - 1.0).abs() < 1e-6);
}

#[test]
fn midi_keys_keep_their_text_for_one_fixture_and_when_all_have_it() {
    let show = rig();
    // One fixture selected: the setting's own key, as before.
    let single = rows(&show, &[0]);
    assert_eq!(midi_target(&show, &row(&single, Attribute::Pan)).key, "Attr(0, Pan)");
    assert_eq!(midi_target(&show, &row(&single, Attribute::Dimmer)).key, "FixtureIntensity(0)");
    // All three have pan: the key names the whole selection, as before.
    let mixed = rows(&show, &[2, 0, 1]);
    assert_eq!(midi_target(&show, &row(&mixed, Attribute::Pan)).key, "Pan:[0, 1, 2]");
    // Only the spots have a gobo: the key names them only.
    assert_eq!(midi_target(&show, &row(&mixed, Attribute::Gobo1)).key, "Gobo1:[0, 1]");
}

#[test]
fn a_position_preset_skips_a_fixture_without_pan_or_tilt() {
    let mut show = rig();
    recall_position(&mut show, &[0, 3], 0.3, 0.6);
    assert!((show.live.number(Setting::Attr(0, Attribute::Pan), -1.0) - 0.3).abs() < 1e-6);
    assert!((show.live.number(Setting::Attr(0, Attribute::Tilt), -1.0) - 0.6).abs() < 1e-6);
    assert!(!show.live.contains(Setting::Attr(3, Attribute::Pan)), "the LED RGB does not move");
    assert!(!show.live.contains(Setting::Attr(3, Attribute::Tilt)));
}

#[test]
fn the_intensity_row_shows_for_an_rgb_fixture_without_a_dimmer() {
    let show = rig();
    let rows = rows(&show, &[3]);
    assert_eq!(rows.iter().map(|r| r.attribute).collect::<Vec<_>>(), [Attribute::Dimmer]);
}

#[test]
fn an_unpatched_fixture_keeps_its_profile_and_its_strobe() {
    let demo = Show::demo(Path::new("x"), Path::new("x"));
    let rows = rows(&demo, &[0, 8]);
    assert_eq!(row(&rows, Attribute::Strobe).having, [0, 8], "the plan still blinks for them");
    assert_eq!(row(&rows, Attribute::Gobo1).coverage(2).as_deref(), Some("1/2"));
}

#[test]
fn a_new_cue_keeps_no_setting_a_fixture_cannot_use() {
    let mut show = rig();
    show.live.set(Setting::Attr(0, Attribute::Gobo1), Value::Number(0.4));
    // Stored before the inspector followed the real type: the wash has no gobo.
    show.live.set(Setting::Attr(2, Attribute::Gobo1), Value::Number(0.4));
    show.live.set(Setting::AttrFx(2, Attribute::Prism), Value::Effect(AttributeEffect { wave: Wave::Sine, bars: 1.0, size: 0.5, phase: 0.0, adapt: true }));
    show.live.set(Setting::Attr(2, Attribute::Zoom), Value::Number(0.9));
    show.selection = SPOTS_AND_WASH.into_iter().collect();
    show.new_cue_from_selection();
    let cue = show.cues.last().map(|c| c.state.clone()).unwrap_or_default();
    assert!(cue.contains(Setting::Attr(0, Attribute::Gobo1)));
    assert!(cue.contains(Setting::Attr(2, Attribute::Zoom)));
    assert!(!cue.contains(Setting::Attr(2, Attribute::Gobo1)));
    assert!(!cue.contains(Setting::AttrFx(2, Attribute::Prism)));
}

#[test]
fn the_colour_line_and_the_other_channels_cover_the_selection() {
    let show = rig();
    assert_eq!(color_labels(&show, &SPOTS_AND_WASH), ["Roue de couleurs", "Pas de couleur"]);
    assert_eq!(beyond_swatches(&show, &SPOTS_AND_WASH), 3, "a wheel and no colour: the swatches only colour the plan");
    assert_eq!(beyond_swatches(&show, &[3]), 0, "the LED RGB takes them");
    assert!(other_channels(&show, &SPOTS_AND_WASH).is_empty(), "the shutter is the Strobe row now");
    assert_eq!(without_light(&show, &SPOTS_AND_WASH), 0);
}

#[test]
fn notes_count_the_fixtures_they_speak_of() {
    assert_eq!(fixtures_text(1, 1), "ce projecteur");
    assert_eq!(fixtures_text(4, 4), "ces projecteurs");
    assert_eq!(fixtures_text(3, 40), "3 des 40 projecteurs");
}

#[test]
fn a_model_chip_keeps_or_removes_its_fixtures() {
    let mut selection: BTreeSet<usize> = [0, 1, 2, 3].into_iter().collect();
    narrow(&mut selection, &[0, 1], false);
    assert_eq!(selection.iter().copied().collect::<Vec<_>>(), [0, 1]);
    let mut selection: BTreeSet<usize> = [0, 1, 2, 3].into_iter().collect();
    narrow(&mut selection, &[0, 1], true);
    assert_eq!(selection.iter().copied().collect::<Vec<_>>(), [2, 3]);
}
