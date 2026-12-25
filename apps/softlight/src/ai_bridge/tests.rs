//! The AI bridge on real shows: its settings reach the DMX, each is one
//! step Ctrl+Z undoes, what it plays never is; the blackout only goes on;
//! nothing forgotten or out of range is ever guessed; names are read as
//! the user wrote them; the door carries orders to the window's thread
//! and closes at once.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use sl_mcp::door::Place;
use sl_mcp::protocol::{EffectChoice, Envelope, Lines, Outcome, Reply, Request, to_line};

use super::*;
use crate::history::tests::{Bench, done};
use crate::media::{Category, Media, Params, Source};
use crate::state::{Setting, Value};

/// The demonstration show's groups.
const FACE: &str = "Lyres face";
const BARS: &str = "Barres patchées";

pub(super) fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

/// Carries out a request as the window does for the AI: a setting as one
/// noted step, anything else as it is. What this computer keeps needs the
/// window (`computer.rs`, tested on its own rules).
pub(super) fn ask(bench: &mut Bench, request: Request) -> Outcome {
    match orders::kind(&request) {
        Kind::Setting => carry_out_noted(&mut bench.show, &mut bench.patch, &mut bench.history, &[], request),
        Kind::History(Way::Undo) => undo_outcome(bench.undo(), Way::Undo),
        Kind::History(Way::Redo) => undo_outcome(bench.redo(), Way::Redo),
        Kind::Read | Kind::Playing => orders::carry_out(&mut bench.show, &bench.history, request),
        Kind::Computer => Outcome::Refused(format!("needs the window: {request:?}")),
    }
}

pub(super) fn is_done(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Done(_))
}

pub(super) fn refusal(outcome: Outcome) -> String {
    match outcome {
        Outcome::Refused(why) => why,
        Outcome::Done(text) => panic!("done, not refused: {text}"),
    }
}

/// Members of a group of the bench's show.
pub(super) fn members(bench: &Bench, group: &str) -> Vec<usize> {
    let g = bench.show.groups.iter().position(|g| g.name == group).unwrap();
    bench.show.group_members(g).collect()
}

/// A library entry of the given section, at the end of the library.
pub(super) fn add_media(bench: &mut Bench, name: &str, category: Category) -> usize {
    bench.show.library.push(Media { name: name.to_owned(), category, source: Source::File(format!("{name}.png").into()), defaults: Params::default() });
    bench.history.look(&mut bench.show, &mut bench.patch, &[]);
    bench.show.library.len() - 1
}

#[test]
fn the_ai_s_colour_and_intensity_reach_the_dmx() {
    let mut bench = Bench::with_bars(1);
    assert!(is_done(&ask(&mut bench, Request::SetIntensity { targets: names(&[BARS]), level: 1.0 })));
    assert!(is_done(&ask(&mut bench, Request::SetColor { targets: names(&[BARS]), color: "#FF0000".to_owned() })));
    bench.show.master = 1.0;
    bench.show.update(1.0);
    crate::real_types::sync(&mut bench.show, &bench.patch);
    crate::patch_bridge::sync_addresses(&mut bench.show, &bench.patch);
    let frames = crate::patch_bridge::frames(&bench.show, &bench.patch, &crate::pixel_map::Sampled::default(), &mut crate::patch_bridge::Buffers::default());
    let universe = frames.universes.iter().find(|u| u.universe == 1).expect("universe 1 sent");
    // The built-in RGB bar: red, green, blue on channels 1 to 3.
    assert_eq!([universe.levels.get(1), universe.levels.get(2), universe.levels.get(3)].map(|l| l.unwrap_or(0)), [255, 0, 0]);
}

