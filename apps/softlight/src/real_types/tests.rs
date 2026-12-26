//! Tests of the mirror of the patch (`real_types.rs`): types, what each
//! type offers, the fallback to the profile, and the promise that what the
//! inspector offers is what reaches the DMX.

use super::*;
use crate::patch_bridge::{GroupChoice, add};
use crate::pixel_map::Sampled;
use crate::state::{Setting, Value};
use sl_show::fixture_type::{Resolution, mode};
use sl_show::{Address, Command, Fixture, FixtureId, FixtureType, Position, builtin};
use std::path::Path;

fn fixture(id: u32, ty: usize, channel: u16) -> Fixture {
    Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode: 0, address: Some(Address { universe: 1, channel }), position: Position::default() }
}

/// A type made of `layout`, every channel 8 bits.
fn synthetic(maker: &str, name: &str, layout: &[(Real, Home)]) -> FixtureType {
    let channels: Vec<(Real, Resolution, Home)> = layout.iter().map(|(a, h)| (a.clone(), Resolution::Coarse, *h)).collect();
    FixtureType { manufacturer: maker.to_owned(), name: name.to_owned(), modes: vec![mode("Standard", &channels)], wheels: Vec::new() }
}

/// A moving wash: pan, tilt, dimmer, zoom; no gobo, prism or iris.
fn aura() -> FixtureType {
    synthetic("Martin", "MAC Aura XB", &[(Real::Pan, Home::HALF), (Real::Tilt, Home::HALF), (Real::Dimmer, Home::ZERO), (Real::Zoom, Home::HALF)])
}

/// An RGBW head with a framing blade softlight cannot set.
fn rgbw_head() -> FixtureType {
    let other = Real::Other("Blade1A".to_owned());
    let layout = [Real::Pan, Real::Tilt, Real::Dimmer, Real::Red, Real::Green, Real::Blue, Real::White, Real::Zoom, other].map(|a| (a, Home::ZERO));
    synthetic("Test", "Tête RGBW", &layout)
}

/// A spot with every attribute softlight drives, plus a shutter.
fn full_spot() -> FixtureType {
    let mut layout: Vec<(Real, Home)> = crate::patch_bridge::ATTRIBUTES.iter().map(|(_, real)| (real.clone(), Home::exact(0x4000))).collect();
    layout.extend([(Real::Dimmer, Home::ZERO), (Real::Shutter, Home::FULL)]);
    synthetic("Test", "Spot complet", &layout)
}

/// A patch with `extra` types added after the built-in ones, and a show
/// with one fixture of each type of `kinds`, linked and synced.
pub fn rig_of(extra: Vec<FixtureType>, kinds: &[usize]) -> (Show, sl_show::Show) {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    for ty in extra {
        patch.apply(Command::AddType(ty)).unwrap();
    }
    let batch: Vec<Fixture> = kinds.iter().enumerate().map(|(i, ty)| fixture(u32::try_from(i).unwrap() + 1, *ty, 1 + u16::try_from(i).unwrap() * 40)).collect();
    add(&mut show, &mut patch, batch, Kind::MovingHead, &GroupChoice::Without).unwrap();
    sync(&mut show, &patch);
    (show, patch)
}

fn rig() -> (Show, sl_show::Show) {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    add(&mut show, &mut patch, vec![fixture(1, builtin::MOVING_HEAD, 1)], Kind::MovingHead, &GroupChoice::Without).unwrap();
    add(&mut show, &mut patch, vec![fixture(2, builtin::RGB, 20)], Kind::LedBar, &GroupChoice::Without).unwrap();
    sync(&mut show, &patch);
    (show, patch)
}

#[test]
fn a_patched_fixture_has_its_real_type() {
    let (show, _) = rig();
    let head = show.real_types.of(0).unwrap();
    assert_eq!((head.model.as_str(), head.look), ("Lyre basique", Look::Spot));
    assert_eq!(head.channels, 11);
    assert_eq!(show.real_types.of(1).map(|t| t.model.as_str()), Some("LED RGB"));
    assert_eq!(show.type_line(0), "Générique · Lyre basique · Standard · 11 canaux");
}

#[test]
fn a_patched_lyre_basique_offers_what_its_mode_has() {
    let (show, _) = rig();
    use Attribute as A;
    let offered: Vec<Attribute> = show.fixture_attributes(0).iter().collect();
    assert_eq!(offered, [A::Dimmer, A::Strobe, A::Pan, A::Tilt, A::PanTiltSpeed, A::ColorWheel, A::Gobo1, A::Zoom, A::Focus]);
    let head = show.real_types.of(0).unwrap();
    assert_eq!(head.color.label(), "Roue de couleurs");
    assert!(!head.color.takes_swatches());
    assert!(head.others.is_empty(), "its shutter is the Strobe row");
    assert_eq!(show.color_label(0), "Roue de couleurs");
    // The LED RGB: intensity only, and RGB.
    assert_eq!(show.fixture_attributes(1).iter().collect::<Vec<_>>(), [A::Dimmer]);
    assert_eq!(show.color_label(1), "RGB");
}

