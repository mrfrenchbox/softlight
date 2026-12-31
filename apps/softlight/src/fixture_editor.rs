//! « Éditeur de projecteurs », in the bottom panel: makes a fixture type
//! nobody has described yet, or corrects one, by hand from its manual:
//! its modes, their channels in order, what each does along its course,
//! its pixels. Each channel can be tried on the real fixture while it is
//! described (`trying.rs`).
//!
//! Without a type open it shows the shelf (`shelf.rs`): a new type, those
//! of the show, the library and its packs. The type open is a draft
//! (`sl_library::draft`): nothing changes in the show nor in the library
//! until « Mettre dans le show » (`in_show.rs`, one step of the show's
//! undo) or « Enregistrer ». The draft has its own « Annuler ».
//!
//! shortcut: a draft is only in memory: closing softlight forgets one that
//! was not saved, without a question. « Enregistrer » is one click, and a
//! type is described in one sitting.
//!
//! Drawn by `panels::bottom_panel` every frame it is chosen, on the
//! window's thread. Its state belongs to the application, not to the show:
//! a draft survives another show being opened.

use std::path::{Path, PathBuf};

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_gdtf::write::About;
use sl_library::Sheet;
use sl_library::draft::{Draft, DraftMode, Place};
use sl_show::FixtureType;

use crate::fixture_library::{Done, FixtureLibrary, Work};
use crate::model::Show;
use crate::theme;

/// The table of a mode's channels.
mod channels;
/// What the chosen channel does along its course.
mod course;
/// The type's names and its modes.
mod identity;
/// From the draft to the show.
mod in_show;
/// Where a type is picked to be edited; the packs.
mod shelf;
/// Trying the channels on a real fixture.
mod trying;

/// Steps « Annuler » remembers.
const MOST_STEPS: usize = 60;
/// Widths of the left and right columns, in points.
const IDENTITY_WIDTH: f32 = 230.0;
const COURSE_WIDTH: f32 = 430.0;

/// The panel's state.
#[derive(Debug, Default)]
pub struct FixtureEditor {
    /// The library, which the add dialog shows too.
    pub library: FixtureLibrary,
    shelf: shelf::Shelf,
    open: Option<Open>,
    /// A type just put in the show, to open the add dialog on: its place,
    /// whether it is a laser.
    to_add: Option<(usize, bool)>,
}

/// The type being edited.
#[derive(Debug)]
struct Open {
    draft: Draft,
    origin: Origin,
    /// The mode shown, by its place.
    mode: usize,
    /// The channel whose course is shown.
    chosen: Option<Place>,
    trying: trying::Trying,
    /// The draft as it was last saved, put in the show, or opened.
    kept: Draft,
    /// The names of the modes `DraftMode::was` counts in, as the show's
    /// type had them: another list (« Annuler » put the type of before
    /// back) and those places mean nothing any more.
    counted: Vec<String>,
    /// The draft given to the library, until it answers.
    saving: Option<Draft>,
    /// The states « Annuler » goes back to, and the last one it knows.
    steps: Vec<Draft>,
    settled: Draft,
    /// « Fermer » asked with changes not kept.
    leaving: bool,
}

/// Where a draft comes from, and so what it may replace.
#[derive(Debug, Default, Clone, PartialEq)]
struct Origin {
    /// A type of the show: its place, maker and model when it was opened.
    in_show: Option<(usize, String, String)>,
    /// Its file in the library, with the maker and model in it.
    file: Option<(PathBuf, String, String)>,
}

impl Open {
    fn new(draft: Draft, origin: Origin) -> Self {
        let counted = draft.modes.iter().map(|m| m.name.clone()).collect();
        Self { origin, counted, mode: 0, chosen: None, trying: trying::Trying::default(), kept: draft.clone(), saving: None, steps: Vec::new(), settled: draft.clone(), leaving: false, draft }
    }

    /// A sheet read from a file; one of the library when `file` says so.
    fn of_sheet(sheet: &Sheet, file: Option<&Path>) -> Self {
        let t = &sheet.fixture_type;
        let origin = Origin { file: file.map(|f| (f.to_path_buf(), t.manufacturer.clone(), t.name.clone())), in_show: None };
        Self::new(Draft::of(t, sheet.laser, sheet.motion), origin)
    }

