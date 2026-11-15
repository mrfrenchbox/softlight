//! The plan: the stage seen from above, one dot per fixture showing the
//! colour and intensity it is given. Click to select (Ctrl, Shift for
//! several), drag a frame around fixtures, drag selected fixtures to move
//! them, wheel to zoom, middle button (or right button) to slide the view.

use egui::{Color32, Modifiers, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use sl_show::{Attribute, Command, Fixture, FixtureId, Position, Show};

use super::UiState;
use crate::session::Session;
use crate::theme;

/// Default zoom, in screen points per metre.
const DEFAULT_ZOOM: f32 = 60.0;
const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 8.0..=400.0;
const FIXTURE_RADIUS: f32 = 13.0;
/// Warm white for fixtures without colour mixing.
const WARM_WHITE: [f32; 3] = [1.0, 0.9, 0.75];

#[derive(Debug, Clone)]
pub struct PlanView {
    /// Shift of the stage's centre from the middle of the view, in points.
    offset: Vec2,
    zoom: f32,
    drag: Option<Drag>,
}

impl Default for PlanView {
    fn default() -> Self {
        Self { offset: Vec2::ZERO, zoom: DEFAULT_ZOOM, drag: None }
    }
}

impl PlanView {
    /// Back to the stage's centre at the default zoom.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    /// Moving the selected fixtures; `last` is the previous pointer place.
    Move { last: Position },
    /// Drawing a selection frame from this corner.
    Frame { from: Pos2 },
}

/// Converts between stage metres and screen points.
#[derive(Debug, Clone, Copy)]
struct Mapping {
    centre: Pos2,
    zoom: f32,
}

impl Mapping {
    fn screen(self, p: Position) -> Pos2 {
        self.centre + vec2(p.x, -p.y) * self.zoom
    }

    fn stage(self, s: Pos2) -> Position {
        let v = (s - self.centre) / self.zoom;
        Position { x: v.x, y: -v.y }
    }
}

pub fn plan(ui: &mut Ui, session: &mut Session, state: &mut UiState, blackout: bool) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = response.rect;
    zoom_and_slide(ui, &response, &mut state.plan);
    let map = Mapping { centre: rect.center() + state.plan.offset, zoom: state.plan.zoom };
    draw_grid(&painter, rect, map);
    let show = &session.show;
    for fixture in &show.patch().fixtures {
        draw_fixture(&painter, map, show, fixture, state.selection.contains(&fixture.id), blackout);
    }
    if show.patch().fixtures.is_empty() {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Les projecteurs ajoutés au patch apparaissent ici.", theme::body_font(), theme::TEXT_FAINT);
    }
    let modifiers = ui.input(|i| i.modifiers);
    let pointer = response.interact_pointer_pos().or_else(|| response.hover_pos());
    let hit = pointer.and_then(|p| fixture_at(show, map, p));
    if response.clicked() {
        match hit {
            Some(id) => state.click(id, modifiers),
            None if !modifiers.command && !modifiers.shift => state.selection.clear(),
            None => {}
        }
    }
    drag(&response, &painter, map, session, state, hit, modifiers);
}

fn zoom_and_slide(ui: &Ui, response: &egui::Response, view: &mut PlanView) {
    if response.dragged_by(PointerButton::Middle) || response.dragged_by(PointerButton::Secondary) {
        view.offset += response.drag_delta();
    }
    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
    if let (true, Some(pointer)) = (scroll != 0.0, response.hover_pos()) {
        let old = view.zoom;
        view.zoom = (old * (scroll / 400.0).exp()).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        // The point under the pointer stays under it.
        let from_centre = pointer - response.rect.center() - view.offset;
        view.offset -= from_centre * (view.zoom / old - 1.0);
    }
}

