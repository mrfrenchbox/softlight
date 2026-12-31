use std::path::Path;

use egui::{Pos2, Vec2};

use super::*;
use crate::model::Mount;
use crate::pixel_map::{Placements, Sampled};
use crate::state::Value;

fn demo() -> Show {
    Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"))
}

fn now(show: &Show) -> Room {
    room(show, &PixelMap::new(show, &Sampled::default(), &mut Placements::default()), 0.0)
}

/// A show with only this fixture of the demo, at the middle of the front
/// edge, 4 m high, lit in red.
fn alone(index: usize) -> Show {
    let mut show = demo();
    let mut element = show.elements[index].clone();
    element.pos = Pos2::new(show.stage.size().x / 2.0, show.stage.size().y);
    element.mount = Mount::DEFAULT;
    element.group = None;
    show.elements = vec![element];
    show.selection.clear();
    show.output = crate::state::State::default();
    (show.master, show.blackout) = (1.0, false);
    show.output.set(Setting::FixtureIntensity(0), Value::Number(1.0));
    show.output.set(Setting::FixtureColor(0), Value::Color(Color32::RED));
    show
}

fn first(kind: Kind) -> usize {
    demo().elements.iter().position(|e| e.kind == kind).unwrap()
}

fn head_at(pan: f32, tilt: f32) -> Show {
    let mut show = alone(first(Kind::MovingHead));
    show.output.set(Setting::Attr(0, Attribute::Pan), Value::Number(pan));
    show.output.set(Setting::Attr(0, Attribute::Tilt), Value::Number(tilt));
    show
}

fn close(a: P3, b: P3) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
}

#[test]
fn a_head_at_the_middle_of_its_travel_lights_the_floor_under_it() {
    let show = head_at(0.5, 0.5);
    let room = now(&show);
    let [beam] = &room.beams[..] else { panic!("{:?}", room.beams) };
    assert!(close(beam.aim, [0.0, 0.0, -1.0]) && beam.floor, "{beam:?}");
    assert!((beam.length - (4.0 - HEAD[2] - 0.01)).abs() < 1e-3);
    assert_eq!(beam.color, Color32::RED);
    // Standing, it lights up and nothing stops it.
    let mut standing = show;
    standing.elements[0].mount.standing = true;
    let beam = now(&standing).beams[0];
    assert!(close(beam.aim, [0.0, 0.0, 1.0]) && !beam.floor);
}

#[test]
fn pan_and_tilt_turn_the_beam_by_the_degrees_of_the_fixture() {
    // Without a file: 270° of tilt, 540° of pan. A sixth of the tilt is 45°.
    let forty_five = 0.5 + 45.0 / 270.0;
    let half = std::f32::consts::FRAC_1_SQRT_2;
    assert!(close(now(&head_at(0.5, forty_five)).beams[0].aim, [0.0, half, -half]), "upstage");
    // A quarter turn of pan more: seen from above, anticlockwise (GDTF).
    let quarter = 0.5 + 90.0 / 540.0;
    assert!(close(now(&head_at(quarter, forty_five)).beams[0].aim, [-half, 0.0, -half]), "to the left");
    // The head itself turned by its hook, clockwise on the plan.
    let mut turned = head_at(0.5, forty_five);
    turned.elements[0].mount.turn = 90.0;
    assert!(close(now(&turned).beams[0].aim, [half, 0.0, -half]), "{:?}", now(&turned).beams[0].aim);
}

#[test]
fn the_blackout_and_the_master_put_every_light_out() {
    let mut show = head_at(0.5, 0.5);
    show.master = 0.5;
    assert_eq!(now(&show).beams[0].color, theme::dim(Color32::RED, 0.5));
    show.blackout = true;
    let room = now(&show);
    assert!(room.beams.is_empty() && room.rays.is_empty());
    assert_eq!(room.bodies.len(), 1, "the fixture itself is still shown");
    // The whole demo too, whatever it plays.
    let mut demo = demo();
    demo.blackout = true;
    let room = now(&demo);
    assert!(room.beams.is_empty() && room.rays.is_empty() && room.bodies.len() == demo.elements.len());
}

#[test]
fn a_prism_splits_the_beam_and_the_zoom_widens_it() {
    let mut show = head_at(0.5, 0.5);
    show.output.set(Setting::Attr(0, Attribute::Zoom), Value::Number(0.0));
    let narrow = now(&show).beams[0].widens;
    show.output.set(Setting::Attr(0, Attribute::Zoom), Value::Number(1.0));
    assert!(now(&show).beams[0].widens > 2.0 * narrow);
    show.output.set(Setting::Attr(0, Attribute::Prism), Value::Number(1.0));
    let beams = now(&show).beams;
    assert_eq!(beams.len(), 3);
    assert!((beams.iter().map(|b| b.share).sum::<f32>() - 1.0).abs() < 1e-5, "the same light, shared");
}

#[test]
fn a_bar_lights_along_its_whole_length_leaning_towards_the_audience() {
    let mut show = alone(first(Kind::LedBar));
    show.elements[0].bar = crate::model::Bar { length: 2.0, ..crate::model::Bar::DEFAULT };
    show.elements[0].mount.tilt = 90.0;
    let room = now(&show);
    assert_eq!(room.cells.len(), 10, "the demo's ten pixels");
    let ends = room.beams.iter().map(|b| b.from[0]).fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
    assert!(ends.0 < -0.8 && ends.1 > 0.8, "{ends:?}");
    assert!(room.beams.iter().all(|b| close(b.aim, [0.0, -1.0, 0.0]) && (b.length - BAR_BEAM).abs() < 1e-4), "flat, towards the audience");
}

#[test]
fn a_laser_shows_its_rays_only_while_it_may_light_up() {
    let mut show = head_at(0.5, 0.5);
    show.set_laser(&[0], true);
    assert!(now(&show).rays.is_empty() && now(&show).beams.is_empty());
    assert!(lasers_held(&show), "the view says the switch is off");
    show.laser_on = true;
    assert_eq!(now(&show).rays.len(), usize::from(RAYS));
    assert!(!lasers_held(&show));
    show.blackout = true;
    assert!(now(&show).rays.is_empty());
}

#[test]
fn places_are_those_of_the_exported_plan() {
    let mut show = alone(first(Kind::LedBar));
    show.elements[0].pos = Pos2::new(1.0, 2.0);
    show.elements[0].mount.height = 3.0;
    let stage: Vec2 = show.stage.size();
    assert!(close(now(&show).bodies[0].center, [1.0 - stage.x / 2.0, stage.y - 2.0, 3.0]));
}
