//! Tests of the Palettes panel's tiles (`tiles.rs`): read from the
//! fixtures of a show (two Varytec Hero Spot 90 from the user's file, a LED
//! RGB, a LED RGBW, a Lyre basique and, when the samples are there, a
//! BeskydBeam with gobo pictures), applied each in its own way, the
//! group's positions and movements, by hand and stored like any setting.

use egui::Color32;

use super::*;
use crate::model::{Cue, Group, Kind, Member};
use crate::patch_bridge::{GroupChoice, add};
use crate::real_types::courses::tests::{beskyd_beam, hero_spot};
use crate::real_types::courses::raw;
use crate::state::{Setting, State, Value};
use crate::timeline::Timeline;
use sl_show::{Command, Fixture, FixtureId, Position, builtin};

/// The Hero Spots.
pub(super) const HEROES: [usize; 2] = [0, 1];
/// The LED RGB.
pub(super) const RGB: usize = 2;
/// The LED RGBW.
pub(super) const RGBW: usize = 3;
/// The Lyre basique.
pub(super) const BASIC: usize = 4;

/// The rig above; whether the BeskydBeam is in it.
pub(super) fn rig() -> (Show, bool) {
    rig_with(Vec::new())
}

/// The rig above, then one fixture of each of `extra`, at the end.
pub(super) fn rig_with(extra: Vec<sl_show::FixtureType>) -> (Show, bool) {
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    patch.apply(Command::AddType(hero_spot())).unwrap();
    let hero = patch.patch().types.len() - 1;
    let fixture = |id: u32, ty: usize| Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode: 0, address: None, position: Position::default() };
    let mut fixtures = vec![fixture(1, hero), fixture(2, hero), fixture(3, builtin::RGB), fixture(4, builtin::RGBW), fixture(5, builtin::MOVING_HEAD)];
    let beam = beskyd_beam();
    let has_beam = beam.is_some();
    if let Some(beam) = beam {
        patch.apply(Command::AddType(beam)).unwrap();
        fixtures.push(fixture(6, patch.patch().types.len() - 1));
    }
    for (k, ty) in extra.into_iter().enumerate() {
        patch.apply(Command::AddType(ty)).unwrap();
        fixtures.push(fixture(10 + u32::try_from(k).unwrap(), patch.patch().types.len() - 1));
    }
    add(&mut show, &mut patch, fixtures, Kind::MovingHead, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    for (i, element) in show.elements.iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = 2.0 + i as f32 * 3.0;
        element.pos = egui::Pos2::new(x, 2.0);
    }
    show.update(0.0);
    (show, has_beam)
}

/// The tile of that family and name.
pub(super) fn find(show: &Show, family: Family, label: &str) -> Tile {
    tiles(show).into_iter().find(|t| t.family == family && t.label == label).unwrap_or_else(|| panic!("no tile « {label} » in {family:?}"))
}

/// Clicks a tile on `selected` (nothing: every fixture), then plays a tick.
pub(super) fn click(show: &mut Show, selected: &[usize], tile: &Tile) {
    show.selection = selected.iter().copied().collect();
    let targets = targets(show);
    let changes = changes(show, &targets, &tile.action, Choices::default());
    give(show, changes);
    let now = show.now + 0.02;
    show.update(now);
}

/// Clicks the tile of that family and name.
pub(super) fn play(show: &mut Show, selected: &[usize], family: Family, label: &str) {
    let tile = find(show, family, label);
    click(show, selected, &tile);
}

/// Whether the live state holds the tile of that family and name.
pub(super) fn active_named(show: &mut Show, selected: &[usize], family: Family, label: &str) -> bool {
    let tile = find(show, family, label);
    active(show, selected, &tile)
}

/// The DMX value (0..255) of a fixture's attribute.
pub(super) fn dmx(show: &Show, i: usize, attribute: Attribute) -> u16 {
    let course = show.real_types.of(i).and_then(|r| r.courses.get(attribute));
    course.map_or_else(|| raw(show.live.number(crate::model::attr_setting(i, attribute), 0.0)) / 257, |c| c.dmx(show.live.number(crate::model::attr_setting(i, attribute), 0.0)))
}

/// Whether the live state holds `tile` on `selected`.
pub(super) fn active(show: &mut Show, selected: &[usize], tile: &Tile) -> bool {
    show.selection = selected.iter().copied().collect();
    let targets = targets(show);
    is_active(show, &changes(show, &targets, &tile.action, Choices::default()))
}

