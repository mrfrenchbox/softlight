//! The canvas: one plan for placing, selecting and watching everything.
//! Wheel zooms around the cursor, middle button (or Space + drag) pans.
//! Click selects a fixture, a surface or an output frame; Shift adds; drag
//! on empty space draws a lasso. In Edit mode, drag to move, drag the round
//! handles of a surface to warp it, drag the square corners of an output
//! to resize its zone. Drop a media on a surface to play it there.

use egui::{Align2, CornerRadius, Pos2, Rect, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::canvas_draw::{self, Highlight, Scene, Transform};
use crate::canvas_grab::{self, Grab};
use crate::edit_rules::PlanItem;
use crate::layers::Layers;
use crate::model::{Focus, STAGE_SIZE, Show};
use crate::outputs;
use crate::sidebar::MediaDrag;
use crate::surface_draw;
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
    /// A corner, cut-out point or warp point being placed.
    Point(Grab),
    OutputCorner(usize, usize),
    Output(usize),
}

/// What is under the pointer, by priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    Handle(usize, usize),
    CutoutHandle(usize, usize, usize),
    WarpHandle(usize, usize),
    OutputCorner(usize, usize),
    Fixture(usize),
    Output(usize),
    Surface(usize),
    Nothing,
}

#[derive(Debug, Default)]
pub struct CanvasState {
    transform: Option<Transform>,
    drag: Option<Drag>,
    locate: Option<(usize, f64)>,
    context_target: Option<Hit>,
    /// A stage area to frame in the view on the next frame.
    zoom_to: Option<Rect>,
    /// The point last grabbed, which the arrow keys move.
    active: Option<Grab>,
    /// Snapping guides of the point being dragged.
    guides: Vec<[Pos2; 2]>,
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
    if let Some(area) = state.zoom_to.take() {
        state.transform = Some(frame_area(rect, area));
    }
    let mut t = *state.transform.get_or_insert_with(|| fit(rect));
    navigate(ui, &response, &mut t);
    state.transform = Some(t);
    show.aids.pointer = response.hover_pos().map(|p| t.to_stage(p));

    let hit = response
        .hover_pos()
        .map_or(Hit::Nothing, |p| hit_test(show, t, p));
    if show.aids.pen.is_some() {
        crate::pen::interact(ui, &response, show, t);
    } else {
        interact(ui, &response, show, state, (hit, t));
        drop_media(&response, show, t);
        context_menu(&response, show, state, (hit, time), layers);
        let focused = match show.focus {
            Focus::Surface(i) => Some(i),
            _ => None,
        };
        if state.active.is_some_and(|g| Some(g.surface()) != focused) {
            state.active = None;
        }
        canvas_grab::nudge(ui, show, state.active, focused, t);
    }

