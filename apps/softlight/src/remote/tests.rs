use std::collections::BTreeSet;
use std::path::Path;

use sl_remote::{Order, Target};

use super::*;
use crate::fixtures::Attribute;
use crate::model::TriggerMode;
use crate::state::{Setting, Value};

const PHONE: LinkId = 4;
const OTHER: LinkId = 5;

/// The demonstration show, its first scene playing, and what a phone saw.
fn bench() -> (Remote, Show) {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.launch_scene(0);
    show.update(0.0);
    let mut remote = Remote::default();
    remote.lists.follow(&show);
    (remote, show)
}

fn ask_as(remote: &mut Remote, show: &mut Show, link: LinkId, guest: bool, order: Order) {
    let now = show.now;
    remote.apply(show, now, vec![Event::Asked { link, guest, order }]);
}

fn ask(remote: &mut Remote, show: &mut Show, order: Order) {
    ask_as(remote, show, PHONE, false, order);
}

fn running(show: &Show) -> Vec<usize> {
    show.active_cues.iter().map(|(i, _)| *i).collect()
}

#[test]
fn a_phone_plays_scenes_master_tempo_and_blackout() {
    let (mut remote, mut show) = bench();
    let lists = remote.lists.number();
    ask(&mut remote, &mut show, Order::Go);
    assert_eq!(show.current_scene, Some(1));
    ask(&mut remote, &mut show, Order::Previous);
    assert_eq!(show.current_scene, Some(0));
    ask(&mut remote, &mut show, Order::Scene { lists, index: 2 });
    assert_eq!(show.current_scene, Some(2));
    ask(&mut remote, &mut show, Order::Master(0.4));
    assert_eq!(show.master, 0.4);
    ask(&mut remote, &mut show, Order::Auto(true));
    assert!(show.auto.on);
    ask(&mut remote, &mut show, Order::Blackout(true));
    ask(&mut remote, &mut show, Order::Blackout(true));
    assert!(show.blackout, "asked twice is not a switch");
    ask(&mut remote, &mut show, Order::Blackout(false));
    assert!(!show.blackout);
    assert_eq!(remote.take_messages(), [("Noir (téléphone)".to_owned(), false), ("Noir retiré (téléphone)".to_owned(), false)]);
}

#[test]
fn a_cue_held_stops_when_the_finger_lifts_or_the_phone_leaves() {
    let (mut remote, mut show) = bench();
    show.cues[0].trigger = TriggerMode::Held;
    remote.lists.follow(&show);
    let lists = remote.lists.number();
    let cue = |down| Order::Cue { lists, index: 0, down };
    ask(&mut remote, &mut show, cue(true));
    assert_eq!(running(&show), [0]);
    ask(&mut remote, &mut show, cue(false));
    assert!(running(&show).is_empty());
    // Two phones on it: it stops with the last one.
    ask(&mut remote, &mut show, cue(true));
    ask_as(&mut remote, &mut show, OTHER, false, cue(true));
    remote.apply(&mut show, 0.0, vec![Event::Left { link: PHONE, name: "Téléphone".to_owned() }]);
    assert_eq!(running(&show), [0], "the other finger is still there");
    remote.close(&mut show);
    assert!(running(&show).is_empty(), "the remote switched off lets everything go");
}

#[test]
fn a_plain_cue_starts_at_a_touch_and_stops_at_the_next() {
    let (mut remote, mut show) = bench();
    show.cues[0].trigger = TriggerMode::Toggle;
    remote.lists.follow(&show);
    let lists = remote.lists.number();
    for expected in [vec![0], vec![]] {
        ask(&mut remote, &mut show, Order::Cue { lists, index: 0, down: true });
        ask(&mut remote, &mut show, Order::Cue { lists, index: 0, down: false });
        assert_eq!(running(&show), expected);
    }
}

#[test]
fn an_order_about_lists_that_changed_since_is_left_out() {
    let (mut remote, mut show) = bench();
    show.cues[0].trigger = TriggerMode::Held;
    remote.lists.follow(&show);
    let lists = remote.lists.number();
    ask(&mut remote, &mut show, Order::Cue { lists, index: 0, down: true });
    show.scenes.swap(1, 2);
    ask(&mut remote, &mut show, Order::Scene { lists, index: 2 });
    assert_eq!(show.current_scene, Some(0), "the finger saw another scene there");
    ask(&mut remote, &mut show, Order::Cue { lists, index: 0, down: false });
    assert!(running(&show).is_empty(), "a finger lifted always counts");
    let lists = remote.lists.number();
    ask(&mut remote, &mut show, Order::Scene { lists, index: 99 });
    assert_eq!(show.current_scene, Some(0), "no such scene");
}

#[test]
fn a_guest_s_phone_plays_but_never_darkens_the_room() {
    let (mut remote, mut show) = bench();
    show.set_auto(true);
    show.guest_auto_resume_seconds = 20.0;
    show.master = 0.8;
    for order in [Order::Blackout(true), Order::Master(0.0), Order::Auto(false)] {
        ask_as(&mut remote, &mut show, PHONE, true, order);
    }
    assert!(!show.blackout && show.auto.on && show.master == 0.8);
    assert_eq!(remote.take_messages().len(), 3, "each refusal is said");
    let lists = remote.lists.number();
    ask_as(&mut remote, &mut show, PHONE, true, Order::Scene { lists, index: 1 });
    assert_eq!(show.current_scene, Some(1));
    assert_eq!(show.auto_waits_for(), Some(20.0), "the rotation comes back after the guest's delay");
}