#[test]
fn every_tile_is_read_from_the_fixtures_without_saving_anything() {
    let (show, has_beam) = rig();
    let all = tiles(&show);
    let labels = |family: Family| all.iter().filter(|t| t.family == family).map(|t| t.label.as_str()).collect::<Vec<_>>();
    let colors = labels(Family::Color);
    assert!(colors.contains(&"Rouge") && colors.contains(&"Blanc chaud") && colors.contains(&"Bleu clair"), "standard and the Hero's wheel: {colors:?}");
    assert!(all.iter().any(|t| t.row.contains("Hero Spot 90") && t.label == "Violet" && t.color.is_some()), "a wheel slot shows its colour");
    let gobos = labels(Family::Gobo);
    assert!(gobos.contains(&"Gobo 3") && gobos.contains(&"Gobo droite rapide") && gobos.contains(&"Gobo arrêté"), "{gobos:?}");
    if has_beam {
        assert!(all.iter().any(|t| t.family == Family::Gobo && t.picture.is_some()), "a gobo with its picture");
    }
    let beam = labels(Family::Beam);
    for wanted in ["Sans prisme", "Prisme", "Prisme tournant", "Ouvert", "Strobe lent", "Strobe rapide"] {
        assert!(beam.contains(&wanted), "{wanted}: {beam:?}");
    }
    assert_eq!(labels(Family::Position).len(), aim::Look::ALL.len());
    let moving = labels(Family::Movement);
    assert!(moving.contains(&"Cercle") && moving.contains(&"Show auto 1") && moving.contains(&"Programme PT 2"), "movements and the Hero's programmes: {moving:?}");
    assert_eq!(labels(Family::Intensity), ["Éteint", "25 %", "50 %", "75 %", "Plein feu"]);
    let empty = Show::empty(std::path::Path::new("pas-de-materiaux"));
    assert!(tiles(&empty).is_empty(), "no fixture, no tile");
}

#[test]
fn two_modes_of_a_model_give_one_line_of_tiles() {
    let (show, _) = rig();
    let all = tiles(&show);
    let reds = all.iter().filter(|t| t.family == Family::Color && t.label == "Rouge" && t.row.contains("Hero")).count();
    assert_eq!(reds, 1);
}

#[test]
fn a_standard_colour_is_mixed_or_taken_from_the_nearest_slot() {
    let (mut show, _) = rig();
    let red = find(&show, Family::Color, "Rouge");
    click(&mut show, &[HEROES[0], RGB, RGBW], &red);
    assert_eq!(dmx(&show, HEROES[0], Attribute::ColorWheel), 18, "the Hero's « Rouge », 14-22");
    assert_eq!(show.live.color(Setting::FixtureColor(RGB), Color32::WHITE), Color32::from_rgb(255, 0, 0));
    assert_eq!(show.live.color(Setting::FixtureColor(RGBW), Color32::WHITE), Color32::from_rgb(255, 0, 0));
    assert!(show.held_by_hand(Setting::FixtureColor(RGB)), "set by hand, over the cues");
    assert!(!show.live.contains(Setting::FixtureColor(HEROES[1])), "not selected: untouched");
    assert!(active(&mut show, &[HEROES[0], RGB], &red), "the badge");
    let blue = find(&show, Family::Color, "Bleu");
    assert!(!active(&mut show, &[HEROES[0], RGB], &blue));
}

#[test]
fn a_cmy_lyre_mixes_a_standard_colour_and_leaves_its_wheel() {
    use sl_show::Attribute as Real;
    use sl_show::fixture_type::{Home, Resolution::Coarse, mode};
    let [c, m, y] = sl_show::CMY_FLAGS.map(|name| Real::Other(name.to_owned()));
    let layout = [Real::Dimmer, c, m, y, Real::ColorWheel].map(|a| (a, Coarse, Home::ZERO));
    let cmy = sl_show::FixtureType { manufacturer: "Test".to_owned(), name: "Lyre CMY".to_owned(), modes: vec![mode("Standard", &layout)], wheels: Vec::new() };
    let (mut show, _) = rig_with(vec![cmy]);
    let lyre = show.elements.len() - 1;
    let red = find(&show, Family::Color, "Rouge");
    click(&mut show, &[lyre], &red);
    assert_eq!(show.live.color(Setting::FixtureColor(lyre), Color32::WHITE), Color32::from_rgb(255, 0, 0), "mixed with its flags");
    assert!(!show.live.contains(Setting::Attr(lyre, Attribute::ColorWheel)), "its wheel stays where it is");
}

