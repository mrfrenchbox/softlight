//! Asking before deleting fixtures: « Supprimer 3 projecteurs ? »,
//! Supprimer (Entrée) or Annuler (Échap), and a « Ne plus demander » box
//! that turns the question off on this computer (a user preference, kept
//! by `Files`; the ☰ menu turns it back on). Ctrl+Z stays the safety net
//! either way.
//!
//! A view that offers « Supprimer » only leaves a request in egui's
//! memory (`request`, or `request_from_patch` for a fixture of the patch
//! that is on no plan): the plan's and the lists' right-click menus, the
//! Delete and Backspace keys (`DesignApp::run`), the inspector, the
//! palette, the Patch view.
//! `serve`, called once per frame by `DesignApp::serve_delete`, takes it,
//! refuses it (Live, padlocks), deletes at once when the question is off,
//! or shows the question until it is answered. While it is on screen
//! (`asking`) the window runs no shortcut, palette entry nor action, and
//! a new request is dropped. « Supprimer » has the keyboard focus: Enter
//! answers through it; a raw Enter counts only when no widget has the
//! focus (Enter on « Ne plus demander » or « Annuler » never deletes), a
//! held key's repeats never count, and Escape always cancels. On the
//! window's thread, under the application's lock.

use egui::{Event, Id, Key, PointerButton, RichText};
use egui_phosphor::regular as icon;
use sl_show::FixtureId;

use super::{Wanted, delete_wanted, question, refusal};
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

/// What a view asked to delete.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    /// Fixtures of the plan, by canvas number.
    Plan(Vec<usize>),
    /// Fixtures of the patch, by patch number (the Patch view's rows).
    Patch(Vec<FixtureId>),
}

/// Asks for the fixtures at `indices` (canvas numbers) to be deleted:
/// served at the end of this frame or the next (`serve`).
pub fn request(ctx: &egui::Context, indices: impl IntoIterator<Item = usize>) {
    leave(ctx, Asked::Plan(indices.into_iter().collect()));
}

/// Asks for the patch fixtures `ids` to be deleted, from the patch and
/// from the plan (the « Supprimer » of a Patch view row on no plan).
pub fn request_from_patch(ctx: &egui::Context, ids: impl IntoIterator<Item = FixtureId>) {
    leave(ctx, Asked::Patch(ids.into_iter().collect()));
}

/// Leaves a request, and makes sure a frame comes to serve it.
fn leave(ctx: &egui::Context, asked: Asked) {
    ctx.data_mut(|d| d.insert_temp(request_id(), asked));
    ctx.request_repaint();
}

/// Whether the question is on screen: the window then runs no shortcut,
/// no palette entry and no action (`DesignApp::frame`).
#[must_use]
pub fn asking(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.get_temp::<Pending>(pending_id()).is_some())
}

/// What the deletion asked about looked like: deleting goes ahead only if
/// it is still the same (same fixtures, same links to the patch, same
/// patch).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sign {
    /// The names, plan then patch.
    names: Vec<String>,
    /// The patch fixture each plan fixture drives.
    links: Vec<Option<u32>>,
    /// How many fixtures the plan has.
    elements: usize,
    /// The patch's revision.
    revision: u64,
}

impl Sign {
    fn of(show: &Show, patch: &sl_show::Show, wanted: &Wanted) -> Self {
        Self {
            names: wanted.names(show, patch),
            links: wanted.indices.iter().map(|i| show.elements.get(*i).and_then(|e| e.fixture)).collect(),
            elements: show.elements.len(),
            revision: patch.revision(),
        }
    }
}

/// A deletion waiting for its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    /// What it deletes.
    wanted: Wanted,
    /// What it looked like when asked.
    sign: Sign,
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

