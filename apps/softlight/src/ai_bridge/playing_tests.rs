//! The AI's other tools on real shows: a surface's blend mode and volume
//! are steps Ctrl+Z undoes; the big timelines, « Enchaînement auto » and
//! the lasers' switch are played, never steps; the lasers are only ever
//! cut; the lists tell the places, the timelines and the plateau.

use std::path::Path;

use sl_mcp::protocol::{Outcome, Request};
use sl_show::{Address, Fixture, FixtureId, Position, builtin};

use super::tests::{add_media, ask, is_done, names, refusal};
use crate::history::History;
use crate::history::tests::{Bench, done};
use crate::media::Category;
use crate::model::{Going, Kind, Show};
use crate::patch_bridge::{GroupChoice, add};
use crate::show_timeline::ShowTimeline;
use crate::state::{BLEND_MODES, Setting, VideoKey};

const SCREEN: &str = "Écran central";

fn blend(mode: &str) -> Request {
    Request::SetSurfaceBlend { surface: SCREEN.to_owned(), mode: mode.to_owned() }
}

#[test]
fn a_surface_s_blend_mode_is_set_as_the_inspector_sets_it() {
    let mut bench = Bench::demo();
    assert!(is_done(&ask(&mut bench, blend("addition"))));
    let chosen = bench.show.live.index(Setting::SurfaceBlend(0));
    assert_eq!(chosen.map(|i| BLEND_MODES[i]), Some("Addition"));
    assert!(bench.show.held_by_hand(Setting::SurfaceBlend(0)), "by hand, over the cues");
    for (asked, named) in [("Produit", "Produit"), ("multiply", "Produit"), ("écran", "Écran"), ("Screen", "Écran"), ("Normal", "Normal")] {
        assert!(is_done(&ask(&mut bench, blend(asked))), "{asked}");
        assert_eq!(bench.show.live.index(Setting::SurfaceBlend(0)).map(|i| BLEND_MODES[i]), Some(named), "{asked}");
    }
    let why = refusal(ask(&mut bench, blend("soustraction")));
    assert!(why.contains("Normal, Addition, Produit ou Écran"), "{why}");
    let why = refusal(ask(&mut bench, Request::SetSurfaceBlend { surface: "Masque poutre".to_owned(), mode: "Normal".to_owned() }));
    assert!(why.contains("masque"), "a mask plays nothing: {why}");
    assert!(done(&bench.undo()));
    assert_eq!(bench.show.live.index(Setting::SurfaceBlend(0)).map(|i| BLEND_MODES[i]), Some("Écran"), "Ctrl+Z: one step back");
}

#[test]
fn a_surface_s_volume_is_set_only_while_it_plays_a_video() {
    let mut bench = Bench::demo();
    add_media(&mut bench, "Clip", Category::Video);
    let volume = |level| Request::SetSurfaceVolume { surface: SCREEN.to_owned(), level };
    assert!(is_done(&ask(&mut bench, Request::SetSurfaceMedia { surface: SCREEN.to_owned(), media: None })));
    let why = refusal(ask(&mut bench, volume(0.4)));
    assert!(why.contains("ne joue pas de vidéo"), "{why}");
    assert!(is_done(&ask(&mut bench, Request::SetSurfaceMedia { surface: SCREEN.to_owned(), media: Some("Clip".to_owned()) })));
    assert!(is_done(&ask(&mut bench, volume(0.4))));
    let setting = Setting::SurfaceVideo(0, VideoKey::Volume);
    assert!((bench.show.live.number(setting, 1.0) - 0.4).abs() < 1e-6);
    assert!(refusal(ask(&mut bench, volume(1.5))).contains("Rien n'a été fait"));
    assert!(done(&bench.undo()));
    assert!((bench.show.live.number(setting, 1.0) - 1.0).abs() < 1e-6, "Ctrl+Z");
}

/// The demonstration show with two big timelines, « Intro » and « Final ».
fn with_timelines() -> Bench {
    let mut bench = Bench::demo();
    bench.show.timelines.push(ShowTimeline::new("Intro".to_owned()));
    bench.show.timelines.push(ShowTimeline::new("Final".to_owned()));
    assert!(bench.look(), "the user's own step");
    bench
}

fn going(bench: &Bench) -> Option<(usize, Going)> {
    bench.show.running_timeline().map(|r| (r.index, r.going))
}

#[test]
fn a_big_timeline_starts_pauses_and_stops_never_a_step() {
    let mut bench = with_timelines();
    assert!(refusal(ask(&mut bench, Request::PauseTimeline)).contains("aucune grande timeline en place"));
    assert!(is_done(&ask(&mut bench, Request::StartTimeline { timeline: "final".to_owned() })));
    assert_eq!(going(&bench), Some((1, Going::Playing)));
    assert!(!bench.look(), "not a step");
    let Outcome::Done(paused) = ask(&mut bench, Request::PauseTimeline) else { panic!("paused") };
    assert!(paused.contains("en pause"), "{paused}");
    assert_eq!(going(&bench), Some((1, Going::Paused)));
    let Outcome::Done(again) = ask(&mut bench, Request::PauseTimeline) else { panic!("played on") };
    assert!(again.contains("relancée"), "{again}");
    assert_eq!(going(&bench), Some((1, Going::Playing)));
    assert!(is_done(&ask(&mut bench, Request::StartTimeline { timeline: "1".to_owned() })), "by its number");
    assert_eq!(going(&bench).map(|(i, _)| i), Some(0), "in place of the other");
    assert!(is_done(&ask(&mut bench, Request::StopTimeline)));
    assert_eq!(going(&bench), None);
    let Outcome::Done(nothing) = ask(&mut bench, Request::StopTimeline) else { panic!("nothing to stop is not an error") };
    assert!(nothing.contains("aucune"), "{nothing}");
    assert!(refusal(ask(&mut bench, Request::StartTimeline { timeline: "Rappel".to_owned() })).contains("introuvable"));
    assert!(!bench.look(), "never a step");
}

