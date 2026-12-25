use std::collections::BTreeSet;
use std::path::Path;

use sl_gamepad::{Axis, Change, PadInfo};

use super::*;
use crate::fixtures::{Attribute, SPOT, WASH};
use crate::state::{Setting, Value};

const PAD: PadId = PadId(7);

fn info() -> PadInfo {
    PadInfo { name: "DualSense Wireless Controller".to_owned(), source: Source::Hid, vendor: Some(0x054c), product: Some(0x0ce6) }
}

/// A pad plugged in, on the demonstration show (its scenes, groups, a
/// running scene).
fn bench() -> (Pads, Show) {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.launch_scene(0);
    show.update(0.0);
    let mut pads = Pads::without_devices();
    pads.apply(&mut show, 0.0, vec![Incoming { pad: PAD, change: Change::Connected(info()) }]);
    (pads, show)
}

fn send(pads: &mut Pads, show: &mut Show, now: f64, changes: Vec<Change>) {
    pads.apply(show, now, changes.into_iter().map(|change| Incoming { pad: PAD, change }).collect());
}

fn press(pads: &mut Pads, show: &mut Show, button: Button) {
    send(pads, show, show.now, vec![Change::Button(button, true)]);
    send(pads, show, show.now, vec![Change::Button(button, false)]);
}

#[test]
fn a_pad_plugged_in_is_said_and_listed() {
    let (mut pads, show) = bench();
    assert_eq!(pads.take_messages(), vec![("Manette branchée : DualSense Wireless Controller".to_owned(), false)]);
    let rows = pads.rows(&show);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].on && rows[0].lit);
}

#[test]
fn cross_is_go_square_the_blackout() {
    let (mut pads, mut show) = bench();
    press(&mut pads, &mut show, Button::South);
    assert_eq!(show.current_scene, Some(1), "Go: the next scene");
    press(&mut pads, &mut show, Button::Home);
    assert!(show.blackout);
    press(&mut pads, &mut show, Button::Home);
    assert!(!show.blackout);
}

#[test]
fn circle_flashes_the_selection_while_held() {
    let (mut pads, mut show) = bench();
    show.selection = BTreeSet::from([0, 1]);
    show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.2));
    send(&mut pads, &mut show, 0.1, vec![Change::Button(Button::East, true)]);
    assert_eq!(show.live.number(Setting::FixtureIntensity(0), 0.0), 1.0);
    assert_eq!(show.live.number(Setting::FixtureIntensity(1), 0.0), 1.0);
    send(&mut pads, &mut show, 0.2, vec![Change::Button(Button::East, false)]);
    assert!((show.live.number(Setting::FixtureIntensity(0), 0.0) - 0.2).abs() < 1e-6, "given back");
}

#[test]
fn a_pad_unplugged_gives_back_its_flash_and_says_so() {
    let (mut pads, mut show) = bench();
    show.selection = BTreeSet::from([0]);
    let before = show.live.get(Setting::FixtureIntensity(0)).cloned();
    send(&mut pads, &mut show, 0.1, vec![Change::Button(Button::East, true)]);
    send(&mut pads, &mut show, 0.2, vec![Change::Disconnected]);
    assert_eq!(show.live.get(Setting::FixtureIntensity(0)).cloned(), before);
    assert!(pads.take_messages().iter().any(|(text, error)| text.starts_with("Manette débranchée") && *error));
    assert!(pads.rows(&show).is_empty());
}

#[test]
fn the_left_stick_turns_the_heads_while_pushed_and_stops_when_let_go() {
    let (mut pads, mut show) = bench();
    show.selection = BTreeSet::from([0]);
    let pan = |show: &Show| show.base_number(Setting::Attr(0, Attribute::Pan)).unwrap();
    let start = pan(&show);
    send(&mut pads, &mut show, 1.0, vec![Change::Axis(Axis::LeftX, 1.0)]);
    for tick in 1..=10 {
        send(&mut pads, &mut show, 1.0 + f64::from(tick) * 0.02, Vec::new());
    }
    let turned = pan(&show) - start;
    assert!(turned > 0.0, "{turned}");
    send(&mut pads, &mut show, 1.22, vec![Change::Axis(Axis::LeftX, 0.0)]);
    let stopped = pan(&show);
    send(&mut pads, &mut show, 2.0, Vec::new());
    assert_eq!(pan(&show), stopped, "a stick let go leaves them where they are");
    assert!(show.held_by_hand(Setting::Attr(0, Attribute::Pan)));
}

