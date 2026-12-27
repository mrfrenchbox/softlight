//! Under the Patch view's table: the plan's fixtures « hors patch », those
//! no patch fixture stands behind (never patched, like the demo's, or
//! taken out of the patch by an older softlight). They get no DMX. Each
//! can be selected and located like the table's, and deleted from here,
//! through the same question and undo step as anywhere
//! (`fixture_delete::request`).
//!
//! Drawn by `patch_view::patch_view` every frame the Patch view is shown,
//! on the window's thread: one pass over the plan and the patch per frame,
//! the rows drawn only while the section is open.

use std::collections::HashSet;

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use crate::edit_rules::DELETE_LOCKED;
use crate::model::Show;
use crate::patch_bridge::kind_label;
use crate::theme;

/// The plan's fixtures no patch fixture stands behind, by canvas number.
#[must_use]
pub fn off_patch(show: &Show, patch: &sl_show::Patch) -> Vec<usize> {
    let numbers: HashSet<u32> = patch.fixtures.iter().map(|f| f.id.0).collect();
    (0..show.elements.len()).filter(|i| show.elements[*i].fixture.is_none_or(|n| !numbers.contains(&n))).collect()
}

/// The section, folded at first: a line saying what they are, « Supprimer
/// les N », then one row per fixture with its own « Localiser » and
/// « Supprimer ».
pub fn section(ui: &mut Ui, show: &mut Show, patch: &sl_show::Patch, editable: bool) {
    let listed = off_patch(show, patch);
    if listed.is_empty() {
        return;
    }
    ui.add_space(theme::UNIT * 2.0);
    egui::CollapsingHeader::new(format!("Sur le plan, hors patch ({})", listed.len())).id_salt("hors-patch").default_open(false).show(ui, |ui| {
        ui.label(RichText::new("Ces projecteurs sont sur le plan sans être dans le patch : ils ne reçoivent pas de DMX. « Supprimer » les retire du plan (même question qu'ailleurs, Ctrl+Z les remet). Pour en piloter un : « Ajouter » le même modèle au patch.").small().color(theme::TEXT_FAINT));
        let all = format!("{} Supprimer les {}", icon::TRASH, listed.len());
        if ui.add_enabled(editable, egui::Button::new(all)).on_disabled_hover_text(DELETE_LOCKED).clicked() {
            crate::fixture_delete::request(ui.ctx(), listed.iter().copied());
        }
        egui::Grid::new("hors-patch-liste").striped(true).num_columns(4).spacing([theme::UNIT * 2.0, theme::UNIT * 0.5]).show(ui, |ui| {
            for index in listed {
                let Some(element) = show.elements.get(index) else { continue };
                let (name, kind) = (element.name.clone(), element.kind);
                super::selecting_text(ui, show, &[index], &name);
                ui.label(RichText::new(kind_label(kind)).color(theme::TEXT_MUTED));
                super::locate_button(ui, show, &[index]);
                let delete = egui::Button::new(RichText::new(format!("{} Supprimer", icon::TRASH)).small());
                if ui.add_enabled(editable, delete).on_hover_text("Le retirer du plan").on_disabled_hover_text(DELETE_LOCKED).clicked() {
                    crate::fixture_delete::request(ui.ctx(), [index]);
                }
                ui.end_row();
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_plan_fixtures_no_patch_fixture_stands_behind_are_listed() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let count = show.elements.len();
        let mut patch = sl_show::Patch { types: sl_show::builtin::types(), fixtures: Vec::new() };
        assert_eq!(off_patch(&show, &patch).len(), count, "the demo: never patched");
        show.elements[2].fixture = Some(7);
        show.elements[3].fixture = Some(8);
        let at = sl_show::Address { universe: 1, channel: 1 };
        patch.fixtures.push(sl_show::Fixture { id: sl_show::FixtureId(7), name: "Spot".to_owned(), fixture_type: sl_show::builtin::RGB, mode: 0, address: Some(at), position: sl_show::Position::default() });
        let listed = off_patch(&show, &patch);
        assert_eq!(listed.len(), count - 1, "fixture 7 is in the patch");
        assert!(!listed.contains(&2) && listed.contains(&3), "8 was taken out of the patch: listed");
    }
}
