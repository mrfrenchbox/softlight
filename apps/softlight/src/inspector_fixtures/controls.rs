//! The inspector's « Contrôle » section: the commands of the selected
//! fixtures' control channels (« Reset », « Lampe allumée »…) as buttons.
//! A click asks first (« Envoyer Reset à 3 projecteurs ? »); confirmed,
//! each fixture that has the command gets its own value, held for a few
//! seconds then let go (`patch_bridge::control_hold`). Never stored in a
//! scene, a cue or a timeline. Works in Live too: relighting a lamp during
//! a show must stay possible.
//!
//! Drawn by `fixtures_panel` every frame while fixtures have the focus, on
//! the window's thread. The question waiting for an answer is kept in
//! egui's memory (UI state only).

use egui::{Id, RichText, Ui};

use super::folding_section;
use crate::model::Show;
use crate::patch_bridge::control_hold::HOLD;
use crate::theme;
use crate::widgets::choice_button;

/// The commands of the selection: each name once, in order of first
/// appearance, with each fixture that has it (its patch number and the
/// value it takes).
#[must_use]
pub fn commands(show: &Show, selected: &[usize]) -> Vec<(String, Vec<(u32, f32)>)> {
    let mut found: Vec<(String, Vec<(u32, f32)>)> = Vec::new();
    for &i in selected {
        let (Some(real), Some(number)) = (show.real_types.of(i), show.elements.get(i).and_then(|e| e.fixture)) else { continue };
        for (name, value) in real.courses.controls.iter().flat_map(crate::real_types::courses::Control::commands) {
            match found.iter_mut().find(|(n, _)| *n == name) {
                Some((_, fixtures)) => fixtures.push((number, value)),
                None => found.push((name, vec![(number, value)])),
            }
        }
    }
    found
}

/// Sends a confirmed command: each fixture its own value, held from now.
pub fn send(show: &mut Show, fixtures: &[(u32, f32)]) {
    let now = show.now;
    for (number, value) in fixtures {
        show.aids.controls.start(&[*number], *value, now);
    }
}

/// The section, when the selection has commands.
pub fn controls_section(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    let found = commands(show, selected);
    if found.is_empty() {
        return;
    }
    let asking = Id::new("softlight-commande-a-confirmer");
    folding_section(ui, "Contrôle", "Contrôle", false, |ui| {
        ui.label(RichText::new(format!("Une commande est tenue {HOLD:.0} s puis relâchée ; jamais enregistrée dans une scène.")).small().color(theme::TEXT_FAINT));
        let mut waiting: Option<String> = ui.data(|d| d.get_temp(asking));
        ui.horizontal_wrapped(|ui| {
            for (name, _) in &found {
                if ui.add(choice_button(waiting.as_deref() == Some(name), name)).on_hover_text("Demande confirmation avant d'envoyer").clicked() {
                    waiting = Some(name.clone());
                }
            }
        });
        if let Some((name, fixtures)) = waiting.as_ref().and_then(|w| found.iter().find(|(n, _)| n == w))
            && let Some(confirmed) = confirm(ui, name, fixtures.len())
        {
            if confirmed {
                send(show, fixtures);
            }
            waiting = None;
        }
        ui.data_mut(|d| d.insert_temp(asking, waiting));
        let numbers: Vec<u32> = found.iter().flat_map(|(_, f)| f.iter().map(|(n, _)| *n)).collect();
        if let Some(left) = show.aids.controls.remaining(&numbers, show.now) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Commande en cours : encore {left:.0} s")).color(theme::ACCENT));
                if ui.button("Arrêter").clicked() {
                    show.aids.controls.stop(&numbers);
                }
            });
        }
    });
}

/// The question for a command; `Some(true)` sent, `Some(false)` cancelled,
/// `None` while it waits.
fn confirm(ui: &mut Ui, name: &str, count: usize) -> Option<bool> {
    let whom = if count == 1 { "1 projecteur".to_owned() } else { format!("{count} projecteurs") };
    let mut answer = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("Envoyer « {name} » à {whom} ?")).color(theme::TEXT));
        if ui.button("Envoyer").clicked() {
            answer = Some(true);
        }
        if ui.button("Annuler").clicked() {
            answer = Some(false);
        }
    });
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;
    use crate::patch_bridge::{GroupChoice, add};
    use sl_show::{Command, Fixture, FixtureId, Position, builtin};

    #[test]
    fn a_reset_goes_to_each_fixture_that_has_one() {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        patch.apply(Command::AddType(crate::real_types::courses::tests::hero_spot())).unwrap();
        let hero = patch.patch().types.len() - 1;
        let fixture = |id: u32, ty: usize| Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode: 0, address: None, position: Position::default() };
        add(&mut show, &mut patch, vec![fixture(7, hero), fixture(8, builtin::MOVING_HEAD), fixture(9, hero)], Kind::MovingHead, &GroupChoice::Without).unwrap();
        crate::real_types::sync(&mut show, &patch);
        let found = commands(&show, &[0, 1, 2]);
        assert_eq!(found.len(), 1);
        let (name, fixtures) = &found[0];
        assert_eq!((name.as_str(), fixtures.iter().map(|(n, _)| *n).collect::<Vec<_>>()), ("Reset", vec![7, 9]), "the Lyre basique has none");
        show.now = 3.0;
        send(&mut show, fixtures);
        assert!(show.aids.controls.value(9, 4.0).is_some());
        assert!(show.aids.controls.value(8, 4.0).is_none());
    }
}