#[test]
fn each_setting_of_the_ai_is_one_step_that_ctrl_z_undoes() {
    let mut bench = Bench::demo();
    let face = members(&bench, FACE);
    let before: Vec<Option<Value>> = face.iter().map(|i| bench.show.live.get(Setting::FixtureColor(*i)).cloned()).collect();
    assert!(is_done(&ask(&mut bench, Request::SetColor { targets: names(&[FACE]), color: "Rouge".to_owned() })));
    let red = Value::Color(egui::Color32::from_rgb(255, 0, 0));
    assert!(face.iter().all(|i| bench.show.live.get(Setting::FixtureColor(*i)) == Some(&red)));
    let label = bench.history.next_undo().unwrap().to_owned();
    assert!(label.starts_with("IA : couleur Rouge"), "{label}");
    assert!(done(&bench.undo()));
    let after: Vec<Option<Value>> = face.iter().map(|i| bench.show.live.get(Setting::FixtureColor(*i)).cloned()).collect();
    assert_eq!(after, before, "Ctrl+Z puts the colours back");
    assert!(done(&bench.redo()));
    assert!(face.iter().all(|i| bench.show.live.get(Setting::FixtureColor(*i)) == Some(&red)));
}

#[test]
fn the_user_s_pending_change_stays_their_own_step() {
    let mut bench = Bench::demo();
    let original = bench.show.notes.clone();
    bench.show.notes = "notes de l'utilisateur".to_owned();
    assert!(is_done(&ask(&mut bench, Request::SetIntensity { targets: names(&[FACE]), level: 0.3 })));
    assert!(done(&bench.undo()), "the AI's step");
    assert_eq!(bench.show.notes, "notes de l'utilisateur", "the user's change is not undone with the AI's");
    assert!(done(&bench.undo()), "the user's own step");
    assert_eq!(bench.show.notes, original);
}

#[test]
fn every_kind_of_setting_is_undone() {
    let mut bench = Bench::demo();
    let logo = add_media(&mut bench, "Logo", Category::Image);
    let blur = add_media(&mut bench, "Flou", Category::Effect);
    let surface = bench.show.surfaces[0].name.clone();
    let scenes = bench.show.scenes.len();
    let cues = bench.show.cues.len();
    let requests = vec![
        Request::SetAttribute { targets: names(&[FACE]), attribute: "zoom".to_owned(), value: 0.8 },
        Request::PlayLook { targets: names(&[FACE]), family: "Position".to_owned(), label: "Centre scène".to_owned(), row: None },
        Request::SetSurfaceMedia { surface: surface.clone(), media: Some("Logo".to_owned()) },
        Request::SetSurfaceEffects { surface: surface.clone(), effects: vec![EffectChoice { effect: "Flou".to_owned(), amount: 0.4 }] },
        Request::SetSurfaceOpacity { surface: surface.clone(), level: 0.5 },
        Request::StoreScene { name: "Final".to_owned() },
        Request::CreateCue { name: "Zoom face".to_owned(), targets: names(&[FACE]) },
    ];
    let count = requests.len();
    for request in requests {
        let shown = format!("{request:?}");
        let outcome = ask(&mut bench, request);
        assert!(is_done(&outcome), "{shown}: {outcome:?}");
    }
    assert_eq!(bench.show.live.media(Setting::SurfaceMedia(0)), Some(logo));
    assert_eq!(bench.show.live.effects(Setting::SurfaceEffects(0)).first().map(|e| e.media), Some(blur));
    assert_eq!(bench.show.scenes.last().unwrap().name, "Final");
    assert_eq!(bench.show.cues.last().unwrap().name, "Zoom face");
    for _ in 0..count {
        assert!(done(&bench.undo()));
    }
    assert_eq!(bench.show.scenes.len(), scenes);
    assert_eq!(bench.show.cues.len(), cues);
    assert_ne!(bench.show.live.media(Setting::SurfaceMedia(0)), Some(logo));
}

#[test]
fn what_the_ai_plays_is_never_a_step_as_by_hand() {
    let mut bench = Bench::demo();
    let steps_before = bench.history.next_undo().map(str::to_owned);
    for request in [Request::LaunchScene { scene: "2".to_owned() }, Request::Go, Request::ToggleCue { cue: "1".to_owned() }, Request::StopAllCues, Request::SetMaster { level: 0.5 }, Request::SetTempo { bpm: 128.0 }, Request::SetVideo { on: false }] {
        let shown = format!("{request:?}");
        assert!(is_done(&ask(&mut bench, request)), "{shown}");
        assert!(!bench.look(), "{shown} is not a step");
    }
    assert_eq!(bench.history.next_undo().map(str::to_owned), steps_before);
    assert!((bench.show.master - 0.5).abs() < f32::EPSILON);
}

