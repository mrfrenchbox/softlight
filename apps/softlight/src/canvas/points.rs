//! Points of a shape on the plan: a double-click on an edge adds one, a
//! right-click on a point of the selected surface takes it out (chosen by
//! the user on 24 December), and a magnifier shows large the point being
//! placed, with the arrow keys too.
//!
//! Called by `canvas` every frame the plan is shown, on the window's
//! thread; the change itself is in `surface_points.rs`.

use egui::{CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::canvas_draw::{Scene, Transform};
use crate::canvas_grab::Grab;
use crate::edit_rules::PlanItem;
use crate::layers::surface_visible;
use crate::model::{Focus, Show};
use crate::surface_points::{self, Changed, OnEdge, Outline};
use crate::theme;

/// How near an edge a double-click adds a point, in screen points.
const EDGE_RADIUS: f32 = 9.0;
/// How much larger than the plan the magnifier shows.
const LARGER: f32 = 5.0;
/// The magnifier's side, in screen points.
const SIZE: f32 = 180.0;
/// From the point to the magnifier's middle: the pointer and the point's
/// coordinates stay clear.
const AWAY: Vec2 = Vec2::new(115.0, 135.0);
/// Its lines through the point.
const LINES: egui::Color32 = egui::Color32::from_rgb(0x4C, 0xFF, 0xB4);

const PERSPECTIVE_LOST: &str = "Le quad est devenu une forme libre : son image est posée droite, sans perspective (Ctrl+Z pour revenir)";

/// The surface and the place on its edge under the pointer: the selected
/// surface first, then the topmost one.
pub(super) fn edge_at(show: &Show, t: Transform, pointer: Pos2) -> Option<(usize, OnEdge)> {
    let selected = match show.focus {
        Focus::Surface(i) => Some(i),
        _ => None,
    };
    let on = |index: usize| {
        let surface = show.surfaces.get(index).filter(|_| surface_visible(show, index) && show.can_edit_on_plan(PlanItem::Surface(index)))?;
        surface_points::nearest_edge(surface, t.to_stage(pointer), EDGE_RADIUS / t.zoom).map(|place| (index, place))
    };
    selected.and_then(on).or_else(|| (0..show.surfaces.len()).rev().find_map(on))
}

/// Adds a point on the edge under the pointer; the point, for the arrow
/// keys.
pub(super) fn add_at(ctx: &egui::Context, show: &mut Show, t: Transform, pointer: Pos2) -> Option<Grab> {
    let (index, place) = edge_at(show, t, pointer)?;
    let changed = surface_points::add(show.surfaces.get_mut(index)?, place);
    say(ctx, changed);
    show.focus = Focus::Surface(index);
    Some(match place.outline {
        Outline::Shape => Grab::Corner(index, place.index),
        Outline::Cutout(c) => Grab::Cutout(index, c, place.index),
    })
}

/// Takes out the point `grab`, if it belongs to the selected surface (its
/// points are seen) and at least three stay. Returns whether it did.
pub(super) fn remove(ctx: &egui::Context, show: &mut Show, grab: Grab) -> bool {
    let (index, outline, point) = match grab {
        Grab::Corner(s, p) => (s, Outline::Shape, p),
        Grab::Cutout(s, c, p) => (s, Outline::Cutout(c), p),
        Grab::Warp(..) => return false,
    };
    if show.focus != Focus::Surface(index) || !show.can_edit_on_plan(PlanItem::Surface(index)) {
        return false;
    }
    let Some(surface) = show.surfaces.get_mut(index).filter(|s| surface_points::removable(s, outline, point)) else { return false };
    let changed = surface_points::remove(surface, outline, point);
    say(ctx, changed);
    true
}

fn say(ctx: &egui::Context, changed: Changed) {
    if changed.perspective_lost {
        crate::files::notify(ctx, PERSPECTIVE_LOST.to_owned(), false);
    }
}

/// Where a double-click would add a point: a small ring on the edge.
pub(super) fn draw_edge(painter: &Painter, t: Transform, place: OnEdge) {
    let at = t.to_screen(place.at);
    painter.circle(at, 4.5, theme::BG_PANEL, Stroke::new(1.5, theme::ACCENT));
}

/// Where the magnifier goes for a point at `at` (screen): beside it, on
/// the side where there is room, always inside `rect`.
fn place(rect: Rect, at: Pos2) -> Rect {
    let half = Vec2::splat(SIZE / 2.0);
    let x = if at.x + AWAY.x + half.x <= rect.right() { at.x + AWAY.x } else { at.x - AWAY.x };
    let y = if at.y - AWAY.y - half.y >= rect.top() { at.y - AWAY.y } else { at.y + AWAY.y };
    let room = rect.shrink2(half.min(rect.size() / 2.0));
    Rect::from_center_size(Pos2::new(x, y).clamp(room.min, room.max), half * 2.0)
}

/// The magnifier: the surfaces and the outputs' frames around the point
/// `at` (stage), larger, with a cross on the point.
pub(super) fn magnifier(painter: &Painter, rect: Rect, scene: &Scene<'_>, at: Pos2, selected: Option<usize>) {
    let glass = place(rect, scene.t.to_screen(at));
    let zoom = scene.t.zoom * LARGER;
    let t = Transform { origin: glass.center() - at.to_vec2() * zoom, zoom };
    let inside = painter.with_clip_rect(glass.intersect(painter.clip_rect()));
    inside.rect_filled(glass, CornerRadius::ZERO, theme::BG_CANVAS);
    crate::surface_draw::draw_surfaces(&inside, &Scene { t, ..*scene }, selected, false);
    crate::outputs::draw_frames(&inside, scene.show, t);
    let line = Stroke::new(1.0, LINES);
    inside.hline(glass.x_range(), glass.center().y, line);
    inside.vline(glass.center().x, glass.y_range(), line);
    painter.rect_stroke(glass, CornerRadius::ZERO, Stroke::new(2.0, egui::Color32::WHITE), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Mode;
    use crate::surfaces::{Shape, Surface};

    const T: Transform = Transform { origin: Pos2::ZERO, zoom: 100.0 };

    fn show() -> Show {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        let quad = |x: f32| Shape::Quad([Pos2::new(x, 1.0), Pos2::new(x + 2.0, 1.0), Pos2::new(x + 2.0, 3.0), Pos2::new(x, 3.0)]);
        show.add_surface(Surface::new("A", quad(1.0)));
        show.add_surface(Surface::new("B", quad(5.0)));
        show.tab = crate::model::Tab::Surfaces;
        show.focus = Focus::Fixtures;
        show
    }

    #[test]
    fn a_point_is_added_then_taken_out() {
        let (ctx, mut show) = (egui::Context::default(), show());
        // Just outside the edge: the first click deselected the surface.
        let grab = add_at(&ctx, &mut show, T, Pos2::new(200.0, 94.0));
        assert_eq!((grab, show.focus), (Some(Grab::Corner(0, 1)), Focus::Surface(0)));
        assert!(remove(&ctx, &mut show, Grab::Corner(0, 1)));
        assert_eq!(show.surfaces[0].shape.handles().len(), 4);
    }

    #[test]
    fn nothing_changes_in_live_nor_on_a_locked_surface_nor_far_from_an_edge() {
        let (ctx, mut show) = (egui::Context::default(), show());
        assert_eq!(add_at(&ctx, &mut show, T, Pos2::new(200.0, 200.0)), None);
        show.focus = Focus::Surface(0);
        show.surfaces[0].locked = true;
        assert_eq!(add_at(&ctx, &mut show, T, Pos2::new(200.0, 100.0)), None);
        assert!(!remove(&ctx, &mut show, Grab::Corner(0, 0)));
        show.surfaces[0].locked = false;
        show.mode = Mode::Live;
        assert_eq!(add_at(&ctx, &mut show, T, Pos2::new(200.0, 100.0)), None);
        assert!(!remove(&ctx, &mut show, Grab::Corner(0, 0)));
    }

    #[test]
    fn only_a_point_of_the_selected_surface_is_taken_out() {
        let (ctx, mut show) = (egui::Context::default(), show());
        show.focus = Focus::Surface(1);
        assert!(!remove(&ctx, &mut show, Grab::Corner(0, 0)), "its points are not shown: the menu opens");
    }

    #[test]
    fn the_magnifier_stays_in_the_plan_and_off_the_point() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0));
        for x in [0.0, 300.0, 895.0] {
            for y in [0.0, 250.0, 598.0] {
                let glass = place(rect, Pos2::new(x, y));
                assert!(rect.contains_rect(glass), "{x} {y}: {glass:?}");
                assert!(!glass.contains(Pos2::new(x, y)), "{x} {y}: {glass:?}");
            }
        }
    }

    /// The plan, frame by frame, without any window.
    struct Plan {
        ctx: egui::Context,
        show: Show,
        state: super::super::CanvasState,
        time: f64,
    }

    impl Plan {
        fn new() -> Self {
            let mut plan = Self { ctx: egui::Context::default(), show: show(), state: super::super::CanvasState::default(), time: 0.0 };
            plan.frame(Vec::new());
            plan
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 0.03;
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
            let input = egui::RawInput { time: Some(self.time), events, screen_rect: Some(screen), ..Default::default() };
            let layers = crate::layers::Layers::default();
            self.ctx.run_ui(input, |ui| super::super::canvas(ui, &mut self.show, &mut self.state, &layers)).textures_delta.clear();
        }

        fn at(&self, p: Pos2) -> Pos2 {
            self.state.transform.unwrap().to_screen(p)
        }

        fn press(&mut self, at: Pos2, button: egui::PointerButton, pressed: bool) {
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE }]);
        }

        fn click(&mut self, at: Pos2, button: egui::PointerButton) {
            self.press(at, button, true);
            self.press(at, button, false);
        }

        fn points(&self) -> Vec<Pos2> {
            self.show.surfaces[0].shape.handles()
        }
    }

    #[test]
    fn a_double_click_on_the_edge_then_a_right_click_on_the_point() {
        use egui::PointerButton::{Primary, Secondary};
        let mut plan = Plan::new();
        let edge = plan.at(Pos2::new(1.7, 1.0));
        plan.click(edge, Primary);
        assert_eq!(plan.points().len(), 4, "one click adds nothing");
        plan.click(edge, Primary);
        assert_eq!(plan.points().len(), 5);
        assert!(plan.points()[1].distance(Pos2::new(1.7, 1.0)) < 0.02);
        plan.time += 1.0;
        plan.click(edge, Secondary);
        assert_eq!(plan.points().len(), 4);
        // Again where nothing is left to take out: the menu, no change.
        plan.time += 1.0;
        plan.click(edge, Secondary);
        assert_eq!(plan.points().len(), 4);
    }

    #[test]
    fn a_double_click_inside_adds_nothing() {
        let mut plan = Plan::new();
        let inside = plan.at(Pos2::new(2.0, 2.0));
        plan.click(inside, egui::PointerButton::Primary);
        plan.click(inside, egui::PointerButton::Primary);
        assert_eq!(plan.points().len(), 4);
    }

    #[test]
    fn the_point_being_dragged_or_nudged_is_said_to_the_outputs() {
        let mut plan = Plan::new();
        let corner = plan.at(Pos2::new(1.0, 1.0));
        plan.press(corner, egui::PointerButton::Primary, true);
        plan.frame(vec![egui::Event::PointerMoved(corner - Vec2::new(30.0, 41.0))]);
        assert_eq!(plan.show.aids.placing, Some(plan.points()[0]));
        plan.press(corner - Vec2::new(30.0, 41.0), egui::PointerButton::Primary, false);
        plan.frame(Vec::new());
        assert_eq!(plan.show.aids.placing, None);
        let key = |pressed| egui::Event::Key { key: egui::Key::ArrowLeft, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        plan.frame(vec![key(true)]);
        assert_eq!(plan.show.aids.placing, Some(plan.points()[0]));
        plan.time += 2.0;
        plan.frame(vec![key(false)]);
        assert_eq!(plan.show.aids.placing, None, "only for a moment");
    }
}
