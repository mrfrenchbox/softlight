//! The canvas: one plan for placing, selecting and watching everything.
//! Wheel (or a pinch) zooms around the cursor; two fingers on a Mac
//! trackpad, the middle button or Space + drag pan; « Tout voir » (Origine)
//! frames the stage and everything placed (`canvas/view.rs`, which also
//! opens a show framed that way). Click selects a fixture, a surface or an
//! output frame; Shift (or Ctrl) adds; drag on empty space draws a lasso;
//! double-click a fixture selects its group; right-click opens actions
//! (`canvas/menus.rs`). In Edit mode, drag to move, drag the points of a
//! surface to warp it or the round handle above it to turn it
//! (`canvas/turn_handle.rs`), drag the square corners of an output to
//! resize its zone, drag the corners of the one bar selected to stretch it
//! or its round handle to turn it (`canvas/bar_handles.rs`), arrow keys
//! nudge (`canvas_grab`), double-click an edge to add a point, right-click
//! a point to take it out (`canvas/points.rs`). Only what the open tab is
//! about moves, never what is locked (`edit_rules`).
//! Drop a media on a surface to play it there. The stage is the show's
//! (`Show::stage`); while its « Plateau » section is open, a size typed
//! there is drawn dashed. Each frame the canvas writes the pointer and the
//! view's centre in `show.aids` (new items land at that centre), and after
//! a stage resize the view follows (`EditAids::view_shift`), so everything
//! stays at the same place on the screen.
//!
//! `canvas` is called by `DesignApp::central_view` (`main.rs`) every frame
//! while the Canvas view is shown, on the window's thread. Each frame it
//! hit-tests and draws every fixture, surface and output frame: the cost
//! grows with the show. Surface pictures arrive ready from the graphics
//! card (`layers`); nothing here waits.

use std::collections::BTreeSet;

use egui::{Align2, CornerRadius, Pos2, Rect, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::canvas_draw::{self, Highlight, Scene, Transform};
use crate::canvas_grab::{self, Grab};
use crate::edit_rules::PlanItem;
use crate::layers::Layers;
use crate::model::{Focus, Show};
use crate::outputs;
use crate::pixel_map::PixelMap;
use crate::sidebar::MediaDrag;
use crate::surface_draw;
use crate::theme;
use crate::widgets::icon_button;
use bar_handles::BarHandle;

mod bar_handles;
mod hover_tip;
mod menus;
#[cfg(test)]
mod plan_bench;
mod points;
mod turn_handle;
pub mod view;

/// Hit distance around a fixture, in screen points.
const HIT_MARGIN: f32 = 4.0;
/// The smallest area that picks a fixture, in screen points on each side:
/// a far-out LED bar drawn as a thin stroke is still easy to hit.
const MIN_HIT_POINTS: f32 = 16.0;
/// How long "Localiser" flashes an element, in seconds.
const LOCATE_SECONDS: f64 = 2.5;
/// The zoom label's tooltip: 100 % is the stage filling the view; how to
/// zoom and move on this computer (`view::sort_scrolls`).
const ZOOM_HELP: &str = if cfg!(target_os = "macos") {
    "100 % : le plateau remplit la vue · Pincer ou molette de souris : zoom · Deux doigts, molette enfoncée ou Espace + glisser : déplacer la vue"
} else {
    "100 % : le plateau remplit la vue · Molette : zoom · Molette enfoncée ou Espace + glisser : déplacer la vue"
};

/// How long a point moved with the arrow keys is shown large.
const NUDGED_SECONDS: f64 = 1.5;

/// What a primary-button drag is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    /// A selection rectangle: where the drag started and where the
    /// pointer is now, in screen points.
    Lasso(Pos2, Pos2),
    /// The selected fixtures, all together (those the tab and locks allow).
    Fixtures,
    /// A whole surface: index in `show.surfaces`.
    Surface(usize),
    /// A surface turning around its middle: index in `show.surfaces`.
    Turn(usize),
    /// A corner, cut-out point or warp point being placed.
    Point(Grab),
    /// One corner of an output's zone: output (index in `show.outputs`),
    /// corner (0..4, clockwise from top-left).
    OutputCorner(usize, usize),
    /// An output's whole zone: index in `show.outputs`.
    Output(usize),
    /// A handle of the one bar selected: fixture (index in
    /// `show.elements`), handle.
    Bar(usize, BarHandle),
}