#[test]
fn the_ai_puts_the_blackout_on_and_nothing_it_asks_lifts_it() {
    let mut bench = Bench::demo();
    assert!(is_done(&ask(&mut bench, Request::Blackout)));
    assert!(bench.show.blackout);
    let everything = vec![
        Request::LaunchScene { scene: "1".to_owned() },
        Request::Go,
        Request::ReleaseAll,
        Request::StoreScene { name: "Après le noir".to_owned() },
        Request::SetMaster { level: 1.0 },
        Request::SetIntensity { targets: names(&[FACE]), level: 0.4 },
        Request::Undo,
        Request::Redo,
        Request::Undo,
        Request::SetVideo { on: true },
    ];
    for request in everything {
        let shown = format!("{request:?}");
        let _ = ask(&mut bench, request);
        assert!(bench.show.blackout, "still on after {shown}");
    }
}

#[test]
fn values_out_of_range_and_unknown_names_change_nothing() {
    let mut bench = Bench::demo();
    let (scene, master, bpm) = (bench.show.current_scene, bench.show.master, bench.show.bpm);
    let live = bench.show.live.clone();
    let refusals = [
        Request::SetIntensity { targets: names(&[FACE]), level: 1.5 },
        Request::SetIntensity { targets: names(&[FACE]), level: f32::NAN },
        Request::SetColor { targets: names(&[FACE]), color: "#GG0000".to_owned() },
        Request::SetColor { targets: names(&[FACE]), color: "chartreuse".to_owned() },
        Request::SetColor { targets: names(&["Personne"]), color: "Rouge".to_owned() },
        Request::SetColor { targets: Vec::new(), color: "Rouge".to_owned() },
        Request::SetAttribute { targets: names(&[FACE]), attribute: "couleur du vent".to_owned(), value: 0.5 },
        Request::PlayLook { targets: names(&[FACE]), family: "Couleur".to_owned(), label: "Introuvable".to_owned(), row: None },
        Request::LaunchScene { scene: "Inconnue".to_owned() },
        Request::LaunchScene { scene: "0".to_owned() },
        Request::ToggleCue { cue: "999".to_owned() },
        Request::SetMaster { level: -0.1 },
        Request::SetTempo { bpm: 1000.0 },
        Request::StoreScene { name: "  ".to_owned() },
    ];
    for request in refusals {
        let shown = format!("{request:?}");
        let why = refusal(ask(&mut bench, request));
        assert!(why.contains("Rien n'a été fait") || why.contains("introuvable"), "{shown}: {why}");
    }
    assert_eq!((bench.show.current_scene, bench.show.master, bench.show.bpm), (scene, master, bpm));
    assert!(bench.show.live == live, "nothing set");
    assert!(!bench.look(), "no step");
}

#[test]
fn risky_looks_on_every_fixture_need_named_groups() {
    let mut bench = Bench::demo();
    let why = refusal(ask(&mut bench, Request::SetIntensity { targets: names(&["tous"]), level: 1.0 }));
    assert!(why.contains("confirmation"), "{why}");
    assert!(is_done(&ask(&mut bench, Request::SetIntensity { targets: names(&["tous"]), level: 0.3 })), "a low level asks nothing");
    assert!(is_done(&ask(&mut bench, Request::SetIntensity { targets: names(&[FACE, "Lyres contre"]), level: 1.0 })));
}

#[test]
fn names_are_read_as_the_user_wrote_them() {
    let bench = Bench::demo();
    let face = members(&bench, FACE);
    assert_eq!(names::fixtures(&bench.show, &names(&["lyres FACE"])).unwrap().0, face, "capitals do not matter");
    let first = bench.show.elements[0].name.clone();
    assert_eq!(names::fixtures(&bench.show, &names(&[&first])).unwrap().0, vec![0]);
    assert_eq!(names::fixtures(&bench.show, &names(&["1"])).unwrap().0, vec![0], "a fixture's number, from 1");
    let (all, every) = names::fixtures(&bench.show, &names(&["Tous"])).unwrap();
    assert!(every);
    assert_eq!(all.len(), bench.show.elements.len());
    let (twice, _) = names::fixtures(&bench.show, &names(&[FACE, FACE])).unwrap();
    assert_eq!(twice, face, "each once");
    assert!(names::fixtures(&bench.show, &names(&["Lyres côté cour"])).unwrap_err().contains("introuvable"));
    assert_eq!(names::fold("  Scène Élevée "), "scene elevee");
}

