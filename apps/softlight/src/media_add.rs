//! « Ajouter »: images and videos of the disk into the library, by the
//! button of the media grid and of the Médias tab (files, or a whole
//! folder with those inside it), or dropped on the window. Decided with
//! the user on 26 December 2026 (`docs/vagues/suite-2026-12-26.md`). The
//! files are pointed to where they are, never copied.
//!
//! In three moments, all on the window's thread:
//! - `button` leaves what is asked (`deferred::Ask`): the dialog opens once
//!   the frame is over;
//! - `gather` then reads the folders, the application's lock released
//!   (`deferred::Deferred::run`);
//! - `DesignApp::media_gathered` puts the new media at the end of the
//!   library, under the lock: one step of the history. The line it leaves
//!   (`Show::media_added`, drawn by `told_line`) offers « Annuler l'ajout »;
//!   `DesignApp::follow_added`, every frame, carries that out and takes the
//!   line away once it says nothing true any more.

use std::collections::{BTreeSet, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use egui::text::{LayoutJob, TextFormat};
use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use crate::deferred::{self, Ask};
use crate::folder_walk::{MAX_ENTRIES, files_under};
use crate::history::{Answer, Way};
use crate::media::{self, Media, Source};
use crate::model::{Focus, Show, Tab};
use crate::theme;

/// How many folders deep a folder is added: packs inside packs.
const MAX_DEPTH: usize = 16;
/// The most media added at once: beyond, a disk was picked rather than a
/// folder of loops.
const MAX_ADDED: usize = 2_000;
/// Seconds a line stays when it has nothing to take back.
const LINE_STAYS: f64 = 8.0;

/// Where a menu entry's second line starts: under its name, past the icon.
const UNDER_NAME: f32 = 20.0;

/// What a folder dropped in Live is answered.
const FOLDER_LOCKED: &str = "Mode Live : repasse en Édition (touche E) pour ajouter un dossier entier, le lire peut figer les sorties un moment.";

/// What was picked or dropped, once the disk was read (`gather`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gathered {
    /// The images and videos, in the order they join the library.
    files: Vec<PathBuf>,
    /// The names of the folders among what was picked.
    folders: Vec<String>,
    /// How many folders inside those hold an image or a video.
    inside: usize,
    /// How many folders the system would not read.
    unread: usize,
    /// Nothing is to be added, and why.
    refused: Option<String>,
}

/// Reads what was picked or dropped: the images and videos among `paths`,
/// and those of the folders. Live reads no folder (`read_folders`): it
/// takes as long as the disk needs, and the output windows wait. Reads
/// the disk: not for the application's lock.
#[must_use]
pub fn gather(paths: &[PathBuf], read_folders: bool) -> Gathered {
    let mut found = Gathered::default();
    for path in paths {
        if !path.is_dir() {
            found.files.extend(is_media(path).then(|| path.clone()));
        } else if read_folders {
            found.read(path);
        } else {
            found.refused = Some(FOLDER_LOCKED.to_owned());
        }
    }
    if found.files.len() > MAX_ADDED {
        found.refused = Some(format!("{} médias d'un coup, c'est trop ({MAX_ADDED} au plus) : rien n'a été ajouté. Choisis un dossier plus petit.", found.files.len()));
    }
    found.files.sort_by_cached_key(|f| f.to_string_lossy().to_lowercase());
    found
}

fn is_media(path: &Path) -> bool {
    media::from_file(path).is_some()
}

/// « 1 média », « 9 médias ».
fn count(n: usize, one: &str, several: &str) -> String {
    format!("{n} {}", if n > 1 { several } else { one })
}

impl Gathered {
    /// Adds what `folder` and those inside it hold.
    fn read(&mut self, folder: &Path) {
        let name = crate::media_grid::folder_name(folder);
        let walk = files_under(folder, MAX_DEPTH, MAX_ENTRIES);
        if walk.cut {
            self.refused = Some(format!("Dossier « {name} » trop grand (plus de {MAX_ENTRIES} fichiers) : rien n'a été ajouté. Choisis un dossier plus petit."));
        }
        let media: Vec<PathBuf> = walk.files.into_iter().filter(|f| is_media(f)).collect();
        self.inside += media.iter().filter_map(|f| f.parent()).filter(|p| *p != folder).collect::<BTreeSet<_>>().len();
        self.unread += walk.unread;
        self.folders.push(name);
        self.files.extend(media);
    }

