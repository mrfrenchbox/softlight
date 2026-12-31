//! The OSC link with real sockets on this computer (127.0.0.1): what a
//! show tells, what it does of what comes, who leads, echoes, and a port
//! already taken.

mod madmapper;

use std::path::Path;
use std::time::Duration;

use super::*;

/// The demonstration show, its first scene playing, at the show's second 10.
fn show() -> Show {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.launch_scene(0);
    show.update(10.0);
    show
}

/// A link that `lead`s, sending to a listener of the test's own.
fn link(lead: Lead, show: &Show) -> (Osc, Receiver) {
    let ear = Receiver::start(Ipv4Addr::LOCALHOST, 0).unwrap();
    let choice = Choice { on: true, listen: 0, to: SocketAddrV4::new(Ipv4Addr::LOCALHOST, ear.port()), lead, share: Share::default() };
    let osc = Osc::start(choice, show);
    assert_eq!(osc.status().error, None);
    (osc, ear)
}

/// What `ear` hears: `count` messages, or what came within `wait`.
fn heard(ear: &Receiver, count: usize, wait: Duration) -> Vec<Event> {
    let started = Instant::now();
    let mut got = Vec::new();
    while got.len() < count && started.elapsed() < wait {
        ear.drain(100, |event, _| got.push(event));
        std::thread::sleep(Duration::from_millis(2));
    }
    got
}

const MOMENT: Duration = Duration::from_millis(150);
const LONG: Duration = Duration::from_secs(3);

#[test]
fn softlight_tells_its_tempo_scenes_taps_and_colours_given_by_hand() {
    let mut show = show();
    let (mut osc, ear) = link(Lead::Softlight, &show);
    osc.exchange(&mut show, 10.0);
    assert_eq!(heard(&ear, 1, LONG), [Event::Tempo(show.bpm)], "the tempo at once");
    show.launch_scene(2);
    show.tap(10.1);
    show.tap(10.6);
    show.set_from_controller(Setting::FixtureColor(0), Value::Color(egui::Color32::from_rgb(255, 40, 0)));
    osc.exchange(&mut show, 10.6);
    let tempo = show.bpm;
    assert_eq!(heard(&ear, 4, LONG), [Event::Scene(2), Event::Downbeat, Event::Color([255, 40, 0]), Event::Tempo(tempo)], "the two taps make a tempo");
    osc.exchange(&mut show, 10.7);
    assert!(heard(&ear, 1, MOMENT).is_empty(), "nothing new");
    assert_eq!(osc.status().counts.sent, 5);
}

#[test]
fn the_tempo_is_told_ten_times_a_second_at_most_and_again_while_softlight_leads() {
    let mut show = show();
    let (mut osc, ear) = link(Lead::Softlight, &show);
    let start = show.bpm;
    osc.exchange(&mut show, 10.0);
    show.set_bpm(121.0);
    osc.exchange(&mut show, 10.02);
    show.set_bpm(122.0);
    osc.exchange(&mut show, 10.05);
    osc.exchange(&mut show, 10.15);
    assert_eq!(heard(&ear, 2, LONG), [Event::Tempo(start), Event::Tempo(122.0)], "121 was never told: 122 came before it could be");
    osc.exchange(&mut show, 11.0);
    assert!(heard(&ear, 1, MOMENT).is_empty());
    osc.exchange(&mut show, 12.2);
    assert_eq!(heard(&ear, 1, LONG), [Event::Tempo(122.0)], "told again for whoever started later");
}

#[test]
fn what_comes_is_left_alone_while_softlight_leads() {
    let mut show = show();
    let (mut osc, _ear) = link(Lead::Softlight, &show);
    osc.apply(&mut show, 10.0, vec![(Event::Scene(1), 10.0), (Event::Tempo(140.0), 10.0)]);
    assert_eq!(show.current_scene, Some(0));
    assert_ne!(show.bpm, 140.0);
    assert_eq!(osc.status().counts, Counts { received: 2, applied: 0, left: 2, sent: 0 });
}

#[test]
fn following_launches_the_scene_gives_the_colour_takes_the_tempo_and_the_bar_line() {
    let mut show = show();
    let (mut osc, ear) = link(Lead::Other, &show);
    osc.exchange(&mut show, 10.0);
    osc.apply(&mut show, 10.0, vec![(Event::Scene(1), 10.0), (Event::Color([0, 0, 255]), 10.0), (Event::Tempo(140.0), 10.0)]);
    assert_eq!(show.current_scene, Some(1));
    assert_eq!(show.live.get(Setting::FixtureColor(0)), Some(&Value::Color(egui::Color32::from_rgb(0, 0, 255))));
    assert!(show.held_by_hand(Setting::FixtureColor(0)), "held by hand, until the next scene");
    assert_eq!(show.bpm, 140.0);
    show.update(10.3);
    osc.apply(&mut show, 10.3, vec![(Event::Downbeat, 10.3)]);
    assert!((show.beat_clock / 4.0 - (show.beat_clock / 4.0).round()).abs() < 1e-9, "a bar line now: {}", show.beat_clock);
    assert_eq!(osc.status().last, Some("premier temps de la mesure"));
    show.launch_scene(2);
    osc.exchange(&mut show, 10.4);
    assert!(heard(&ear, 1, MOMENT).is_empty(), "the other leads: nothing is told");
}

