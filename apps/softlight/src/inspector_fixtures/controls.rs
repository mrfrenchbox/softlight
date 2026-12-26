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
/// appearance, with where it goes on each fixture that has it.
#[must_use]
pub fn commands(show: &Show, selected: &[usize]) -> Vec<(String, Vec<Target>)> {
    let mut found: Vec<(String, Vec<Target>)> = Vec::new();
    for &i in selected {
        let (Some(real), Some(fixture)) = (show.real_types.of(i), show.elements.get(i).and_then(|e| e.fixture)) else { continue };
        for control in &real.courses.controls {
            for (name, value) in &control.commands {
                let target = Target { fixture, channel: control.attribute.clone(), value: crate::real_types::courses::unit(*value) };
                match found.iter_mut().find(|(n, _)| n == name) {
                    Some((_, targets)) => targets.push(target),
                    None => found.push((name.clone(), vec![target])),
                }
            }
        }
    }
    found
}

/// Where a command goes on one fixture.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The fixture's number in the patch.
    pub fixture: u32,
    /// Its control channel's patch attribute.
    pub channel: sl_show::Attribute,
    /// The value the channel takes (0..1).
    pub value: f32,
}

/// Sends a confirmed command: each fixture its own channel and value,
/// held from now.
pub fn send(show: &mut Show, targets: &[Target]) {
    let now = show.now;
    for target in targets {
        show.aids.controls.start(target.fixture, &target.channel, target.value, now);
    }
}

/// The section, when the selection has commands.
pub fn controls_section(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    let found = commands(show, selected);
    if found.is_empty() {
        return;
    }
    let asking = Id::new("softlight-commande-a-confirmer");
    folding_section(ui, "Contrôle", "Contrôle", false, None, |ui| {
        ui.label(RichText::new(format!("Une commande est tenue {HOLD:.0} s puis relâchée ; jamais enregistrée dans une scène.")).small().color(theme::TEXT_FAINT));
        // Kept as an `Option`, read back as one: egui keeps by type.
        let mut waiting = ui.data(|d| d.get_temp::<Option<String>>(asking)).flatten();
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
        let numbers: Vec<u32> = found.iter().flat_map(|(_, f)| f.iter().map(|t| t.fixture)).collect();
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

    /// A show of moving heads: number 8 a « Lyre basique », the others
    /// spots with a « Reset ».
    fn spots(numbers: &[u32]) -> (Show, sl_show::Show) {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        patch.apply(Command::AddType(crate::real_types::courses::tests::hero_spot())).unwrap();
        let hero = patch.patch().types.len() - 1;
        let fixture = |id: u32| Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: if id == 8 { builtin::MOVING_HEAD } else { hero }, mode: 0, address: None, position: Position::default() };
        add(&mut show, &mut patch, numbers.iter().copied().map(fixture).collect(), Kind::MovingHead, &GroupChoice::Without).unwrap();
        crate::real_types::sync(&mut show, &patch);
        (show, patch)
    }

    #[test]
    fn a_reset_goes_to_each_fixture_that_has_one() {
        let (mut show, _patch) = spots(&[7, 8, 9]);
        let found = commands(&show, &[0, 1, 2]);
        assert_eq!(found.len(), 1);
        let (name, fixtures) = &found[0];
        assert_eq!((name.as_str(), fixtures.iter().map(|t| t.fixture).collect::<Vec<_>>()), ("Reset", vec![7, 9]), "the Lyre basique has none");
        show.now = 3.0;
        send(&mut show, fixtures);
        assert!(show.aids.controls.holds(9, 4.0));
        assert!(!show.aids.controls.holds(8, 4.0));
    }

    #[test]
    fn the_question_waits_for_its_answer_then_the_command_goes() {
        let (mut show, _patch) = spots(&[7]);
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut time = 0.0;
        let mut frame = |show: &mut Show, events: Vec<egui::Event>| {
            time += 0.03;
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(340.0, 300.0));
            let input = egui::RawInput { time: Some(time), events, screen_rect: Some(screen), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| controls_section(ui, show, &[0]));
            output.textures_delta.clear();
            output
        };
        let mut click = |show: &mut Show, text: &str| {
            let texts = crate::off_screen::texts_in(&frame(show, Vec::new()));
            let at = texts.iter().find(|(whole, _)| whole == text).map(|(_, area)| area.center()).unwrap_or_else(|| panic!("« {text} » not drawn"));
            // One frame more: a section opens on the next one.
            crate::off_screen::click(at).into_iter().chain([Vec::new()]).for_each(|events| {
                frame(show, events);
            });
        };
        click(&mut show, "CONTRÔLE");
        click(&mut show, "Reset");
        assert!(!show.aids.controls.holds(7, show.now), "nothing goes before the answer");
        click(&mut show, "Annuler");
        assert!(!show.aids.controls.holds(7, show.now));
        click(&mut show, "Reset");
        click(&mut show, "Envoyer");
        assert!(show.aids.controls.holds(7, show.now), "confirmed: sent");
    }
}
