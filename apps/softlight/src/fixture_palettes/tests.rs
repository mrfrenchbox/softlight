//! Tests of the palettes (`fixture_palettes.rs`): recorded from one model,
//! applied to the same model, to another one, to a wheel-only fixture and
//! to a plain one; read back from a show file.

use super::*;
use crate::model::Kind;
use crate::patch_bridge::{GroupChoice, add};
use crate::real_types::courses::tests::{beskyd_beam, hero_spot};
use sl_show::{Command, Fixture, FixtureId, Position, builtin};

/// Two Hero Spot 90 (0, 1), a LED RGB (2), a Lyre basique (3) and, when
/// the samples are there, a BeskydBeam (4).
fn rig() -> (Show, bool) {
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    patch.apply(Command::AddType(hero_spot())).unwrap();
    let hero = patch.patch().types.len() - 1;
    let fixture = |id: u32, ty: usize| Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode: 0, address: None, position: Position::default() };
    let mut fixtures = vec![fixture(1, hero), fixture(2, hero), fixture(3, builtin::RGB), fixture(4, builtin::MOVING_HEAD)];
    let beam = beskyd_beam();
    let has_beam = beam.is_some();
    if let Some(beam) = beam {
        patch.apply(Command::AddType(beam)).unwrap();
        fixtures.push(fixture(5, patch.patch().types.len() - 1));
    }
    add(&mut show, &mut patch, fixtures, Kind::MovingHead, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    (show, has_beam)
}

/// Gives the settings, as a click would.
fn give(show: &mut Show, settings: Vec<(Setting, Value)>) {
    for (setting, value) in settings {
        show.set_by_hand(setting, value);
        show.output.set(setting, show.live.get(setting).cloned().unwrap_or(Value::Number(0.0)));
    }
}

/// The DMX value (0..255) of fixture `i`'s attribute.
fn dmx(show: &Show, i: usize, attribute: Attribute) -> u16 {
    course(show, i, attribute).map_or_else(|| raw(show.attr(i, attribute)) / 257, |c| c.dmx(show.attr(i, attribute)))
}

/// The middle of the Hero's named range `name` of `attribute`.
fn hero_range(show: &Show, attribute: Attribute, name: &str) -> f32 {
    let c = course(show, 0, attribute).unwrap();
    unit(c.functions.all().iter().flat_map(|f| &f.sets).find(|s| s.name == name).unwrap().range.middle())
}

#[test]
fn a_red_from_a_led_gives_the_wheel_its_nearest_red() {
    let (mut show, _) = rig();
    give(&mut show, vec![(Setting::FixtureColor(2), Value::Color(Color32::from_rgb(255, 20, 30)))]);
    let palette = record(&show, &[2], Pool::Color, "Rouge".to_owned()).unwrap();
    assert_eq!(palette.color, Some(Color32::from_rgb(255, 20, 30)));
    let settings = apply(&show, &[0, 2, 3], &palette);
    give(&mut show, settings);
    assert_eq!(dmx(&show, 0, Attribute::ColorWheel), 18, "the Hero's « Rouge », 14-22");
    assert_eq!(show.output.color(Setting::FixtureColor(2), Color32::WHITE), Color32::from_rgb(255, 20, 30));
    let plan = show.output.color(Setting::FixtureColor(0), Color32::WHITE);
    assert!(plan.r() > 200 && plan.g() < 80, "the plan shows the slot's colour: {plan:?}");
}

#[test]
fn a_gobo_palette_gives_each_model_its_own_gobo_3() {
    let (mut show, has_beam) = rig();
    let three = hero_range(&show, Attribute::Gobo1, "Gobo 3");
    give(&mut show, vec![(Setting::Attr(0, Attribute::Gobo1), Value::Number(three))]);
    let palette = record(&show, &[0], Pool::Gobo, next_name(&[], Pool::Gobo)).unwrap();
    assert_eq!(palette.name, "Gobo 1");
    let gobo = palette.values.iter().find(|s| s.attribute == Attribute::Gobo1).unwrap();
    assert_eq!(gobo.range.as_deref(), Some("Gobo 3"));
    let mut everyone = vec![1, 2, 3];
    if has_beam {
        everyone.push(4);
    }
    let settings = apply(&show, &everyone, &palette);
    give(&mut show, settings);
    assert_eq!(dmx(&show, 1, Attribute::Gobo1), 60, "the same model: the same value");
    assert!(!show.output.contains(Setting::Attr(2, Attribute::Gobo1)), "the LED has no gobo: left alone");
    assert!((show.attr(3, Attribute::Gobo1) - three).abs() < 1e-4, "a plain channel takes the value");
    if has_beam {
        assert_eq!(dmx(&show, 4, Attribute::Gobo1), 37, "the BeskydBeam's own « Gobo 3 »");
    }
}