    fn mode(&self) -> Option<&DraftMode> {
        self.draft.modes.get(self.mode)
    }

    fn changed(&self) -> bool {
        self.draft != self.kept
    }

    /// Keeps what a finished change left, for « Annuler »: while a value
    /// is dragged or a name typed, it is one step.
    fn settle(&mut self, busy: bool) {
        if busy || self.draft == self.settled {
            return;
        }
        if self.steps.len() >= MOST_STEPS {
            self.steps.remove(0);
        }
        self.steps.push(std::mem::replace(&mut self.settled, self.draft.clone()));
    }

    fn undo(&mut self) {
        if let Some(before) = self.steps.pop() {
            self.draft = before.clone();
            self.settled = before;
            self.mode = self.mode.min(self.draft.modes.len().saturating_sub(1));
            self.chosen = None;
        }
    }

    /// What the library is asked to write.
    fn save(&mut self) -> Work {
        self.saving = Some(self.draft.clone());
        let fixture_type = self.draft.build();
        // Renamed, it is another type: the first keeps its file.
        let replaces = self.origin.file.as_ref().filter(|(_, maker, name)| (maker, name) == (&fixture_type.manufacturer, &fixture_type.name)).map(|(path, ..)| path.clone());
        Work::Save { about: About { laser: self.draft.laser, motion: self.draft.motion, ..About::default() }, fixture_type, replaces }
    }

    /// The library has written the draft it was given, there.
    fn saved(&mut self, path: PathBuf) {
        if let Some(draft) = self.saving.take() {
            let FixtureType { manufacturer, name, .. } = draft.build();
            self.origin.file = Some((path, manufacturer, name));
            self.kept = draft;
        }
    }
}

/// What the panel reads and changes besides the show.
pub struct Around<'a> {
    pub patch: &'a mut sl_show::Show,
    /// The DMX output is on.
    pub dmx_on: bool,
}

/// The panel: the shelf, or the type open.
pub fn panel(ui: &mut Ui, show: &mut Show, editor: &mut FixtureEditor, around: &mut Around<'_>) {
    editor.library.look();
    let Some(open) = &mut editor.open else {
        show.channel_test = None;
        editor.open = shelf::shelf(ui, show, around.patch.patch(), &mut editor.shelf, &mut editor.library);
        return;
    };
    open.trying.end_if_taken_away(show);
    let asked = header(ui, show, open, around);
    ui.separator();
    ui.horizontal_top(|ui| {
        column(ui, "marque et modes", IDENTITY_WIDTH, |ui| identity::column(ui, open));
        ui.separator();
        let middle = (ui.available_width() - COURSE_WIDTH - theme::UNIT * 3.0).max(channels::LEAST_WIDTH);
        ui.vertical(|ui| {
            ui.set_width(middle);
            channels::table(ui, open);
        });
        ui.separator();
        column(ui, "plages", COURSE_WIDTH, |ui| course::column(ui, open));
    });
    let busy = ui.input(|i| i.pointer.any_down()) || ui.ctx().egui_wants_keyboard_input();
    open.settle(busy);
    show.channel_test = open.trying.test(open.draft.modes.get(open.mode), open.draft.laser, around.patch.patch());
    match asked {
        Some(Asked::Close) => editor.open = None,
        Some(Asked::Save) => {
            let work = open.save();
            editor.library.ask(work);
        }
        Some(Asked::PutInShow) => match in_show::put(open, show, around.patch) {
            Ok(put) => {
                editor.to_add = put.add.map(|index| (index, open.draft.laser));
                crate::files::notify(ui.ctx(), put.text, false);
            }
            Err(why) => crate::files::notify(ui.ctx(), why, true),
        },
        None => {}
    }
}

/// A column of the panel, `width` points wide, that scrolls by itself.
fn column(ui: &mut Ui, id: &str, width: f32, draw: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(width - theme::UNIT * 1.5);
            draw(ui);
        });
    });
}

/// What the header's buttons ask.
enum Asked {
    Close,
    Save,
    PutInShow,
}

