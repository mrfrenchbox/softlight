//! Questions that must be answered before going on: unsaved changes
//! before closing a show, and a recovery copy found at launch.

use std::path::PathBuf;

use egui::{Context, RichText};

use crate::theme;

/// What the user wanted to do when asked about unsaved changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Quit,
    New,
    /// The demonstration show.
    Demo,
    Open(PathBuf),
}

/// An open question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// The show has unsaved changes.
    Unsaved(Intent),
    /// A recovery copy newer than the show was found at launch.
    Recovery { copy: PathBuf, show: Option<PathBuf> },
}

/// The answer, when given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Save,
    DontSave,
    Cancel,
    Recover,
    Ignore,
}

/// Shows the question in the middle of the window, above everything.
pub fn ask(ctx: &Context, question: &Question, show_title: &str) -> Option<Answer> {
    let mut answer = None;
    egui::Modal::new(egui::Id::new("question")).show(ctx, |ui| {
        ui.set_width(420.0);
        match question {
            Question::Unsaved(_) => {
                ui.heading(format!("Enregistrer « {show_title} » ?"));
                ui.label(RichText::new("Le show a des changements qui ne sont pas encore enregistrés.").color(theme::TEXT_MUTED));
                ui.add_space(theme::UNIT);
                ui.horizontal(|ui| {
                    if ui.button("Enregistrer").clicked() {
                        answer = Some(Answer::Save);
                    }
                    if ui.button("Ne pas enregistrer").clicked() {
                        answer = Some(Answer::DontSave);
                    }
                    if ui.button("Annuler").clicked() {
                        answer = Some(Answer::Cancel);
                    }
                });
            }
            Question::Recovery { show, .. } => {
                ui.heading("Copie de secours trouvée");
                let which = show.as_ref().map_or_else(|| "d'un show pas encore enregistré".to_owned(), |p| format!("de « {} »", p.display()));
                ui.label(format!("softlight s'est fermé sans enregistrer. Une copie de secours {which}, plus récente, existe."));
                ui.add_space(theme::UNIT);
                ui.horizontal(|ui| {
                    if ui.button("Récupérer la copie").clicked() {
                        answer = Some(Answer::Recover);
                    }
                    let other = if show.as_ref().is_some_and(|p| p.exists()) { "Garder le show enregistré" } else { "Ignorer la copie" };
                    if ui.button(other).on_hover_text("La copie reste sur le disque jusqu'à ce qu'une nouvelle copie de secours la remplace").clicked() {
                        answer = Some(Answer::Ignore);
                    }
                });
            }
        }
    });
    answer
}
