//! The review of lot A with lot B in: what a controller gives back is
//! playing, never a step; what plays is never changed by Ctrl+Z in Live;
//! what comes from elsewhere (a HAP copy, a MIDI learn) is no step and
//! keeps what can be redone; outputs and fields put back exactly.

use super::*;
use crate::midi::give_back::{Lent, toggle};
use crate::midi::targets::Drives;
use crate::output_window::Monitor;
use crate::outputs::Destination;

const LIGHT: Setting = Setting::FixtureIntensity(2);

/// A Flash pressed then released on `drives`: nothing to undo after.
fn flash(bench: &mut Bench, drives: &Drives) {
    let lent = Lent::take(&mut bench.show, drives, 1.0).unwrap();
    assert!(!bench.look(), "pressed: playing");
    lent.give_back(&mut bench.show);
    assert!(!bench.look(), "released: playing, {:?}", bench.history.next_undo());
}

#[test]
fn a_flash_or_a_toggle_given_back_is_never_a_step() {
    let mut bench = Bench::demo();
    flash(&mut bench, &Drives::Setting(LIGHT));
    flash(&mut bench, &Drives::SceneFade(1));
    // The toggle reads the light as it is out.
    bench.show.update(0.0);
    let lent = toggle(&mut bench.show, &Drives::Setting(LIGHT), None);
    assert!(!bench.look());
    assert!(toggle(&mut bench.show, &Drives::Setting(LIGHT), lent).is_none(), "given back");
    assert!(!bench.look());
    assert_eq!(bench.history.next_undo(), None);
}

#[test]
fn ctrl_z_right_after_a_flash_undoes_the_user_s_own_edit() {
    let mut bench = Bench::demo();
    let before = bench.show.live.get(LIGHT).cloned();
    bench.show.notes.push_str("Pont à 21 h");
    bench.look();
    flash(&mut bench, &Drives::Setting(LIGHT));
    assert!(matches!(bench.undo(), Answer::Done { label, .. } if label == "Notes"));
    assert!(bench.show.notes.is_empty());
    assert_eq!(bench.show.live.get(LIGHT).cloned(), before, "the flash's value never comes back");
    assert!(!bench.show.held_by_hand(LIGHT));
}

#[test]
fn live_refuses_an_edit_of_what_plays_edition_allows_it() {
    let mut bench = Bench::demo();
    bench.show.launch_scene(1);
    bench.look();
    bench.show.scenes[1].timeline.set_key(Setting::SurfaceOpacity(0), 2.0, Value::Number(0.2));
    bench.look();
    bench.show.cues[0].state.set(LIGHT, Value::Number(0.9));
    bench.look();
    bench.show.toggle_cue(0);
    bench.show.mode = Mode::Live;
    assert!(matches!(bench.undo(), Answer::Refused(why) if why.contains("joue")), "the running cue");
    bench.show.toggle_cue(0);
    assert!(done(&bench.undo()), "the cue stopped: allowed in Live");
    assert!(matches!(bench.undo(), Answer::Refused(why) if why.contains("joue")), "the running scene's timeline");
    bench.show.mode = Mode::Edit;
    assert!(done(&bench.undo()));
}

#[test]
fn live_never_opens_closes_or_reroutes_an_output() {
    for (name, gesture) in [
        ("écran", (|s: &mut Show, _: &mut sl_show::Show| s.outputs[0].destination = Destination::Window) as Gesture),
        ("sortie active", |s, _| s.outputs[1].enabled = false),
        ("routes DMX", |_, p| {
            let route = sl_engine::Route { universe: 1, target: sl_engine::Target::ArtNet { node: std::net::Ipv4Addr::new(2, 0, 0, 10), port: sl_dmx::artnet::PortAddress::new(0).unwrap() } };
            let settings = sl_show::OutputSettings { routes: vec![route], ..sl_show::OutputSettings::default() };
            p.apply(sl_show::Command::SetOutputs(settings)).unwrap();
        }),
    ] {
        let mut bench = Bench::demo();
        gesture(&mut bench.show, &mut bench.patch);
        assert!(bench.look(), "{name}");
        bench.show.mode = Mode::Live;
        assert!(matches!(bench.undo(), Answer::Refused(why) if why.contains("Live")), "{name}");
    }
    let mut bench = Bench::demo();
    bench.show.outputs[0].name = "Face".to_owned();
    bench.look();
    bench.show.mode = Mode::Live;
    assert!(done(&bench.undo()), "a name is not the plan");
}