#[test]
fn a_wheel_slot_gives_led_fixtures_its_colour() {
    let (mut show, _) = rig();
    let violet = tiles(&show).into_iter().find(|t| t.label == "Violet" && t.row.contains("Hero")).unwrap();
    click(&mut show, &[HEROES[0], RGB], &violet);
    assert_eq!(dmx(&show, HEROES[0], Attribute::ColorWheel), 126, "the Hero's « Violet », 122-130");
    let slot = violet.color.unwrap();
    assert_eq!(show.live.color(Setting::FixtureColor(RGB), Color32::WHITE), slot, "the LED mixes the slot's colour");
    assert_eq!(show.live.color(Setting::FixtureColor(HEROES[0]), Color32::WHITE), slot, "the plan shows the Hero's slot");
}

#[test]
fn with_nothing_selected_a_tile_reaches_every_fixture_that_can() {
    let (mut show, has_beam) = rig();
    let half = find(&show, Family::Intensity, "50 %");
    click(&mut show, &[], &half);
    let lit = (0..show.elements.len()).filter(|i| show.live.number(Setting::FixtureIntensity(*i), 0.0) > 0.4).count();
    let can = (0..show.elements.len()).filter(|i| show.has_attribute(*i, Attribute::Dimmer)).count();
    assert_eq!(lit, can);
    assert!(can >= if has_beam { 5 } else { 4 }, "{can}");
    let gobo = find(&show, Family::Gobo, "Gobo 3");
    click(&mut show, &[], &gobo);
    assert!(!show.live.contains(Setting::Attr(RGB, Attribute::Gobo1)), "a LED has no gobo");
    assert!(show.live.contains(Setting::Attr(HEROES[1], Attribute::Gobo1)) || show.live.contains(Setting::Attr(HEROES[1], Attribute::Gobo2)));
}

#[test]
fn rotations_shutter_prism_and_programmes_each_in_their_own_way() {
    let (mut show, _) = rig();
    let hero = &[HEROES[0]];
    play(&mut show, hero, Family::Gobo, "Gobo droite rapide");
    let course = show.real_types.of(HEROES[0]).and_then(|r| r.courses.get(Attribute::Gobo1Rotation)).cloned().unwrap();
    let (way, speed) = course.rotation.unwrap().state(show.live.number(Setting::Attr(HEROES[0], Attribute::Gobo1Rotation), 0.0));
    assert_eq!(way, Way::Right);
    assert!(speed > 0.8, "{speed}");
    play(&mut show, hero, Family::Beam, "Strobe lent");
    let strobe = show.real_types.of(HEROES[0]).and_then(|r| r.courses.get(Attribute::Strobe)).cloned().unwrap();
    let state = strobe.shutter.as_ref().unwrap().state(&strobe, show.live.number(Setting::Attr(HEROES[0], Attribute::Strobe), 0.0));
    assert!(matches!(state, crate::real_types::courses::ShutterState::Strobe(Some(hz)) if (hz - catalog::STROBE_SLOW).abs() < 0.2), "{state:?}");
    for (name, from, to) in [("Sans prisme", 0, 7), ("Prisme", 8, 134), ("Prisme tournant", 135, 255)] {
        play(&mut show, hero, Family::Beam, name);
        let value = dmx(&show, HEROES[0], Attribute::Prism);
        assert!((from..=to).contains(&value), "{name}: {value}");
    }
    play(&mut show, hero, Family::Movement, "Show auto 2");
    let channel = show.real_types.of(HEROES[0]).unwrap().extras.iter().position(|e| matches!(e, sl_show::Attribute::Other(n) if n == "EffectsSync")).unwrap();
    let value = dmx(&show, HEROES[0], Attribute::EXTRAS[channel]);
    assert!((48..88).contains(&value), "« Show auto 2 », 48-87: {value}");
}