#[test]
fn the_timeline_list_marks_the_one_in_place() {
    let mut bench = Bench::demo();
    let Outcome::Done(none) = ask(&mut bench, Request::ListTimelines) else { panic!("read") };
    assert!(none.contains("Aucune grande timeline"), "{none}");
    let mut bench = with_timelines();
    assert!(is_done(&ask(&mut bench, Request::StartTimeline { timeline: "Final".to_owned() })));
    let Outcome::Done(list) = ask(&mut bench, Request::ListTimelines) else { panic!("read") };
    assert!(list.contains("1. Intro") && list.contains("2. Final"), "{list}");
    let final_line = list.lines().find(|l| l.contains("Final")).unwrap();
    assert!(final_line.contains("[en place : joue"), "{list}");
    assert!(!list.lines().find(|l| l.contains("Intro")).unwrap().contains("en place"));
}

#[test]
fn auto_goes_on_and_off_as_the_top_bar_and_is_never_a_step() {
    let mut bench = Bench::demo();
    let Outcome::Done(on) = ask(&mut bench, Request::SetAuto { on: true }) else { panic!("on") };
    assert!(bench.show.auto.on);
    assert!(on.contains("temps"), "{on}");
    assert!(!bench.look(), "not a step");
    assert!(is_done(&ask(&mut bench, Request::SetAuto { on: false })));
    assert!(!bench.show.auto.on);
}

/// A show with the built-in laser, its switch lit by a human.
fn with_a_laser() -> Bench {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    let laser = Fixture { id: FixtureId(1), name: "Laser jardin".to_owned(), fixture_type: builtin::LASER, mode: 0, address: Some(Address { universe: 1, channel: 1 }), position: Position::default() };
    add(&mut show, &mut patch, vec![laser], Kind::LedBar, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    let history = History::new(&mut show, &patch, &[]);
    let mut bench = Bench { show, patch, history };
    bench.show.light_lasers();
    assert!(bench.show.laser_on);
    bench
}

#[test]
fn the_ai_cuts_the_lasers_and_nothing_it_asks_lights_them() {
    let mut bench = with_a_laser();
    let Outcome::Done(cut) = ask(&mut bench, Request::CutLasers) else { panic!("cut") };
    assert!(!bench.show.laser_on);
    assert!(cut.contains("humain"), "{cut}");
    let everything = [
        Request::Undo,
        Request::Redo,
        Request::ReleaseAll,
        Request::SetIntensity { targets: names(&["tous"]), level: 0.3 },
        Request::StoreScene { name: "Avec laser".to_owned() },
        Request::LaunchScene { scene: "1".to_owned() },
        Request::Go,
        Request::SetMaster { level: 1.0 },
        Request::SetAuto { on: true },
        Request::CutLasers,
    ];
    for request in everything {
        let shown = format!("{request:?}");
        let _ = ask(&mut bench, request);
        assert!(!bench.show.laser_on, "still cut after {shown}");
    }
    let Outcome::Done(again) = ask(&mut bench, Request::CutLasers) else { panic!("twice is no error") };
    assert!(again.contains("déjà"), "{again}");
    let mut bench = Bench::demo();
    let Outcome::Done(none) = ask(&mut bench, Request::CutLasers) else { panic!("a show without laser") };
    assert!(none.contains("pas de laser"), "{none}");
}

#[test]
fn the_lists_tell_the_places_the_plateau_and_what_plays() {
    let mut bench = with_timelines();
    bench.show.turn_surface(1, 30.0);
    let Outcome::Done(state) = ask(&mut bench, Request::GetShowState) else { panic!("state") };
    for line in ["Plateau : ", "Enchaînement auto : arrêté", "Grande timeline en place : aucune"] {
        assert!(state.contains(line), "{line}: {state}");
    }
    let Outcome::Done(surfaces) = ask(&mut bench, Request::ListSurfaces) else { panic!("surfaces") };
    let screen = surfaces.lines().find(|l| l.contains(SCREEN)).unwrap();
    assert!(screen.contains("fusion Normal") && screen.contains("milieu (10.00 ; 2.20) m") && screen.contains("8.80 × 2.80 m"), "{screen}");
    assert!(surfaces.lines().any(|l| l.contains("Masque poutre") && l.contains("masque")), "{surfaces}");
    assert!(surfaces.lines().all(|l| l.contains("tournée de 30°") == l.contains("Mur gauche")), "the one turned, alone: {surfaces}");
    let Outcome::Done(fixtures) = ask(&mut bench, Request::ListFixtures) else { panic!("fixtures") };
    assert!(fixtures.lines().all(|l| l.contains("plan (")), "{fixtures}");
    assert!(fixtures.lines().any(|l| l.contains("angle 0°")), "fixed fixtures tell their angle: {fixtures}");
}
