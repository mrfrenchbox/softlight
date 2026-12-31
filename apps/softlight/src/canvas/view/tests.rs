//! Tests of the plan's view: « Tout voir », the zoom limits, the trackpad
//! and the grid (`canvas/view.rs`).

use std::path::Path;

use egui::{Modifiers, MouseWheelUnit, TouchPhase};

use super::*;
use crate::model::{Element, Kind, Stage};

/// The stage of a new show and of the demo: 20 × 12 m.
const STAGE_SIZE: Vec2 = Vec2::new(20.0, 12.0);
use crate::outputs::{Output, OutputKind};

/// The canvas left by the panels in the default window (1680 × 980), in
/// points: about 1050 × 604.
fn default_view() -> Rect {
    Rect::from_min_size(Pos2::new(290.0, 48.0), Vec2::new(1050.0, 604.0))
}

/// The canvas of the smallest window (1100 × 700): about 470 × 324.
fn small_view() -> Rect {
    Rect::from_min_size(Pos2::new(290.0, 48.0), Vec2::new(470.0, 324.0))
}

fn empty() -> Show {
    Show::empty(Path::new("pas-de-materiaux"))
}

fn demo() -> Show {
    Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"))
}

fn spot_at(x: f32, y: f32) -> Element {
    Element { name: "Lyre".to_owned(), kind: Kind::MovingHead, profile: crate::fixtures::SPOT, group: None, pos: Pos2::new(x, y), address: "—".to_owned(), locked: false, fixture: None, bar: crate::model::Bar::DEFAULT, laser: None, mount: crate::model::Mount::DEFAULT }
}

/// The view before this change: the 20 × 12 m stage fitted with 48 points
/// of margin, between 10 and 200 points per metre.
fn old_fit(view: Rect) -> Transform {
    let margin = theme::UNIT * 6.0;
    let zoom = ((view.width() - margin * 2.0) / STAGE_SIZE.x).min((view.height() - margin * 2.0) / STAGE_SIZE.y).clamp(10.0, 200.0);
    Transform { origin: view.center() - STAGE_SIZE * zoom / 2.0, zoom }
}

/// Whether a stage point lands in the view, inside its margin.
fn seen(view: Rect, t: Transform, p: Pos2) -> bool {
    view.shrink(SHOW_ALL_MARGIN - 0.5).contains(t.to_screen(p))
}

#[test]
fn tout_voir_shows_a_fixture_beside_the_stage_and_a_far_output() {
    let mut show = empty();
    show.elements.push(spot_at(-30.0, 5.0));
    show.outputs.push(Output::new("Écran latéral", OutputKind::LedScreen, Rect::from_min_max(Pos2::new(50.0, 2.0), Pos2::new(55.0, 5.0)), (1920, 1080)));
    let bounds = content_bounds(&show, STAGE_SIZE);
    assert!(bounds.min.x < -30.0 && bounds.max.x >= 55.0, "{bounds:?}");
    for view in [default_view(), small_view()] {
        let t = show_all(view, &show, STAGE_SIZE);
        for p in [Pos2::new(-30.0, 5.0), Pos2::new(55.0, 5.0), Pos2::ZERO, Pos2::new(20.0, 12.0)] {
            assert!(seen(view, t, p), "{p:?} in {view:?} at {t:?}");
        }
    }
}

#[test]
fn tout_voir_skips_positions_that_are_not_numbers_or_absurdly_far() {
    let mut show = empty();
    show.elements.push(spot_at(f32::NAN, 3.0));
    show.elements.push(spot_at(f32::INFINITY, f32::NEG_INFINITY));
    show.elements.push(spot_at(5.0e6, 2.0));
    show.outputs.push(Output::new("Perdue", OutputKind::Projector, Rect::from_min_max(Pos2::new(f32::NAN, 0.0), Pos2::new(1.0, 1.0)), (1920, 1080)));
    assert_eq!(content_bounds(&show, STAGE_SIZE), stage_rect(STAGE_SIZE));
    let t = show_all(default_view(), &show, STAGE_SIZE);
    assert!(t.zoom.is_finite() && t.origin.x.is_finite() && t.origin.y.is_finite());
}

#[test]
fn a_show_with_everything_on_its_stage_opens_as_before() {
    let show = demo();
    assert_eq!(content_bounds(&show, STAGE_SIZE), stage_rect(STAGE_SIZE), "every demo fixture, surface and output is on the stage");
    for view in [default_view(), small_view()] {
        let (new, old) = (show_all(view, &show, STAGE_SIZE), old_fit(view));
        assert!((new.zoom - old.zoom).abs() < 1e-4, "{new:?} against {old:?}");
        assert!(new.origin.distance(old.origin) < 1e-3, "{new:?} against {old:?}");
        assert_eq!(zoom_label(new.zoom, stage_fill_zoom(view, STAGE_SIZE)), "100 %");
    }
}