#[test]
fn a_position_palette_records_pan_and_tilt() {
    let (mut show, _) = rig();
    give(&mut show, vec![(Setting::Attr(0, Attribute::Pan), Value::Number(0.25)), (Setting::Attr(0, Attribute::Tilt), Value::Number(0.75))]);
    let palette = record(&show, &[0], Pool::Position, "Chant".to_owned()).unwrap();
    let settings = apply(&show, &[1, 3], &palette);
    give(&mut show, settings);
    assert!((show.attr(3, Attribute::Pan) - 0.25).abs() < 1e-4);
    assert!((show.attr(1, Attribute::Tilt) - 0.75).abs() < 1e-4);
    assert!(record(&show, &[2], Pool::Position, "Rien".to_owned()).is_none(), "a LED has no position");
}

#[test]
fn a_position_and_a_focus_reach_another_model_and_another_mode() {
    // A Hero Spot in 16 channels (0), the same in 6 channels (1), another
    // GDTF model whose functions have other names and courses (2).
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    for ty in [hero_spot(), crate::real_types::courses::tests::other_head()] {
        patch.apply(Command::AddType(ty)).unwrap();
    }
    let count = patch.patch().types.len();
    let fixture = |id: u32, ty: usize, mode: usize| Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode, address: None, position: Position::default() };
    add(&mut show, &mut patch, vec![fixture(1, count - 2, 0), fixture(2, count - 2, 1), fixture(3, count - 1, 0)], Kind::MovingHead, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    // Tilt at 67.5° (3/4 of -135..135), focus at 30 %.
    give(&mut show, vec![(Setting::Attr(0, Attribute::Tilt), Value::Number(0.75)), (Setting::Attr(0, Attribute::Focus), Value::Number(0.3))]);
    let position = record(&show, &[0], Pool::Position, "Haut".to_owned()).unwrap();
    let tilt = position.values.iter().find(|s| s.attribute == Attribute::Tilt).unwrap();
    assert!(tilt.physical.as_ref().is_some_and(|(p, _)| (p - 67.5).abs() < 0.1), "{:?}", tilt.physical);
    let beam = record(&show, &[0], Pool::Beam, "Net".to_owned()).unwrap();
    let settings: Vec<(Setting, Value)> = apply(&show, &[1, 2], &position).into_iter().chain(apply(&show, &[1, 2], &beam)).collect();
    give(&mut show, settings);
    assert!((show.attr(1, Attribute::Tilt) - 0.75).abs() < 0.01, "the other mode: the same 67.5°");
    assert!((show.attr(2, Attribute::Tilt) - 0.875).abs() < 0.01, "the other model: 67.5° of -90..90, {}", show.attr(2, Attribute::Tilt));
    assert!((show.attr(2, Attribute::Focus) - 0.3).abs() < 1e-3, "a focus without unit nor names: the value");
}

#[test]
fn applying_a_colour_keeps_pixel_mapping() {
    let (mut show, _) = rig();
    give(&mut show, vec![(Setting::FixturePixelMap(2), Value::Flag(true))]);
    let palette = Palette { name: "Rouge".to_owned(), pool: Pool::Color, color: Some(Color32::RED), values: Vec::new() };
    let settings = apply(&show, &[2], &palette);
    assert!(settings.iter().all(|(s, _)| *s != Setting::FixturePixelMap(2)));
}

#[test]
fn palettes_are_read_back_entry_by_entry() {
    let palette = Palette { name: "Rouge".to_owned(), pool: Pool::Color, color: Some(Color32::RED), values: vec![Stored { attribute: Attribute::ColorWheel, value: 0.07, model: None, function: None, range: Some("Rouge".to_owned()), physical: None }] };
    let text = serde_json::to_value(vec![palette.clone()]).unwrap();
    let mut entries = text.as_array().unwrap().clone();
    entries.push(serde_json::json!({"name": 3}));
    let mut warnings = Vec::new();
    assert_eq!(read(Some(serde_json::Value::Array(entries)), &mut warnings), vec![palette]);
    assert_eq!(warnings.len(), 1);
    assert!(read(None, &mut warnings).is_empty(), "a show from before palettes");
    let names = vec![Palette { name: "Gobo 1".to_owned(), pool: Pool::Gobo, color: None, values: Vec::new() }];
    assert_eq!(next_name(&names, Pool::Gobo), "Gobo 2");
}

#[test]
fn palettes_go_through_the_show_s_canvas() {
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    show.palettes.push(Palette { name: "Chant".to_owned(), pool: Pool::Position, color: None, values: vec![Stored { attribute: Attribute::Pan, value: 0.25, model: Some("Varytec · Hero Spot 90".to_owned()), function: None, range: None, physical: None }] });
    let text = crate::document::to_saved_text_with(&show, &[], &mut crate::document::SceneTexts::default()).unwrap();
    let (back, warnings) = crate::document::from_text(&text, std::path::Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.palettes, show.palettes);
}
