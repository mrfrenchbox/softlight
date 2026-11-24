//! The plan's right-click menus: on a fixture (its group, every fixture of
//! its model, locate it, back to the scene, a new cue), on a surface (fit
//! actions first, as in MadMapper), on an output's frame (`outputs::ops`:
//! duplicate, change type, delete) and on empty space (add surfaces,
//! « Tout voir », « Taille du plateau… », select every fixture). Also `group_of`, the group a
//! fixture on the plan stands for (double-click, tooltip).
//!
//! `context_menu` is called by `canvas::canvas` every frame while the
//! Canvas view is shown and the drawing tool is off, on the window's
//! thread; a menu is built only while it is open.

use egui::{Rect, RichText, Ui};
use egui_phosphor::regular as icon;

use super::{CanvasState, Hit, LOCATE_SECONDS};
use crate::layers::Layers;
use crate::model::{Focus, Member, Show};

/// Right-click: selects what is under the pointer, then shows its menu
/// (fixture, surface, or the canvas itself).
pub(super) fn context_menu(response: &egui::Response, show: &mut Show, state: &mut CanvasState, (hit, time): (Hit, f64), layers: &Layers) {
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
        Some(Hit::Output(index) | Hit::OutputCorner(index, _)) => {
            if let Some(action) = crate::outputs::ops::output_menu(ui, index) {
                crate::outputs::ops::run(ui.ctx(), show, action);
            }
        }
        _ => canvas_menu(ui, show, state),
    });
}

/// The group a fixture on the plan stands for: its own while it is still
/// in it, otherwise the first group holding it. Added « sans groupe », it
/// may have joined one in a show saved before that was recorded; taken out
/// of its own group (« Retirer du groupe »), it no longer stands for it.
pub(super) fn group_of(show: &Show, fixture: usize) -> Option<usize> {
    let holds = |g: usize| show.groups.get(g).is_some_and(|g| g.members.contains(&Member::Fixture(fixture)));
    show.elements
        .get(fixture)
        .and_then(|e| e.group)
        .filter(|g| holds(*g))
        .or_else(|| (0..show.groups.len()).find(|g| holds(*g)))
}

/// Right-click on a fixture: its whole group, every fixture of its model,
/// locate it, back to the scene, a new cue from the selection.
fn fixture_menu(ui: &mut Ui, show: &mut Show, state: &mut CanvasState, index: usize, time: f64) {
    let group = group_of(show, index);
    if ui
        .add_enabled(group.is_some(), egui::Button::new(format!("{}  Sélectionner tout le groupe", icon::SELECTION)))
        .on_disabled_hover_text("Ce projecteur n'est dans aucun groupe")
        .clicked()
        && let Some(group) = group
    {
        show.select_group(group);
        ui.close();
    }
    if let Some(model) = crate::fixture_models::same_model(show, index)
        && ui
            .button(format!("{}  Sélectionner les {} ({})", icon::SELECTION, model.label, model.members.len()))
            .on_hover_text(model.tooltip)
            .clicked()
    {
        show.selection = model.members.into_iter().collect();
        show.focus = Focus::Fixtures;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Element, Group, Kind};
    use egui::Pos2;

    fn spot(group: Option<usize>) -> Element {
        Element { name: "Lyre".to_owned(), kind: Kind::MovingHead, profile: crate::fixtures::SPOT, group, pos: Pos2::new(1.0, 1.0), address: "—".to_owned(), locked: false, fixture: None }
    }

    fn group(name: &str, fixtures: &[usize]) -> Group {
        Group { name: name.to_owned(), kind: None, members: fixtures.iter().copied().map(Member::Fixture).collect(), locked: false }
    }

    #[test]
    fn a_fixture_added_without_a_group_stands_for_the_first_group_holding_it() {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        show.elements = vec![spot(Some(0)), spot(None), spot(None)];
        show.groups = vec![group("Face", &[0]), group("Bloc", &[1]), group("Tout", &[0, 1])];
        assert_eq!(group_of(&show, 0), Some(0), "the group it was added with");
        assert_eq!(group_of(&show, 1), Some(1), "joined since, in a show saved before that was kept");
        assert_eq!(group_of(&show, 2), None, "in no group");
    }

    #[test]
    fn a_fixture_taken_out_of_its_own_group_no_longer_stands_for_it() {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        show.elements = vec![spot(Some(0)), spot(Some(0))];
        // « Retirer du groupe » on both, in the group they were added with.
        show.groups = vec![group("Face", &[]), group("Tout", &[0])];
        assert_eq!(group_of(&show, 0), Some(1), "the group still holding it");
        assert_eq!(group_of(&show, 1), None, "in no group any more");
    }
}
