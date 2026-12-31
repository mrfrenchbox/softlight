//! Questions that must be answered before going on: unsaved changes
//! before closing a show, a recovery copy found at launch or when its
//! show is opened, and the files an opened show cannot find.
//!
//! `files.rs` holds the question and draws it every frame while it waits
//! (`DesignApp::follow_files`), on the window's thread. Meanwhile the
//! window's shortcuts, actions and dropped files do nothing; the blackout
//! key still works.

use std::path::PathBuf;

use egui::{Context, RichText};

use crate::missing_files::Missing;
use crate::theme;

/// What the user wanted to do when asked about unsaved changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// Close softlight.
    Quit,
    /// A new, empty show.
    New,
    /// The demonstration show.
    Demo,
    /// The show file at this path.
    Open(PathBuf),
}

/// An open question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// The show has unsaved changes.
    Unsaved(Intent),
    /// A recovery copy newer than the show was found, at launch or when
    /// that show was opened. `copy` is its path; `show` is the show it
    /// belongs to (`None`: a show never saved).
    Recovery { copy: PathBuf, show: Option<PathBuf> },
    /// The show just opened needs files neither the disk nor its own
    /// copies could give (`missing_files.rs`).
    Missing(Missing),
}

/// The answer, when given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Unsaved changes: save (asking where if needed), and go on once saved.
    Save,
    /// Unsaved changes: go on, losing them.
    DontSave,
    /// Unsaved changes: do nothing.
    Cancel,
    /// Recovery copy: open it in place of the show.
    Recover,
    /// Recovery copy: keep the show as it is; the copy stays on disk.
    Ignore,
    /// Missing files: look for them around the show's own file.
    SearchNearby,
    /// Missing files: pick a folder to look for them in.
    SearchFolder,
    /// Missing files: go on without them.
    Continue,
}

/// How many missing files the alert names before « et N autres ».
const LISTED: usize = 8;

/// Shows the question in the middle of the window, above everything.
/// Returns the answer on the frame it is given. `may_search`: a folder
/// dialog may open (not in Live mode). `on_disk`: the show has a file, so
/// a folder to look in.
pub fn ask(ctx: &Context, question: &Question, show_title: &str, (may_search, on_disk): (bool, bool)) -> Option<Answer> {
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
            Question::Missing(missing) => answer = missing_alert(ui, missing, show_title, (may_search, on_disk)),
        }
    });
    answer
}

/// The alert for the files a show cannot find: what is missing, and the
/// choice to let softlight look for it around the show, to pick a folder,
/// or to go on without.
fn missing_alert(ui: &mut egui::Ui, missing: &Missing, show_title: &str, (may_search, on_disk): (bool, bool)) -> Option<Answer> {
    let mut answer = None;
    ui.heading("Il manque des fichiers à ce show");
    ui.label(RichText::new(format!("« {show_title} » en a besoin, et softlight ne les trouve ni dans ce dossier ni dans le show lui-même.")).color(theme::DANGER));
    ui.add_space(theme::UNIT);
    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
        listing(ui, "Matériaux", &missing.materials);
        let media: Vec<String> = missing.media.iter().map(|p| p.display().to_string()).collect();
        listing(ui, "Images, vidéos et morceaux", &media);
    });
    ui.add_space(theme::UNIT);
    ui.label(RichText::new("Les matériaux retrouvés sont copiés dans ton dossier de matériaux, sans écraser un fichier qui y est. Les images, vidéos et morceaux retrouvés restent où ils sont.").color(theme::TEXT_MUTED));
    ui.add_space(theme::UNIT);
    ui.horizontal_wrapped(|ui| {
        if on_disk {
            let nearby = ui.add_enabled(may_search, egui::Button::new("Les chercher pour moi"));
            if nearby.on_hover_text("Dans le dossier du show et ses sous-dossiers, par le nom des fichiers").on_disabled_hover_text(crate::edit_rules::FILE_ACTION_LOCKED).clicked() {
                answer = Some(Answer::SearchNearby);
            }
        }
        let search = ui.add_enabled(may_search, egui::Button::new("Choisir le dossier…"));
        if search.clicked() {
            answer = Some(Answer::SearchFolder);
        }
        if !may_search {
            search.on_disabled_hover_text(crate::edit_rules::FILE_ACTION_LOCKED);
        }
        if ui.button("Continuer sans").on_hover_text("Les éléments qui manquent restent à leur place dans le show, vides, en attendant leur fichier").clicked() {
            answer = Some(Answer::Continue);
        }
    });
    answer
}

/// One titled list of names, cut after `LISTED`.
fn listing(ui: &mut egui::Ui, title: &str, names: &[String]) {
    let total = names.len();
    if total == 0 {
        return;
    }
    ui.label(RichText::new(format!("{title} ({total})")).strong());
    for name in names.iter().take(LISTED) {
        ui.label(format!("  {name}"));
    }
    if total > LISTED {
        ui.label(RichText::new(format!("  … et {} autres", total - LISTED)).color(theme::TEXT_MUTED));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_of_the_missing_files_alert() {
        let missing = Missing { materials: vec!["vague.fs".to_owned()], media: vec!["/media/cle/show/boucle.mp4".into(), "/media/cle/show/logo.png".into()] };
        for (name, on_disk) in [("fichiers-manquants", true), ("fichiers-manquants-sans-dossier", false)] {
            crate::off_screen::picture(name, egui::Vec2::new(420.0, 300.0), &[], |ui| {
                missing_alert(ui, &missing, "Show d'essai", (true, on_disk));
            });
        }
    }
}