/// What is under the pointer, by priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    /// A handle of a surface's shape (a corner, a free shape's point, an
    /// ellipse's edge): surface (index in `show.surfaces`), handle (index
    /// in `shape.handles()`).
    Handle(usize, usize),
    /// A point of a cut-out: surface, cut-out (index in `cutouts`), point
    /// (index in that cut-out's `points`).
    CutoutHandle(usize, usize, usize),
    /// A point of a surface's fine warp grid: surface, point (index in
    /// `warp_points()`).
    WarpHandle(usize, usize),
    /// A corner of the selected output's zone: output (index in
    /// `show.outputs`), corner (0..4, clockwise from top-left).
    OutputCorner(usize, usize),
    /// A handle of the one bar selected (`bar_handles`): fixture (index in
    /// `show.elements`), handle.
    BarHandle(usize, BarHandle),
    /// The round handle that turns the selected surface (`turn_handle`):
    /// index in `show.surfaces`.
    TurnHandle(usize),
    /// A fixture: index in `show.elements`.
    Fixture(usize),
    /// The frame edge of an output's zone: index in `show.outputs`.
    Output(usize),
    /// Inside a surface: index in `show.surfaces`.
    Surface(usize),
    /// Empty stage: a click deselects, a drag draws a lasso.
    Nothing,
}

/// What the canvas keeps from one frame to the next. Reset when another
/// show is put in place (`DesignApp::replace_show`).
#[derive(Debug, Default)]
pub struct CanvasState {
    /// How the stage maps to the view; `None` frames everything (« Tout
    /// voir », `view::show_all`) on the next frame.
    transform: Option<Transform>,
    /// The user zoomed, panned or framed since the show opened. Until then
    /// the opening « Tout voir » is redone whenever the canvas changes size
    /// (the window fitting the screen, the panels settling).
    taken_over: bool,
    /// The canvas rectangle of the last frame, to see it change size.
    last_rect: Option<Rect>,
    /// Wheel and trackpad state (`view::navigate`).
    nav: view::Navigation,
    /// The primary-button drag in progress, from its start to its release.
    drag: Option<Drag>,
    /// The fixtures « Localiser » flashes (index in `show.elements`) and
    /// until when (egui's clock, in seconds).
    locate: Option<(BTreeSet<usize>, f64)>,
    /// What was under the pointer at the last right press that opened a
    /// menu: the menu stays open over several frames and stays about it.
    context_target: Option<Hit>,
    /// Where on the stage the right button went down, for « Viser ici ».
    context_point: Option<Pos2>,
    /// What a right press chose, until the button is let go
    /// (`right_click`).
    right: crate::right_click::RightPress<Hit>,
    /// A stage area to frame in the view on the next frame.
    zoom_to: Option<Rect>,
    /// The point last grabbed, which the arrow keys move.
    active: Option<Grab>,
    /// Until when (egui's clock, in seconds) the point the arrow keys
    /// moved is shown large.
    nudged_until: f64,
    /// Snapping guides of the point being dragged.
    guides: Vec<[Pos2; 2]>,
    /// The surfaces as pixel mapping read them last, for their memory.
    pixels: crate::pixel_map::Placements,
}

impl CanvasState {
    /// Fixtures or surfaces changed numbers (a deletion, an undo, a
    /// redo): forgets what it kept by number (the fixtures « Localiser »
    /// flashes, the menu's target, a right press going on), so nothing
    /// lands on the one that took the number.
    pub fn forget_numbers(&mut self) {
        self.locate = None;
        self.context_target = None;
        self.context_point = None;
        self.right = crate::right_click::RightPress::default();
    }

    /// The point being placed, by the pointer or the arrow keys.
    fn placing(&self, time: f64) -> Option<Grab> {
        match self.drag {
            Some(Drag::Point(grab)) => Some(grab),
            None if time < self.nudged_until => self.active,
            _ => None,
        }
    }

    /// « Tout voir »: frames the stage and everything placed on the next
    /// frame.
    pub fn show_all(&mut self) {
        self.transform = None;
        self.taken_over = true;
    }