fn drag(response: &egui::Response, painter: &egui::Painter, map: Mapping, session: &mut Session, state: &mut UiState, hit: Option<FixtureId>, modifiers: Modifiers) {
    let Some(pointer) = response.interact_pointer_pos() else { return };
    if response.drag_started_by(PointerButton::Primary) {
        state.plan.drag = Some(match hit {
            Some(id) => {
                if !state.selection.contains(&id) {
                    state.click(id, modifiers);
                }
                Drag::Move { last: map.stage(pointer) }
            }
            None => Drag::Frame { from: pointer },
        });
    }
    match state.plan.drag {
        Some(Drag::Move { last }) if response.dragged_by(PointerButton::Primary) => {
            let now = map.stage(pointer);
            let (dx, dy) = (now.x - last.x, now.y - last.y);
            if dx == 0.0 && dy == 0.0 {
                // Held still: nothing moved, no undo step.
                return;
            }
            let moves = state
                .selection
                .iter()
                .filter_map(|id| session.show.patch().fixture(*id))
                .map(|f| Command::Move(f.id, Position { x: f.position.x + dx, y: f.position.y + dy }))
                .collect();
            super::apply(&mut session.show, Command::Batch(moves), &mut state.message);
            state.plan.drag = Some(Drag::Move { last: now });
        }
        Some(Drag::Frame { from }) => {
            let frame = Rect::from_two_pos(from, pointer);
            painter.rect(frame, 2.0, theme::ACCENT_SOFT, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
            if response.drag_stopped() {
                let inside = session.show.patch().fixtures.iter().filter(|f| frame.contains(map.screen(f.position))).map(|f| f.id);
                if !modifiers.command && !modifiers.shift {
                    state.selection.clear();
                }
                for id in inside {
                    if !state.selection.contains(&id) {
                        state.selection.push(id);
                    }
                }
            }
        }
        _ => {}
    }
    if response.drag_stopped() {
        state.plan.drag = None;
    }
}

fn fixture_at(show: &Show, map: Mapping, pointer: Pos2) -> Option<FixtureId> {
    // The last drawn is on top.
    show.patch().fixtures.iter().rev().find(|f| map.screen(f.position).distance(pointer) <= FIXTURE_RADIUS + 2.0).map(|f| f.id)
}

fn draw_grid(painter: &egui::Painter, rect: Rect, map: Mapping) {
    painter.rect_filled(rect, 0.0, theme::BG_CANVAS);
    // One line per metre, or every 5 m when zoomed out.
    let step = if map.zoom < 20.0 { 5.0 } else { 1.0 };
    let top_left = map.stage(rect.left_top());
    let bottom_right = map.stage(rect.right_bottom());
    let line = Stroke::new(1.0, theme::BG_CARD);
    let mut x = (top_left.x / step).floor() * step;
    while x <= bottom_right.x {
        let sx = map.screen(Position { x, y: 0.0 }).x;
        painter.line_segment([pos2(sx, rect.top()), pos2(sx, rect.bottom())], line);
        x += step;
    }
    let mut y = (bottom_right.y / step).floor() * step;
    while y <= top_left.y {
        let sy = map.screen(Position { x: 0.0, y }).y;
        painter.line_segment([pos2(rect.left(), sy), pos2(rect.right(), sy)], line);
        y += step;
    }
    let centre = map.screen(Position::default());
    let axis = Stroke::new(1.0, theme::BORDER);
    painter.line_segment([pos2(centre.x, rect.top()), pos2(centre.x, rect.bottom())], axis);
    painter.line_segment([pos2(rect.left(), centre.y), pos2(rect.right(), centre.y)], axis);
    painter.text(pos2(rect.center().x, rect.bottom() - theme::UNIT), egui::Align2::CENTER_BOTTOM, "public", theme::small_font(), theme::TEXT_FAINT);
}

fn draw_fixture(painter: &egui::Painter, map: Mapping, show: &Show, fixture: &Fixture, selected: bool, blackout: bool) {
    let at = map.screen(fixture.position);
    let fill = light(show, fixture, blackout);
    let stroke = if selected { Stroke::new(2.5, theme::ACCENT) } else { Stroke::new(1.0, theme::BORDER) };
    painter.circle(at, FIXTURE_RADIUS, fill, stroke);
    let label = if selected { theme::TEXT } else { theme::TEXT_MUTED };
    painter.text(at + vec2(0.0, FIXTURE_RADIUS + 2.0), egui::Align2::CENTER_TOP, fixture.id.0.to_string(), theme::small_font(), label);
}

/// The colour a fixture gives out, as far as its attributes tell: mixed
/// colour (or warm white), times its dimmer and the master.
fn light(show: &Show, fixture: &Fixture, blackout: bool) -> Color32 {
    let Ok(mode) = show.patch().mode_of(fixture) else { return theme::BG_CARD };
    let value = |a: Attribute| mode.channel(&a).map(|c| show.values().get(fixture.id, &a).unwrap_or_else(|| c.home.unit()));
    let white = value(Attribute::White).unwrap_or(0.0);
    let colour = match (value(Attribute::Red), value(Attribute::Green), value(Attribute::Blue)) {
        (Some(r), Some(g), Some(b)) => [r + white, g + white, b + white],
        _ => WARM_WHITE,
    };
    let master = if blackout { 0.0 } else { show.master() };
    let level = value(Attribute::Dimmer).unwrap_or(1.0) * master;
    let byte = |c: f32| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..=255
        let b = ((c * level).clamp(0.0, 1.0) * 255.0).round() as u8;
        b
    };
    Color32::from_rgb(byte(colour[0]), byte(colour[1]), byte(colour[2]))
}
