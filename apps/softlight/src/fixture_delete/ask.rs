//! Asking before deleting fixtures: « Supprimer 3 projecteurs ? »,
//! Supprimer (Entrée) or Annuler (Échap), and a « Ne plus demander » box
//! that turns the question off on this computer (a user preference, kept
//! by `Files`; the ☰ menu turns it back on). Ctrl+Z stays the safety net
//! either way.
//!
//! A view that offers « Supprimer » only leaves a request in egui's
//! memory (`request`): the plan's and the lists' right-click menus, the
//! Delete and Backspace keys (`DesignApp::run`), the inspector, the
//! palette. `serve`, called once per frame by `DesignApp::serve_delete`,
//! takes it, refuses it (Live, padlocks), deletes at once when the
//! question is off, or shows the question until it is answered. On the
//! window's thread, under the application's lock.

use egui::{Id, Key, RichText};
use egui_phosphor::regular as icon;

use super::{delete, question, refusal};
use crate::model::Show;
use crate::theme;

/// The most fixture names the question lists; the rest are counted.
const NAMES_SHOWN: usize = 8;
/// The question's width, in points.
const WIDTH: f32 = 400.0;

/// Where a request waits in egui's memory until `serve` takes it.
fn request_id() -> Id {
    Id::new("softlight-supprimer-demande")
}

/// Where the question on screen keeps what it asks about.
fn pending_id() -> Id {
    Id::new("softlight-supprimer-question")
}

/// Asks for the fixtures at `indices` (canvas numbers) to be deleted:
/// served at the end of this frame or the next (`serve`).
pub fn request(ctx: &egui::Context, indices: impl IntoIterator<Item = usize>) {
    let indices: Vec<usize> = indices.into_iter().collect();
    ctx.data_mut(|d| d.insert_temp(request_id(), indices));
}

/// A deletion waiting for its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    /// The fixtures, by canvas number.
    indices: Vec<usize>,
    /// Their names when asked: the show must still be the same to delete.
    names: Vec<String>,
    /// The question was on screen in an earlier frame: Enter may answer it
    /// (the Enter that chose « Supprimer » in the palette must not).
    seen: bool,
    /// « Ne plus demander » is ticked.
    stop_asking: bool,
}

/// What the user answered this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// « Supprimer » or Enter.
    Delete,
    /// « Annuler », Escape or a click beside the question.
    Cancel,
}

/// The answer from this frame's buttons and keys. Enter counts only once
/// the question was seen in an earlier frame.
#[must_use]
pub const fn answer(seen: bool, delete_clicked: bool, enter: bool, cancelled: bool) -> Option<Choice> {
    if delete_clicked || (seen && enter) {
        Some(Choice::Delete)
    } else if cancelled {
        Some(Choice::Cancel)
    } else {
        None
    }
}

/// What `serve` did this frame, for the window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Served {
    /// The status bar's line, and whether it is an error.
    pub message: Option<(String, bool)>,
    /// « Ne plus demander » was ticked when deleting: the question is off.
    pub stop_asking: bool,
    /// Fixtures were deleted: what remembered them by number (a
    /// controller's Flash) must forget.
    pub deleted: bool,
}

/// Takes this frame's request and shows the question while one waits
/// (see the module's header). `ask`: whether to ask first.
pub fn serve(ctx: &egui::Context, show: &mut Show, patch: &mut sl_show::Show, ask: bool) -> Served {
    let mut served = Served::default();
    if let Some(indices) = ctx.data_mut(|d| d.remove_temp::<Vec<usize>>(request_id())) {
        let mut indices: Vec<usize> = indices.into_iter().filter(|i| *i < show.elements.len()).collect();
        indices.sort_unstable();
        indices.dedup();
        if let Some(why) = refusal(show, &indices) {
            served.message = Some((why, true));
        } else if ask && !indices.is_empty() {
            let names = names_of(show, &indices);
            ctx.data_mut(|d| d.insert_temp(pending_id(), Pending { indices, names, seen: false, stop_asking: false }));
        } else {
            return finish(show, patch, &indices, false);
        }
    }
    let Some(mut pending) = ctx.data_mut(|d| d.get_temp::<Pending>(pending_id())) else { return served };
    match show_question(ctx, &mut pending) {
        None => {
            pending.seen = true;
            ctx.data_mut(|d| d.insert_temp(pending_id(), pending));
        }
        Some(choice) => {
            ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
            if choice == Choice::Delete {
                return confirmed(show, patch, &pending);
            }
        }
    }
    served
}

/// The deletion the question was answered for, if the show is still the
/// one it asked about.
fn confirmed(show: &mut Show, patch: &mut sl_show::Show, pending: &Pending) -> Served {
    if names_of(show, &pending.indices) != pending.names {
        return Served { message: Some(("Le show a changé pendant la question : rien n'a été supprimé".to_owned(), true)), ..Served::default() };
    }
    finish(show, patch, &pending.indices, pending.stop_asking)
}

/// Deletes, and says how it went.
fn finish(show: &mut Show, patch: &mut sl_show::Show, indices: &[usize], stop_asking: bool) -> Served {
    match delete(show, patch, indices) {
        Ok(line) => {
            let line = if stop_asking { format!("{line} · question désactivée (menu ☰ pour la remettre)") } else { line };
            Served { message: Some((line, false)), stop_asking, deleted: true }
        }
        Err(why) => Served { message: Some((why, true)), ..Served::default() },
    }
}