#[test]
fn an_rgbw_head_shows_rgbw_and_lists_its_other_channels() {
    let (show, _) = rig_of(vec![rgbw_head()], &[builtin::types().len()]);
    let head = show.real_types.of(0).unwrap();
    assert_eq!(head.color.label(), "RGBW");
    assert!(head.others.is_empty(), "the blade has a row of its own");
    assert_eq!(show.fixture_attributes(0).iter().collect::<Vec<_>>(), [Attribute::Dimmer, Attribute::Pan, Attribute::Tilt, Attribute::Zoom, Attribute::Extra1]);
    assert_eq!(head.extra_label(0).as_deref(), Some("Blade1A"));
}

/// The DMX of the show now, with no picture on the canvas.
fn frames(show: &Show, patch: &sl_show::Show) -> sl_engine::Frames {
    crate::patch_bridge::frames(show, patch, &Sampled::default(), &mut crate::patch_bridge::Buffers::default())
}

#[test]
fn a_bar_s_type_names_its_pixels() {
    let (show, _) = rig_of(Vec::new(), &[builtin::RGB, builtin::LED_BAR_RGB_16]);
    assert_eq!(show.real_types.of(1).map(|t| t.light.pixels()), Some(16));
    assert_eq!(show.type_line(1), "Générique · Barre LED RGB 16 pixels · Pixels · 48 canaux · 16 pixels");
    assert_eq!(show.type_line(0), "Générique · LED RGB · 3 canaux · 3 canaux", "no pixels: as before");
    assert_eq!(show.color_label(1), "RGB");
}

/// The frame with fixture 0 given `attribute` at a value away from its
/// rest, against the frame without it.
fn changes_the_frame(show: &mut Show, patch: &sl_show::Show, attribute: Attribute) -> bool {
    show.output = crate::state::State::default();
    let before = frames(show, patch);
    // The intensity rests at 0 (`attr_default`): full is away from it.
    let value = if show.attr_default(0, attribute) < 0.5 { 1.0 } else { 0.0 };
    show.output.set(crate::model::attr_setting(0, attribute), Value::Number(value));
    frames(show, patch) != before
}

#[test]
fn what_the_inspector_offers_is_what_reaches_dmx() {
    let shutter_only = synthetic("Test", "Shutter seul", &[(Real::Shutter, Home::FULL), (Real::Pan, Home::HALF)]);
    let types = vec![aura(), rgbw_head(), full_spot(), shutter_only];
    let first_extra = builtin::types().len();
    let all = [builtin::DIMMER, builtin::RGB, builtin::RGBW, builtin::MOVING_HEAD, first_extra, first_extra + 1, first_extra + 2, first_extra + 3];
    for ty in all {
        let (mut show, patch) = rig_of(types.clone(), &[ty]);
        let name = show.real_types.of(0).map(|t| t.model.clone()).unwrap_or_default();
        for attribute in Attribute::ALL {
            assert_eq!(show.has_attribute(0, attribute), changes_the_frame(&mut show, &patch, attribute), "{name}: {attribute:?}");
        }
    }
}

#[test]
fn a_fixture_without_a_readable_type_falls_back_to_its_profile() {
    let (mut show, patch) = rig();
    // Linked to a number the patch does not have: « hors patch ».
    show.elements[0].fixture = Some(999);
    show.elements.push(Element { fixture: None, ..show.elements[0].clone() });
    sync(&mut show, &patch);
    for index in [0, 2] {
        assert!(show.real_types.of(index).is_none());
        assert_eq!(show.fixture_attributes(index), fixtures::SPOT.set(), "the saved profile");
        assert_eq!(show.type_line(index), "Profil type Spot hybride · hors patch");
        assert_eq!(show.color_label(index), fixtures::SPOT.color);
        assert!((show.attr_default(index, Attribute::Zoom) - 0.4).abs() < 1e-6, "the canvas default");
    }
    // The demo is not patched: its profiles, Strobe included.
    let demo = Show::demo(Path::new("x"), Path::new("x"));
    assert!(demo.has_attribute(0, Attribute::Strobe));
    assert!(!demo.has_attribute(8, Attribute::Gobo1), "a demo wash");
}