#[test]
fn when_both_lead_nothing_done_from_the_network_is_told_back() {
    let mut show = show();
    let (mut osc, ear) = link(Lead::Both, &show);
    osc.exchange(&mut show, 10.0);
    assert_eq!(heard(&ear, 1, LONG), [Event::Tempo(show.bpm)]);
    osc.apply(&mut show, 10.1, vec![(Event::Scene(1), 10.1), (Event::Color([0, 255, 0]), 10.1), (Event::Tempo(90.0), 10.1), (Event::Downbeat, 10.1)]);
    assert_eq!((show.current_scene, show.bpm), (Some(1), 90.0));
    osc.exchange(&mut show, 10.2);
    osc.exchange(&mut show, 12.5);
    assert!(heard(&ear, 1, MOMENT).is_empty(), "nothing goes back");
    show.launch_scene(2);
    osc.exchange(&mut show, 12.6);
    assert_eq!(heard(&ear, 1, LONG), [Event::Scene(2)], "what happens here still goes");
}

#[test]
fn an_echo_of_what_was_told_is_left_alone() {
    let mut show = show();
    let (mut osc, ear) = link(Lead::Both, &show);
    show.launch_scene(2);
    osc.exchange(&mut show, 10.0);
    assert_eq!(heard(&ear, 2, LONG).len(), 2, "the scene and the tempo");
    let launches = show.happened().launches;
    let bpm = show.bpm;
    osc.apply(&mut show, 10.4, vec![(Event::Scene(2), 10.4), (Event::Tempo(bpm), 10.4)]);
    assert_eq!(show.happened().launches, launches, "the scene is not launched again");
    osc.apply(&mut show, 11.5, vec![(Event::Scene(2), 11.5)]);
    assert_eq!(show.happened().launches, launches + 1, "a second later, it is asked again");
}

#[test]
fn a_tempo_the_sound_sets_and_a_scene_the_show_lacks_are_left_alone_and_said() {
    let mut show = show();
    let (mut osc, _ear) = link(Lead::Other, &show);
    show.tempo.sound_followed = true;
    let bpm = show.bpm;
    osc.apply(&mut show, 10.0, vec![(Event::Tempo(140.0), 10.0)]);
    assert_eq!(show.bpm, bpm);
    assert!(osc.status().note.is_some_and(|note| note.contains("son")), "{:?}", osc.status().note);
    let scenes = show.scenes.len();
    osc.apply(&mut show, 10.0, vec![(Event::Scene(scenes), 10.0)]);
    assert_eq!(show.current_scene, Some(0));
    assert_eq!(osc.status().note, Some(format!("Scène {} reçue : le show en a {scenes}", scenes + 1).as_str()));
    let mut unshared = Choice { share: Share { scenes: false, ..Share::default() }, ..osc.choice };
    unshared.on = true;
    osc.set(unshared, &show);
    osc.apply(&mut show, 10.0, vec![(Event::Scene(1), 10.0)]);
    assert_eq!(show.current_scene, Some(0), "scenes are not shared");
}

#[test]
fn opening_a_show_tells_nothing_of_its_past() {
    let mut show = show();
    let (mut osc, ear) = link(Lead::Both, &show);
    osc.exchange(&mut show, 10.0);
    let _ = heard(&ear, 1, LONG);
    let mut other = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    other.launch_scene(1);
    other.launch_scene(2);
    other.bpm = show.bpm;
    osc.show_replaced(&other);
    osc.exchange(&mut other, 10.5);
    assert!(heard(&ear, 1, MOMENT).is_empty());
}

#[test]
fn a_port_already_taken_is_said_and_tried_again() {
    let show = show();
    let (first, _ear) = link(Lead::Softlight, &show);
    let port = first.status().listening.unwrap();
    let choice = Choice { on: true, listen: port, ..Choice::default() };
    let mut second = Osc::start(choice, &show);
    let error = second.status().error.unwrap_or_default().to_owned();
    assert!(error.contains("déjà pris"), "{error}");
    assert_eq!(second.status().listening, None);
    drop(first);
    second.set(choice, &show);
    assert_eq!(second.status().listening, Some(port), "the port is free again");
    second.set(Choice { on: false, ..choice }, &show);
    assert_eq!(second.status().listening, None);
    assert!(!second.is_on());
}

#[test]
fn a_scene_launched_on_one_computer_is_launched_on_the_other() {
    let (mut here, mut there) = (show(), show());
    let (mut follower, _) = link(Lead::Other, &there);
    let port = follower.status().listening.unwrap();
    let choice = Choice { on: true, listen: 0, to: SocketAddrV4::new(Ipv4Addr::LOCALHOST, port), lead: Lead::Softlight, share: Share::default() };
    let mut leader = Osc::start(choice, &here);
    here.set_bpm(133.0);
    here.launch_scene(3);
    leader.exchange(&mut here, 10.0);
    // The scene goes first and the tempo last, each in its own packet: the
    // tempo may be followed a frame after the scene.
    let started = Instant::now();
    while (there.current_scene, there.bpm) != (Some(3), 133.0) && started.elapsed() < LONG {
        follower.exchange(&mut there, 10.0);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!((there.current_scene, there.bpm), (Some(3), 133.0));
}
