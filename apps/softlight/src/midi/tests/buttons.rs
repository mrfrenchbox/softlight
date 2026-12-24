//! Tests of what a button lends and gives back (`midi/give_back.rs`): a
//! Flash gives back what was there before it, a Toggle what was under
//! it, and a button held is let go when its device goes, a learn starts
//! or its assignment is removed. Fake devices, no window, no real port.

use super::*;
use crate::model::TriggerMode;

/// A cue that sets fixture 0's intensity, started.
fn running_cue(bench: &mut Bench, level: f32) {
    let mut state = State::default();
    state.set(Setting::FixtureIntensity(0), Value::Number(level));
    bench.show.cues.push(crate::model::Cue { name: "Sous".to_owned(), state, timeline: crate::timeline::Timeline::default(), trigger: Default::default(), cell: None });
    let cue = bench.show.cues.len() - 1;
    bench.show.toggle_cue(cue);
    bench.tick();
}

/// Presses then releases a CC button, a tick each.
fn press_release(bench: &mut Bench, key: ControlKey) {
    bench.fake.moves(NANO, key, Raw::seven(127));
    bench.tick();
    bench.fake.moves(NANO, key, Raw::seven(0));
    bench.tick();
}

#[test]
fn a_flash_gives_back_what_was_there_before_it() {
    let mut bench = Bench::new(&[NANO]);
    running_cue(&mut bench, 0.3);
    bench.assign(intensity(0), NANO, cc(33), Behaviour::Flash);
    bench.fake.moves(NANO, cc(33), Raw::seven(127));
    bench.tick();
    assert!((bench.intensity(0) - 1.0).abs() < 1e-6, "on while pressed, over the cue");
    bench.fake.moves(NANO, cc(33), Raw::seven(0));
    bench.tick();
    assert!((bench.intensity(0) - 0.3).abs() < 1e-6, "the cue's value comes back, not 0: {}", bench.intensity(0));
    assert!(!bench.show.held_by_hand(Setting::FixtureIntensity(0)));
    // A value held by hand before the flash (another fader, the mouse) is
    // held again after it.
    bench.show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.6));
    bench.tick();
    press_release(&mut bench, cc(33));
    assert!((bench.intensity(0) - 0.6).abs() < 1e-3, "{}", bench.intensity(0));
    assert!(bench.show.held_by_hand(Setting::FixtureIntensity(0)));
}

#[test]
fn a_flash_released_after_a_scene_change_leaves_the_scene_alone() {
    let mut bench = Bench::new(&[NANO]);
    bench.show.live.set(Setting::FixtureIntensity(0), Value::Number(0.8));
    bench.show.store_scene();
    let scene = bench.show.scenes.len() - 1;
    bench.show.scenes[scene].fade = 0.0;
    bench.assign(intensity(0), NANO, cc(33), Behaviour::Flash);
    bench.fake.moves(NANO, cc(33), Raw::seven(127));
    bench.tick();
    bench.show.launch_scene(scene);
    bench.tick();
    bench.fake.moves(NANO, cc(33), Raw::seven(0));
    bench.now += 1.0;
    bench.tick();
    assert!((bench.intensity(0) - 0.8).abs() < 1e-6, "{}", bench.intensity(0));
}

#[test]
fn a_blackout_flash_gives_back_the_blackout_it_found() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(MidiTarget::blackout(), NANO, cc(33), Behaviour::Flash);
    bench.show.blackout = true;
    press_release(&mut bench, cc(33));
    assert!(bench.show.blackout, "it was on before: still on");
    bench.show.blackout = false;
    press_release(&mut bench, cc(33));
    assert!(!bench.show.blackout);
}

#[test]
fn a_toggle_turns_back_to_what_was_under_it() {
    let mut bench = Bench::new(&[NANO]);
    bench.show.live.set(Setting::FixtureIntensity(0), Value::Number(0.8));
    bench.assign(intensity(0), NANO, cc(32), Behaviour::Toggle);
    bench.tick();
    press_release(&mut bench, cc(32));
    assert!(bench.intensity(0).abs() < 1e-6, "on: the first press puts it out");
    press_release(&mut bench, cc(32));
    assert!((bench.intensity(0) - 0.8).abs() < 1e-6, "the second gives back 80 %, not 100 %");
    assert!(!bench.show.held_by_hand(Setting::FixtureIntensity(0)));
    bench.assign(MidiTarget::master(), NANO, cc(35), Behaviour::Toggle);
    bench.show.master = 0.7;
    press_release(&mut bench, cc(35));
    press_release(&mut bench, cc(35));
    assert!((bench.show.master - 0.7).abs() < 1e-6);
}

#[test]
fn a_toggle_turned_off_stays_off_whatever_runs_under_it() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(intensity(0), NANO, cc(32), Behaviour::Toggle);
    press_release(&mut bench, cc(32));
    assert!((bench.intensity(0) - 1.0).abs() < 1e-6);
    // A cue starts underneath, on: off must still mean off.
    running_cue(&mut bench, 0.9);
    press_release(&mut bench, cc(32));
    assert!(bench.intensity(0).abs() < 1e-6, "{}", bench.intensity(0));
    // On again: what is under it (the cue) is on, so it is given back.
    press_release(&mut bench, cc(32));
    assert!((bench.intensity(0) - 0.9).abs() < 1e-6, "{}", bench.intensity(0));
}