#[test]
fn a_patched_fixture_rests_at_its_channel_home() {
    let (show, _) = rig();
    assert!((show.attr_default(0, Attribute::Zoom) - 0.5).abs() < 1e-4, "Lyre basique zoom rests at half");
    assert!((show.attr(0, Attribute::Zoom) - 0.5).abs() < 1e-4, "and Show::attr says so");
    assert!(show.attr_default(0, Attribute::PanTiltSpeed).abs() < 1e-6, "its speed channel rests at zero");
    assert!(show.attr_default(0, Attribute::Dimmer).abs() < 1e-6, "the intensity rests at zero");
    // An attribute it lacks keeps the canvas default.
    assert!((show.attr_default(0, Attribute::Iris) - 1.0).abs() < 1e-6);
}

#[test]
fn a_fade_to_nothing_ends_at_the_resting_value_without_a_jump() {
    let (mut show, patch) = rig();
    let zoom = Setting::Attr(0, Attribute::Zoom);
    let mut wide = crate::state::State::default();
    wide.set(zoom, Value::Number(1.0));
    show.scenes.push(crate::model::Scene { name: "Large".to_owned(), state: wide, timeline: crate::timeline::Timeline::default(), fade: 0.0, skip_auto: false, cell: None });
    show.scenes.push(crate::model::Scene { name: "Rien".to_owned(), state: crate::state::State::default(), timeline: crate::timeline::Timeline::default(), fade: 2.0, skip_auto: false, cell: None });
    show.update(0.0);
    show.launch_scene(0);
    show.update(0.1);
    show.launch_scene(1);
    show.update(1.1);
    assert!((show.attr(0, Attribute::Zoom) - 0.75).abs() < 1e-3, "half-way from 1 to the rest 0.5");
    show.update(2.099);
    let before_end = show.attr(0, Attribute::Zoom);
    let dmx_before = frames(&show, &patch);
    show.update(2.2);
    assert!(!show.output.contains(zoom), "the fade is over");
    assert!((show.attr(0, Attribute::Zoom) - before_end).abs() < 1e-2, "no jump: {before_end} then {}", show.attr(0, Attribute::Zoom));
    let level = |f: &sl_engine::Frames| f.universes.first().and_then(|u| u.levels.get(1 + 9).ok());
    let (a, b) = (level(&dmx_before), level(&frames(&show, &patch)));
    assert!(a.zip(b).is_some_and(|(a, b)| a.abs_diff(b) <= 1), "DMX zoom {a:?} then {b:?}");
}

#[test]
fn the_timeline_offers_what_each_fixture_has() {
    use Attribute as A;
    let (mut show, _) = rig();
    show.focus = crate::model::Focus::Fixtures;
    show.selection = std::iter::once(0).collect();
    let mut expected = vec![Setting::FixtureIntensity(0), Setting::FixtureColor(0)];
    expected.extend([A::Strobe, A::Pan, A::Tilt, A::PanTiltSpeed, A::ColorWheel, A::Gobo1, A::Zoom, A::Focus].map(|a| Setting::Attr(0, a)));
    assert_eq!(show.animatable_settings(), expected, "a patched Lyre basique");
    // A demo wash, « hors patch »: its profile, strobe included.
    let mut demo = Show::demo(Path::new("x"), Path::new("x"));
    demo.selection = std::iter::once(8).collect();
    let mut expected = vec![Setting::FixtureIntensity(8), Setting::FixtureColor(8)];
    expected.extend([A::Strobe, A::Pan, A::Tilt, A::PanTiltSpeed, A::Cto, A::Zoom].map(|a| Setting::Attr(8, a)));
    assert_eq!(demo.animatable_settings(), expected);
}

#[test]
fn the_fallback_profile_follows_the_real_mode() {
    let patch = sl_show::Show::new();
    let types = &patch.patch().types;
    assert_eq!(fallback_profile(&types[builtin::MOVING_HEAD].modes[0]), fixtures::SPOT, "Lyre basique has a gobo");
    assert_eq!(fallback_profile(&aura().modes[0]), fixtures::WASH);
    assert_eq!(fallback_profile(&types[builtin::RGB].modes[0]), fixtures::BAR);
    assert_eq!(tab_kind(&aura().modes[0]), Kind::MovingHead);
    assert_eq!(tab_kind(&types[builtin::DIMMER].modes[0]), Kind::LedBar);
}