#[test]
fn a_long_pause_never_makes_the_heads_leap() {
    let (mut pads, mut show) = bench();
    show.selection = BTreeSet::from([0]);
    let pan = |show: &Show| show.base_number(Setting::Attr(0, Attribute::Pan)).unwrap();
    send(&mut pads, &mut show, 1.0, vec![Change::Axis(Axis::LeftX, 1.0)]);
    let start = pan(&show);
    send(&mut pads, &mut show, 60.0, Vec::new());
    // At most a tenth of a second at 108 °/s of a 540° travel.
    assert!(pan(&show) - start <= 0.02 + 1e-5);
}

#[test]
fn r2_raises_the_intensity_and_with_create_held_the_zoom() {
    let (mut pads, mut show) = bench();
    show.selection = BTreeSet::from([0]);
    show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.0));
    send(&mut pads, &mut show, 1.0, Vec::new());
    send(&mut pads, &mut show, 1.0, vec![Change::Axis(Axis::R2, 1.0)]);
    send(&mut pads, &mut show, 1.05, Vec::new());
    let level = show.live.number(Setting::FixtureIntensity(0), 0.0);
    assert!((level - 0.04).abs() < 1e-4, "{level}");
    let zoom = show.base_number(Setting::Attr(0, Attribute::Zoom)).unwrap();
    send(&mut pads, &mut show, 1.06, vec![Change::Button(Button::Select, true)]);
    send(&mut pads, &mut show, 1.1, Vec::new());
    assert!(show.base_number(Setting::Attr(0, Attribute::Zoom)).unwrap() > zoom);
    assert!((show.live.number(Setting::FixtureIntensity(0), 0.0) - level).abs() < 1e-4, "the intensity stays");
}

#[test]
fn r1_steps_through_groups_and_with_create_through_fixtures() {
    let (mut pads, mut show) = bench();
    show.selection.clear();
    press(&mut pads, &mut show, Button::R1);
    let group: BTreeSet<usize> = show.selection.clone();
    assert!(group.len() > 1);
    send(&mut pads, &mut show, 0.1, vec![Change::Button(Button::Select, true)]);
    press(&mut pads, &mut show, Button::R1);
    assert_eq!(show.selection.len(), 1);
    assert!(group.contains(show.selection.iter().next().unwrap()));
    assert!(pads.take_messages().iter().any(|(text, _)| text.starts_with("Sélection")));
}

#[test]
fn the_arrows_step_colours_and_gobos() {
    let mut show = crate::motion::testing::show_of(&[SPOT, WASH]);
    let mut pads = Pads::without_devices();
    pads.apply(&mut show, 0.0, vec![Incoming { pad: PAD, change: Change::Connected(info()) }]);
    show.selection = BTreeSet::from([0, 1]);
    press(&mut pads, &mut show, Button::DpadRight);
    assert!(show.held_by_hand(Setting::Attr(0, Attribute::ColorWheel)), "the spot's wheel");
    assert!(show.held_by_hand(Setting::FixtureColor(1)), "the wash's swatch");
    press(&mut pads, &mut show, Button::DpadDown);
    assert!(show.held_by_hand(Setting::Attr(0, Attribute::Gobo1)));
}

#[test]
fn a_pad_switched_off_does_nothing() {
    let (mut pads, mut show) = bench();
    show.midi_map.pads.set_on("DualSense Wireless Controller", false);
    press(&mut pads, &mut show, Button::West);
    assert!(!show.blackout);
    assert!(!pads.rows(&show)[0].on);
}

#[test]
fn une_cue_tenue_de_la_manette_se_lance_a_lappui_et_sarrete_au_relache() {
    let (mut pads, mut show) = bench();
    let target = crate::midi::MidiTarget::cue(2);
    show.cues[2].trigger = TriggerMode::Held;
    show.midi_map.pads.set(PadInput::Button(Button::East), PadAction::Target(target));
    send(&mut pads, &mut show, 0.1, vec![Change::Button(Button::East, true)]);
    assert!(show.cue_running(2), "l'appui lance la cue tenue");
    send(&mut pads, &mut show, 0.2, vec![Change::Button(Button::East, false)]);
    assert!(!show.cue_running(2), "le relache arrete la cue tenue");
}

#[test]
fn une_manette_debranchee_arrete_les_cues_qu_elle_tenait() {
    let (mut pads, mut show) = bench();
    let target = crate::midi::MidiTarget::cue(2);
    show.cues[2].trigger = TriggerMode::Held;
    show.midi_map.pads.set(PadInput::Button(Button::East), PadAction::Target(target));
    send(&mut pads, &mut show, 0.1, vec![Change::Button(Button::East, true)]);
    assert!(show.cue_running(2));
    send(&mut pads, &mut show, 0.2, vec![Change::Disconnected]);
    assert!(!show.cue_running(2), "la manette debranchee relache ses cues tenues");
    assert!(
        pads.take_messages().iter().any(|(text, error)| text.starts_with("Manette débranchée") && *error),
        "le debranchement est signale"
    );
}