#[test]
fn a_hap_copy_or_a_midi_learn_is_no_step_and_keeps_what_can_be_redone() {
    let mut bench = Bench::demo();
    bench.show.notes.push('x');
    bench.look();
    assert!(done(&bench.undo()));
    // A « Convertir en HAP » finishes: its copy joins the library.
    let copy = crate::media::from_file(Path::new("clip.hap.mov")).unwrap();
    bench.show.library.push(copy);
    bench.history.library_read(&bench.show);
    // A MIDI learn completes in the playback thread's tick.
    let control = crate::midi::assignments::ControlRef { device: Some("APC".to_owned()), channel: 1, kind: sl_midi::control::ControlKind::Note, number: 40 };
    bench.show.midi_map.assign(crate::model::MidiTarget::go(), control, sl_midi::behaviour::Behaviour::Trigger, |_| String::new());
    bench.show.note_learned();
    assert!(!bench.look(), "{:?}", bench.history.next_undo());
    assert_eq!(bench.history.next_redo(), Some("Notes"));
    assert!(done(&bench.redo()));
}

#[test]
fn undoing_an_older_midi_change_keeps_an_assignment_learnt_since() {
    let mut bench = Bench::demo();
    let control = |number| crate::midi::assignments::ControlRef { device: Some("APC".to_owned()), channel: 1, kind: sl_midi::control::ControlKind::Note, number };
    let assign = |show: &mut Show, target, number| {
        show.midi_map.assign(target, control(number), sl_midi::behaviour::Behaviour::Trigger, |_| String::new());
    };
    assign(&mut bench.show, crate::model::MidiTarget::master(), 1);
    bench.look();
    bench.show.midi_map.remove("master");
    bench.look();
    assign(&mut bench.show, crate::model::MidiTarget::go(), 2);
    bench.show.note_learned();
    assert!(done(&bench.undo()), "the removal undone");
    assert!(bench.show.midi_map.for_target("master").is_some());
    assert!(bench.show.midi_map.for_target("go").is_some(), "the learnt one stays");
    assert!(done(&bench.undo()));
    assert!(bench.show.midi_map.for_target("master").is_none());
    assert!(bench.show.midi_map.for_target("go").is_some());
}

fn screen(name: &str) -> Monitor {
    Monitor { name: name.to_owned(), width: 1920, height: 1080, primary: name == "Portable", refresh_hz: 60.0 }
}

#[test]
fn an_output_put_back_never_moves_another_one() {
    let monitors = vec![screen("Portable"), screen("EPSON")];
    let mut bench = Bench::demo();
    bench.show.outputs[1].destination = Destination::Monitor(1);
    bench.history = History::new(&mut bench.show, &bench.patch, &monitors);
    // VP jardin leaves EPSON; then VP cour is sent there.
    bench.show.outputs[1].destination = Destination::Preview;
    assert!(bench.history.look(&mut bench.show, &mut bench.patch, &monitors));
    bench.show.outputs[2].destination = Destination::Monitor(1);
    assert!(bench.history.look(&mut bench.show, &mut bench.patch, &monitors));
    // The second step set aside: VP jardin wants EPSON back, VP cour keeps it.
    let id = bench.show.outputs[2].id;
    let second = bench.history.steps.take_undo().unwrap();
    assert!(second.screens.iter().any(|c| c.id == id));
    let answer = bench.history.undo(&mut bench.show, &mut bench.patch, &monitors);
    assert!(matches!(&answer, Answer::Done { notes, .. } if notes.iter().any(|n| n.contains("EPSON"))), "{answer:?}");
    assert_eq!(bench.show.outputs[2].destination, Destination::Monitor(1), "never moved");
    assert_eq!(bench.show.outputs[1].destination, Destination::Preview);
    assert_eq!(bench.show.outputs[1].awaited_screen.as_ref().map(|s| s.name.as_str()), Some("EPSON"));
}

