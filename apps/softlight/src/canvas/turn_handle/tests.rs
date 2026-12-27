//! The round handle above the surface selected: where it is, who has one,
//! and what a drag does.

use super::super::plan_bench::{Plan, VIEW, two_quads};
use super::super::toolbar_area;
use super::*;
use crate::model::{Group, Member, Mode, Tab};
use crate::state::{Setting, Value};
use crate::surfaces::Shape;

/// 50 points per metre, the stage's corner at 100, 100.
const T: Transform = Transform { origin: Pos2::new(100.0, 100.0), zoom: 50.0 };

/// The two quads, the first one selected: 2 × 2 m, its middle at 2, 2.
fn selected() -> Show {
    let mut show = two_quads();
    show.focus = Focus::Surface(0);
    show
}

fn handle(show: &Show, t: Transform) -> Option<Pos2> {
    handled(show).and_then(|(_, surface)| place(surface, t, VIEW)).map(|[_, at]| at)
}

fn near(a: Option<Pos2>, b: Pos2) {
    assert!(a.is_some_and(|a| a.distance(b) < 0.01), "{a:?} instead of {b:?}");
}

#[test]
fn it_is_above_the_surface_and_turns_with_it() {
    let mut show = selected();
    let middle = Pos2::new(200.0, 200.0);
    near(handle(&show, T), middle - Vec2::new(0.0, 50.0 + GAP));
    show.turn_surface(0, 90.0);
    near(handle(&show, T), middle + Vec2::new(50.0 + GAP, 0.0));
    let at = handle(&show, T).unwrap();
    assert_eq!(handle_at(&show, T, VIEW, at + Vec2::new(4.0, -4.0)), Some(0));
    assert_eq!(handle_at(&show, T, VIEW, at + Vec2::new(8.0, 0.0)), None);
}

#[test]
fn only_the_surface_selected_seen_and_free_to_move_has_one() {
    type Change = fn(&mut Show);
    let without: [(&str, Change); 6] = [
        ("nothing selected", |s| s.focus = Focus::Fixtures),
        ("Live", |s| s.mode = Mode::Live),
        ("its padlock", |s| s.surfaces[0].locked = true),
        ("its group's", |s| s.groups.push(Group { name: "Murs".to_owned(), kind: None, members: vec![Member::Surface(0)], locked: true })),
        ("another tab", |s| s.tab = Tab::Outputs),
        ("hidden", |s| s.output.set(Setting::SurfaceVisible(0), Value::Flag(false))),
    ];
    assert!(handle(&selected(), T).is_some());
    for (what, change) in without {
        let mut show = selected();
        change(&mut show);
        assert_eq!(handle(&show, T), None, "{what}");
    }
    // A drag begun before the padlock or Live turns nothing after.
    for (what, change) in &without[1..5] {
        let mut show = selected();
        change(&mut show);
        drag(&mut show, 0, Pos2::new(300.0, 200.0), T, false);
        assert!(show.surfaces[0].turn.abs() < f32::EPSILON, "{what}");
    }
}

#[test]
fn it_turns_by_steps_of_15_degrees_or_freely_with_alt() {
    let mut show = selected();
    let middle = Pos2::new(200.0, 200.0);
    // 37° from straight up, clockwise.
    let toward = middle + Vec2::angled((37.0f32 - 90.0).to_radians()) * 80.0;
    drag(&mut show, 0, toward, T, false);
    assert!((show.surfaces[0].turn - 30.0).abs() < 1e-3, "{}", show.surfaces[0].turn);
    drag(&mut show, 0, toward, T, true);
    assert!((show.surfaces[0].turn - 37.0).abs() < 1e-2, "{}", show.surfaces[0].turn);
    drag(&mut show, 0, middle, T, true);
    assert!((show.surfaces[0].turn - 37.0).abs() < 1e-2, "the pointer on the middle: no way to turn to");
}