#[test]
fn a_setting_waiting_to_be_learnt_takes_the_first_button_pressed() {
    let (mut pads, mut show) = bench();
    show.midi_learn = Some(MidiTarget::scene(2));
    press(&mut pads, &mut show, Button::Home);
    assert!(show.midi_learn.is_none());
    assert!(show.take_played().learned, "not a step of the undo history");
    assert_eq!(show.midi_map.pads.input_of("scene:2"), Some(PadInput::Button(Button::Home)));
    press(&mut pads, &mut show, Button::Home);
    assert_eq!(show.current_scene, Some(2), "it fires the scene");
    // Learnt again elsewhere, it moves; the button it replaces is said.
    show.midi_learn = Some(MidiTarget::scene(2));
    press(&mut pads, &mut show, Button::South);
    assert_eq!(show.midi_map.pads.action(PadInput::Button(Button::Home)), &PadAction::Nothing);
    assert!(pads.take_messages().iter().any(|(text, _)| text.contains("remplace go")));
}

#[test]
fn a_number_learnt_on_a_trigger_follows_its_depth() {
    let (mut pads, mut show) = bench();
    show.midi_learn = Some(MidiTarget::of(Setting::SurfaceOpacity(0)));
    send(&mut pads, &mut show, 0.1, vec![Change::Axis(Axis::L2, 0.0)]);
    send(&mut pads, &mut show, 0.2, vec![Change::Axis(Axis::L2, 1.0)]);
    assert_eq!(show.midi_map.pads.input_of("SurfaceOpacity(0)"), Some(PadInput::L2));
    send(&mut pads, &mut show, 0.3, vec![Change::Axis(Axis::L2, 0.52)]);
    assert!((show.live.number(Setting::SurfaceOpacity(0), 0.0) - 0.5).abs() < 1e-4);
    assert!(show.held_by_hand(Setting::SurfaceOpacity(0)));
}

#[test]
fn a_stick_is_never_learnt_and_nothing_moves_while_learning() {
    let (mut pads, mut show) = bench();
    show.selection = BTreeSet::from([0]);
    show.midi_learn = Some(MidiTarget::master());
    let pan = show.base_number(Setting::Attr(0, Attribute::Pan));
    send(&mut pads, &mut show, 1.0, vec![Change::Axis(Axis::LeftX, 1.0)]);
    send(&mut pads, &mut show, 1.05, Vec::new());
    assert!(show.midi_learn.is_some());
    assert_eq!(show.base_number(Setting::Attr(0, Attribute::Pan)), pan);
}

#[test]
fn the_pads_map_is_saved_with_the_show_only_when_changed() {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let plain = crate::document::to_text(&show, &[]).unwrap();
    assert!(!plain.contains("\"pads\""), "the preset is not written: older shows save unchanged");
    show.midi_map.pads.set(PadInput::Button(Button::Home), PadAction::Blackout);
    show.midi_map.pads.set_on("Xbox Wireless Controller", false);
    let text = crate::document::to_text(&show, &[]).unwrap();
    let (back, warnings) = crate::document::from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.midi_map.pads, show.midi_map.pads);
}

#[test]
fn in_guest_mode_go_keeps_the_guest_delay_not_the_auto_pause() {
    let (mut pads, mut show) = bench();
    show.set_auto(true);
    show.auto.settings.pause = 10.0;
    show.guest_mode = true;
    show.guest_auto_resume_seconds = 90.0;
    press(&mut pads, &mut show, Button::South);
    let waits = show.auto_waits_for().expect("the rotation waits for the guest");
    assert!((waits - 90.0).abs() < 1e-6, "the guest's delay, not the auto's pause: {waits}");
}

#[test]
fn in_guest_mode_a_learnt_blackout_button_does_nothing() {
    let (mut pads, mut show) = bench();
    let target = crate::midi::MidiTarget::blackout();
    show.midi_map.pads.set(PadInput::Button(Button::North), PadAction::Target(target));
    show.guest_mode = true;
    show.blackout = true;
    press(&mut pads, &mut show, Button::North);
    assert!(show.blackout, "a guest never lifts the blackout, even through a learnt button");
}

#[test]
fn a_pad_button_assigned_to_cut_the_lasers_cuts_them_and_never_lights_them() {
    let (mut pads, mut show) = bench();
    show.midi_map.pads.set(PadInput::Button(Button::East), PadAction::Target(crate::midi::MidiTarget::laser_cut()));
    show.laser_on = true;
    for (at, expected) in [(0.1, false), (0.3, false)] {
        send(&mut pads, &mut show, at, vec![Change::Button(Button::East, true)]);
        send(&mut pads, &mut show, at + 0.1, vec![Change::Button(Button::East, false)]);
        assert_eq!(show.laser_on, expected, "cut at the first press, still cut at the next");
    }
}
