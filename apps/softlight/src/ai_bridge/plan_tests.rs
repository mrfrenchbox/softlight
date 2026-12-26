//! The AI on the plan, by the rules of a hand: a surface moves whole and
//! keeps its shape, a fixture goes where it is told, fixed fixtures turn
//! and moving heads stay; each move is one step Ctrl+Z undoes; nothing
//! moves in Live, nor what is locked, alone or by its group; a place or an
//! angle out of reach changes nothing.

use egui::Pos2;
use sl_mcp::protocol::{Outcome, Request};

use super::tests::{ask, is_done, members, names, refusal};
use crate::history::tests::{Bench, done};
use crate::model::{Bar, Mode};

const SCREEN: &str = "Écran central";
const BARS: &str = "Barres LED";
const FACE: &str = "Lyres face";

fn move_screen(x: f32, y: f32) -> Request {
    Request::MoveSurface { surface: SCREEN.to_owned(), x, y }
}

#[test]
fn a_surface_moved_by_the_ai_keeps_its_shape_and_is_one_step() {
    let mut bench = Bench::demo();
    let before = bench.show.surfaces[0].clone();
    assert_eq!(before.name, SCREEN);
    let size = before.shape.bounds().size();
    assert!(is_done(&ask(&mut bench, move_screen(6.0, 9.0))));
    let after = &bench.show.surfaces[0];
    let bounds = after.shape.bounds();
    assert!((bounds.center() - Pos2::new(6.0, 9.0)).length() < 1e-4, "{bounds:?}");
    assert!((bounds.size() - size).length() < 1e-4, "same size");
    assert_eq!(after.cutouts, before.cutouts, "its holes are its own: they follow");
    let label = bench.history.next_undo().unwrap();
    assert!(label.starts_with("IA : surface « Écran central » déplacée"), "{label}");
    assert!(done(&bench.undo()));
    assert_eq!(bench.show.surfaces[0], before, "Ctrl+Z puts it back");
}

#[test]
fn a_fixture_moved_by_the_ai_goes_where_it_says() {
    let mut bench = Bench::demo();
    let name = bench.show.elements[0].name.clone();
    let before = bench.show.elements[0].pos;
    assert!(is_done(&ask(&mut bench, Request::MoveFixture { fixture: name, x: 3.5, y: 8.25 })));
    assert_eq!(bench.show.elements[0].pos, Pos2::new(3.5, 8.25));
    assert!(is_done(&ask(&mut bench, Request::MoveFixture { fixture: "2".to_owned(), x: 1.0, y: 1.0 })), "by its number in list_fixtures");
    assert_eq!(bench.show.elements[1].pos, Pos2::new(1.0, 1.0));
    assert!(done(&bench.undo()));
    assert!(done(&bench.undo()));
    assert_eq!(bench.show.elements[0].pos, before);
}

#[test]
fn the_tubes_turn_and_the_moving_heads_stay() {
    let mut bench = Bench::demo();
    let bars = members(&bench, BARS);
    let heads = members(&bench, FACE);
    let Outcome::Done(text) = ask(&mut bench, Request::TurnFixtures { targets: names(&[BARS, FACE]), angle: 45.0 }) else { panic!("turned") };
    assert!(text.contains(&format!("{} projecteur(s) fixe(s)", bars.len())), "{text}");
    assert!(bars.iter().all(|i| (bench.show.elements[*i].bar.angle - 45.0).abs() < 1e-4));
    assert!(heads.iter().all(|i| bench.show.elements[*i].bar == Bar::DEFAULT), "a moving head keeps the default");
    let why = refusal(ask(&mut bench, Request::TurnFixtures { targets: names(&[FACE]), angle: 10.0 }));
    assert!(why.contains("aucun projecteur fixe"), "{why}");
    assert!(done(&bench.undo()));
    assert!(bars.iter().all(|i| bench.show.elements[*i].bar.angle.abs() < 1e-4), "Ctrl+Z turns them back");
}

#[test]
fn in_live_the_plan_does_not_move() {
    let mut bench = Bench::demo();
    bench.show.mode = Mode::Live;
    let (surfaces, elements) = (bench.show.surfaces.clone(), bench.show.elements.clone());
    let first = bench.show.elements[0].name.clone();
    for request in [move_screen(6.0, 9.0), Request::MoveFixture { fixture: first, x: 1.0, y: 1.0 }, Request::TurnFixtures { targets: names(&[BARS]), angle: 90.0 }] {
        let shown = format!("{request:?}");
        let why = refusal(ask(&mut bench, request));
        assert!(why.contains("Live") && why.contains("Rien n'a été fait"), "{shown}: {why}");
    }
    assert_eq!(bench.show.surfaces, surfaces);
    assert_eq!(bench.show.elements, elements);
}

#[test]
fn what_is_locked_stays_where_it_is_alone_or_by_its_group() {
    let mut bench = Bench::demo();
    bench.show.surfaces[0].locked = true;
    let why = refusal(ask(&mut bench, move_screen(6.0, 9.0)));
    assert!(why.contains("verrouill"), "{why}");
    let group = bench.show.groups.iter().position(|g| g.name == BARS).unwrap();
    bench.show.groups[group].locked = true;
    let bar = members(&bench, BARS)[0];
    let name = bench.show.elements[bar].name.clone();
    let (surfaces, elements) = (bench.show.surfaces.clone(), bench.show.elements.clone());
    let why = refusal(ask(&mut bench, Request::MoveFixture { fixture: name.clone(), x: 1.0, y: 1.0 }));
    assert!(why.contains("verrouill"), "{why}");
    let why = refusal(ask(&mut bench, Request::TurnFixtures { targets: names(&[BARS]), angle: 30.0 }));
    assert!(why.contains("verrouill") && why.contains(&name), "the locked ones are named: {why}");
    assert_eq!(bench.show.surfaces, surfaces);
    assert_eq!(bench.show.elements, elements);
}

#[test]
fn a_place_or_an_angle_out_of_reach_changes_nothing() {
    let mut bench = Bench::demo();
    let (surfaces, elements) = (bench.show.surfaces.clone(), bench.show.elements.clone());
    let refusals = [
        move_screen(f32::NAN, 1.0),
        move_screen(1.0e6, 1.0),
        Request::MoveFixture { fixture: "1".to_owned(), x: 1.0, y: f32::INFINITY },
        Request::MoveFixture { fixture: "999".to_owned(), x: 1.0, y: 1.0 },
        Request::MoveSurface { surface: "Inconnue".to_owned(), x: 1.0, y: 1.0 },
        Request::TurnFixtures { targets: names(&[BARS]), angle: 200.0 },
        Request::TurnFixtures { targets: names(&[BARS]), angle: f32::NAN },
        Request::TurnFixtures { targets: Vec::new(), angle: 10.0 },
    ];
    for request in refusals {
        let shown = format!("{request:?}");
        let why = refusal(ask(&mut bench, request));
        assert!(why.contains("Rien n'a été fait"), "{shown}: {why}");
    }
    assert_eq!(bench.show.surfaces, surfaces);
    assert_eq!(bench.show.elements, elements);
    assert!(!bench.look(), "no step");
}