/// A Flash on fixture 0 held down on the nanoKONTROL2.
fn flash_held(bench: &mut Bench) {
    bench.assign(intensity(0), NANO, cc(33), Behaviour::Flash);
    bench.fake.moves(NANO, cc(33), Raw::seven(127));
    bench.tick();
    assert!((bench.intensity(0) - 1.0).abs() < 1e-6);
}

#[test]
fn a_flash_held_on_a_device_that_goes_is_released() {
    for what in ["débranché", "éteint", "rebranché", "en panne", "autre profil"] {
        let mut bench = Bench::new(&[NANO]);
        flash_held(&mut bench);
        match what {
            "débranché" => bench.fake.desk().devices.clear(),
            "éteint" => bench.show.midi_map.set_on(NANO, false),
            "rebranché" => bench.fake.desk().devices[0].connection = 40,
            "en panne" => bench.fake.desk().devices[0].input_open = false,
            _ => bench.show.midi_map.set_profile(NANO, Some("Mackie Control".to_owned())),
        }
        bench.tick();
        bench.tick();
        assert!(bench.intensity(0).abs() < 1e-6, "{what}: {}", bench.intensity(0));
    }
}

#[test]
fn a_flash_held_when_a_learn_starts_or_its_assignment_goes_is_released() {
    let mut bench = Bench::new(&[NANO]);
    flash_held(&mut bench);
    bench.show.midi_learn = Some(MidiTarget::master());
    bench.tick();
    assert!(bench.intensity(0).abs() < 1e-6, "« Assigner » pressed while the flash was held");
    bench.show.midi_learn = None;
    bench.tick();
    flash_held(&mut bench);
    bench.show.midi_map.remove("FixtureIntensity(0)");
    bench.tick();
    assert!(bench.intensity(0).abs() < 1e-6, "its assignment was removed");
}

#[test]
fn une_cue_tenue_midi_lance_a_lappui_et_sarrete_au_relache() {
    let mut bench = Bench::new(&[NANO]);
    let mut state = State::default();
    state.set(Setting::FixtureIntensity(0), Value::Number(1.0));
    bench.show.cues.push(crate::model::Cue { name: "Sous".to_owned(), state, timeline: crate::timeline::Timeline::default(), trigger: TriggerMode::Held, cell: None });
    let cue = bench.show.cues.len() - 1;
    bench.assign(MidiTarget::cue(cue), NANO, cc(32), Behaviour::Toggle);
    bench.tick();
    assert!(!bench.show.cue_running(cue), "rien au depart");
    bench.fake.moves(NANO, cc(32), Raw::seven(127));
    bench.tick();
    assert!(bench.show.cue_running(cue), "l'appui lance la cue tenue");
    assert!((bench.intensity(0) - 1.0).abs() < 1e-6, "la cue est active");
    bench.fake.moves(NANO, cc(32), Raw::seven(0));
    bench.tick();
    assert!(!bench.show.cue_running(cue), "le relache arrete la cue tenue");
    assert!((bench.intensity(0) - 0.0).abs() < 1e-6, "la lumiere revient a 0");
}

#[test]
fn une_cue_bascule_midi_ne_sarrete_pas_au_relache() {
    let mut bench = Bench::new(&[NANO]);
    let mut state = State::default();
    state.set(Setting::FixtureIntensity(0), Value::Number(1.0));
    bench.show.cues.push(crate::model::Cue { name: "Sous".to_owned(), state, timeline: crate::timeline::Timeline::default(), trigger: Default::default(), cell: None });
    let cue = bench.show.cues.len() - 1;
    bench.assign(MidiTarget::cue(cue), NANO, cc(32), Behaviour::Toggle);
    bench.tick();
    bench.fake.moves(NANO, cc(32), Raw::seven(127));
    bench.tick();
    assert!(bench.show.cue_running(cue), "le premier appui lance");
    bench.fake.moves(NANO, cc(32), Raw::seven(0));
    bench.tick();
    assert!(bench.show.cue_running(cue), "le relache ne fait rien en bascule");
    bench.fake.moves(NANO, cc(32), Raw::seven(127));
    bench.tick();
    assert!(!bench.show.cue_running(cue), "le second appui arrete");
}

#[test]
fn a_held_cue_stops_when_its_controller_goes() {
    let mut bench = Bench::new(&[NANO]);
    let mut state = State::default();
    state.set(Setting::FixtureIntensity(0), Value::Number(1.0));
    bench.show.cues.push(crate::model::Cue { name: "Sous".to_owned(), state, timeline: crate::timeline::Timeline::default(), trigger: TriggerMode::Held, cell: None });
    let cue = bench.show.cues.len() - 1;
    bench.assign(MidiTarget::cue(cue), NANO, cc(32), Behaviour::Toggle);
    bench.tick();
    bench.fake.moves(NANO, cc(32), Raw::seven(127));
    bench.tick();
    assert!(bench.show.cue_running(cue), "held down");
    bench.fake.desk().devices.clear();
    bench.tick();
    bench.tick();
    assert!(!bench.show.cue_running(cue), "the controller went: the held cue stops");
}
