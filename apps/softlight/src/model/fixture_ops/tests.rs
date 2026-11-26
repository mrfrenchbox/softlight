//! Deleting fixtures on the demonstration show: whatever is deleted (the
//! first, one in the middle, the last, several apart), every fixture left
//! keeps exactly its values, groups, timeline lanes, holds, selection and
//! MIDI assignments, under its new number.

use std::collections::BTreeSet;
use std::path::Path;

use super::*;
use crate::fixtures::Attribute;
use crate::midi::assignments::ControlRef;
use crate::model::{Focus, MidiTarget, fixture_of};
use crate::state::{State, Value};

fn demo() -> Show {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.update(0.0);
    show.launch_scene(1);
    // Something of each kind that names fixtures by their place.
    let last = show.elements.len() - 1;
    show.set_by_hand(Setting::FixtureIntensity(3), Value::Number(0.3));
    show.set_by_hand(Setting::Attr(last, Attribute::Pan), Value::Number(0.7));
    show.live.set(Setting::FixtureColor(12), Value::Color(egui::Color32::RED));
    show.scenes[0].timeline.set_key(Setting::FixtureIntensity(5), 1.0, Value::Number(0.4));
    show.cues[0].timeline.set_key(Setting::Attr(0, Attribute::Tilt), 2.0, Value::Number(0.9));
    show.cues[1].state.set(Setting::FixturePixelMap(last), Value::Flag(true));
    let control = |number| ControlRef { device: Some("APC".to_owned()), channel: 1, kind: sl_midi::control::ControlKind::Cc, number };
    let direct = sl_midi::behaviour::Behaviour::Direct;
    show.midi_map.assign(MidiTarget::of(Setting::FixtureIntensity(4)), control(1), direct, |_| String::new());
    show.midi_map.assign(MidiTarget::of(Setting::FixtureIntensity(0)), control(2), direct, |_| String::new());
    show.midi_map.assign(MidiTarget::attribute(Attribute::Pan, vec![0, 7, last], "Pan"), control(3), direct, |_| String::new());
    show.midi_map.assign(MidiTarget::attribute(Attribute::Zoom, vec![0], "Zoom"), control(4), direct, |_| String::new());
    show.selection = BTreeSet::from([0, 2, 9, last]);
    show.focus = Focus::Fixtures;
    show.update(0.5);
    show
}

/// The name of fixture `index`, or « ? ».
fn name(show: &Show, index: usize) -> String {
    show.elements.get(index).map_or_else(|| "?".to_owned(), |e| e.name.clone())
}

/// One state's settings of fixture `index`, numbered 0.
fn of_state(state: &State, index: usize) -> Vec<String> {
    state.iter().filter(|(s, _)| fixture_of(**s) == Some(index)).map(|(s, v)| format!("{:?}={v:?}", rebind_fixture(*s, 0))).collect()
}

/// Everything that names fixture `index`, written without its number.
fn fingerprint(show: &Show, index: usize) -> Vec<String> {
    let mut found = vec![format!("{:?}", show.elements[index])];
    for state in [&show.live, &show.output].into_iter().chain(show.scenes.iter().map(|s| &s.state)).chain(show.cues.iter().map(|c| &c.state)) {
        found.push(of_state(state, index).join(";"));
    }
    for timeline in show.scenes.iter().map(|s| &s.timeline).chain(show.cues.iter().map(|c| &c.timeline)) {
        let lanes: Vec<String> = timeline.lanes.iter().filter(|l| fixture_of(l.setting) == Some(index)).map(|l| format!("{:?}{:?}", rebind_fixture(l.setting, 0), l.keys)).collect();
        found.push(lanes.join(";"));
    }
    found.push(format!("tenu {:?}", [Setting::FixtureIntensity(index), Setting::Attr(index, Attribute::Pan)].map(|s| show.held_by_hand(s))));
    found.push(format!("choisi {}", show.selection.contains(&index)));
    found
}

/// The groups, with their members by name, in order.
fn groups(show: &Show) -> Vec<Vec<String>> {
    show.groups
        .iter()
        .map(|g| {
            g.members
                .iter()
                .map(|m| match m {
                    Member::Fixture(i) => name(show, *i),
                    Member::Surface(i) => format!("surface {i}"),
                })
                .collect()
        })
        .collect()
}

/// One MIDI assignment: its control's number, what it drives (fixture
/// numbers left out), and the fixtures it drives by name (`None`: none).
type Line = (u16, String, Option<Vec<String>>);