    /// Follows what a stage resize moved (`EditAids::view_shift`, stage
    /// metres): everything stays at the same place on the screen.
    fn follow(&mut self, shift: Vec2) {
        if let Some(t) = &mut self.transform
            && shift.is_finite()
        {
            t.origin -= shift * t.zoom;
        }
    }

    /// The view for this frame in `rect`: a framing asked, the opening one
    /// following the canvas size, or the view as the user left it.
    fn settle(&mut self, rect: Rect, show: &Show, stage: Vec2) -> Transform {
        if let Some(area) = self.zoom_to.take() {
            self.transform = Some(view::frame(rect, area, view::SURFACE_MARGIN));
            self.taken_over = true;
        }
        if !self.taken_over && self.last_rect != Some(rect) {
            self.transform = None;
        }
        self.last_rect = Some(rect);
        *self.transform.get_or_insert_with(|| view::show_all(rect, show, stage))
    }
}

/// The canvas view, in all the space left by the panels: navigation, then
/// clicks, drags, drops and menus (or the drawing tool while it is on),
/// then the plan is drawn, with the toolbar on top.
pub fn canvas(ui: &mut Ui, show: &mut Show, state: &mut CanvasState, layers: &Layers) {
    let rect = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(rect, Sense::click_and_drag());
    let time = ui.input(|i| i.time);
    let t = navigate(ui, &response, show, state, rect);
    let started = response.drag_started_by(egui::PointerButton::Primary);
    // A drag takes what was pressed: a quick hand has already left the
    // handle when egui says that it is a drag.
    let pressed = if started { ui.input(|i| i.pointer.press_origin()) } else { None };
    let hit = pressed
        .or_else(|| response.hover_pos())
        .map_or(Hit::Nothing, |p| hit_test(show, (t, rect), p));
    respond(ui, &response, show, state, (hit, t, time), layers);
    // The outputs show the cross on the point itself: the magnet, the fine
    // mode and the arrow keys put it elsewhere than the pointer.
    show.aids.placing = state.placing(time).and_then(|grab| grab.position(show));
    // The surfaces as pixel mapping reads them, in memory kept from frame to
    // frame.
    let mut pixels = std::mem::take(&mut state.pixels);
    let map = PixelMap::new(show, layers.sampled(), &mut pixels);
    draw_plan(&ui.painter_at(rect), rect, (&*show, &map), state, layers, (hit, t, time));
    state.pixels = pixels;
    if state.drag.is_none() && show.aids.pen.is_none() {
        hover_tip::draw(ui.ctx(), show, hit, response.hover_pos());
    }
    toolbar(ui, rect, show, state, (t, show.stage.size()));
    crate::media_trial::trial_bar(ui, rect, show);
}

/// This frame's view: a stage resize followed, the framing settled, the
/// wheel, pinch and pan applied; the pointer and the view's centre noted
/// in `show.aids`.
fn navigate(ui: &Ui, response: &egui::Response, show: &mut Show, state: &mut CanvasState, rect: Rect) -> Transform {
    let stage = show.stage.size();
    state.follow(std::mem::take(&mut show.aids.view_shift));
    let mut t = state.settle(rect, show, stage);
    let floor = || view::zoom_floor(rect, view::content_bounds(show, stage));
    if view::navigate(ui, response, &mut state.nav, &mut t, floor) {
        state.taken_over = true;
    }
    state.transform = Some(t);
    show.aids.pointer = response.hover_pos().map(|p| t.to_stage(p));
    show.aids.view_center = Some(t.to_stage(rect.center()));
    t
}

/// What the user does on the plan: the drawing tool while it is on, else
/// clicks, drags, drops, the right-click menu and the arrow keys.
fn respond(ui: &Ui, response: &egui::Response, show: &mut Show, state: &mut CanvasState, (hit, t, time): (Hit, Transform, f64), layers: &Layers) {
    if show.aids.pen.is_some() {
        crate::pen::interact(ui, response, show, t);
        return;
    }
    interact(ui, response, show, state, (hit, t));
    drop_media(response, show, t);
    menus::context_menu(ui, response, show, state, hit, layers);
    // « Localiser » from a menu, the plan's or a list's, or from the card.
    if let Some(fixtures) = crate::fixture_menu::take_locate(ui.ctx()) {
        state.locate = Some((fixtures, time + LOCATE_SECONDS));
    }
    let focused = match show.focus {
        Focus::Surface(i) => Some(i),
        _ => None,
    };
    if state.active.is_some_and(|g| Some(g.surface()) != focused) {
        state.active = None;
    }
    if canvas_grab::nudge(ui, show, state.active, focused, t) {
        state.nudged_until = time + NUDGED_SECONDS;
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(NUDGED_SECONDS));
    }
}