#[test]
fn a_cue_made_by_the_ai_leaves_the_window_as_it_was() {
    let mut bench = Bench::demo();
    bench.show.selection = std::collections::BTreeSet::from([0]);
    let (focus, clip) = (bench.show.focus, bench.show.clip);
    assert!(is_done(&ask(&mut bench, Request::SetIntensity { targets: names(&[FACE]), level: 0.7 })));
    assert!(is_done(&ask(&mut bench, Request::CreateCue { name: "Face douce".to_owned(), targets: names(&[FACE]) })));
    assert_eq!(bench.show.selection, std::collections::BTreeSet::from([0]));
    assert_eq!((bench.show.focus, bench.show.clip), (focus, clip));
    let cue = bench.show.cues.last().unwrap();
    assert!(members(&bench, FACE).iter().all(|i| cue.state.get(Setting::FixtureIntensity(*i)).is_some()));
}

#[test]
fn a_surface_takes_a_media_as_the_inspector_gives_it() {
    let mut bench = Bench::demo();
    add_media(&mut bench, "Logo", Category::Image);
    add_media(&mut bench, "Flou", Category::Effect);
    let surface = bench.show.surfaces[0].name.clone();
    let why = refusal(ask(&mut bench, Request::SetSurfaceMedia { surface: surface.clone(), media: Some("Flou".to_owned()) }));
    assert!(why.contains("set_surface_effects"), "{why}");
    let why = refusal(ask(&mut bench, Request::SetSurfaceEffects { surface: surface.clone(), effects: vec![EffectChoice { effect: "Logo".to_owned(), amount: 0.5 }] }));
    assert!(why.contains("n'est pas un effet"), "{why}");
    assert!(is_done(&ask(&mut bench, Request::SetSurfaceMedia { surface: surface.clone(), media: None })));
    assert_eq!(bench.show.live.media(Setting::SurfaceMedia(0)), None);
}

#[test]
fn the_lists_name_things_as_requests_take_them() {
    let mut bench = Bench::demo();
    for request in [Request::GetShowState, Request::ListFixtures, Request::ListGroups, Request::ListScenes, Request::ListCues, Request::ListSurfaces, Request::ListMedia, Request::GetHistory, Request::ListLooks { targets: names(&[FACE]) }] {
        let shown = format!("{request:?}");
        let Outcome::Done(text) = ask(&mut bench, request) else { panic!("{shown}") };
        assert!(!text.is_empty(), "{shown}");
    }
    let Outcome::Done(groups) = ask(&mut bench, Request::ListGroups) else { panic!() };
    assert!(groups.contains("1. Lyres face"), "{groups}");
    let Outcome::Done(looks) = ask(&mut bench, Request::ListLooks { targets: names(&[FACE]) }) else { panic!() };
    assert!(looks.contains("Couleur") && looks.contains("Position"), "{looks}");
    assert!(!bench.look(), "reading changes nothing");
}

#[test]
fn a_movement_played_again_stops() {
    let mut bench = Bench::demo();
    let circle = || Request::PlayLook { targets: names(&[FACE]), family: "Mouvements".to_owned(), label: "Cercle".to_owned(), row: None };
    let Outcome::Done(started) = ask(&mut bench, circle()) else { panic!("started") };
    let Outcome::Done(stopped) = ask(&mut bench, circle()) else { panic!("stopped") };
    assert!(!started.contains("arrêté") && stopped.contains("arrêté"), "{started} / {stopped}");
}

#[test]
fn a_long_request_gives_a_short_step_name() {
    let label = step_label(&"x".repeat(200));
    assert_eq!(label.chars().count(), LABEL_CHARS + 1);
    assert!(label.ends_with('…'));
    assert_eq!(step_label("go"), "IA : go");
}

// ------------------------------------------------------------- the door