/// The names of the fixtures at `indices` (« ? » for one not there).
fn names_of(show: &Show, indices: &[usize]) -> Vec<String> {
    indices.iter().map(|i| show.elements.get(*i).map_or_else(|| "?".to_owned(), |e| e.name.clone())).collect()
}

/// The question, drawn over everything. Returns the answer, if any.
fn show_question(ctx: &egui::Context, pending: &mut Pending) -> Option<Choice> {
    let mut delete_clicked = false;
    let mut cancel_clicked = false;
    let modal = egui::Modal::new(Id::new("softlight-supprimer-projecteurs")).show(ctx, |ui| {
        ui.set_width(WIDTH);
        ui.heading(question(&pending.names));
        ui.add_space(theme::UNIT * 0.5);
        let listed: Vec<&str> = pending.names.iter().take(NAMES_SHOWN).map(String::as_str).collect();
        let more = pending.names.len().saturating_sub(NAMES_SHOWN);
        let list = if more > 0 { format!("{} et {more} autre(s)", listed.join(", ")) } else { listed.join(", ") };
        if pending.names.len() > 1 {
            ui.label(RichText::new(list).color(theme::TEXT_MUTED));
        }
        ui.label(RichText::new("Ils quittent le plan et le patch. Ctrl+Z les remet, avec leur adresse, leurs groupes, leurs réglages et leurs assignations MIDI.").small().color(theme::TEXT_FAINT));
        ui.add_space(theme::UNIT * 0.5);
        ui.checkbox(&mut pending.stop_asking, "Ne plus demander").on_hover_text("Supprime aussitôt, sans cette question. Pour la remettre : menu ☰, « Demander avant de supprimer des projecteurs ».");
        ui.add_space(theme::UNIT * 0.5);
        ui.horizontal(|ui| {
            let delete = egui::Button::new(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::BG_CANVAS)).fill(theme::DANGER).shortcut_text("Entrée");
            delete_clicked = ui.add(delete).clicked();
            cancel_clicked = ui.add(egui::Button::new("Annuler").shortcut_text("Échap")).clicked();
        });
    });
    let (enter, escape) = ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    answer(pending.seen, delete_clicked, enter, cancel_clicked || escape || modal.should_close())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_answers_only_a_question_already_seen() {
        assert_eq!(answer(false, false, true, false), None, "the Enter that asked does not answer");
        assert_eq!(answer(true, false, true, false), Some(Choice::Delete));
        assert_eq!(answer(false, true, false, false), Some(Choice::Delete), "a click always answers");
        assert_eq!(answer(false, false, false, true), Some(Choice::Cancel));
        assert_eq!(answer(true, false, false, false), None, "waiting");
    }

    fn frame(ctx: &egui::Context, show: &mut Show, patch: &mut sl_show::Show, ask: bool, events: Vec<egui::Event>) -> Served {
        let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
        let mut served = Served::default();
        let mut output = ctx.run_ui(input, |ui| served = serve(ui.ctx(), show, patch, ask));
        output.textures_delta.clear();
        served
    }

    fn key(key: Key) -> egui::Event {
        egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }
    }

    fn demo() -> (Show, sl_show::Show) {
        (Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux")), sl_show::Show::new())
    }

    #[test]
    fn the_question_waits_for_enter_then_deletes() {
        let (mut show, mut patch) = demo();
        let ctx = egui::Context::default();
        let count = show.elements.len();
        request(&ctx, [0, 3, 3]);
        let first = frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]);
        assert_eq!((first.message, show.elements.len()), (None, count), "asked, nothing deleted by the Enter that asked");
        let answered = frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]);
        assert_eq!(show.elements.len(), count - 2);
        assert!(answered.deleted && answered.message.is_some_and(|(line, error)| line.contains("2 projecteurs supprimés") && !error));
        assert_eq!(frame(&ctx, &mut show, &mut patch, true, Vec::new()), Served::default(), "the question is gone");
    }

    #[test]
    fn escape_deletes_nothing_and_without_the_question_it_is_at_once() {
        let (mut show, mut patch) = demo();
        let ctx = egui::Context::default();
        let count = show.elements.len();
        request(&ctx, [1]);
        frame(&ctx, &mut show, &mut patch, true, Vec::new());
        frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Escape)]);
        assert_eq!(show.elements.len(), count);
        assert_eq!(frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]), Served::default(), "nothing waits any more");
        request(&ctx, [1]);
        let at_once = frame(&ctx, &mut show, &mut patch, false, Vec::new());
        assert!(at_once.deleted && show.elements.len() == count - 1);
    }

    #[test]
    fn a_refusal_is_said_at_once_without_a_question() {
        let (mut show, mut patch) = demo();
        let ctx = egui::Context::default();
        show.mode = crate::model::Mode::Live;
        request(&ctx, [0]);
        let refused = frame(&ctx, &mut show, &mut patch, true, Vec::new());
        assert!(refused.message.is_some_and(|(line, error)| line.contains("Live") && error));
        assert_eq!(frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]), Served::default());
    }
}
