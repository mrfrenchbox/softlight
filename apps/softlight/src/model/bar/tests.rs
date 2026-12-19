use super::*;
use crate::model::Show;
use std::path::Path;

fn close(a: Pos2, b: Pos2) -> bool {
    a.distance(b) < 1e-4
}

#[test]
fn the_default_bar_is_today_s_horizontal_1_10_m() {
    let bar = Bar::default();
    assert_eq!(bar, Bar::DEFAULT);
    assert_eq!(bar.size(), Vec2::new(1.1, 0.22));
    let center = Pos2::new(5.0, 7.2);
    assert_eq!(bar.bounds(center), Rect::from_center_size(center, Vec2::new(1.1, 0.22)), "the very room it took before");
    let [first, last] = bar.ends(center);
    assert!(close(first, Pos2::new(4.45, 7.2)) && close(last, Pos2::new(5.55, 7.2)), "pixel 1 on the left");
}

#[test]
fn a_reversed_bar_starts_at_its_other_end() {
    let bar = Bar { reversed: true, ..Bar::DEFAULT };
    let [first, last] = bar.ends(Pos2::ZERO);
    assert!(close(first, Pos2::new(0.55, 0.0)) && close(last, Pos2::new(-0.55, 0.0)));
}

#[test]
fn a_bar_turned_a_quarter_stands_upright_clockwise() {
    let bar = Bar::DEFAULT.turned_to(90.0);
    let [first, last] = bar.ends(Pos2::ZERO);
    assert!(close(first, Pos2::new(0.0, -0.55)), "pixel 1 at the top: {first:?}");
    assert!(close(last, Pos2::new(0.0, 0.55)));
    let bounds = bar.bounds(Pos2::ZERO);
    assert!((bounds.width() - 0.22).abs() < 1e-5 && (bounds.height() - 1.1).abs() < 1e-5, "{bounds:?}");
    // The corners go round it clockwise, the first top left before turning.
    let corners = bar.corners(Pos2::ZERO);
    assert!(close(corners[0], Pos2::new(0.11, -0.55)), "{corners:?}");
    assert!(close(corners[2], Pos2::new(-0.11, 0.55)));
}

#[test]
fn a_bar_turned_45_degrees_takes_the_room_of_its_diagonal() {
    let bar = Bar::DEFAULT.turned_to(45.0);
    let side = (1.1 + 0.22) * std::f32::consts::FRAC_1_SQRT_2;
    let bounds = bar.bounds(Pos2::ZERO);
    assert!((bounds.width() - side).abs() < 1e-4 && (bounds.height() - side).abs() < 1e-4);
    for corner in bar.corners(Pos2::ZERO) {
        assert!(bounds.expand(1e-4).contains(corner));
    }
}

#[test]
fn angles_stay_between_minus_180_and_180() {
    assert!((normalized(270.0) + 90.0).abs() < 1e-4);
    assert!((normalized(-180.0) - 180.0).abs() < 1e-4);
    assert!((normalized(540.0) - 180.0).abs() < 1e-4);
    assert!((normalized(-30.0) + 30.0).abs() < 1e-4);
    assert!((Bar::DEFAULT.turned_to(-200.0).angle - 160.0).abs() < 1e-4);
}

#[test]
fn a_turn_snaps_to_steps_of_15_degrees() {
    assert!((snapped(37.0, 15.0) - 30.0).abs() < 1e-4);
    assert!((snapped(38.0, 15.0) - 45.0).abs() < 1e-4);
    assert!((snapped(-7.0, 15.0)).abs() < 1e-4);
    assert!((snapped(179.0, 15.0) - 180.0).abs() < 1e-4);
}

#[test]
fn a_dragged_corner_stretches_the_bar_and_the_opposite_corner_stays() {
    let bar = Bar::DEFAULT;
    let center = Pos2::new(2.0, 2.0);
    let opposite = bar.corners(center)[0];
    // The bottom-right corner pulled 0.9 m right and 0.08 m down.
    let to = bar.corners(center)[2] + Vec2::new(0.9, 0.08);
    let (moved, stretched) = bar.with_corner_at(center, 2, to);
    assert!((stretched.length - 2.0).abs() < 1e-4 && (stretched.width - 0.3).abs() < 1e-4, "{stretched:?}");
    assert!(close(stretched.corners(moved)[0], opposite), "the opposite corner stays");
    assert!(close(stretched.corners(moved)[2], to));
    assert_eq!((stretched.angle, stretched.reversed), (bar.angle, bar.reversed));
}