#[test]
fn a_wash_type_gets_the_wash_look_and_a_fixture_out_of_the_patch_its_profile() {
    let (mut show, mut patch) = rig();
    patch.apply(Command::AddType(aura())).unwrap();
    let aura_type = patch.patch().types.len() - 1;
    add(&mut show, &mut patch, vec![fixture(3, aura_type, 40)], Kind::MovingHead, &GroupChoice::Without).unwrap();
    sync(&mut show, &patch);
    assert_eq!(show.fixture_look(2), Look::Wash);
    assert_eq!(show.elements[2].profile, fixtures::WASH);
    // The demo's washes are not patched: their profile gives the look.
    let demo = Show::demo(Path::new("x"), Path::new("x"));
    assert_eq!(demo.fixture_look(0), Look::Spot);
    assert_eq!(demo.fixture_look(8), Look::Wash, "the first demo wash");
}

#[test]
fn the_mirror_follows_a_removal_and_its_undo() {
    let (mut show, mut patch) = rig();
    let before = patch.clone();
    patch.apply(Command::RemoveFixture(FixtureId(1))).unwrap();
    assert!(show.real_types.of(0).is_some(), "not before the next frame");
    sync(&mut show, &patch);
    assert!(show.real_types.of(0).is_none(), "hors patch: its profile again");
    assert_eq!(show.fixture_attributes(0), fixtures::SPOT.set());
    patch = before;
    sync(&mut show, &patch);
    assert_eq!(show.real_types.of(0).map(|t| t.model.as_str()), Some("Lyre basique"));
}

#[test]
fn a_reused_number_gives_the_new_element_its_type_only() {
    let (mut show, mut patch) = rig();
    patch.apply(Command::RemoveFixture(FixtureId(1))).unwrap();
    add(&mut show, &mut patch, vec![fixture(1, builtin::RGBW, 100)], Kind::LedBar, &GroupChoice::Without).unwrap();
    sync(&mut show, &patch);
    assert!(show.real_types.of(0).is_none(), "the old element let go");
    assert_eq!(show.real_types.of(2).map(|t| t.model.as_str()), Some("LED RGBW"));
}

#[test]
fn the_same_model_imported_twice_is_one_type() {
    let (mut show, mut patch) = rig();
    patch.apply(Command::AddType(aura())).unwrap();
    patch.apply(Command::AddType(aura())).unwrap();
    let count = patch.patch().types.len();
    add(&mut show, &mut patch, vec![fixture(3, count - 2, 40), fixture(4, count - 1, 60)], Kind::MovingHead, &GroupChoice::Without).unwrap();
    sync(&mut show, &patch);
    assert_eq!(show.real_types.slot(2), show.real_types.slot(3));
    assert!(show.real_types.slot(2).is_some());
}

#[test]
fn nothing_is_rebuilt_while_the_patch_and_the_elements_stay() {
    let (mut show, patch) = rig();
    let before = show.real_types.of(0).cloned();
    assert!(!show.real_types.sync(&show.elements, &patch));
    assert_eq!(show.real_types.of(0).cloned(), before, "the mirror is unchanged");
    show.elements.push(show.elements[0].clone());
    assert!(show.real_types.sync(&show.elements, &patch), "one more element");
}

/// A fixture with one channel softlight has no attribute for, `name`.
fn with_other(name: &str) -> FixtureType {
    synthetic("Test", name, &[(Real::Dimmer, Home::ZERO), (Real::Other(name.to_owned()), Home::ZERO)])
}

#[test]
fn the_same_extra_row_of_two_types_is_two_rows() {
    let first = builtin::types().len();
    let (show, _) = rig_of(vec![with_other("Effects1"), with_other("Blade1A")], &[first, first + 1, first]);
    let rows: Vec<crate::inspector_fixtures::rules::Row> = crate::inspector_fixtures::rules::rows(&show, &[0, 1, 2]).into_iter().filter(|r| r.attribute == Attribute::Extra1).collect();
    let having: Vec<Vec<usize>> = rows.iter().map(|r| r.having.clone()).collect();
    assert_eq!(having, [vec![0, 2], vec![1]], "a programme and a blade never share a slider");
}

#[test]
fn a_fixture_that_changes_type_forgets_its_other_channels_and_commands() {
    let first = builtin::types().len();
    let (mut show, mut patch) = rig_of(vec![with_other("Effects1"), with_other("Blade1A")], &[first]);
    let extra = Setting::Attr(0, Attribute::Extra1);
    show.set_by_hand(extra, Value::Number(0.7));
    show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.5));
    show.aids.controls.start(1, &Real::Control, 1.0, show.now);
    // The same fixture number, patched again as the other type.
    patch.apply(Command::RemoveFixture(FixtureId(1))).unwrap();
    patch.apply(Command::AddFixture(fixture(1, first + 1, 1))).unwrap();
    sync(&mut show, &patch);
    assert!(!show.live.contains(extra), "the programme's value would move the blade");
    assert!(show.live.contains(Setting::FixtureIntensity(0)), "its intensity stays");
    assert!(!show.aids.controls.holds(1, show.now), "its command lets go");
}
