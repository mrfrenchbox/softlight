//! The canvas: one plan for placing, selecting and watching everything.
//! Wheel zooms around the cursor, middle button (or Space + drag) pans.
//! Click selects a fixture or a surface, Shift adds, drag on empty space
//! draws a lasso. In Edit mode, drag a fixture or a surface to move it, and
//! drag the round handles of the selected surface to warp it. Drop a
//! library entry on a surface to show it there. Right-click opens actions.

use egui::{Align2, CornerRadius, Pos2, Rect, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::canvas_draw::{self, Highlight, Scene, Transform};
use crate::layers::Layers;
use crate::model::{Focus, Mode, STAGE_SIZE, Show};
use crate::sidebar::MediaDrag;
use crate::surface_draw;
use crate::surfaces::Content;
use crate::theme;
use crate::widgets::icon_button;

/// Hit distance around a fixture, in screen points.
const HIT_MARGIN: f32 = 4.0;
/// How long "Localiser" flashes an element, in seconds.
const LOCATE_SECONDS: f64 = 2.5;
/// Zoom limits, in screen points per metre.
const MIN_ZOOM: f32 = 10.0;
const MAX_ZOOM: f32 = 200.0;
/// Zoom change per scrolled point.
const ZOOM_PER_SCROLL: f32 = 0.0015;

/// What a primary-button drag is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    Lasso(Pos2, Pos2),
    Fixtures,
    Surface(usize),
    Handle(usize, usize),
}

/// What is under the pointer, by priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    Handle(usize, usize),
    Fixture(usize),
    Surface(usize),
    Nothing,
}

#[derive(Debug, Default)]
pub struct CanvasState {
    transform: Option<Transform>,
    drag: Option<Drag>,
    locate: Option<(usize, f64)>,
    context_target: Option<Hit>,
}

impl CanvasState {
    /// Re-fits the stage in the view on the next frame.
    pub fn reset_view(&mut self) {
        self.transform = None;
    }
}

pub fn canvas(ui: &mut Ui, show: &mut Show, state: &mut CanvasState, layers: &Layers) {
    let rect = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(rect, Sense::click_and_drag());
    let time = ui.input(|i| i.time);
    let mut t = *state.transform.get_or_insert_with(|| fit(rect));
    navigate(ui, &response, &mut t);
    state.transform = Some(t);

    let hit = response
        .hover_pos()
        .map_or(Hit::Nothing, |p| hit_test(show, t, p));
    interact(ui, &response, show, state, hit, t);
    drop_media(&response, show, t);
    context_menu(&response, show, state, hit, time);

    let painter = ui.painter_at(rect);
    let scene = Scene {
        show,
        layers,
        t,
        time,
    };
    canvas_draw::draw_background(&painter, rect, &scene);
    let selected_surface = match show.focus {
        Focus::Surface(i) => Some(i),
        _ => None,
    };
    surface_draw::draw_surfaces(&painter, &scene, selected_surface, show.mode == Mode::Edit);
    for index in 0..show.elements.len() {
        if !show.groups[show.elements[index].group].visible {
            continue;
        }
        let hl = Highlight {
            selected: show.focus == Focus::Fixtures && show.selection.contains(&index),
            hovered: hit == Hit::Fixture(index),
            locating: state
                .locate
                .is_some_and(|(i, until)| i == index && time < until),
        };
        canvas_draw::draw_element(&painter, &scene, index, hl);
    }
    if let Some(Drag::Lasso(from, to)) = state.drag {
        canvas_draw::draw_lasso(&painter, from, to);
    }
    if state.drag.is_none() {
        hover_tooltip(&response, show, hit);
    }
    toolbar(ui, rect, show, state, t);
}