#[test]
fn the_wheel_floor_is_never_above_10_and_looks_at_both_axes() {
    let view = default_view();
    // Today's stage: at least as far as before.
    assert!((zoom_floor(view, stage_rect(STAGE_SIZE)) - 10.0).abs() < 1e-4);
    // A wide plan: a quarter of « Tout voir ».
    let wide = Rect::from_min_max(Pos2::new(-100.0, 0.0), Pos2::new(200.0, 12.0));
    let floor = zoom_floor(view, wide);
    assert!(floor < 10.0);
    assert!((floor - frame(view, wide, SHOW_ALL_MARGIN).zoom / 4.0).abs() < 1e-5);
    // A deep plan (a front truss 30 m out): the depth decides, so « Tout
    // voir » is never under the floor and the wheel never jumps after it.
    let deep = Rect::from_min_max(Pos2::ZERO, Pos2::new(20.0, 42.0));
    let deep_all = frame(view, deep, SHOW_ALL_MARGIN).zoom;
    assert!(zoom_floor(view, deep) <= deep_all / 4.0 + 1e-5);
    assert!(step_zoom(deep_all, 0.9, zoom_floor(view, deep)) < deep_all, "the wheel zooms out from « Tout voir »");
    // Never below the absolute floor, even for a broken plan.
    let absurd = Rect::from_min_max(Pos2::new(-FAR, -FAR), Pos2::new(FAR, FAR));
    assert!(zoom_floor(small_view(), absurd) >= ABSOLUTE_FLOOR);
}

#[test]
fn the_wheel_never_snaps_a_framed_view() {
    let view = default_view();
    let floor = zoom_floor(view, stage_rect(STAGE_SIZE));
    // « Zoomer sur la surface » on a small surface: the ceiling.
    let close = frame(view, Rect::from_min_size(Pos2::new(5.0, 5.0), Vec2::splat(0.2)), SURFACE_MARGIN);
    assert!((close.zoom - CEILING).abs() < f32::EPSILON);
    let out = step_zoom(close.zoom, 0.94, floor);
    assert!(out < CEILING && out > CEILING * 0.9, "one notch out stays close: {out}");
    assert!((step_zoom(close.zoom, 1.06, floor) - CEILING).abs() < f32::EPSILON, "no further in");
    // Below the floor (a framing of a huge plan): never forced up, never
    // further out, and zooming in works.
    let far = floor / 10.0;
    assert!((step_zoom(far, 0.5, floor) - far).abs() < f32::EPSILON);
    assert!(step_zoom(far, 1.5, floor) > far);
    // The pointer stays over the same stage point.
    let t = Transform { origin: Pos2::new(300.0, 100.0), zoom: 42.0 };
    let pointer = Pos2::new(640.0, 400.0);
    let after = zoom_at(t, pointer, 1.3, floor);
    assert!(after.to_stage(pointer).distance(t.to_stage(pointer)) < 1e-4);
}

#[test]
fn the_zoom_label_reads_100_when_the_stage_fills_the_view() {
    assert_eq!(zoom_label(42.0, 42.0), "100 %");
    assert_eq!(zoom_label(21.0, 42.0), "50 %");
    assert_eq!(zoom_label(0.42, 42.0), "1.0 %");
    assert_eq!(zoom_label(0.0042, 42.0), "0.0 %");
}

#[test]
fn the_grid_keeps_lines_readable_at_every_zoom() {
    assert_eq!(grid(42.0), Some(Grid { step: 1.0, every: 5 }), "today's 1 m and 5 m look");
    assert_eq!(grid(12.7), Some(Grid { step: 5.0, every: 2 }));
    assert_eq!(grid(400.0), Some(Grid { step: 0.1, every: 5 }));
    assert_eq!(grid(0.0001), None, "no grey fill when even 10 km lines would crowd");
    for zoom in [0.001, 0.01, 0.3, 2.0, 9.0, 18.7, 42.0, 120.0, 400.0] {
        if let Some(g) = grid(zoom) {
            assert!(g.step * zoom >= 25.0, "{zoom} pt/m gives {g:?}");
        }
    }
    assert_eq!(grid_label(grid(42.0)), "grille 1 m");
    assert_eq!(grid_label(grid(400.0)), "grille 10 cm");
    assert_eq!(grid_label(grid(0.02)), "grille 5 km");
    assert_eq!(caption(STAGE_SIZE, grid(42.0), 0), "Plateau 20 × 12 m · grille 1 m · public en bas · cadres bleus pointillés : zones diffusées par les sorties");
}

