//! The plan's right-click menus: on a fixture (`fixture_menu`, shared with
//! the Lyres and Fixes lists: its group, its model, locate it, back to the
//! scene, a new cue, « Supprimer »), on a surface (fit actions first, as in
//! MadMapper), on an output's frame (`outputs::ops`: duplicate, change
//! type, delete) and on empty space (add surfaces, « Tout voir », « Taille
//! du plateau… », select every fixture).
//!
//! What the menu is about is chosen when the right button goes down, and
//! the menu opens when it is let go, even after a small slip or a long
//! hold (`right_click`). `context_menu` is called by `canvas::canvas`
//! every frame while the Canvas view is shown and the drawing tool is off,
//! on the window's thread; a menu is built only while it is open.

use egui::{Rect, RichText, Ui};
use egui_phosphor::regular as icon;

use super::{CanvasState, Hit};
use crate::layers::Layers;
use crate::model::{Focus, Show};
use crate::right_click::{Button, menu, menu_command};

/// Right-click: on the press, selects what is under the pointer and
/// keeps it as the menu's target; on the release, shows its menu
/// (fixture, surface, output, or the canvas itself). On a point of the
/// selected surface it takes the point out instead.
pub(super) fn context_menu(ui: &Ui, response: &egui::Response, show: &mut Show, state: &mut CanvasState, hit: Hit, layers: &Layers) {
    let button = Button::read(ui.ctx());
    let pressed_here = button.pressed && response.hovered();
    if pressed_here {
        if super::grab_of(hit).is_some_and(|grab| super::points::remove(ui.ctx(), show, grab)) {
            // The points after it changed numbers.
            state.active = None;
            return;
        }
        select_for_menu(show, hit);
    }
    let opened = state.right.follow(button, || response.hovered().then_some(hit));
    if let Some(target) = opened {
        state.context_target = Some(target);
    }
    menu(response, menu_command(opened.is_some(), pressed_here, response.clicked()), |ui| match state.context_target {
        Some(Hit::Fixture(index) | Hit::BarHandle(index, _)) => crate::fixture_menu::fixture_menu(ui, show, index),
        Some(Hit::Surface(index) | Hit::Handle(index, _) | Hit::CutoutHandle(index, ..) | Hit::WarpHandle(index, _)) => {
            surface_menu(ui, show, state, layers, index);
        }
        Some(Hit::Output(index) | Hit::OutputCorner(index, _)) => {
            if let Some(action) = crate::outputs::ops::output_menu(ui, index) {
                crate::outputs::ops::run(ui.ctx(), show, action);
            }
        }
        _ => canvas_menu(ui, show, state),
    });
}

/// What a right press selects: the fixture (alone, unless already
/// selected), the surface or the output under the pointer.
fn select_for_menu(show: &mut Show, hit: Hit) {
    match hit {
        Hit::Fixture(index) | Hit::BarHandle(index, _) => crate::fixture_menu::select_for_menu(show, index),
        Hit::Surface(index) | Hit::Handle(index, _) | Hit::CutoutHandle(index, ..) | Hit::WarpHandle(index, _) => show.focus = Focus::Surface(index),
        Hit::Output(index) | Hit::OutputCorner(index, _) => show.focus = Focus::Output(index),
        Hit::Nothing => {}
    }
}

/// Right-click on a surface: fit actions first, as in MadMapper.
fn surface_menu(ui: &mut Ui, show: &mut Show, state: &mut CanvasState, layers: &Layers, index: usize) {
    let Some(surface) = show.surfaces.get(index) else { return };
    ui.label(RichText::new(&surface.name).strong());
    let bounds = Rect::from_points(&surface.stage_outline());
    if !surface.mask {
        if ui.button(format!("{}  Choisir un média…", icon::SQUARES_FOUR)).clicked() {
            show.choose_media(&[index]);
            ui.close();
        }
        ui.separator();
    }
    crate::surface_fit_ui::fit_actions(ui, show, layers, index, true);
    ui.separator();
    if ui.button(format!("{}  Zoomer sur la surface", icon::MAGNIFYING_GLASS_PLUS)).clicked() {
        state.zoom_to = Some(bounds);
        ui.close();
    }
    crate::inspector::surface_actions(ui, show, index);
}

/// Right-click on empty space: add a surface or import SVG shapes (Edit
/// mode), « Tout voir », the stage's size (the inspector's « Plateau »
/// section), select every fixture.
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
        crate::svg::import_with_dialog(ui.ctx());
        ui.close();
    }
    ui.separator();
    if ui
        .button(format!("{}  Tout voir", icon::ARROWS_OUT_SIMPLE))
        .on_hover_text("Le plateau et tout ce qui est posé, même à côté (Origine)")
        .clicked()
    {
        state.show_all();
        ui.close();
    }
    if ui
        .button(format!("{}  Taille du plateau…", icon::RULER))
        .on_hover_text("Largeur, profondeur et point fixe, dans l'inspecteur")
        .clicked()
    {
        // With nothing selected, the inspector shows the « Plateau » section.
        show.selection.clear();
        show.focus = Focus::Fixtures;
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