/// Places the whole stage in the view with a margin.
fn fit(rect: Rect) -> Transform {
    let margin = theme::UNIT * 6.0;
    let zoom = ((rect.width() - margin * 2.0) / STAGE_SIZE.x)
        .min((rect.height() - margin * 2.0) / STAGE_SIZE.y);
    let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    Transform {
        origin: rect.center() - STAGE_SIZE * zoom / 2.0,
        zoom,
    }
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

fn hit_test(show: &Show, t: Transform, pointer: Pos2) -> Hit {
    if let Focus::Surface(index) = show.focus
        && show.mode == Mode::Edit
        && let Some(surface) = show.surfaces.get(index).filter(|s| s.visible && !s.locked)
        && let Some(handle) = surface_draw::handle_at(surface, t, pointer)
    {
        return Hit::Handle(index, handle);
    }
    // Topmost fixture first: elements later in the list are drawn on top.
    let fixture = (0..show.elements.len()).rev().find(|i| {
        let e = &show.elements[*i];
        show.groups[e.group].visible
            && canvas_draw::element_rect(e, t)
                .expand(HIT_MARGIN)
                .contains(pointer)
    });
    if let Some(index) = fixture {
        return Hit::Fixture(index);
    }
    surface_draw::surface_at(&show.surfaces, t.to_stage(pointer)).map_or(Hit::Nothing, Hit::Surface)
}

fn interact(
    ui: &Ui,
    response: &egui::Response,
    show: &mut Show,
    state: &mut CanvasState,
    hit: Hit,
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
        && let Hit::Fixture(index) = hit
    {
        show.select_group(show.elements[index].group);
        return;
    }
    if response.clicked() {
        click(show, hit, additive);
    }
    if response.drag_started_by(egui::PointerButton::Primary) {
        state.drag = start_drag(response, show, hit, additive);
    }
    if response.dragged_by(egui::PointerButton::Primary) {
        continue_drag(response, show, state, t);
    }
    if response.drag_stopped() {
        if let Some(Drag::Lasso(from, to)) = state.drag {
            lasso_select(show, t, Rect::from_two_pos(from, to), additive);
        }
        state.drag = None;
    }
}

fn click(show: &mut Show, hit: Hit, additive: bool) {
    match hit {
        Hit::Fixture(index) => {
            if !additive || show.focus != Focus::Fixtures {
                show.selection.clear();
            }
            if !show.selection.remove(&index) {
                show.selection.insert(index);
            }
            show.focus = Focus::Fixtures;
        }
        Hit::Surface(index) | Hit::Handle(index, _) => show.focus = Focus::Surface(index),
        Hit::Nothing if !additive => {
            show.selection.clear();
            show.focus = Focus::Fixtures;
        }
        Hit::Nothing => {}
    }
}

fn start_drag(
    response: &egui::Response,
    show: &mut Show,
    hit: Hit,
    additive: bool,
) -> Option<Drag> {
    let editing = show.mode == Mode::Edit;
    match hit {
        Hit::Handle(surface, handle) => Some(Drag::Handle(surface, handle)),
        Hit::Fixture(index) if editing && !show.groups[show.elements[index].group].locked => {
            if !show.selection.contains(&index) || show.focus != Focus::Fixtures {
                show.selection = std::iter::once(index).collect();
            }
            show.focus = Focus::Fixtures;
            Some(Drag::Fixtures)
        }
        Hit::Surface(index) => {
            show.focus = Focus::Surface(index);
            (editing && !show.surfaces[index].locked).then_some(Drag::Surface(index))
        }
        Hit::Fixture(_) => None,
        Hit::Nothing => {
            if !additive {
                show.selection.clear();
            }
            show.focus = Focus::Fixtures;
            response.interact_pointer_pos().map(|p| Drag::Lasso(p, p))
        }
    }
}

fn continue_drag(
    response: &egui::Response,
    show: &mut Show,
    state: &mut CanvasState,
    t: Transform,
) {
    let delta = response.drag_delta() / t.zoom;
    match state.drag {
        Some(Drag::Fixtures) => {
            for index in show.selection.clone() {
                if let Some(e) = show.elements.get_mut(index) {
                    e.pos += delta;
                }
            }
        }
        Some(Drag::Surface(index)) => {
            if let Some(s) = show.surfaces.get_mut(index) {
                s.shape.translate(delta);
            }
        }
        Some(Drag::Handle(index, handle)) => {
            if let (Some(s), Some(p)) = (
                show.surfaces.get_mut(index),
                response.interact_pointer_pos(),
            ) {
                s.shape.set_handle(handle, t.to_stage(p));
            }
        }
        Some(Drag::Lasso(from, _)) => {
            if let Some(to) = response.interact_pointer_pos() {
                state.drag = Some(Drag::Lasso(from, to));
            }
        }
        None => {}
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
    show.focus = Focus::Fixtures;
}

/// A library entry dropped on a surface becomes what the surface shows.
fn drop_media(response: &egui::Response, show: &mut Show, t: Transform) {
    let Some(pointer) = response.hover_pos() else {
        return;
    };
    let Some(payload) = response.dnd_release_payload::<MediaDrag>() else {
        return;
    };
    let Some(index) = surface_draw::surface_at(&show.surfaces, t.to_stage(pointer)) else {
        return;
    };
    if !show.is_effect(payload.0) {
        show.surfaces[index].content = Content::Media(payload.0);
        show.surfaces[index].mask = false;
        show.focus = Focus::Surface(index);
    }
}

fn context_menu(
    response: &egui::Response,
    show: &mut Show,
    state: &mut CanvasState,
    hit: Hit,
    time: f64,
) {
    if response.secondary_clicked() {
        state.context_target = Some(hit);
        match hit {
            Hit::Fixture(index) if !show.selection.contains(&index) => {
                show.selection = std::iter::once(index).collect();
                show.focus = Focus::Fixtures;
            }
            Hit::Surface(index) | Hit::Handle(index, _) => show.focus = Focus::Surface(index),
            _ => {}
        }
    }
    response.context_menu(|ui| match state.context_target {
        Some(Hit::Fixture(index)) => fixture_menu(ui, show, state, index, time),
        Some(Hit::Surface(index) | Hit::Handle(index, _)) => {
            crate::inspector::surface_actions(ui, show, index)
        }
        _ => canvas_menu(ui, show, state),
    });
}

fn fixture_menu(ui: &mut Ui, show: &mut Show, state: &mut CanvasState, index: usize, time: f64) {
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

fn canvas_menu(ui: &mut Ui, show: &mut Show, state: &mut CanvasState) {
    for (kind, glyph, label) in [
        ("quad", icon::SQUARE, "Ajouter un quad"),
        ("triangle", icon::TRIANGLE, "Ajouter un triangle"),
        ("cercle", icon::CIRCLE, "Ajouter un cercle"),
    ] {
        if ui.button(format!("{glyph}  {label}")).clicked() {
            crate::surfaces::add_surface(show, kind);
            ui.close();
        }
    }
    if ui
        .button(format!(
            "{}  Importer des formes SVG…",
            icon::FILE_ARROW_DOWN
        ))
        .clicked()
    {
        crate::svg::import_with_dialog(show);
        ui.close();
    }
    ui.separator();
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
        show.focus = Focus::Fixtures;
        ui.close();
    }
}

fn hover_tooltip(response: &egui::Response, show: &Show, hit: Hit) {
    match hit {
        Hit::Fixture(index) => {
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
        Hit::Handle(..) => response.show_tooltip_text("Glisser pour déformer la surface"),
        Hit::Surface(index) => {
            let s = &show.surfaces[index];
            response.show_tooltip_text(format!(
                "{} · {}\nGlisser : déplacer · Clic : régler · Déposer un média ici",
                s.name,
                s.shape.kind_label()
            ));
        }
        Hit::Nothing => {}
    }
}

fn toolbar(ui: &mut Ui, rect: Rect, show: &mut Show, state: &mut CanvasState, t: Transform) {
    let bar = Rect::from_min_size(
        rect.left_top() + Vec2::splat(theme::UNIT),
        Vec2::new(260.0, 34.0),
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
            ui.separator();
            for (kind, glyph, tip) in [
                ("quad", icon::SQUARE, "Ajouter un quad (Q)"),
                ("triangle", icon::TRIANGLE, "Ajouter un triangle"),
                ("cercle", icon::CIRCLE, "Ajouter un cercle"),
            ] {
                if icon_button(ui, glyph, tip, false).clicked() {
                    crate::surfaces::add_surface(show, kind);
                }
            }
            if icon_button(ui, icon::FILE_ARROW_DOWN, "Importer des formes SVG", false).clicked() {
                crate::svg::import_with_dialog(show);
            }
        });
    ui.painter().text(
        rect.right_bottom() - Vec2::splat(theme::UNIT),
        Align2::RIGHT_BOTTOM,
        "Glisser : lasso ou déplacer · Poignées rondes : déformer · Clic droit : actions",
        theme::small_font(),
        theme::TEXT_FAINT,
    );
}