#[test]
fn a_ready_position_aims_each_head_and_is_held_by_hand() {
    let (mut show, _) = rig();
    let center = find(&show, Family::Position, "Centre scène");
    click(&mut show, &HEROES, &center);
    let pan = |show: &Show, i: usize| show.live.number(Setting::Attr(i, Attribute::Pan), 0.5);
    // The two Heroes stand at x = 2 and 5 on a 20 m stage: both turn
    // towards cour.
    assert!(pan(&show, 0) > 0.5 && pan(&show, 1) > 0.5, "{} {}", pan(&show, 0), pan(&show, 1));
    assert!(show.held_by_hand(Setting::Attr(0, Attribute::Pan)));
    assert!(active(&mut show, &HEROES, &center));
    assert!(!active_named(&mut show, &HEROES, Family::Position, "Public"));
    assert!(!show.live.contains(Setting::Attr(RGB, Attribute::Pan)), "a LED does not move");
}

#[test]
fn viser_ici_turns_each_head_towards_the_point_and_leaves_its_movement() {
    let (mut show, _) = rig();
    play(&mut show, &HEROES, Family::Movement, "Cercle");
    let moving = show.live.effect(Setting::AttrFx(0, Attribute::Pan));
    assert!(moving.is_some());
    // Between the two Heroes, at x = 2 and 5: they turn towards each other.
    let changes = aim_at(&show, &HEROES, egui::Pos2::new(3.5, show.elements[0].pos.y + 2.0), show.tile_choices);
    give(&mut show, changes);
    let pan = |i: usize| show.live.number(Setting::Attr(i, Attribute::Pan), 0.5);
    assert!(pan(0) > 0.5 && pan(1) < 0.5, "{} {}", pan(0), pan(1));
    assert!((pan(0) + pan(1) - 1.0).abs() < 1e-3, "the point is halfway");
    assert_eq!(show.live.effect(Setting::AttrFx(0, Attribute::Pan)), moving);
    assert!(show.held_by_hand(Setting::Attr(1, Attribute::Tilt)));
}

#[test]
fn a_fan_opens_along_each_groups_order() {
    let (mut show, _) = rig();
    show.groups.push(Group { name: "Spots".to_owned(), kind: Some(Kind::MovingHead), members: vec![Member::Fixture(1), Member::Fixture(0)], locked: false });
    play(&mut show, &[], Family::Position, "Éventail large");
    let pan = |i: usize| show.live.number(Setting::Attr(i, Attribute::Pan), 0.5);
    assert!(pan(1) < 0.5 && pan(0) > 0.5, "the group's first is at the fan's jardin end: {} {}", pan(1), pan(0));
    assert_eq!(sets(&show, &[0, 1, BASIC]), vec![vec![1, 0], vec![BASIC]]);
}

#[test]
fn a_movement_starts_smoothly_and_a_second_click_stops_it_smoothly() {
    let (mut show, _) = rig();
    let circle = find(&show, Family::Movement, "Cercle");
    click(&mut show, &HEROES, &circle);
    let fx = show.live.effect(Setting::AttrFx(0, Attribute::Pan)).unwrap();
    assert_eq!(fx.wave, crate::fixtures::Wave::Sine);
    assert!(fx.adapt, "never faster than the motor");
    assert!((fx.size - 60.0 / 540.0).abs() < 1e-4, "60° of the Hero's 540°");
    assert!(show.held_by_hand(Setting::AttrFx(0, Attribute::Tilt)));
    assert!(active(&mut show, &HEROES, &circle));
    // A second Hero a step later in the cycle (« décalé »).
    let second = show.live.effect(Setting::AttrFx(1, Attribute::Pan)).unwrap();
    assert!((second.phase - 0.5).abs() < 1e-5);
    // It grows: barely moving at first, swinging after the ramp.
    let swing = |show: &mut Show, now: f64| {
        show.update(now);
        (show.output.number(Setting::Attr(0, Attribute::Pan), 0.5) - show.live.number(Setting::Attr(0, Attribute::Pan), 0.5)).abs()
    };
    let early = swing(&mut show, 0.05);
    let mut later = 0.0_f32;
    for k in 0..40 {
        later = later.max(swing(&mut show, 2.0 + f64::from(k) * 0.1));
    }
    assert!(early < 0.01 && later > 0.04, "{early} then {later}");
    // A second click stops it: taken from the live state, shrinking.
    let changes = changes(&show, &HEROES, &circle.action, Choices::default());
    assert!(is_active(&show, &changes));
    let stop = stop_moves(&show, &HEROES);
    give(&mut show, stop);
    assert!(show.live.effect(Setting::AttrFx(0, Attribute::Pan)).is_none());
    assert!(show.output.effect(Setting::AttrFx(0, Attribute::Pan)).is_some() || !show.motion_live.ramps.is_empty(), "still shrinking");
    for k in 0..20 {
        show.update(6.1 + f64::from(k) * 0.1);
    }
    let rest = show.live.number(Setting::Attr(0, Attribute::Pan), 0.5);
    assert!((show.output.number(Setting::Attr(0, Attribute::Pan), rest) - rest).abs() < 1e-6, "at rest after the ramp");
}