/// A door of the test's own.
fn place(name: &str) -> Place {
    let base = std::env::temp_dir().join(format!("softlight-ia-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    Place::under(&base, &format!("-{name}"))
}

/// Sends one request through the door, as `sl-mcp` does, and reads the
/// reply.
fn knock(place: &Place, id: u64, request: Request) -> Reply {
    let mut stream = sl_mcp::door::connect(place).unwrap();
    stream.write_all(&to_line(&Envelope { id, request }).unwrap()).unwrap();
    let mut lines = Lines::default();
    let mut buffer = [0_u8; 4096];
    loop {
        let count = stream.read(&mut buffer).unwrap();
        assert!(count > 0, "closed without a reply");
        if let Some(line) = lines.push(&buffer[..count]).unwrap().first() {
            return serde_json::from_str(line).unwrap();
        }
    }
}

/// Waits for `ready`, two seconds at most.
fn soon(mut ready: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while !ready() {
        if started.elapsed() > Duration::from_secs(2) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

#[test]
fn unticked_no_door_is_open() {
    let bridge = Bridge::default();
    assert!(!bridge.allowed());
    assert_eq!(bridge.status(), Status::Off);
}

#[test]
fn an_order_goes_to_the_window_and_its_answer_back() {
    let place = place("aller-retour");
    let mut bridge = Bridge::default();
    bridge.allow_at(true, &place, Duration::from_secs(5)).unwrap();
    assert_eq!(bridge.status(), Status::Waiting);
    let knocking = place.clone();
    let ai = std::thread::spawn(move || knock(&knocking, 42, Request::Go));
    // The window's pass: the order, answered.
    let mut orders = Vec::new();
    assert!(soon(|| {
        orders.extend(bridge.take_orders());
        !orders.is_empty()
    }));
    assert!(matches!(bridge.status(), Status::Connected(1)));
    let order = orders.pop().unwrap();
    assert_eq!(order.request, Request::Go);
    order.answer(Outcome::Done("Go : scène « Intro »".to_owned()));
    assert_eq!(ai.join().unwrap(), Reply { id: 42, outcome: Outcome::Done("Go : scène « Intro »".to_owned()) });
    assert!(soon(|| bridge.status() == Status::Waiting), "the AI left");
}

#[test]
fn an_order_the_window_does_not_take_in_time_is_answered_busy_and_never_done() {
    let place = place("occupe");
    let mut bridge = Bridge::default();
    bridge.allow_at(true, &place, Duration::from_millis(100)).unwrap();
    let knocking = place.clone();
    let started = Instant::now();
    let reply = knock(&knocking, 1, Request::Blackout);
    assert!(matches!(&reply.outcome, Outcome::Refused(why) if why.contains("occupé")), "{reply:?}");
    assert!(started.elapsed() < Duration::from_secs(3));
    // The window comes back: the late order is over, not carried out.
    assert!(bridge.take_orders().iter().all(door::Order::expired));
}

#[test]
fn unticking_closes_the_door_at_once() {
    let place = place("fermeture");
    let mut bridge = Bridge::default();
    bridge.allow_at(true, &place, Duration::from_secs(5)).unwrap();
    let _idle = sl_mcp::door::connect(&place).unwrap();
    assert!(soon(|| bridge.status() == Status::Connected(1)));
    let started = Instant::now();
    bridge.allow_at(false, &place, Duration::from_secs(5)).unwrap();
    assert_eq!(bridge.status(), Status::Off);
    assert!(started.elapsed() < Duration::from_millis(50), "nothing waited for under the lock");
    let workers = bridge.close();
    let closing = Instant::now();
    drop(workers);
    assert!(closing.elapsed() < Duration::from_millis(500), "the threads end within a moment");
    assert!(sl_mcp::door::connect(&place).is_err(), "nobody listens any more");
}

#[test]
fn the_status_bar_shows_the_ai_only_when_allowed() {
    let place = place("voyant");
    let mut bridge = Bridge::default();
    assert_eq!(bridge.status(), Status::Off);
    bridge.allow_at(true, &place, Duration::from_secs(5)).unwrap();
    assert_eq!(bridge.status(), Status::Waiting);
    let refused = Bridge::default().allow_at(true, &place, Duration::from_secs(5)).unwrap_err();
    assert!(refused.contains("une autre fenêtre softlight"), "{refused}");
}