#[test]
fn framing_and_zoom_follow_the_show_stage() {
    let mut show = empty();
    show.stage = Stage::new(60.0, 40.0);
    let stage = show.stage.size();
    assert_eq!(content_bounds(&show, stage), Rect::from_min_size(Pos2::ZERO, stage));
    for view in [default_view(), small_view()] {
        let t = show_all(view, &show, stage);
        assert!(seen(view, t, Pos2::ZERO) && seen(view, t, Pos2::new(60.0, 40.0)));
        assert_eq!(zoom_label(t.zoom, stage_fill_zoom(view, stage)), "100 %");
    }
    let small = show_all(small_view(), &show, stage);
    assert!(small.zoom < 10.0, "the smallest window needs less than the old floor: {small:?}");
    // 100 % is now 12.7 points per metre in the default window (the depth
    // decides), where it was 42.3 for 20 × 12.
    assert!((stage_fill_zoom(default_view(), stage) - 12.7).abs() < 1e-3);
    let old = show_all(default_view(), &empty(), STAGE_SIZE);
    assert_eq!(zoom_label(old.zoom, stage_fill_zoom(default_view(), stage)), "333 %");
}

#[test]
fn the_caption_counts_what_lies_outside_the_stage() {
    let mut show = demo();
    assert_eq!(outside_stage(&show, STAGE_SIZE), 0, "the demo is all on its stage");
    show.elements[0].pos = Pos2::new(-3.0, 5.0);
    show.outputs[0].region = show.outputs[0].region.translate(Vec2::new(0.0, 30.0));
    show.surfaces[0].shape.translate(Vec2::new(19.0, 0.0));
    assert_eq!(outside_stage(&show, STAGE_SIZE), 3);
    assert!(caption(STAGE_SIZE, grid(42.0), 3).ends_with(" · 3 éléments hors plateau"));
    assert!(caption(STAGE_SIZE, grid(42.0), 1).ends_with(" · 1 élément hors plateau"));
    assert_eq!(outside_stage(&show, Vec2::new(200.0, 200.0)), 1, "only the fixture beside the jardin edge");
}

#[test]
fn a_huge_stage_draws_only_the_grid_lines_in_view() {
    let view = default_view();
    let stage = Vec2::new(1000.0, 600.0);
    for zoom in [0.5, 1.4, 42.0, 400.0] {
        let Some(g) = grid(zoom) else { continue };
        // The view somewhere in the middle of the stage.
        let t = Transform { origin: view.center() - Vec2::new(500.0, 300.0) * zoom, zoom };
        let shown = Rect::from_min_max(t.to_stage(view.min), t.to_stage(view.max));
        let xs = axis_lines(shown.min.x.max(0.0), shown.max.x.min(stage.x), g.step);
        let ys = axis_lines(shown.min.y.max(0.0), shown.max.y.min(stage.y), g.step);
        let count = xs.count() + ys.count();
        assert!(count > 0);
        assert!(count as f32 <= (view.width() + view.height()) / 25.0 + 4.0, "{count} lines at {zoom} pt/m");
    }
    assert_eq!(axis_lines(30.0, 10.0, 1.0).count(), 0, "nothing of the stage in view");
    assert_eq!(axis_lines(0.0, f32::INFINITY, 1.0).count(), 0);
    assert_eq!(axis_lines(0.0, 20.0, 1.0), 0..=20);
}

fn wheel(unit: MouseWheelUnit, delta: Vec2, modifiers: Modifiers) -> egui::Event {
    egui::Event::MouseWheel { unit, delta, phase: TouchPhase::Move, modifiers }
}

#[test]
fn a_trackpad_scroll_pans_and_a_mouse_wheel_zooms() {
    let trackpad = sort_scrolls(&[wheel(MouseWheelUnit::Point, Vec2::new(3.0, -4.0), Modifiers::NONE), wheel(MouseWheelUnit::Point, Vec2::new(1.0, 1.0), Modifiers::NONE)]);
    assert_eq!(trackpad, Scrolls { points: Some(Vec2::new(4.0, -3.0)), lines: false });
    let mouse = sort_scrolls(&[wheel(MouseWheelUnit::Line, Vec2::new(0.0, 1.0), Modifiers::NONE)]);
    assert_eq!(mouse, Scrolls { points: None, lines: true });
    let zoom_key = sort_scrolls(&[wheel(MouseWheelUnit::Point, Vec2::new(0.0, 5.0), Modifiers::COMMAND)]);
    assert_eq!(zoom_key, Scrolls::default(), "⌘ or Ctrl + scroll is egui's zoom, not a pan");
    assert_eq!(sort_scrolls(&[egui::Event::Zoom(1.1)]), Scrolls::default(), "a pinch is read as egui's zoom factor");
}
