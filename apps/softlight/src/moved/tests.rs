//! What a big timeline moves: where it is seen, what its pixels take, and
//! that its place on the plan never changes.

use super::*;
use crate::pixel_map::{self, ReadBack, Sampled};
use crate::state::Value;
use crate::surface_draw::{covers, surface_at};
use crate::surfaces::{Shape, Surface};
use egui::Color32;
use std::path::Path;

/// One surface, 4 m wide and 2 m high, in the middle of a stage; one bar.
fn show() -> Show {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let corners = [(4.0, 3.0), (8.0, 3.0), (8.0, 5.0), (4.0, 5.0)].map(|(x, y)| Pos2::new(x, y));
    show.add_surface(Surface::new("Mur", Shape::Quad(corners)));
    let demo = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.elements = demo.elements.into_iter().filter(|e| e.kind == Kind::LedBar).take(1).collect();
    show.elements[0].pos = Pos2::new(2.0, 2.0);
    show.elements[0].bar = Bar::DEFAULT;
    show
}

fn put(show: &mut Show, setting: impl Fn(Place) -> Setting, values: &[(Place, f32)]) {
    for (place, v) in values {
        show.output.set(setting(*place), Value::Number(*v));
    }
}

fn near(a: Pos2, b: Pos2) {
    assert!(a.distance(b) < 1e-3, "{a:?} instead of {b:?}");
}

#[test]
fn a_place_is_moved_stretched_and_turned_around_its_middle() {
    let mut show = show();
    assert_eq!(show.surface_move(0), None, "nothing moves it");
    put(&mut show, |p| Setting::SurfacePlace(0, p), &[(Place::Right, 1.0), (Place::Up, 2.0), (Place::Size, 2.0), (Place::Turn, 90.0)]);
    let moved = show.surface_move(0).unwrap();
    near(moved.there(Pos2::new(6.0, 4.0)), Pos2::new(7.0, 2.0));
    // The middle of its right side: 2 m, twice, now towards the bottom.
    near(moved.there(Pos2::new(8.0, 4.0)), Pos2::new(7.0, 6.0));
    for p in [Pos2::new(4.0, 3.0), Pos2::new(6.5, 4.75)] {
        near(moved.back(moved.there(p)).unwrap(), p);
    }
    assert_eq!(moved.text(), "1.00 m à droite · 2.00 m plus haut · 200 % · 90°");
}

#[test]
fn a_surface_turned_by_hand_is_moved_around_the_same_middle() {
    let mut show = show();
    show.surfaces[0].shape = Shape::Triangle([(4.0, 3.0), (8.0, 5.0), (4.0, 5.0)].map(|(x, y)| Pos2::new(x, y)));
    let middle = Pos2::new(6.0, 4.0);
    put(&mut show, |p| Setting::SurfacePlace(0, p), &[(Place::Turn, 90.0)]);
    for degrees in [0.0, 30.0, 135.0] {
        show.turn_surface(0, degrees);
        near(show.surface_move(0).unwrap().there(middle), middle);
    }
}

#[test]
fn it_is_picked_where_it_is_seen_and_not_at_all_once_it_has_shrunk() {
    let mut show = show();
    let (before, after) = (Pos2::new(5.0, 4.0), Pos2::new(15.0, 4.0));
    assert_eq!((surface_at(&show, before), surface_at(&show, after)), (Some(0), None));
    put(&mut show, |p| Setting::SurfacePlace(0, p), &[(Place::Right, 10.0)]);
    assert_eq!((surface_at(&show, before), surface_at(&show, after)), (None, Some(0)));
    put(&mut show, |p| Setting::SurfacePlace(0, p), &[(Place::Size, 0.0)]);
    assert!(!covers(&show, 0, Pos2::new(16.0, 4.0)), "nothing left of it");
}

#[test]
fn the_pixels_take_the_picture_where_it_is_now() {
    let mut show = show();
    let mut sampled = Sampled::default();
    // Red on its left half, blue on its right one.
    sampled.publish(std::iter::once(ReadBack::shown(show.surfaces[0].id, 1, (2, 1), &[[255, 0, 0, 255], [0, 0, 255, 255]])));
    let at = |show: &Show, x: f32, y: f32| pixel_map::color_at(show, &sampled, Pos2::new(x, y));
    assert_eq!(at(&show, 4.2, 4.0), Some(Color32::RED));
    // Turned half round: blue is on the left.
    put(&mut show, |p| Setting::SurfacePlace(0, p), &[(Place::Right, 10.0), (Place::Turn, 180.0)]);
    assert_eq!(at(&show, 4.2, 4.0), None, "it left");
    assert_eq!(at(&show, 14.2, 4.0), Some(Color32::BLUE));
    assert_eq!(at(&show, 17.8, 4.0), Some(Color32::RED));
}

