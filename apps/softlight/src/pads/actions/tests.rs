use std::path::Path;

use super::*;
use crate::fixtures::{BAR, SPOT};
use crate::motion::testing::show_of;

fn pan(show: &Show, fixture: usize) -> f32 {
    show.base_number(Setting::Attr(fixture, Attribute::Pan)).unwrap()
}

#[test]
fn a_stick_turns_the_selection_at_a_speed_following_the_push() {
    let mut show = show_of(&[SPOT, SPOT, BAR]);
    show.selection = BTreeSet::from([0, 1, 2]);
    show.set_by_hand(Setting::Attr(1, Attribute::Pan), Value::Number(0.3));
    let before = [pan(&show, 0), pan(&show, 1)];
    // Full push for a second: half of the prudent 216 °/s, 108° of 540°.
    assert!(turn(&mut show, &[([1.0, 0.0], false)], 1.0));
    assert!((pan(&show, 0) - (before[0] + 0.2)).abs() < 1e-5);
    assert!((pan(&show, 1) - (before[1] + 0.2)).abs() < 1e-5, "the spread is kept");
    assert!(show.take_played().settings.contains(&Setting::Attr(0, Attribute::Pan)), "a controller's, not a step");
    // The fine stick: a tenth.
    turn(&mut show, &[([-1.0, 0.0], true)], 1.0);
    assert!((pan(&show, 0) - (before[0] + 0.18)).abs() < 1e-5);
}

#[test]
fn a_stick_at_rest_or_nothing_selected_moves_nothing() {
    let mut show = show_of(&[SPOT]);
    show.selection = BTreeSet::from([0]);
    assert!(!turn(&mut show, &[([0.0, 0.0], false)], 1.0));
    show.selection.clear();
    assert!(!turn(&mut show, &[([1.0, 1.0], false)], 1.0));
    assert!(show.take_played().is_empty());
}

#[test]
fn up_on_the_stick_lifts_the_beam() {
    let mut show = show_of(&[SPOT]);
    show.selection = BTreeSet::from([0]);
    let tilt = |show: &Show| show.base_number(Setting::Attr(0, Attribute::Tilt)).unwrap();
    let before = tilt(&show);
    turn(&mut show, &[([0.0, 1.0], false)], 0.5);
    assert!(tilt(&show) < before, "toward tilt 0, the top of the pad");
}

#[test]
fn triggers_move_intensity_or_zoom_at_their_rate() {
    let mut show = show_of(&[SPOT, BAR]);
    show.selection = BTreeSet::from([0, 1]);
    let level = |show: &Show, f: usize| show.base_number(Setting::FixtureIntensity(f)).unwrap();
    show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.0));
    show.set_by_hand(Setting::FixtureIntensity(1), Value::Number(0.0));
    nudge(&mut show, 1.0, false, 0.5);
    assert!((level(&show, 0) - 0.4).abs() < 1e-5 && (level(&show, 1) - 0.4).abs() < 1e-5);
    nudge(&mut show, -1.0, false, 10.0);
    assert_eq!(level(&show, 0), 0.0, "never below 0");
    let zoom = show.base_number(Setting::Attr(0, Attribute::Zoom)).unwrap();
    nudge(&mut show, -0.5, true, 0.2);
    assert!((show.base_number(Setting::Attr(0, Attribute::Zoom)).unwrap() - (zoom - 0.05).max(0.0)).abs() < 1e-5);
    assert!(!show.held_by_hand(Setting::Attr(1, Attribute::Zoom)), "a bar has no zoom");
}

#[test]
fn a_flash_lights_the_selected_fixtures_that_have_a_dimmer() {
    let mut show = show_of(&[SPOT, BAR]);
    assert!(flash_target(&show).is_none());
    show.selection = BTreeSet::from([1, 0]);
    assert_eq!(flash_target(&show), Some(crate::midi::Drives::Attribute { attribute: Attribute::Dimmer, fixtures: vec![0, 1] }));
}

#[test]
fn l1_and_r1_step_through_the_groups_and_their_fixtures() {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.selection.clear();
    let groups: Vec<usize> = (0..show.groups.len()).filter(|g| show.group_members(*g).next().is_some()).collect();
    assert!(groups.len() >= 2);
    let first = cycle(&mut show, true, false).unwrap();
    assert!(first.contains(&show.groups[groups[0]].name), "{first}");
    assert_eq!(show.selection, show.group_members(groups[0]).collect());
    cycle(&mut show, true, false);
    assert_eq!(show.selection, show.group_members(groups[1]).collect());
    cycle(&mut show, false, false);
    cycle(&mut show, false, false);
    assert_eq!(show.selection, show.group_members(*groups.last().unwrap()).collect(), "round the other way");
    show.select_group(groups[0]);
    let members: Vec<usize> = show.group_members(groups[0]).collect();
    cycle(&mut show, true, true);
    assert_eq!(show.selection, BTreeSet::from([members[0]]));
    cycle(&mut show, true, true);
    assert_eq!(show.selection, BTreeSet::from([members[1]]));
    cycle(&mut show, false, true);
    cycle(&mut show, false, true);
    assert_eq!(show.selection, BTreeSet::from([*members.last().unwrap()]), "within the same group");
}

#[test]
fn revenir_a_la_scene_from_a_pad_is_playing_not_a_step() {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.launch_scene(0);
    show.note_live();
    show.take_played();
    show.selection = BTreeSet::from([0]);
    show.focus = Focus::Surface(0);
    show.set_from_controller(Setting::Attr(0, Attribute::Pan), Value::Number(0.9));
    revert(&mut show);
    assert!(!show.held_by_hand(Setting::Attr(0, Attribute::Pan)));
    assert_eq!(show.focus, Focus::Surface(0), "the inspector stays where it was");
    assert_eq!(show.noted_live().0, &show.live, "nothing left for the history to take as the user's");
    assert!(show.take_played().settings.contains(&Setting::Attr(0, Attribute::Pan)));
}