    /// Where the media come from, before what became of them: nothing for
    /// files picked one by one.
    fn origin(&self) -> String {
        let folders = match self.folders.as_slice() {
            [] => return String::new(),
            [one] => format!("Dossier « {one} »"),
            several => format!("{} dossiers", several.len()),
        };
        let inside = if self.inside == 0 { String::new() } else { format!(", {}", count(self.inside, "sous-dossier", "sous-dossiers")) };
        format!("{folders}{inside} : ")
    }

    /// What is said once `new` media were added and `known` were in the
    /// library already, and whether something went wrong.
    fn told(&self, new: usize, known: usize) -> (String, bool) {
        if let Some(why) = &self.refused {
            return (why.clone(), true);
        }
        let unread = if self.unread == 0 { String::new() } else { format!(" · {}", count(self.unread, "dossier illisible", "dossiers illisibles")) };
        let text = match (new, known) {
            (0, 0) => format!("{}ni image ni vidéo, rien n'a été ajouté", self.origin()),
            (0, _) => "Tout est déjà là : rien n'a été ajouté".to_owned(),
            (_, 0) => format!("{}{}", self.origin(), count(new, "média ajouté", "médias ajoutés")),
            _ => format!("{}{}, {known} déjà là", self.origin(), count(new, "média ajouté", "médias ajoutés")),
        };
        (format!("{text}{unread}"), self.unread > 0)
    }
}

/// The line shown after media were added, or taken back.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    text: String,
    /// Something went wrong: another colour.
    error: bool,
    /// The library entries added, which « Annuler l'ajout » takes back.
    /// Empty: nothing to take back.
    new: Range<usize>,
    /// No view has scrolled to them yet.
    unseen: bool,
    /// « Annuler l'ajout » was clicked.
    take_back: bool,
    /// When the line goes, with nothing to take back (`Show::now`).
    until: f64,
}

impl Added {
    /// A line with nothing to take back.
    fn said(text: String, error: bool, now: f64) -> Self {
        Self { text, error, new: 0..0, unseen: false, take_back: false, until: now + LINE_STAYS }
    }
}

/// Puts the media of `gathered` that the library has not at its end.
/// Returns the line that says so.
fn add(show: &mut Show, gathered: &Gathered) -> Added {
    let start = show.library.len();
    if gathered.refused.is_none() {
        let file = |m: &Media| if let Source::File(path) = &m.source { Some(path.clone()) } else { None };
        let mut known: HashSet<PathBuf> = show.library.iter().filter_map(file).collect();
        show.library.extend(gathered.files.iter().filter(|f| known.insert((*f).clone())).filter_map(|f| media::from_file(f)));
    }
    let new = start..show.library.len();
    let (text, error) = gathered.told(new.len(), gathered.files.len() - new.len());
    Added { unseen: !new.is_empty(), new, ..Added::said(text, error, show.now) }
}

/// What is said once the undo asked by « Annuler l'ajout » of `new`
/// answered: they are gone, or why not.
fn taken_back(show: &Show, new: &Range<usize>, answer: &Answer) -> Added {
    let (text, error) = match answer {
        Answer::Done { .. } if show.library.len() <= new.start => (format!("Ajout annulé : {}", count(new.len(), "média enlevé", "médias enlevés")), false),
        Answer::Done { notes, .. } => (notes.join(" · "), true),
        Answer::Refused(why) => (why.clone(), true),
        Answer::Nothing => ("Rien à annuler".to_owned(), false),
    };
    Added::said(text, error, show.now)
}

impl Show {
    /// Whether the library entry at `index` was just added: said on its
    /// picture while the line is there.
    #[must_use]
    pub fn just_added(&self, index: usize) -> bool {
        self.media_added.as_ref().is_some_and(|a| a.new.contains(&index))
    }

    /// Once, whether there is something just added to scroll to: for the
    /// first view that draws it.
    pub fn take_unseen_media(&mut self) -> bool {
        self.media_added.as_mut().is_some_and(|a| std::mem::take(&mut a.unseen))
    }