#[test]
fn a_bar_is_moved_with_its_pixels_and_a_moving_head_never() {
    let mut show = show();
    put(&mut show, |p| Setting::FixturePlace(0, p), &[(Place::Up, 1.0), (Place::Size, 2.0), (Place::Turn, 450.0)]);
    let bar = show.element_out(0).unwrap();
    near(bar.pos, Pos2::new(2.0, 1.0));
    assert!((bar.bar.length - 2.2).abs() < 1e-4 && (bar.bar.angle - 90.0).abs() < 1e-3, "{:?}", bar.bar);
    let [first, last] = bar.pixel_line();
    near(first, Pos2::new(2.0, -0.1));
    near(last, Pos2::new(2.0, 2.1));
    assert_eq!((show.elements[0].pos, show.elements[0].bar), (Pos2::new(2.0, 2.0), Bar::DEFAULT), "the plan is the same");
    show.elements[0].kind = Kind::MovingHead;
    assert_eq!(show.element_move(0), None);
}

#[test]
fn a_value_no_one_could_type_is_never_drawn() {
    let mut show = show();
    put(&mut show, |p| Setting::SurfacePlace(0, p), &[(Place::Right, f32::NAN), (Place::Up, f32::INFINITY), (Place::Size, -4.0)]);
    assert!(show.surface_move(0).is_none_or(|m| !m.seen()));
    put(&mut show, |p| Setting::SurfacePlace(0, p), &[(Place::Size, 1.0)]);
    assert_eq!(show.surface_move(0), None);
}

#[test]
fn a_big_timeline_moves_it_and_puts_it_back() {
    let mut show = show();
    let turn = Setting::SurfacePlace(0, Place::Turn);
    show.new_timeline();
    show.timelines[0].set_clock(crate::show_timeline::Clock::seconds(), 120.0);
    show.timelines[0].length = 8.0;
    show.timelines[0].set_key(turn, 0.0, Value::Number(0.0));
    show.timelines[0].set_key(turn, 4.0, Value::Number(720.0));
    show.update(0.0);
    show.start_timeline(0, 0.0);
    show.update(0.0);
    show.update(1.0);
    assert!((show.output.number(turn, 0.0) - 180.0).abs() < 1.0);
    show.update(6.0);
    let straight = show.surface_move(0).unwrap();
    near(straight.there(Pos2::new(8.0, 4.0)), Pos2::new(8.0, 4.0));
    // Two turns round is straight already: it does not spin back.
    show.stop_timeline();
    show.update(6.5);
    assert!((show.output.number(turn, 0.0) - 720.0).abs() < 1e-3);
    show.update(8.0);
    assert_eq!(show.surface_move(0), None);
    // Nothing of it is in what a scene would store.
    show.store_scene();
    assert!(show.scenes[0].state.iter().all(|(s, _)| s.place().is_none()));
}

#[test]
fn it_follows_its_surface_and_is_offered_for_what_is_chosen() {
    use crate::model::Focus;
    let mut show = show();
    show.focus = Focus::Surface(0);
    assert_eq!(show.place_settings().len(), 4);
    assert!(show.animatable_settings().iter().all(|s| s.place().is_none()), "a scene's timeline has none");
    show.new_timeline();
    show.timelines[0].set_key(Setting::SurfacePlace(1, Place::Right), 0.0, Value::Number(2.0));
    let shape = show.surfaces[0].shape.clone();
    show.add_surface(Surface::new("Deux", shape));
    show.delete_surface(0);
    assert_eq!(show.timelines[0].lanes[0].setting, Setting::SurfacePlace(0, Place::Right));
    assert_eq!(show.setting_label(show.timelines[0].lanes[0].setting), "Deux · gauche-droite");
    show.focus = Focus::Fixtures;
    show.selection.insert(0);
    assert_eq!(show.place_settings(), Place::ALL.map(|p| Setting::FixturePlace(0, p)));
}