/// Draws the plan: background and stage, a typed stage size, surfaces,
/// output frames, handles, fixtures, the lasso and the drawing tool.
fn draw_plan(painter: &egui::Painter, rect: Rect, (show, map): (&Show, &PixelMap<'_>), state: &CanvasState, layers: &Layers, (hit, t, time): (Hit, Transform, f64)) {
    let stage = show.stage.size();
    let scene = Scene { show, layers, t, time };
    canvas_draw::draw_background(painter, rect, t, stage, view::outside_stage(show, stage));
    // The size typed in the « Plateau » section, while it is shown.
    if show.focus == Focus::Fixtures
        && show.selection.is_empty()
        && let Some(edit) = show.aids.stage_edit.filter(|e| e.size() != show.stage)
    {
        canvas_draw::draw_stage_preview(painter, t, edit.preview(show.stage));
    }
    let selected_surface = match show.focus {
        Focus::Surface(i) => Some(i),
        _ => None,
    };
    let selected_editable = selected_surface.is_some_and(|i| show.can_edit_on_plan(PlanItem::Surface(i)));
    surface_draw::draw_surfaces(painter, &scene, selected_surface, selected_editable);
    outputs::draw_frames(painter, show, t);
    if show.layout_editable() && show.aids.pen.is_none() {
        let hovered = if state.drag.is_some() { None } else { grab_of(hit) };
        canvas_grab::draw_hover(painter, show, t, hovered, selected_surface);
        if state.drag.is_none()
            && matches!(hit, Hit::Surface(_) | Hit::Output(_) | Hit::Nothing)
            && let Some(pointer) = show.aids.pointer
            && let Some((index, place)) = points::edge_at(show, t, t.to_screen(pointer))
            && Some(index) == selected_surface
        {
            points::draw_edge(painter, t, place);
        }
    }
    if let Some(Drag::Point(grab)) = state.drag
        && let Some(at) = grab.position(show)
    {
        canvas_grab::draw_drag(painter, t, at, &state.guides);
    }
    for index in 0..show.elements.len() {
        let hl = Highlight {
            selected: show.focus == Focus::Fixtures && show.selection.contains(&index),
            hovered: hit == Hit::Fixture(index),
            locating: state.locate.as_ref().is_some_and(|(fixtures, until)| time < *until && fixtures.contains(&index)),
        };
        canvas_draw::draw_element(painter, &scene, map, index, hl);
    }
    if show.aids.pen.is_none() {
        let hovered = match hit {
            Hit::BarHandle(_, handle) if state.drag.is_none() => Some(handle),
            _ => None,
        };
        bar_handles::draw(painter, show, t, hovered);
        turn_handle::draw(painter, show, t, rect, matches!(hit, Hit::TurnHandle(_)));
    }
    if let Some(Drag::Bar(index, handle)) = state.drag {
        bar_handles::draw_drag(painter, show, t, (index, handle));
    }
    if let Some(Drag::Lasso(from, to)) = state.drag {
        canvas_draw::draw_lasso(painter, from, to);
    }
    crate::pen::draw(painter, show, t, rect);
    if let Some(at) = show.aids.placing {
        points::magnifier(painter, rect, &scene, at, selected_surface);
    }
}

/// What is under the pointer in `view`: the handles of the one bar
/// selected, the selected surface's round handle and its own points, then
/// the corners of any surface that may move, the selected output's corners,
/// fixtures, output frames, and last the surfaces themselves.
fn hit_test(show: &Show, (t, view): (Transform, Rect), pointer: Pos2) -> Hit {
    if let Some((index, handle)) = bar_handles::handle_at(show, t, pointer) {
        return Hit::BarHandle(index, handle);
    }
    if let Some(index) = turn_handle::handle_at(show, t, view, pointer) {
        return Hit::TurnHandle(index);
    }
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
    let fixture = (0..show.elements.len()).rev().find(|i| canvas_draw::fixture_box(show, *i, t).is_some_and(|b| hits(b, pointer)));
    if let Some(index) = fixture {
        return Hit::Fixture(index);
    }
    if let Some(index) = outputs::frame_at(show, t, pointer) {
        return Hit::Output(index);
    }
    surface_draw::surface_at(show, t.to_stage(pointer)).map_or(Hit::Nothing, Hit::Surface)
}

/// Whether `pointer` picks a fixture whose body is `body` (on screen): a
/// margin around it, and never less than `MIN_HIT_POINTS` along or across,
/// so a thin bar or a dot far out is as easy to hit as a fingertip. A
/// turned bar is hit along itself, not in the empty corners around it.
#[must_use]
fn hits(body: canvas_draw::OnScreen, pointer: Pos2) -> bool {
    body.reaches(pointer, HIT_MARGIN, MIN_HIT_POINTS)
}

/// Clicks and primary-button drags. While Space is held a drag pans the
/// view (`navigate`), so nothing else happens.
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
        && let Some(group) = crate::fixture_menu::group_of(show, index)
    {
        show.select_group(group);
        return;
    }
    if response.double_clicked()
        && matches!(hit, Hit::Surface(_) | Hit::Output(_) | Hit::Nothing)
        && let Some(pointer) = response.interact_pointer_pos()
        && let Some(grab) = points::add_at(&response.ctx, show, t, pointer)
    {
        state.active = Some(grab);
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

/// A click selects what was hit; with Shift or Ctrl a fixture is added to
/// the selection, or taken out of it. On empty space it deselects, unless
/// Shift or Ctrl is held.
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
        Hit::Surface(index) | Hit::TurnHandle(index) | Hit::Handle(index, _) | Hit::CutoutHandle(index, ..) | Hit::WarpHandle(index, _) => show.focus = Focus::Surface(index),
        Hit::Output(index) | Hit::OutputCorner(index, _) => show.focus = Focus::Output(index),
        Hit::Nothing if !additive => {
            show.selection.clear();
            show.focus = Focus::Fixtures;
        }
        // The bar stays selected alone.
        Hit::BarHandle(..) | Hit::Nothing => {}
    }
}