    let painter = ui.painter_at(rect);
    let scene = Scene {
        show: &*show,
        layers,
        t,
        time,
    };
    canvas_draw::draw_background(&painter, rect, t);
    let selected_surface = match show.focus {
        Focus::Surface(i) => Some(i),
        _ => None,
    };
    let selected_editable = selected_surface.is_some_and(|i| show.can_edit_on_plan(PlanItem::Surface(i)));
    surface_draw::draw_surfaces(&painter, &scene, selected_surface, selected_editable);
    outputs::draw_frames(&painter, show, t);
    if show.layout_editable() && show.aids.pen.is_none() {
        let hovered = if state.drag.is_some() { None } else { grab_of(hit) };
        canvas_grab::draw_hover(&painter, show, t, hovered, selected_surface);
    }
    if let Some(Drag::Point(grab)) = state.drag
        && let Some(at) = grab.position(show)
    {
        canvas_grab::draw_drag(&painter, t, at, &state.guides);
    }
    for index in 0..show.elements.len() {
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
    crate::pen::draw(&painter, show, t, rect);
    if state.drag.is_none() && show.aids.pen.is_none() {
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

/// Shows a stage area as large as possible in the view, with a margin.
fn frame_area(view: Rect, area: Rect) -> Transform {
    let margin = theme::UNIT * 8.0;
    let size = area.size().max(Vec2::splat(0.1));
    let zoom = ((view.width() - margin * 2.0) / size.x).min((view.height() - margin * 2.0) / size.y).clamp(MIN_ZOOM, MAX_ZOOM * 2.0);
    Transform { origin: view.center() - area.center().to_vec2() * zoom, zoom }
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
        && show.can_edit_on_plan(PlanItem::Surface(index))
        && crate::layers::surface_visible(show, index)
        && let Some(surface) = show.surfaces.get(index)
    {
        if let Some(handle) = surface_draw::handle_at(surface, t, pointer) {
            return Hit::Handle(index, handle);
        }
        if let Some((cutout, point)) = surface_draw::cutout_handle_at(surface, t, pointer) {
            return Hit::CutoutHandle(index, cutout, point);
        }
        if let Some(point) = surface_draw::warp_handle_at(surface, t, pointer) {
            return Hit::WarpHandle(index, point);
        }
    }
    if let Some((surface, corner)) = canvas_grab::corner_at(show, t, pointer) {
        return Hit::Handle(surface, corner);
    }
    if let Focus::Output(index) = show.focus
        && show.can_edit_on_plan(PlanItem::Output(index))
        && let Some(corner) = show
            .outputs
            .get(index)
            .and_then(|o| outputs::corner_at(o, t, pointer))
    {
        return Hit::OutputCorner(index, corner);
    }
    // Topmost fixture first: elements later in the list are drawn on top.
    let fixture = (0..show.elements.len()).rev().find(|i| {
        canvas_draw::element_rect(&show.elements[*i], t)
            .expand(HIT_MARGIN)
            .contains(pointer)
    });
    if let Some(index) = fixture {
        return Hit::Fixture(index);
    }
    if let Some(index) = outputs::frame_at(show, t, pointer) {
        return Hit::Output(index);
    }
    surface_draw::surface_at(show, t.to_stage(pointer)).map_or(Hit::Nothing, Hit::Surface)
}

fn interact(
    ui: &Ui,
    response: &egui::Response,
    show: &mut Show,
    state: &mut CanvasState,
    (hit, t): (Hit, Transform),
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
    if (response.clicked() || response.drag_started_by(egui::PointerButton::Primary)) && let Some(grab) = grab_of(hit) {
        state.active = Some(grab);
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
        state.guides.clear();
    }
}

/// The point under the pointer, if it is one that can be placed.
const fn grab_of(hit: Hit) -> Option<Grab> {
    match hit {
        Hit::Handle(s, h) => Some(Grab::Corner(s, h)),
        Hit::CutoutHandle(s, c, p) => Some(Grab::Cutout(s, c, p)),
        Hit::WarpHandle(s, p) => Some(Grab::Warp(s, p)),
        _ => None,
    }
}

/// Moves a point with the pointer: snapped to nearby corners and aligned
/// with them (Alt: free), or slowly for fine placement (Ctrl).
fn drag_point(response: &egui::Response, show: &mut Show, state: &mut CanvasState, grab: Grab, t: Transform) {
    let (fine, free) = response.ctx.input(|i| (i.modifiers.command, i.modifiers.alt));
    let Some(current) = grab.position(show) else { return };
    let target = if fine {
        current + response.drag_delta() / t.zoom * canvas_grab::FINE
    } else {
        response.interact_pointer_pos().map_or(current, |p| t.to_stage(p))
    };
    let snapped = if fine || free { canvas_grab::Snap { point: target, guides: Vec::new() } } else { canvas_grab::snap(show, grab, target, t) };
    state.guides = snapped.guides;
    grab.place(show, snapped.point);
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
        Hit::Surface(index) | Hit::Handle(index, _) | Hit::CutoutHandle(index, ..) | Hit::WarpHandle(index, _) => show.focus = Focus::Surface(index),
        Hit::Output(index) | Hit::OutputCorner(index, _) => show.focus = Focus::Output(index),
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
    match hit {
        Hit::Handle(..) | Hit::CutoutHandle(..) | Hit::WarpHandle(..) => grab_of(hit).map(|grab| {
            show.focus = Focus::Surface(grab.surface());
            Drag::Point(grab)
        }),
        Hit::OutputCorner(output, corner) => Some(Drag::OutputCorner(output, corner)),
        Hit::Fixture(index) if show.can_edit_on_plan(PlanItem::Fixture(index)) => {
            if !show.selection.contains(&index) || show.focus != Focus::Fixtures {
                show.selection = std::iter::once(index).collect();
            }
            show.focus = Focus::Fixtures;
            Some(Drag::Fixtures)
        }
        Hit::Output(index) => {
            show.focus = Focus::Output(index);
            show.can_edit_on_plan(PlanItem::Output(index)).then_some(Drag::Output(index))
        }
        Hit::Surface(index) => {
            show.focus = Focus::Surface(index);
            show.can_edit_on_plan(PlanItem::Surface(index)).then_some(Drag::Surface(index))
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
    let pointer = response.interact_pointer_pos().map(|p| t.to_stage(p));
    match state.drag {
        Some(Drag::Fixtures) => {
            // Only the selected fixtures the open tab and the locks allow.
            let movable: Vec<usize> = show.selection.iter().copied().filter(|i| show.can_edit_on_plan(PlanItem::Fixture(*i))).collect();
            for index in movable {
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
        Some(Drag::Point(grab)) => drag_point(response, show, state, grab, t),
        Some(Drag::OutputCorner(index, corner)) => {
            if let (Some(o), Some(p)) = (show.outputs.get_mut(index), pointer) {
                outputs::drag_corner(o, corner, p);
            }
        }
        Some(Drag::Output(index)) => {
            if let Some(o) = show.outputs.get_mut(index) {
                o.region = o.region.translate(delta);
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
        if area.intersects(canvas_draw::element_rect(e, t)) {
            show.selection.insert(index);
        }
    }
    show.focus = Focus::Fixtures;
}

/// A media dropped on a surface is played there; an effect joins its stack.
fn drop_media(response: &egui::Response, show: &mut Show, t: Transform) {
    let Some(pointer) = response.hover_pos() else {
        return;
    };
    let Some(payload) = response.dnd_release_payload::<MediaDrag>() else {
        return;
    };
    // A mask plays nothing: the media goes to the surface under it.
    let p = t.to_stage(pointer);
    let Some(index) = (0..show.surfaces.len())
        .rev()
        .find(|i| crate::layers::surface_visible(show, *i) && !show.surfaces[*i].mask && show.surfaces[*i].covers(p))
    else {
        return;
    };
    show.set_surface_media(index, payload.0);
    show.focus = Focus::Surface(index);
}

fn context_menu(response: &egui::Response, show: &mut Show, state: &mut CanvasState, (hit, time): (Hit, f64), layers: &Layers) {
    if response.secondary_clicked() {
        state.context_target = Some(hit);
        match hit {
            Hit::Fixture(index) if !show.selection.contains(&index) => {
                show.selection = std::iter::once(index).collect();
                show.focus = Focus::Fixtures;
            }
            Hit::Surface(index) | Hit::Handle(index, _) | Hit::CutoutHandle(index, ..) | Hit::WarpHandle(index, _) => show.focus = Focus::Surface(index),
            Hit::Output(index) | Hit::OutputCorner(index, _) => show.focus = Focus::Output(index),
            _ => {}
        }
    }
    response.context_menu(|ui| match state.context_target {
        Some(Hit::Fixture(index)) => fixture_menu(ui, show, state, index, time),
        Some(Hit::Surface(index) | Hit::Handle(index, _) | Hit::CutoutHandle(index, ..) | Hit::WarpHandle(index, _)) => {
            surface_menu(ui, show, state, layers, index);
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
        .button(format!("{}  Revenir à la scène", icon::ARROWS_CLOCKWISE))
        .clicked()
    {
        show.revert_selection();
        ui.close();
    }
    if ui
        .button(format!(
            "{}  Nouvelle cue avec ces réglages",
            icon::LIGHTNING
        ))
        .clicked()
    {
        show.new_cue_from_selection();
        ui.close();
    }
}

/// Right-click on a surface: fit actions first, as in MadMapper.
fn surface_menu(ui: &mut Ui, show: &mut Show, state: &mut CanvasState, layers: &Layers, index: usize) {
    let Some(surface) = show.surfaces.get(index) else { return };
    ui.label(RichText::new(&surface.name).strong());
    let bounds = Rect::from_points(&surface.stage_outline());
    crate::surface_fit_ui::fit_actions(ui, show, layers, index, true);
    ui.separator();
    if ui.button(format!("{}  Zoomer sur la surface", icon::MAGNIFYING_GLASS_PLUS)).clicked() {
        state.zoom_to = Some(bounds);
        ui.close();
    }
    crate::inspector::surface_actions(ui, show, index);
}

fn canvas_menu(ui: &mut Ui, show: &mut Show, state: &mut CanvasState) {
    let editable = show.layout_editable();
    for (kind, glyph, label) in [
        ("quad", icon::SQUARE, "Ajouter un quad"),
        ("triangle", icon::TRIANGLE, "Ajouter un triangle"),
        ("cercle", icon::CIRCLE, "Ajouter un cercle"),
    ] {
        if ui.add_enabled(editable, egui::Button::new(format!("{glyph}  {label}"))).clicked() {
            crate::surfaces::add_surface(show, kind);
            ui.close();
        }
    }
    if ui
        .add_enabled(editable, egui::Button::new(format!("{}  Importer des formes SVG…", icon::FILE_ARROW_DOWN)))
        .clicked()
    {
        crate::svg::import_with_dialog(show);
        ui.close();
    }
    ui.separator();
    if ui
        .button(format!("{}  Recadrer la vue", icon::ARROWS_OUT_SIMPLE))
        .clicked()
    {
        state.reset_view();
        ui.close();
    }
    if ui
        .button(format!(
            "{}  Sélectionner tous les projecteurs",
            icon::SELECTION
        ))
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
                    RichText::new(format!("{} · {}", show.groups.get(e.group).map_or("sans groupe", |g| g.name.as_str()), e.address))
                        .small()
                        .color(theme::TEXT_MUTED),
                );
                ui.label(
                    RichText::new(format!("Sortie {:.0} %", show.fixture_level(index) * 100.0))
                        .small()
                        .color(theme::TEXT_MUTED),
                );
            });
        }
        Hit::Handle(..) => response.show_tooltip_text("Glisser pour déformer la surface"),
        Hit::WarpHandle(..) => response.show_tooltip_text("Glisser pour courber la surface à cet endroit"),
        Hit::CutoutHandle(..) => response.show_tooltip_text("Glisser pour ajuster la découpe (elle suit la surface)"),
        Hit::OutputCorner(..) => {
            response.show_tooltip_text("Glisser pour agrandir ou réduire la zone diffusée")
        }
        Hit::Output(index) => response.show_tooltip_text(format!(
            "Sortie « {} » · glisser le cadre pour déplacer la zone diffusée",
            show.outputs[index].name
        )),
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
        Vec2::new(410.0, 34.0),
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
                "Recadrer la vue (Origine)",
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
            ui.label(RichText::new(format!("{}  {}", icon::HAND_GRABBING, show.plan_scope())).small().color(theme::TEXT_MUTED))
                .on_hover_text("Ce qu'on peut déplacer sur le plan dans cet onglet ; le reste ne bouge pas par accident. Les éléments verrouillés (cadenas) ne bougent jamais.");
            if !show.layout_editable() {
                ui.label(RichText::new(format!("{}  Plan verrouillé (Live)", icon::LOCK)).small().color(theme::TEXT_MUTED))
                    .on_hover_text("Repasse en Édition (touche E) pour modifier les surfaces");
                return;
            }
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
            let pen = show.aids.pen;
            if icon_button(ui, icon::BOUNDING_BOX, "Quad point par point : clique ses 4 coins (Maj+Q)", pen == Some(crate::model::PenTarget::Quad)).clicked() {
                show.tab = crate::model::Tab::Surfaces;
                show.aids.start_pen(crate::model::PenTarget::Quad);
            }
            if icon_button(ui, icon::PEN_NIB, "Forme libre point par point : reclique le premier point pour fermer (P)", pen == Some(crate::model::PenTarget::Shape)).clicked() {
                show.tab = crate::model::Tab::Surfaces;
                show.aids.start_pen(crate::model::PenTarget::Shape);
            }
            ui.separator();
            let aids = show.aids.on_outputs;
            if icon_button(ui, icon::CROSSHAIR, "Curseur sur les sorties : voir sur la vraie projection le pointeur, la surface sélectionnée et le tracé en cours (C)", aids).clicked() {
                show.aids.on_outputs = !aids;
            }
        });
    ui.painter().text(
        rect.right_bottom() - Vec2::splat(theme::UNIT),
        Align2::RIGHT_BOTTOM,
        "Glisser : lasso ou déplacer · Poignées : déformer · Clic droit : actions",
        theme::small_font(),
        theme::TEXT_FAINT,
    );
}