#[test]
fn lights_are_held_by_hand_and_let_go_without_touching_the_selection() {
    let (mut remote, mut show) = bench();
    let lists = remote.lists.number();
    show.selection = BTreeSet::from([9]);
    let group = Target::Group(0);
    let members: Vec<usize> = show.group_members(0).collect();
    ask(&mut remote, &mut show, Order::Intensity { lists, target: group, level: 0.3 });
    ask(&mut remote, &mut show, Order::Color { lists, target: group, rgb: [255, 0, 0] });
    for &fixture in &members {
        assert_eq!(show.live.number(Setting::FixtureIntensity(fixture), 0.0), 0.3);
        assert_eq!(show.live.get(Setting::FixtureColor(fixture)), Some(&Value::Color(egui::Color32::RED)));
        assert!(show.held_by_hand(Setting::FixtureIntensity(fixture)), "over the cues");
    }
    ask(&mut remote, &mut show, Order::Release { lists, target: group });
    for &fixture in &members {
        assert!(!show.held_by_hand(Setting::FixtureIntensity(fixture)));
    }
    assert!(!show.scene_modified(), "the scene is back as it was saved");
    assert_eq!(show.selection, BTreeSet::from([9]));
}

#[test]
fn the_pad_turns_the_heads_of_the_group_by_a_part_of_their_travel() {
    let (mut remote, mut show) = bench();
    let lists = remote.lists.number();
    let head = show.group_members(0).next().unwrap();
    for (attribute, middle) in [(Attribute::Pan, 0.5), (Attribute::Tilt, 0.5)] {
        show.set_from_controller(Setting::Attr(head, attribute), Value::Number(middle));
    }
    let at = |show: &Show, attribute| show.base_number(Setting::Attr(head, attribute)).unwrap();
    ask(&mut remote, &mut show, Order::Turn { lists, target: Target::Group(0), delta: [0.1, 0.1] });
    assert!(at(&show, Attribute::Pan) > 0.5, "to the right");
    assert!(at(&show, Attribute::Tilt) < 0.5, "up, as on the plan's joystick");
    ask(&mut remote, &mut show, Order::Turn { lists, target: Target::Group(77), delta: [1.0, 1.0] });
}

#[test]
fn the_phones_text_says_what_plays_and_its_number_changes_with_the_lists() {
    let (mut remote, mut show) = bench();
    show.cues[1].name = "Néon \"rouge\" }".to_owned();
    show.toggle_cue(1);
    remote.lists.follow(&show);
    let read = |remote: &Remote, show: &Show| serde_json::from_str::<serde_json::Value>(&screen::text(show, &remote.lists)).unwrap();
    let said = read(&remote, &show);
    assert_eq!(said["t"], "show");
    assert_eq!((said["scene"].clone(), said["on"].clone()), (0.into(), serde_json::json!([1])));
    assert_eq!(said["cues"][1]["n"], "Néon \"rouge\" }");
    assert_eq!(said["scenes"].as_array().map(Vec::len), Some(show.scenes.len()));
    assert_eq!(said["levels"].as_array().map(Vec::len), Some(show.groups.len() + 1));
    let number = said["r"].clone();
    show.master = 0.1;
    remote.lists.follow(&show);
    assert_eq!(read(&remote, &show)["r"], number, "the master is not a list");
    show.scenes[0].name = "Autre".to_owned();
    remote.lists.follow(&show);
    assert_ne!(read(&remote, &show)["r"], number);
}

#[test]
fn nothing_a_phone_does_is_a_step_of_the_undo_history() {
    let (mut remote, mut show) = bench();
    let mut patch = sl_show::Show::new();
    let mut history = crate::history::History::new(&mut show, &patch, &[]);
    let lists = remote.lists.number();
    for order in [Order::Intensity { lists, target: Target::All, level: 0.7 }, Order::Color { lists, target: Target::All, rgb: [0, 0, 255] }, Order::Release { lists, target: Target::All }, Order::Go] {
        ask(&mut remote, &mut show, order);
        assert!(!history.look(&mut show, &mut patch, &[]), "{order:?}: {:?}", history.next_undo());
    }
}

/// The built-in laser added to `show`'s patch, the mirror of the patch
/// built again, as each tick does.
fn with_a_laser(show: &mut Show) {
    let mut patch = sl_show::Show::new();
    let laser = sl_show::Fixture {
        id: sl_show::FixtureId(1),
        name: "Laser".to_owned(),
        fixture_type: sl_show::builtin::LASER,
        mode: 0,
        address: Some(sl_show::Address { universe: 1, channel: 1 }),
        position: sl_show::Position::default(),
    };
    crate::patch_bridge::add(show, &mut patch, vec![laser], crate::model::Kind::LedBar, &crate::patch_bridge::GroupChoice::Without).unwrap();
    crate::real_types::sync(show, &patch);
}

#[test]
fn a_phone_cuts_lit_lasers_but_never_lights_them_and_a_guest_s_cannot() {
    let (mut remote, mut show) = bench();
    with_a_laser(&mut show);
    let read = |remote: &Remote, show: &Show| serde_json::from_str::<serde_json::Value>(&screen::text(show, &remote.lists)).unwrap();
    assert_eq!(read(&remote, &show)["laser"], false, "cut: the phone offers nothing");
    show.light_lasers();
    assert_eq!(read(&remote, &show)["laser"], true, "lit: the phone offers to cut them");
    ask_as(&mut remote, &mut show, PHONE, true, Order::LaserCut);
    assert!(show.laser_on, "a guest's phone cannot");
    ask(&mut remote, &mut show, Order::LaserCut);
    assert!(!show.laser_on);
    ask(&mut remote, &mut show, Order::LaserCut);
    assert!(!show.laser_on, "asked again, they stay cut: no order lights them");
    let said = remote.take_messages();
    assert_eq!(said.len(), 2, "the guest's refusal, then the cut, once: {said:?}");
    assert_eq!(said[1], ("Lasers coupés (téléphone)".to_owned(), false));
}