/// What a new drag will move, selected first; `None` when Live mode, the
/// open tab or a lock keeps it in place.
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
        // Only shown while the bar, or the surface, may be reshaped.
        Hit::BarHandle(index, handle) => Some(Drag::Bar(index, handle)),
        Hit::TurnHandle(index) => Some(Drag::Turn(index)),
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

/// Moves what is dragged by the pointer's movement since the last frame.
fn continue_drag(
    response: &egui::Response,
    show: &mut Show,
    state: &mut CanvasState,
    t: Transform,
) {
    let delta = response.drag_delta() / t.zoom;
    let pointer = response.interact_pointer_pos().map(|p| t.to_stage(p));
    let free = response.ctx.input(|i| i.modifiers.alt);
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
        Some(Drag::Turn(index)) => {
            if let Some(p) = response.interact_pointer_pos() {
                turn_handle::drag(show, index, p, t, free);
            }
        }
        Some(Drag::Point(grab)) => drag_point(response, show, state, grab, t),
        Some(Drag::Bar(index, handle)) => {
            if let Some(p) = response.interact_pointer_pos() {
                bar_handles::drag(show, (index, handle), p, t, free);
            }
        }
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

/// Selects every fixture the lasso touches; Shift or Ctrl keeps the
/// fixtures already selected.
fn lasso_select(show: &mut Show, t: Transform, area: Rect, additive: bool) {
    if !additive {
        show.selection.clear();
    }
    for index in 0..show.elements.len() {
        if canvas_draw::fixture_box(show, index, t).is_some_and(|b| b.touches(area)) {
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
        .find(|i| crate::layers::surface_visible(show, *i) && show.surfaces.get(*i).is_some_and(|s| !s.mask) && surface_draw::covers(show, *i, p))
    else {
        return;
    };
    show.set_surface_media(index, payload.0);
    show.focus = Focus::Surface(index);
}

/// Where the floating toolbar is in the canvas `rect`.
fn toolbar_area(rect: Rect) -> Rect {
    Rect::from_min_size(rect.left_top() + Vec2::splat(theme::UNIT), Vec2::new(480.0, 34.0))
}

/// The floating toolbar at the top left of the canvas (« Tout voir », zoom
/// and grid step, what can move, surface tools in Edit mode), and the hint
/// at the bottom right. `stage`: the stage size, in metres.
fn toolbar(ui: &mut Ui, rect: Rect, show: &mut Show, state: &mut CanvasState, (t, stage): (Transform, Vec2)) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(toolbar_area(rect))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    egui::Frame::new()
        .fill(theme::BG_PANEL)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(4.0)
        .show(&mut child, |ui| {
            if icon_button(ui, icon::ARROWS_OUT_SIMPLE, "Tout voir : le plateau et tout ce qui est posé, même à côté (Origine)", false).clicked() {
                state.show_all();
            }
            let zoom = view::zoom_label(t.zoom, view::stage_fill_zoom(rect, stage));
            ui.label(RichText::new(format!("{zoom} · {}", view::grid_label(view::grid(t.zoom)))).small().color(theme::TEXT_MUTED))
                .on_hover_text(ZOOM_HELP);
            ui.separator();
            ui.label(RichText::new(format!("{}  {}", icon::HAND_GRABBING, show.plan_scope())).small().color(theme::TEXT_MUTED))
                .on_hover_text("Ce qu'on peut déplacer sur le plan dans cet onglet ; le reste ne bouge pas par accident. Les éléments verrouillés (cadenas) ne bougent jamais.");
            if !show.layout_editable() {
                ui.label(RichText::new(format!("{}  Plan verrouillé (Live)", icon::LOCK)).small().color(theme::TEXT_MUTED))
                    .on_hover_text("Repasse en Édition (touche E) pour modifier les surfaces");
                return;
            }
            surface_tools(ui, show);
        });
    ui.painter().text(
        rect.right_bottom() - Vec2::splat(theme::UNIT),
        Align2::RIGHT_BOTTOM,
        "Glisser : lasso ou déplacer · Poignées : déformer · Double-clic sur un bord : ajouter un point · Clic droit : actions, ou enlever un point",
        theme::small_font(),
        theme::TEXT_FAINT,
    );
}

/// The toolbar's Edit-mode part: new surfaces, SVG import, the drawing
/// tools, and the cursor on the outputs.
fn surface_tools(ui: &mut Ui, show: &mut Show) {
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
        crate::svg::import_with_dialog(ui.ctx());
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
    if icon_button(ui, icon::CROSSHAIR, "Curseur sur les sorties : voir sur la vraie projection le pointeur ou le point que tu places, la surface sélectionnée et le tracé en cours (C)", aids).clicked() {
        show.aids.on_outputs = !aids;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thin_or_tiny_fixture_is_still_easy_to_hit() {
        // A 16-pixel LED bar far out: a 12 × 2 point stroke.
        let bar = canvas_draw::OnScreen { center: Pos2::new(100.0, 100.0), half: Vec2::new(6.0, 1.0), axis: Vec2::X };
        assert!(hits(bar, Pos2::new(100.0, 107.0)), "7 points above or below still hits");
        assert!(hits(bar, Pos2::new(92.0, 100.0)), "8 points left too");
        assert!(!hits(bar, Pos2::new(100.0, 109.0)));
        // Turned upright, the same along its new direction.
        let upright = canvas_draw::OnScreen { axis: Vec2::Y, ..bar };
        assert!(hits(upright, Pos2::new(107.0, 100.0)) && hits(upright, Pos2::new(100.0, 109.0)));
        // A large one keeps its own size plus the margin.
        let spot = canvas_draw::OnScreen { center: Pos2::ZERO, half: Vec2::splat(20.0), axis: Vec2::X };
        assert!(hits(spot, Pos2::new(23.9, 23.9)) && !hits(spot, Pos2::new(24.1, 0.0)));
    }

    #[test]
    fn numbers_kept_for_fixtures_are_forgotten_after_a_deletion() {
        let mut state = CanvasState { locate: Some((BTreeSet::from([4]), 12.0)), context_target: Some(Hit::Fixture(4)), ..CanvasState::default() };
        let press = crate::right_click::Button { pressed: true, down: true, released: false };
        state.right.follow(press, || Some(Hit::Fixture(4)));
        state.forget_numbers();
        assert_eq!((state.locate, state.context_target), (None, None));
        let release = crate::right_click::Button { pressed: false, down: false, released: true };
        assert_eq!(state.right.follow(release, || None), None, "the press going on is forgotten");
    }
}