/// The type's name and what can be done with it; what is missing before
/// it can be used.
fn header(ui: &mut Ui, show: &Show, open: &mut Open, around: &Around<'_>) -> Option<Asked> {
    let mut asked = None;
    let problems = open.draft.problems();
    let ready = problems.is_empty();
    let why = format!("Avant : {}", problems.join(" ; "));
    ui.horizontal(|ui| {
        if open.leaving {
            ui.label(RichText::new("Ce projecteur a des changements non enregistrés.").color(theme::WARN));
            if ui.button("Les abandonner").clicked() {
                asked = Some(Asked::Close);
            }
            open.leaving = !ui.button("Continuer").clicked();
            return;
        }
        if ui.button(format!("{} Fermer", icon::ARROW_LEFT)).on_hover_text("Revenir à la bibliothèque").clicked() {
            if open.changed() {
                open.leaving = true;
            } else {
                asked = Some(Asked::Close);
            }
        }
        let built = open.draft.build();
        let name = format!("{} {}", built.manufacturer, built.name);
        ui.label(RichText::new(if name.trim().is_empty() { "Nouveau projecteur" } else { name.trim() }).strong());
        if open.changed() {
            ui.label(RichText::new("modifié").small().color(theme::ACCENT));
        }
        if ui.add_enabled(!open.steps.is_empty(), egui::Button::new(icon::ARROW_COUNTER_CLOCKWISE)).on_hover_text("Annuler le dernier changement de cette fiche").clicked() {
            open.undo();
        }
        ui.separator();
        trying::bar(ui, show, open, around);
        ui.separator();
        if ui.add_enabled(ready, egui::Button::new(format!("{} Enregistrer", icon::FLOPPY_DISK))).on_hover_text("Dans ma bibliothèque : proposé ensuite à l'ajout, dans tous les shows").on_disabled_hover_text(&why).clicked() {
            asked = Some(Asked::Save);
        }
        let editable = show.patch_editable();
        let put = ui.add_enabled(ready && editable, egui::Button::new(format!("{} Mettre dans le show", icon::PLUS)));
        let put = put.on_hover_text("Un projecteur du show qui a la même marque et le même modèle est corrigé ; sinon le type s'ajoute au show");
        if put.on_disabled_hover_text(if editable { why.as_str() } else { crate::edit_rules::PATCH_LOCKED }).clicked() {
            asked = Some(Asked::PutInShow);
        }
        if let Some(problem) = problems.first() {
            ui.label(RichText::new(format!("{} {problem}", icon::WARNING)).small().color(theme::WARN));
        }
    });
    asked
}

impl crate::DesignApp {
    /// At the end of a frame: what the views asked of the fixture library
    /// becomes work, but no file dialog in Live; and the add dialog opens
    /// on the type just put in the show.
    pub(crate) fn collect_library_work(&mut self) {
        for work in self.panels.fixtures.library.take_asked() {
            if work.asks() && !self.show.file_actions_allowed() {
                self.files.tell(crate::edit_rules::FILE_ACTION_LOCKED, false);
            } else {
                self.defer(crate::deferred::Deferred::Library(work));
            }
        }
        if let Some((index, laser)) = self.panels.fixtures.to_add.take()
            && self.show.patch_editable()
        {
            self.patch_view.add = Some(crate::add_fixtures::AddDialog::of_type(&self.patch, index, laser));
        }
    }

    /// What a work on the library gave.
    pub(crate) fn library_done(&mut self, done: Done) {
        let editor = &mut self.panels.fixtures;
        let (text, error) = match done {
            Done::Opened { path, read: Ok(sheet) } => {
                let more = if sheet.warnings.is_empty() { String::new() } else { format!(" ; {}", sheet.warnings.join(" ; ")) };
                // The button is only there with nothing open.
                editor.open = Some(Open::of_sheet(&sheet, None));
                (format!("Ouvert dans l'éditeur : {}{more}", path.display()), false)
            }
            Done::Opened { path, read: Err(e) } => (format!("{} : {e}", path.display()), true),
            Done::Saved(Ok(path)) => {
                let text = format!("Enregistré dans ma bibliothèque : {}", path.display());
                if let Some(open) = &mut editor.open {
                    open.saved(path);
                }
                editor.library.read_again();
                (text, false)
            }
            Done::Saved(Err(e)) => (format!("projecteur non enregistré : {e}"), true),
            Done::Changed(text, error) => {
                editor.library.read_again();
                (text, error)
            }
        };
        self.files.tell(text, error);
    }
}

#[cfg(test)]
mod tests;
