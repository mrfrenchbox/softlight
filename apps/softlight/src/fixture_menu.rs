//! The actions on one fixture, the same in the plan's right-click menu
//! (`canvas/menus.rs`) and in the Lyres and Fixes lists'
//! (`sidebar/fixture_list.rs`): its whole group, every fixture of its
//! model, locate it on the plan, back to the scene, a new cue from the
//! selection, « C'est un laser » (`laser_ui.rs`), and last « Supprimer
//! (N) » (`fixture_delete`).
//!
//! Built only while a menu is open, on the window's thread.

use std::collections::BTreeSet;

use egui::Ui;
use egui_phosphor::regular as icon;

use crate::model::{Focus, Member, Show, View};

/// Where a « Localiser » asked from a list waits for the plan.
fn locate_id() -> egui::Id {
    egui::Id::new("softlight-localiser")
}

/// « Localiser »: shows the plan, which makes these `fixtures` flash.
pub fn locate(ctx: &egui::Context, show: &mut Show, fixtures: impl IntoIterator<Item = usize>) {
    let fixtures: BTreeSet<usize> = fixtures.into_iter().collect();
    ctx.data_mut(|d| d.insert_temp(locate_id(), fixtures));
    show.view = View::Canvas;
}

/// The fixtures a « Localiser » asked to flash, taken once by the plan.
pub fn take_locate(ctx: &egui::Context) -> Option<BTreeSet<usize>> {
    ctx.data_mut(|d| d.remove_temp::<BTreeSet<usize>>(locate_id()))
}

/// The group a fixture stands for: its own while it is still in it,
/// otherwise the first group holding it. Added « sans groupe », it may
/// have joined one in a show saved before that was recorded; taken out of
/// its own group (« Retirer du groupe »), it no longer stands for it.
#[must_use]
pub fn group_of(show: &Show, fixture: usize) -> Option<usize> {
    let holds = |g: usize| show.groups.get(g).is_some_and(|g| g.members.contains(&Member::Fixture(fixture)));
    show.elements
        .get(fixture)
        .and_then(|e| e.group)
        .filter(|g| holds(*g))
        .or_else(|| (0..show.groups.len()).find(|g| holds(*g)))
}

/// The fixtures « Supprimer » acts on from fixture `index`'s menu: the
/// selection when it holds it, otherwise that fixture alone.
#[must_use]
pub fn deleted_by_menu(show: &Show, index: usize) -> Vec<usize> {
    if show.focus == Focus::Fixtures && show.selection.contains(&index) { show.selection.iter().copied().collect() } else { vec![index] }
}

/// The selection a right press on fixture `index` leaves: the fixture
/// alone, unless it is already selected (the menu then acts on all).
pub fn select_for_menu(show: &mut Show, index: usize) {
    if show.focus != Focus::Fixtures || !show.selection.contains(&index) {
        show.selection = std::iter::once(index).collect();
        show.focus = Focus::Fixtures;
    }
}

/// The menu's entries for fixture `index`.
pub fn fixture_menu(ui: &mut Ui, show: &mut Show, index: usize) {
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
        && ui.button(format!("{}  Sélectionner les {} ({})", icon::SELECTION, model.label, model.members.len())).on_hover_text(model.tooltip).clicked()
    {
        show.selection = model.members.into_iter().collect();
        show.focus = Focus::Fixtures;
        ui.close();
    }
    if ui.button(format!("{}  Localiser (faire clignoter)", icon::CROSSHAIR)).clicked() {
        locate(ui.ctx(), show, [index]);
        ui.close();
    }
    if ui.button(format!("{}  Revenir à la scène", icon::ARROWS_CLOCKWISE)).clicked() {
        show.revert_selection();
        ui.close();
    }
    if ui.button(format!("{}  Nouvelle cue avec ces réglages", icon::LIGHTNING)).clicked() {
        show.new_cue_from_selection();
        ui.close();
    }
    let targets = deleted_by_menu(show, index);
    crate::laser_ui::menu_entry(ui, show, index, &targets);
    ui.separator();
    delete_entry(ui, show, index);
}

/// « Supprimer (N) »: from the plan and the patch, after the question if
/// it is on. Greyed in Live.
fn delete_entry(ui: &mut Ui, show: &Show, index: usize) {
    let fixtures = deleted_by_menu(show, index);
    let label = egui::RichText::new(format!("{}  Supprimer ({})", icon::TRASH, fixtures.len())).color(crate::theme::DANGER);
    if ui
        .add_enabled(show.patch_editable(), egui::Button::new(label))
        .on_hover_text("Retire du plan et du patch (Ctrl+Z pour annuler). « Retirer » dans la vue Patch ne fait que dépatcher.")
        .on_disabled_hover_text(crate::edit_rules::DELETE_LOCKED)
        .clicked()
    {
        crate::fixture_delete::request(ui.ctx(), fixtures);
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Element, Group, Kind};
    use egui::Pos2;

    fn spot(group: Option<usize>) -> Element {
        Element { name: "Lyre".to_owned(), kind: Kind::MovingHead, profile: crate::fixtures::SPOT, group, pos: Pos2::new(1.0, 1.0), address: "—".to_owned(), locked: false, fixture: None, bar: crate::model::Bar::DEFAULT, laser: None }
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

    #[test]
    fn supprimer_acts_on_the_selection_holding_the_fixture_or_on_it_alone() {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        show.elements = vec![spot(None), spot(None), spot(None)];
        show.selection = [0, 2].into_iter().collect();
        assert_eq!(deleted_by_menu(&show, 2), [0, 2]);
        assert_eq!(deleted_by_menu(&show, 1), [1]);
        select_for_menu(&mut show, 2);
        assert_eq!(show.selection.len(), 2, "a right press on a selected fixture keeps the selection");
        select_for_menu(&mut show, 1);
        assert_eq!(show.selection.iter().copied().collect::<Vec<_>>(), [1]);
    }
}