/// The answer from this frame's buttons and keys. `enter`: a fresh Enter
/// (not a repeat) while no widget has the focus; it counts only once the
/// question was seen in an earlier frame, and a cancel wins over it.
#[must_use]
pub const fn answer(seen: bool, delete_clicked: bool, enter: bool, cancelled: bool) -> Option<Choice> {
    if delete_clicked {
        Some(Choice::Delete)
    } else if cancelled {
        Some(Choice::Cancel)
    } else if seen && enter {
        Some(Choice::Delete)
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
    /// controller's Flash, the menus) must forget.
    pub deleted: bool,
}

/// Takes this frame's request and shows the question while one waits
/// (see the module's header). `ask`: whether to ask first.
pub fn serve(ctx: &egui::Context, show: &mut Show, patch: &mut sl_show::Show, ask: bool) -> Served {
    let waiting = asking(ctx);
    let taken = ctx.data_mut(|d| {
        let asked = d.get_temp::<Asked>(request_id());
        d.remove::<Asked>(request_id());
        asked
    });
    if let Some(asked) = taken
        && !waiting
    {
        let wanted = match asked {
            Asked::Plan(indices) => Wanted::on_plan(show, indices),
            Asked::Patch(ids) => Wanted::from_patch(show, patch, &ids),
        };
        if let Some(why) = refusal(show, &wanted.indices) {
            return Served { message: Some((why, true)), ..Served::default() };
        }
        if !ask || wanted.is_empty() {
            return finish(show, patch, &wanted, false);
        }
        let sign = Sign::of(show, patch, &wanted);
        ctx.data_mut(|d| d.insert_temp(pending_id(), Pending { wanted, sign, seen: false, stop_asking: false }));
    }
    let Some(mut pending) = ctx.data_mut(|d| d.get_temp::<Pending>(pending_id())) else { return Served::default() };
    match show_question(ctx, &mut pending) {
        None => {
            pending.seen = true;
            ctx.data_mut(|d| d.insert_temp(pending_id(), pending));
            Served::default()
        }
        Some(choice) => {
            ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
            if choice == Choice::Delete { confirmed(show, patch, &pending) } else { Served::default() }
        }
    }
}

/// The deletion the question was answered for, if the show is still the
/// one it asked about.
fn confirmed(show: &mut Show, patch: &mut sl_show::Show, pending: &Pending) -> Served {
    if Sign::of(show, patch, &pending.wanted) != pending.sign {
        return Served { message: Some(("Le show a changé pendant la question : rien n'a été supprimé".to_owned(), true)), ..Served::default() };
    }
    finish(show, patch, &pending.wanted, pending.stop_asking)
}

/// Deletes, and says how it went.
fn finish(show: &mut Show, patch: &mut sl_show::Show, wanted: &Wanted, stop_asking: bool) -> Served {
    match delete_wanted(show, patch, wanted) {
        Ok(line) => {
            let line = if stop_asking { format!("{line} · question désactivée (menu ☰ pour la remettre)") } else { line };
            Served { message: Some((line, false)), stop_asking, deleted: true }
        }
        Err(why) => Served { message: Some((why, true)), ..Served::default() },
    }
}

/// Whether `key` went down this frame, a held key's repeats left out.
fn fresh_press(ctx: &egui::Context, key: Key) -> bool {
    ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Key { key: k, pressed: true, repeat: false, .. } if *k == key)))
}

/// The question, drawn over everything. Returns the answer, if any.
fn show_question(ctx: &egui::Context, pending: &mut Pending) -> Option<Choice> {
    // A focused button takes Enter and Space as a click, repeats included.
    let fresh_enter = fresh_press(ctx, Key::Enter);
    let fresh_key = fresh_enter || fresh_press(ctx, Key::Space);
    let mut delete_clicked = false;
    let mut cancel_clicked = false;
    let names = &pending.sign.names;
    let modal = egui::Modal::new(Id::new("softlight-supprimer-projecteurs")).show(ctx, |ui| {
        ui.set_width(WIDTH);
        ui.heading(question(names));
        ui.add_space(theme::UNIT * 0.5);
        if names.len() > 1 {
            ui.label(RichText::new(listed(names)).color(theme::TEXT_MUTED));
        }
        ui.label(RichText::new("Ils quittent le plan et le patch. Ctrl+Z les remet, avec leur adresse, leurs groupes, leurs réglages et leurs assignations MIDI.").small().color(theme::TEXT_FAINT));
        ui.add_space(theme::UNIT * 0.5);
        ui.checkbox(&mut pending.stop_asking, "Ne plus demander").on_hover_text("Supprime aussitôt, sans cette question. Pour la remettre : menu ☰, « Demander avant de supprimer des projecteurs ».");
        ui.add_space(theme::UNIT * 0.5);
        ui.horizontal(|ui| {
            let delete = egui::Button::new(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::BG_CANVAS)).fill(theme::DANGER).shortcut_text("Entrée");
            let response = ui.add(delete);
            if !pending.seen {
                response.request_focus();
            }
            delete_clicked = response.clicked_by(PointerButton::Primary) || (response.clicked() && fresh_key);
            cancel_clicked = ui.add(egui::Button::new("Annuler").shortcut_text("Échap")).clicked();
        });
    });
    let focused = ctx.memory(|m| m.focused().is_some());
    let escape = ctx.input(|i| i.key_pressed(Key::Escape));
    answer(pending.seen, delete_clicked, fresh_enter && !focused, cancel_clicked || escape || modal.should_close())
}

/// The names listed under the question: the first ones, then a count.
fn listed(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().take(NAMES_SHOWN).map(String::as_str).collect();
    let more = names.len().saturating_sub(NAMES_SHOWN);
    if more > 0 { format!("{} et {more} autre(s)", shown.join(", ")) } else { shown.join(", ") }
}

#[cfg(test)]
mod tests;