#[test]
fn it_can_always_be_seen_and_grabbed_while_its_middle_is_in_view() {
    let free = VIEW.shrink(ROOM - 0.01);
    let bar = toolbar_area(VIEW).expand(ROOM - 0.01);
    let mut shown = 0;
    for step in 0..24u8 {
        let mut show = selected();
        show.turn_surface(0, f32::from(step) * 15.0);
        // From a small surface to one far larger than the view.
        for zoom in [20.0, 100.0, 380.0, 2000.0] {
            for (x, y) in [(600.0, 400.0), (300.0, 90.0), (1150.0, 760.0), (30.0, 420.0)] {
                let middle = Pos2::new(x, y);
                let t = Transform { origin: middle - Vec2::splat(2.0 * zoom), zoom };
                let Some(at) = handle(&show, t) else {
                    assert!((x, y) != (600.0, 400.0), "{zoom} {step}: in the middle of the view, always one");
                    continue;
                };
                shown += 1;
                assert!(free.contains(at) && !bar.contains(at), "{zoom} {step} {middle:?}: {at:?}");
                let angle = angle_toward(middle, at, true).unwrap();
                assert!(normalized(angle - show.surfaces[0].turn).abs() < 0.1, "{zoom} {step} {middle:?}: grabbed, it does not jump: {angle}");
            }
        }
    }
    assert!(shown > 250, "{shown} of 384");
    let away = Transform { origin: Pos2::new(5000.0, 0.0), ..T };
    assert_eq!(handle(&selected(), away), None, "the surface is out of the view");
}

#[test]
fn its_line_starts_on_the_outline() {
    let points = |all: &[(f32, f32)]| all.iter().map(|(x, y)| Pos2::new(*x, *y)).collect::<Vec<_>>();
    let start = |shape: Shape| place(&Surface::new("S", shape), T, VIEW).map(|[edge, _]| T.to_stage(edge));
    // Its top side goes down from 1 to 2 m: 1.5 m above the middle.
    let [a, b, c, d] = [Pos2::new(4.0, 1.0), Pos2::new(8.0, 2.0), Pos2::new(8.0, 5.0), Pos2::new(4.0, 5.0)];
    near(start(Shape::Quad([a, b, c, d])), Pos2::new(6.0, 1.5));
    // The gap of a « U »: from the top of the rectangle around it.
    let u = points(&[(2.0, 1.0), (3.0, 1.0), (3.0, 4.0), (5.0, 4.0), (5.0, 1.0), (6.0, 1.0), (6.0, 5.0), (2.0, 5.0)]);
    near(start(Shape::Polygon(u)), Pos2::new(4.0, 1.0));
}

#[test]
fn an_angle_is_never_minus_zero() {
    assert_eq!([-0.3, 0.0, 29.6, -90.0].map(written), ["0°", "0°", "30°", "-90°"]);
}

#[test]
fn on_the_plan_a_drag_turns_the_surface_and_leaves_it_selected() {
    let mut plan = Plan::new(selected());
    let middle = plan.at(Pos2::new(2.0, 2.0));
    let at = handle(&plan.show, plan.state.transform.unwrap()).unwrap();
    plan.click(at, egui::PointerButton::Primary);
    assert_eq!((plan.show.focus, plan.show.surfaces[0].turn.to_bits()), (Focus::Surface(0), 0), "a click alone changes nothing");
    plan.time += 1.0;
    plan.drag(at, middle + Vec2::new(150.0, 9.0));
    let turned = &plan.show.surfaces[0];
    assert!((turned.turn - 90.0).abs() < 1e-3, "{}", turned.turn);
    assert!(turned.around().middle().distance(Pos2::new(2.0, 2.0)) < 1e-3, "around its middle");
    assert_eq!(plan.show.focus, Focus::Surface(0));
    // Let go: the pointer passes, nothing turns any more.
    plan.point(middle - Vec2::new(150.0, 0.0));
    assert!((plan.show.surfaces[0].turn - 90.0).abs() < 1e-3);
    // Alt held: to the degree.
    plan.held = egui::Modifiers::ALT;
    let at = handle(&plan.show, plan.state.transform.unwrap()).unwrap();
    plan.drag(at, middle + Vec2::angled(10.0f32.to_radians()) * 150.0);
    assert!((plan.show.surfaces[0].turn - 100.0).abs() < 0.1, "{}", plan.show.surfaces[0].turn);
}

/// To look at them: `SOFTLIGHT_IMAGES=<folder> cargo test -p softlight images_of`.
#[test]
fn images_of_the_handle_on_the_plan() {
    for (name, degrees, mask) in [("droite", 0.0, false), ("tournee", 30.0, false), ("masque", -75.0, true)] {
        let mut show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
        show.tab = Tab::Surfaces;
        show.focus = Focus::Surface(1);
        show.surfaces[1].mask = mask;
        show.turn_surface(1, degrees);
        let (mut state, layers) = (super::super::CanvasState::default(), crate::layers::Layers::default());
        crate::off_screen::picture(&format!("plan-surface-{name}"), Vec2::new(1050.0, 604.0), &[], |ui| super::super::canvas(ui, &mut show, &mut state, &layers));
    }
}