#[test]
fn a_turned_bar_stretches_along_itself() {
    let bar = Bar::DEFAULT.turned_to(90.0);
    let center = Pos2::ZERO;
    let opposite = bar.corners(center)[2];
    // Its top-left corner (before turning), now top right, pulled 1 m up.
    let to = bar.corners(center)[0] + Vec2::new(0.0, -1.0);
    let (moved, stretched) = bar.with_corner_at(center, 0, to);
    assert!((stretched.length - 2.1).abs() < 1e-4, "{stretched:?}");
    assert!((stretched.width - 0.22).abs() < 1e-4);
    assert!(close(stretched.corners(moved)[2], opposite));
}

#[test]
fn a_corner_dragged_across_the_bar_leaves_its_smallest_size() {
    let bar = Bar::DEFAULT;
    let center = Pos2::ZERO;
    let opposite = bar.corners(center)[0];
    let (moved, squashed) = bar.with_corner_at(center, 2, opposite - Vec2::splat(3.0));
    assert_eq!(squashed.size(), Vec2::splat(Bar::MIN_SIDE));
    assert!(close(squashed.corners(moved)[0], opposite), "still from the corner that stays");
    let (_, far) = bar.with_corner_at(center, 2, Pos2::new(1e9, 1e9));
    assert_eq!(far.size(), Vec2::splat(Bar::MAX_SIDE));
}

#[test]
fn a_bar_s_pixels_follow_it_and_a_head_s_stay_at_its_centre() {
    let show = Show::demo(Path::new("x"), Path::new("x"));
    let index = show.elements.iter().position(|e| e.kind == Kind::LedBar).unwrap();
    let mut bar = show.elements[index].clone();
    bar.bar = Bar { reversed: true, ..Bar::DEFAULT.turned_to(90.0) };
    let [first, last] = bar.pixel_line();
    assert!(close(first, bar.pos + Vec2::new(0.0, 0.55)), "reversed: pixel 1 at the bottom");
    assert!(close(last, bar.pos - Vec2::new(0.0, 0.55)));
    let head = show.elements.iter().find(|e| e.kind == Kind::MovingHead).unwrap();
    assert_eq!(head.pixel_line(), [head.pos; 2]);
}

/// The demo's canvas as text, and the index of its first bar.
fn demo_canvas() -> (Show, serde_json::Value, usize) {
    let show = Show::demo(Path::new("x"), Path::new("x"));
    let index = show.elements.iter().position(|e| e.kind == Kind::LedBar).unwrap();
    let canvas = serde_json::from_str(&crate::document::to_text(&show, &[]).unwrap()).unwrap();
    (show, canvas, index)
}

fn read(canvas: &serde_json::Value) -> (Show, Vec<String>) {
    crate::document::from_text(&canvas.to_string(), Path::new("x"), &[]).unwrap()
}

#[test]
fn bars_that_never_moved_write_nothing_new_and_an_old_show_opens_unchanged() {
    let (show, canvas, _) = demo_canvas();
    assert!(canvas["elements"].as_array().unwrap().iter().all(|e| e.get("bar").is_none()), "the file stays as before");
    let (back, warnings) = read(&canvas);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(back.elements.iter().all(|e| e.bar == Bar::DEFAULT));
    assert_eq!(back.elements, show.elements);
}

#[test]
fn a_turned_stretched_reversed_bar_comes_back_from_the_file() {
    let (mut show, _, index) = demo_canvas();
    show.elements[index].bar = Bar { angle: -30.0, length: 2.4, width: 0.1, reversed: true };
    let text = crate::document::to_text(&show, &[]).unwrap();
    let (back, warnings) = crate::document::from_text(&text, Path::new("x"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.elements[index].bar, show.elements[index].bar);
    assert_eq!(crate::document::to_text(&back, &[]).unwrap(), text);
}

#[test]
fn a_bar_with_only_part_of_its_shape_takes_the_default_for_the_rest() {
    let (_, mut canvas, index) = demo_canvas();
    canvas["elements"][index]["bar"] = serde_json::json!({ "angle": 90.0 });
    let (back, warnings) = read(&canvas);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.elements[index].bar, Bar { angle: 90.0, ..Bar::DEFAULT });
}

#[test]
fn an_impossible_bar_is_put_right_with_one_warning() {
    let (_, mut canvas, index) = demo_canvas();
    // Too large for the file's numbers: read back as infinite.
    canvas["elements"][index]["bar"] = serde_json::json!({ "angle": 1e39, "length": -4.0, "width": 1e39 });
    canvas["elements"][index + 1]["bar"] = serde_json::json!({ "angle": 900.0, "length": 500.0 });
    let (back, warnings) = read(&canvas);
    assert_eq!(back.elements[index].bar, Bar { angle: 0.0, length: Bar::MIN_SIDE, width: Bar::DEFAULT.width, reversed: false });
    let second = back.elements[index + 1].bar;
    assert!((second.angle - 180.0).abs() < 1e-4 && (second.length - Bar::MAX_SIDE).abs() < 1e-4, "{second:?}");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("1 autre(s)"), "{warnings:?}");
}