    /// Whether the line says nothing true any more. `next_undo`: the
    /// library entries the next undo would take away, if that is what it
    /// does. Another step was made since, or this one was undone: « Annuler
    /// l'ajout » would undo something else.
    fn added_is_over(&self, next_undo: Option<&Range<usize>>) -> bool {
        self.media_added.as_ref().is_some_and(|a| if a.new.is_empty() { self.now >= a.until } else { next_undo != Some(&a.new) })
    }
}

impl crate::DesignApp {
    /// What was picked or dropped joins the library, as one step of the
    /// history. The open grid shows everything again, so the new ones are
    /// in it; without a grid, the Médias tab does, the first one open in
    /// the inspector.
    pub(crate) fn media_gathered(&mut self, gathered: &Gathered) {
        let added = self.history.one_step(&mut self.show, &mut self.patch, &self.monitors, |show| add(show, gathered));
        self.files.tell(added.text.clone(), added.error);
        if !added.new.is_empty() {
            if let Some(grid) = &mut self.show.media_grid {
                grid.show_everything();
            } else {
                self.show.tab = Tab::Media;
                self.show.focus = Focus::Media(added.new.start);
                self.sidebar.search.clear();
                self.sidebar.category = None;
            }
        }
        self.show.media_added = Some(added);
    }

    /// Every frame, before the history looks: « Annuler l'ajout » undoes
    /// the addition, and a line that is over goes.
    pub(crate) fn follow_added(&mut self) {
        let Some(added) = &self.show.media_added else { return };
        let (new, take_back) = (added.new.clone(), added.take_back);
        if take_back {
            // What this frame did before the click is a step of its own.
            self.history.look(&mut self.show, &mut self.patch, &self.monitors);
        }
        if self.show.added_is_over(self.history.next_undo_adds().as_ref()) {
            self.show.media_added = None;
        } else if take_back {
            let answer = self.step_history(Way::Undo, "");
            let line = taken_back(&self.show, &new, &answer);
            self.files.tell(line.text.clone(), line.error);
            self.show.media_added = Some(line);
        }
    }
}

/// « Ajouter » and its menu: files, or a whole folder. Greyed in Live,
/// which opens no file dialog.
pub fn button(ui: &mut Ui, show: &Show) {
    let label = RichText::new(format!("{}  Ajouter", icon::PLUS)).color(theme::BG_PANEL);
    ui.add_enabled_ui(show.file_actions_allowed(), |ui| {
        let menu = egui::containers::menu::MenuButton::from_button(egui::Button::new(label).fill(theme::ACCENT));
        let (response, _) = menu.ui(ui, |ui| {
            if entry(ui, icon::FILE_PLUS, "Des fichiers…", "Un ou plusieurs à la fois") {
                deferred::ask(ui.ctx(), Ask::AddFiles);
            }
            if entry(ui, icon::FOLDER_PLUS, "Un dossier…", "Avec tous ses sous-dossiers") {
                deferred::ask(ui.ctx(), Ask::AddFolder);
            }
        });
        response.on_disabled_hover_text(crate::edit_rules::FILE_ACTION_LOCKED);
    });
}

/// A menu entry with a line under its name. Whether it was clicked.
fn entry(ui: &mut Ui, glyph: &str, name: &str, detail: &str) -> bool {
    let mut job = LayoutJob::default();
    job.append(&format!("{glyph}  {name}\n"), 0.0, TextFormat::simple(theme::body_font(), theme::TEXT));
    job.append(detail, UNDER_NAME, TextFormat::simple(theme::small_font(), theme::TEXT_MUTED));
    ui.button(job).clicked()
}

/// What was just added, with « Annuler l'ajout »: under the pictures of
/// the grid, above the list of the Médias tab. Nothing when nothing was.
pub fn told_line(ui: &mut Ui, show: &mut Show) {
    let Some(added) = &mut show.media_added else { return };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&added.text).color(if added.error { theme::WARN } else { theme::TEXT }));
        if !added.new.is_empty() {
            let undo = ui.button(format!("{}  Annuler l'ajout", icon::ARROW_COUNTER_CLOCKWISE));
            added.take_back |= undo.on_hover_text("Les enlève de la bibliothèque ; les fichiers restent sur le disque").clicked();
        }
    });
}

#[cfg(test)]
mod tests;