#[test]
fn with_no_screen_listed_an_output_is_left_where_it_is() {
    let monitors = vec![screen("Portable"), screen("EPSON")];
    let mut bench = Bench::demo();
    bench.history = History::new(&mut bench.show, &bench.patch, &monitors);
    bench.show.outputs[1].destination = Destination::Monitor(1);
    assert!(bench.history.look(&mut bench.show, &mut bench.patch, &monitors));
    bench.show.outputs[1].destination = Destination::Monitor(0);
    assert!(bench.history.look(&mut bench.show, &mut bench.patch, &monitors));
    assert!(done(&bench.history.undo(&mut bench.show, &mut bench.patch, &[])));
    assert_eq!(bench.show.outputs[1].destination, Destination::Monitor(0), "the system said nothing: nothing moves");
}

#[test]
fn a_field_left_while_a_scene_launched_keeps_its_name_and_the_scene() {
    let mut bench = Bench::demo();
    bench.show.surfaces[0].name = "Écran".to_owned();
    bench.show.set_by_hand(LIGHT, Value::Number(0.66));
    bench.history.keep_aside(&mut bench.show, &mut bench.patch, &[]);
    // A pad launches a scene, then the press leaves the field.
    bench.show.launch_scene(2);
    let launched = bench.show.live.clone();
    bench.history.field_left(&mut bench.show, &mut bench.patch, &[]);
    assert_eq!(bench.history.next_undo(), Some("Nom de la surface"));
    assert_eq!(bench.show.noted_live().0, &launched, "the scene's live state stays noted");
    assert!(!bench.look(), "nothing left over: {:?}", bench.history.next_undo());
    assert!(done(&bench.undo()));
    assert_eq!(bench.show.live, launched);
    assert_ne!(bench.show.surfaces[0].name, "Écran");
}

#[test]
fn deleting_one_item_and_changing_a_later_one_is_a_pure_splice_plus_a_change() {
    use super::super::edit::{ListEdit, Way, list_edit};
    let group = |name: &str| crate::model::Group { name: name.to_owned(), kind: None, members: Vec::new(), locked: false };
    let before = vec![group("A"), group("B"), group("C"), group("D")];
    let after = vec![group("A"), group("C"), group("D2")];
    let edit = list_edit(&before, &after).unwrap();
    assert!(matches!(&edit, ListEdit::Splice { at: 1, before, after, changed } if before.len() == 1 && after.is_empty() && changed.len() == 1), "{edit:?}");
    assert_eq!(edit.renumber(Way::Undo).place(1), Some(2), "C goes back to its place");
    let mut list = after.clone();
    edit.put(&mut list, Way::Undo);
    assert_eq!(list, before);
    edit.put(&mut list, Way::Redo);
    assert_eq!(list, after);
    // Fixtures added at the end while an earlier one changed.
    let before = vec![group("e0"), group("e1"), group("e2")];
    let after = vec![group("e0"), group("e1 libre"), group("e2"), group("n1"), group("n2")];
    let edit = list_edit(&before, &after).unwrap();
    assert!(matches!(&edit, ListEdit::Splice { at: 3, before, after, changed } if before.is_empty() && after.len() == 2 && changed.len() == 1), "{edit:?}");
    let mut list = after.clone();
    edit.put(&mut list, Way::Undo);
    assert_eq!(list, before);
}