#[test]
fn a_wave_on_one_axis_stops_the_other() {
    let (mut show, _) = rig();
    play(&mut show, &HEROES, Family::Movement, "Cercle");
    play(&mut show, &HEROES, Family::Movement, "Vague pan");
    assert!(show.live.effect(Setting::AttrFx(0, Attribute::Pan)).is_some());
    assert!(show.live.effect(Setting::AttrFx(0, Attribute::Tilt)).is_none());
    assert!(active_named(&mut show, &HEROES, Family::Movement, "Vague pan"));
    assert!(!active_named(&mut show, &HEROES, Family::Movement, "Cercle"));
}

#[test]
fn stop_also_stops_a_movement_a_running_cue_plays() {
    let (mut show, _) = rig();
    let mut state = State::default();
    let fx = crate::fixtures::AttributeEffect { wave: crate::fixtures::Wave::Sine, bars: 1.0, size: 0.2, phase: 0.0, adapt: true };
    state.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(fx));
    show.cues.push(Cue { name: "Balayage".to_owned(), state, timeline: Timeline::default(), trigger: Default::default(), cell: None });
    show.toggle_cue(0);
    show.update(1.0);
    let stop = stop_moves(&show, &[0]);
    give(&mut show, stop);
    for k in 0..30 {
        show.update(1.1 + f64::from(k) * 0.1);
    }
    let rest = show.live.number(Setting::Attr(0, Attribute::Pan), show.attr_default(0, Attribute::Pan));
    assert!((show.output.number(Setting::Attr(0, Attribute::Pan), rest) - rest).abs() < 1e-6, "held still over the cue");
}

#[test]
fn a_new_cue_with_these_settings_keeps_the_movement() {
    let (mut show, _) = rig();
    play(&mut show, &HEROES, Family::Position, "Public");
    play(&mut show, &HEROES, Family::Movement, "Huit");
    show.focus = crate::model::Focus::Fixtures;
    show.new_cue_from_selection();
    let cue = show.cues.last().unwrap();
    assert!(cue.state.effect(Setting::AttrFx(0, Attribute::Tilt)).is_some_and(|fx| fx.wave == crate::fixtures::Wave::Double));
    assert!(cue.state.contains(Setting::Attr(1, Attribute::Pan)), "and the position");
}

#[test]
fn the_users_palettes_follow_the_automatic_tiles_in_their_family() {
    let (mut show, _) = rig();
    show.palettes.push(crate::fixture_palettes::Palette { name: "Chant".to_owned(), pool: crate::fixture_palettes::Pool::Position, color: None, values: Vec::new() });
    let positions: Vec<Tile> = tiles(&show).into_iter().filter(|t| t.family == Family::Position).collect();
    assert_eq!(positions.last().map(|t| t.label.as_str()), Some("Chant"));
    assert_eq!(positions.last().map(|t| t.row.as_str()), Some("Mes palettes"));
}

#[test]
fn the_panels_choices_are_brought_within_bounds() {
    let odd = Choices { degrees: f32::NAN, beats: 1000.0, ..Choices::default() }.repaired();
    assert_eq!(odd.degrees, Choices::default().degrees);
    assert_eq!(odd.beats, *BEATS_RANGE.end());
    let read: Choices = serde_json::from_str(r#"{"floor": true}"#).unwrap();
    assert!(read.floor && (read.beats - Choices::default().beats).abs() < f32::EPSILON, "missing fields take their default");
    let mut warnings = Vec::new();
    assert_eq!(Choices::read(None, &mut warnings), Choices::default());
    assert!(warnings.is_empty(), "a show from before says nothing");
    assert_eq!(Choices::read(Some(serde_json::json!("abîmé")), &mut warnings), Choices::default());
    assert_eq!(warnings.len(), 1, "unreadable: the defaults, with a warning");
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    show.tile_choices = Choices { floor: true, beats: 2.0, spread: moves::Spread::Mirror, ..Choices::default() };
    let text = crate::document::to_text(&show, &[]).unwrap();
    let (back, _) = crate::document::from_text(&text, std::path::Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(back.tile_choices, show.tile_choices, "saved with the show");
}
