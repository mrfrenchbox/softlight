//! The canvas: one plan for selecting, placing and watching every element.
//! Wheel zooms around the cursor, middle button (or Space + drag) pans,
//! click selects, Shift adds, drag on empty space draws a lasso, drag on a
//! selected element moves it (Edit mode only), right-click opens actions.

use egui::{Align2, CornerRadius, Pos2, Rect, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::canvas_draw::{self, Highlight, Transform};
use crate::model::{Mode, STAGE_SIZE, Show};
use crate::theme;
use crate::widgets::icon_button;

/// Hit distance around an element, in screen points.
const HIT_MARGIN: f32 = 4.0;
/// How long "Localiser" flashes an element, in seconds.
const LOCATE_SECONDS: f64 = 2.5;
/// Zoom limits, in screen points per metre.
const MIN_ZOOM: f32 = 10.0;
const MAX_ZOOM: f32 = 200.0;
/// Zoom change per scrolled point.
const ZOOM_PER_SCROLL: f32 = 0.0015;

#[derive(Debug, Default)]
pub struct CanvasState {
    transform: Option<Transform>,
    lasso: Option<(Pos2, Pos2)>,
    moving: bool,
    locate: Option<(usize, f64)>,
    context_target: Option<usize>,
}

impl CanvasState {
    /// Re-fits the stage in the view on the next frame.
    pub fn reset_view(&mut self) {
        self.transform = None;
    }
}

pub fn canvas(ui: &mut Ui, show: &mut Show, state: &mut CanvasState) {
    let rect = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(rect, Sense::click_and_drag());
    let time = ui.input(|i| i.time);
    let mut t = *state.transform.get_or_insert_with(|| fit(rect));
    navigate(ui, &response, &mut t);
    state.transform = Some(t);

    let hovered = response.hover_pos().and_then(|p| hit_test(show, t, p));
    select_and_move(ui, &response, show, state, hovered, t);
    context_menu(&response, show, state, hovered, time);

    let painter = ui.painter_at(rect);
    canvas_draw::draw_background(&painter, rect, t);
    for index in 0..show.elements.len() {
        if !show.groups[show.elements[index].group].visible {
            continue;
        }
        let hl = Highlight {
            selected: show.selection.contains(&index),
            hovered: hovered == Some(index),
            locating: state
                .locate
                .is_some_and(|(i, until)| i == index && time < until),
        };
        canvas_draw::draw_element(&painter, show, index, t, time, hl);
    }
    if let Some((from, to)) = state.lasso {
        canvas_draw::draw_lasso(&painter, from, to);
    }
    if let Some(index) = hovered.filter(|_| !state.moving && state.lasso.is_none()) {
        element_tooltip(&response, show, index);
    }
    toolbar(ui, rect, state, t);
}

/// Places the whole stage in the view with a margin.
fn fit(rect: Rect) -> Transform {
    let margin = theme::UNIT * 6.0;
    let zoom = ((rect.width() - margin * 2.0) / STAGE_SIZE.x)
        .min((rect.height() - margin * 2.0) / STAGE_SIZE.y);
    let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    let origin = rect.center() - STAGE_SIZE * zoom / 2.0;
    Transform { origin, zoom }
}

fn navigate(ui: &Ui, response: &egui::Response, t: &mut Transform) {
    let (scroll, middle, space, delta) = ui.input(|i| {
        (
            i.smooth_scroll_delta.y,
            i.pointer.middle_down(),
            i.key_down(egui::Key::Space),
            i.pointer.delta(),
        )
    });
    if let Some(pointer) = response.hover_pos()
        && scroll.abs() > 0.0
    {
        let before = t.to_stage(pointer);
        t.zoom = (t.zoom * (scroll * ZOOM_PER_SCROLL).exp()).clamp(MIN_ZOOM, MAX_ZOOM);
        t.origin = pointer - before.to_vec2() * t.zoom;
    }
    if response.hovered() && (middle || (space && response.dragged())) {
        t.origin += delta;
    }
}

fn hit_test(show: &Show, t: Transform, pointer: Pos2) -> Option<usize> {
    // Topmost first: elements later in the list are drawn on top.
    (0..show.elements.len()).rev().find(|i| {
        let e = &show.elements[*i];
        show.groups[e.group].visible
            && canvas_draw::element_rect(e, t)
                .expand(HIT_MARGIN)
                .contains(pointer)
    })
}

fn select_and_move(
    ui: &Ui,
    response: &egui::Response,
    show: &mut Show,
    state: &mut CanvasState,
    hovered: Option<usize>,
    t: Transform,
) {
    let (additive, space) = ui.input(|i| {
        (
            i.modifiers.shift || i.modifiers.command,
            i.key_down(egui::Key::Space),
        )
    });
    if space {
        return;
    }
    if response.double_clicked()
        && let Some(index) = hovered
    {
        show.select_group(show.elements[index].group);
        return;
    }
    if response.clicked() {
        click_select(show, hovered, additive);
    }
    if response.drag_started_by(egui::PointerButton::Primary) {
        start_drag(response, show, state, hovered, additive);
    }
    if response.dragged_by(egui::PointerButton::Primary) {
        if state.moving {
            move_selection(show, response.drag_delta() / t.zoom);
        } else if let (Some((from, _)), Some(to)) = (state.lasso, response.interact_pointer_pos()) {
            state.lasso = Some((from, to));
        }
    }
    if response.drag_stopped() {
        if let Some((from, to)) = state.lasso.take() {
            lasso_select(show, t, Rect::from_two_pos(from, to), additive);
        }
        state.moving = false;
    }
}

fn click_select(show: &mut Show, hovered: Option<usize>, additive: bool) {
    match hovered {
        Some(index) if additive => {
            if !show.selection.remove(&index) {
                show.selection.insert(index);
            }
        }
        Some(index) => show.selection = std::iter::once(index).collect(),
        None if !additive => show.selection.clear(),
        None => {}
    }
}

fn start_drag(
    response: &egui::Response,
    show: &mut Show,
    state: &mut CanvasState,
    hovered: Option<usize>,
    additive: bool,
) {
    match hovered {
        Some(index)
            if show.mode == Mode::Edit && !show.groups[show.elements[index].group].locked =>
        {
            if !show.selection.contains(&index) {
                show.selection = std::iter::once(index).collect();
            }
            state.moving = true;
        }
        Some(_) => {}
        None => {
            if !additive {
                show.selection.clear();
            }
            state.lasso = response.interact_pointer_pos().map(|p| (p, p));
        }
    }
}

fn move_selection(show: &mut Show, delta: Vec2) {
    for index in show.selection.clone() {
        let Some(e) = show.elements.get_mut(index) else {
            continue;
        };
        if !show.groups[e.group].locked {
            e.pos += delta;
        }
    }
}

fn lasso_select(show: &mut Show, t: Transform, area: Rect, additive: bool) {
    if !additive {
        show.selection.clear();
    }
    for (index, e) in show.elements.iter().enumerate() {
        if show.groups[e.group].visible && area.intersects(canvas_draw::element_rect(e, t)) {
            show.selection.insert(index);
        }
    }
}

fn context_menu(
    response: &egui::Response,
    show: &mut Show,
    state: &mut CanvasState,
    hovered: Option<usize>,
    time: f64,
) {
    if response.secondary_clicked() {
        state.context_target = hovered;
        if let Some(index) = hovered
            && !show.selection.contains(&index)
        {
            show.selection = std::iter::once(index).collect();
        }
    }
    response.context_menu(|ui| match state.context_target {
        Some(index) => {
            let group = show.elements[index].group;
            if ui
                .button(format!("{}  Sélectionner tout le groupe", icon::SELECTION))
                .clicked()
            {
                show.select_group(group);
                ui.close();
            }
            if ui
                .button(format!("{}  Localiser (faire clignoter)", icon::CROSSHAIR))
                .clicked()
            {
                state.locate = Some((index, time + LOCATE_SECONDS));
                ui.close();
            }
            if ui
                .add_enabled(
                    show.selection_has_manual(),
                    egui::Button::new(format!("{}  Relâcher", icon::ARROWS_CLOCKWISE)),
                )
                .clicked()
            {
                show.release_selection();
                ui.close();
            }
        }
        None => {
            if ui
                .button(format!("{}  Recadrer la scène", icon::ARROWS_OUT_SIMPLE))
                .clicked()
            {
                state.reset_view();
                ui.close();
            }
            if ui
                .button(format!("{}  Tout sélectionner", icon::SELECTION))
                .clicked()
            {
                show.selection = (0..show.elements.len()).collect();
                ui.close();
            }
        }
    });
}

fn element_tooltip(response: &egui::Response, show: &Show, index: usize) {
    let e = &show.elements[index];
    response.show_tooltip_ui(|ui| {
        ui.label(RichText::new(&e.name).strong());
        ui.label(
            RichText::new(format!("{} · {}", show.groups[e.group].name, e.address))
                .small()
                .color(theme::TEXT_MUTED),
        );
        ui.label(
            RichText::new(format!("Sortie {:.0} %", show.output_level(e) * 100.0))
                .small()
                .color(theme::TEXT_MUTED),
        );
    });
}

fn toolbar(ui: &mut Ui, rect: Rect, state: &mut CanvasState, t: Transform) {
    let bar = Rect::from_min_size(
        rect.left_top() + Vec2::splat(theme::UNIT),
        Vec2::new(150.0, 34.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    egui::Frame::new()
        .fill(theme::BG_PANEL)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(4.0)
        .show(&mut child, |ui| {
            if icon_button(
                ui,
                icon::ARROWS_OUT_SIMPLE,
                "Recadrer la scène (Origine)",
                false,
            )
            .clicked()
            {
                state.reset_view();
            }
            ui.label(
                RichText::new(format!("{:.0} %", t.zoom / 40.0 * 100.0))
                    .small()
                    .color(theme::TEXT_MUTED),
            )
            .on_hover_text(
                "Molette : zoom · Molette enfoncée ou Espace + glisser : déplacer la vue",
            );
        });
    ui.painter().text(
        rect.right_bottom() - Vec2::splat(theme::UNIT),
        Align2::RIGHT_BOTTOM,
        "Glisser : lasso · Double-clic : groupe · Clic droit : actions",
        theme::small_font(),
        theme::TEXT_FAINT,
    );
}