/// The MIDI assignments, as `Line`s.
fn assignments(show: &Show) -> Vec<Line> {
    use crate::midi::targets::Drives;
    show.midi_map
        .assignments
        .iter()
        .map(|a| match &a.target.drives {
            Drives::Setting(s) => match fixture_of(*s) {
                Some(i) => (a.control.number, format!("{:?}", rebind_fixture(*s, 0)), Some(vec![name(show, i)])),
                None => (a.control.number, format!("{s:?}"), None),
            },
            Drives::Attribute { attribute, fixtures } => (a.control.number, format!("{attribute:?}"), Some(fixtures.iter().map(|i| name(show, *i)).collect())),
            other => (a.control.number, format!("{other:?}"), None),
        })
        .collect()
}

/// `lines` once the fixtures named `gone` are deleted: they leave the
/// lists, and an assignment left with none goes.
fn without(lines: Vec<Line>, gone: &[String]) -> Vec<Line> {
    lines
        .into_iter()
        .filter_map(|(control, what, names)| match names {
            None => Some((control, what, None)),
            Some(names) => {
                let kept: Vec<String> = names.into_iter().filter(|n| !gone.contains(n)).collect();
                (!kept.is_empty()).then_some((control, what, Some(kept)))
            }
        })
        .collect()
}

/// Every setting anywhere names a fixture that is there.
fn every_fixture_named_exists(show: &Show) -> bool {
    let count = show.elements.len();
    let states = [&show.live, &show.output].into_iter().chain(show.scenes.iter().map(|s| &s.state)).chain(show.cues.iter().map(|c| &c.state));
    let settings = states.flat_map(|s| s.iter().map(|(setting, _)| *setting).collect::<Vec<_>>());
    let lanes = show.scenes.iter().map(|s| &s.timeline).chain(show.cues.iter().map(|c| &c.timeline)).flat_map(|t| t.lanes.iter().map(|l| l.setting));
    settings.chain(lanes).filter_map(fixture_of).all(|i| i < count) && show.selection.iter().all(|i| *i < count)
}

fn check_deleting(gone: &[usize]) {
    let mut show = demo();
    let before: Vec<(String, Vec<String>)> = (0..show.elements.len()).map(|i| (name(&show, i), fingerprint(&show, i))).collect();
    let gone_names: Vec<String> = gone.iter().map(|i| name(&show, *i)).collect();
    let (groups_before, midi_before) = (groups(&show), assignments(&show));
    assert_eq!(show.delete_fixtures(gone.iter().copied()), gone, "{gone:?}");
    assert_eq!(show.elements.len(), before.len() - gone.len());
    let left: Vec<&(String, Vec<String>)> = before.iter().filter(|(n, _)| !gone_names.contains(n)).collect();
    for (index, (fixture, print)) in left.iter().enumerate() {
        assert_eq!(&name(&show, index), fixture, "{gone:?}: the order is kept");
        assert_eq!(&fingerprint(&show, index), print, "{gone:?}: « {fixture} » keeps everything");
    }
    let expected: Vec<Vec<String>> = groups_before.iter().map(|g| g.iter().filter(|n| !gone_names.contains(n)).cloned().collect()).collect();
    assert_eq!(groups(&show), expected, "{gone:?}: groups keep their order, emptied or not");
    assert_eq!(assignments(&show), without(midi_before, &gone_names), "{gone:?}");
    assert!(every_fixture_named_exists(&show), "{gone:?}");
}

#[test]
fn deleting_the_first_fixture_keeps_everything_of_the_others() {
    check_deleting(&[0]);
}

#[test]
fn deleting_a_fixture_in_the_middle_keeps_everything_of_the_others() {
    check_deleting(&[12]);
}

#[test]
fn deleting_the_last_fixture_keeps_everything_of_the_others() {
    let last = demo().elements.len() - 1;
    check_deleting(&[last]);
}

#[test]
fn deleting_fixtures_apart_keeps_everything_of_the_others() {
    let last = demo().elements.len() - 1;
    check_deleting(&[0, 3, 4, 12, 20, last]);
    // Every pair, as a property: whatever two go, the rest keep theirs.
    for a in (0..=last).step_by(5) {
        for b in (a + 1..=last).step_by(7) {
            check_deleting(&[a, b]);
        }
    }
}

#[test]
fn an_assignment_left_with_no_fixture_goes_and_the_others_follow() {
    let mut show = demo();
    show.delete_fixtures([0]);
    let lines = assignments(&show);
    assert!(!lines.iter().any(|(_, what, _)| what == "Zoom"), "Zoom drove only the first: {lines:?}");
    assert!(lines.iter().any(|(_, what, names)| what == "Pan" && names.as_ref().is_some_and(|n| n.len() == 2)), "{lines:?}");
    assert!(!lines.iter().any(|(control, ..)| *control == 2), "the first one's intensity: {lines:?}");
}

#[test]
fn deleting_nothing_or_out_of_range_changes_nothing() {
    let mut show = demo();
    let (count, live) = (show.elements.len(), show.live.clone());
    assert!(show.delete_fixtures([count, count + 5]).is_empty());
    assert_eq!((show.elements.len(), &show.live), (count, &live));
}
