//! What the editor shows with no type open: a new type, a file, the types
//! of the show and the library, each to open, correct or copy; and the
//! packs, to bring in or to make from types of the library, with their
//! card (`sl_library::pack::Card`).

use std::collections::BTreeSet;
use std::path::PathBuf;

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_gdtf::motion::Motion;
use sl_library::draft::Draft;
use sl_library::pack::{Card, Found};
use sl_show::{FixtureType, Patch};

use super::{Open, Origin};
use crate::add_fixtures::type_menu::{about, matches};
use crate::fixture_library::{FixtureLibrary, Work, same};
use crate::model::Show;
use crate::theme;
use crate::widgets::section_header;

/// Width of the left column, in points.
const LEFT: f32 = 340.0;
/// The licences offered for a pack, by what they mean.
const LICENCES: [(&str, &str); 3] = [("CC0-1.0", "libre de tout (CC0)"), ("CC-BY-4.0", "libre, en citant l'auteur (CC BY)"), ("CC-BY-SA-4.0", "libre, en citant l'auteur et en partageant pareil (CC BY-SA)")];

/// The shelf's state.
#[derive(Debug, Default)]
pub struct Shelf {
    search: String,
    /// The pack being prepared.
    pack: Option<Pack>,
}

/// A pack being prepared: its card and the files chosen.
#[derive(Debug)]
struct Pack {
    card: Card,
    files: BTreeSet<PathBuf>,
}

impl Shelf {
    /// Starts a pack, with nothing in it.
    pub(super) fn prepare(&mut self) {
        self.pack = Some(Pack { card: Card { name: "Mon pack".to_owned(), licence: "CC0-1.0".to_owned(), ..Card::default() }, files: BTreeSet::new() });
    }
}

/// The shelf. Returns the type to open.
pub fn shelf(ui: &mut Ui, show: &Show, patch: &Patch, state: &mut Shelf, library: &mut FixtureLibrary) -> Option<Open> {
    let mut open = None;
    ui.horizontal_top(|ui| {
        super::column(ui, "fiches du show", LEFT, |ui| open = left(ui, show, patch, library));
        ui.separator();
        ui.vertical(|ui| {
            top(ui, show, state, library);
            if let Some(pack) = &mut state.pack
                && let Some(end) = pack_card(ui, show, pack)
            {
                if end {
                    library.ask(Work::Export { card: pack.card.clone(), files: pack.files.iter().cloned().collect() });
                }
                state.pack = None;
            }
            egui::ScrollArea::vertical().id_salt("bibliothèque").auto_shrink([false, false]).show(ui, |ui| {
                open = open.take().or_else(|| list(ui, state, library));
            });
        });
    });
    open
}

/// A new type, a file, then the show's types.
fn left(ui: &mut Ui, show: &Show, patch: &Patch, library: &mut FixtureLibrary) -> Option<Open> {
    let mut open = None;
    ui.horizontal(|ui| {
        if ui.button(format!("{} Nouveau projecteur", icon::PLUS)).clicked() {
            open = Some(Open::new(Draft::new(), Origin::default()));
        }
        let file = ui.add_enabled(show.file_actions_allowed(), egui::Button::new(format!("{} Ouvrir un fichier…", icon::FOLDER_OPEN)));
        if file.on_hover_text("Une fiche .gdtf, .json (Open Fixture Library) ou .qxf (QLC+)").on_disabled_hover_text(crate::edit_rules::FILE_ACTION_LOCKED).clicked() {
            library.ask(Work::Open);
        }
    });
    section_header(ui, "Dans ce show", None);
    let built_in = sl_show::builtin::types();
    let is_built_in = |t: &FixtureType| built_in.iter().any(|b| same(b, t));
    // The user's own first.
    let (own, simple): (Vec<_>, Vec<_>) = patch.types.iter().enumerate().partition(|(_, t)| !is_built_in(t));
    let first_simple = own.len();
    for (n, (index, fixture_type)) in own.into_iter().chain(simple).enumerate() {
        let used = patch.fixtures.iter().filter(|f| f.fixture_type == index).count();
        let copied = n >= first_simple;
        ui.horizontal(|ui| {
            let (label, tip) = if copied { ("Copier", "Un projecteur intégré à softlight : en faire un à toi à partir de lui") } else { ("Corriger", "Changer sa fiche ; « Mettre dans le show » la corrige sous ses projecteurs") };
            if ui.button(label).on_hover_text(tip).clicked() {
                open = Some(from_show(show, patch, index, fixture_type, copied));
            }
            let count = if used == 0 { String::new() } else { format!(" · {used} dans le show") };
            ui.add(egui::Label::new(format!("{} {}{count}", fixture_type.manufacturer, fixture_type.name)).truncate());
        });
    }
    open
}

/// A type of the show, opened: to correct it, or as a copy of it.
fn from_show(show: &Show, patch: &Patch, index: usize, fixture_type: &FixtureType, copied: bool) -> Open {
    let of_it = |e: &&crate::model::Element| e.fixture.is_some_and(|id| patch.fixture(sl_show::FixtureId(id)).is_some_and(|f| f.fixture_type == index));
    let marked = show.elements.iter().filter(of_it).any(|e| e.laser == Some(true));
    let laser = marked || crate::laser::named(&fixture_type.manufacturer, &fixture_type.name);
    let mut draft = Draft::of(fixture_type, laser, Motion::default());
    if copied {
        copy(&mut draft);
        return Open::new(draft, Origin::default());
    }
    Open::new(draft, Origin { in_show: Some((index, fixture_type.manufacturer.clone(), fixture_type.name.clone())), file: None })
}

/// Makes a draft another type than the one it was opened from.
pub fn copy(draft: &mut Draft) {
    draft.name = format!("{} (copie)", draft.name);
    for mode in &mut draft.modes {
        mode.was = None;
    }
}

/// The library's title, its search and the packs' buttons.
fn top(ui: &mut Ui, show: &Show, state: &mut Shelf, library: &mut FixtureLibrary) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Ma bibliothèque").strong());
        ui.add(egui::TextEdit::singleline(&mut state.search).hint_text("Chercher une marque, un modèle…").desired_width(220.0));
        let files = show.file_actions_allowed();
        let locked = crate::edit_rules::FILE_ACTION_LOCKED;
        if ui.add_enabled(files, egui::Button::new(format!("{} Importer…", icon::DOWNLOAD_SIMPLE))).on_hover_text("Des packs (.zip) ou des fiches (.gdtf, .json d'Open Fixture Library, .qxf de QLC+)").on_disabled_hover_text(locked).clicked() {
            library.ask(Work::Import);
        }
        if ui.add_enabled(files, egui::Button::new("Un dossier…")).on_hover_text("Un pack qui n'est pas dans un .zip").on_disabled_hover_text(locked).clicked() {
            library.ask(Work::ImportFolder);
        }
        let making = state.pack.is_some();
        if ui.add_enabled(!making && !library.found().is_empty(), egui::Button::new(format!("{} Préparer un pack", icon::PACKAGE))).on_hover_text("Réunir des fiches de la bibliothèque dans un seul fichier, à donner ou à proposer à tout le monde").clicked() {
            state.prepare();
        }
        if ui.button(icon::FOLDER_OPEN).on_hover_text("Ouvrir le dossier de ma bibliothèque").clicked() {
            crate::inspector_library::open_folder(ui.ctx(), crate::data_paths::fixtures());
        }
    });
    for warning in library.warnings.iter().take(3) {
        ui.label(RichText::new(format!("{} {warning}", icon::WARNING)).small().color(theme::WARN));
    }
}

/// The card of the pack being prepared. Returns `true` to write it, `false`
/// to give up.
fn pack_card(ui: &mut Ui, show: &Show, pack: &mut Pack) -> Option<bool> {
    let mut end = None;
    egui::Frame::new().stroke(egui::Stroke::new(1.0, theme::BORDER)).corner_radius(theme::RADIUS).inner_margin(theme::UNIT).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Nom du pack");
            ui.add(egui::TextEdit::singleline(&mut pack.card.name).desired_width(150.0));
            ui.label("Fait par");
            ui.add(egui::TextEdit::singleline(&mut pack.card.author).hint_text("nom ou pseudo").desired_width(120.0));
            ui.label("Licence");
            egui::ComboBox::from_id_salt("licence").selected_text(pack.card.licence.clone()).width(110.0).show_ui(ui, |ui| {
                for (licence, meaning) in LICENCES {
                    ui.selectable_value(&mut pack.card.licence, licence.to_owned(), meaning);
                }
            });
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut pack.card.tested, "Essayé sur le vrai matériel").on_hover_text("Seulement si chaque projecteur du pack a été essayé en vrai avec cette fiche");
            ui.add(egui::TextEdit::singleline(&mut pack.card.description).hint_text("Quelques mots : d'où viennent les fiches…").desired_width(260.0));
        });
        ui.horizontal(|ui| {
            let ready = !pack.files.is_empty() && !pack.card.name.trim().is_empty() && show.file_actions_allowed();
            let write = egui::Button::new(format!("{} Enregistrer le pack… ({})", icon::FLOPPY_DISK, pack.files.len()));
            if ui.add_enabled(ready, write).on_disabled_hover_text("Coche des fiches ci-dessous et donne un nom au pack").clicked() {
                end = Some(true);
            }
            if ui.button("Annuler").clicked() {
                end = Some(false);
            }
            ui.label(RichText::new("Coche ci-dessous les fiches à y mettre. N'y mets pas le fichier d'un fabricant sans son accord.").small().color(theme::TEXT_FAINT));
        });
    });
    end
}

/// The library's types. Returns the one to open.
fn list(ui: &mut Ui, state: &mut Shelf, library: &mut FixtureLibrary) -> Option<Open> {
    let mut open = None;
    let mut aside = None;
    let wanted = state.search.to_lowercase();
    let own = crate::data_paths::fixtures();
    for found in library.found().iter().filter(|f| matches(&wanted, &f.sheet.fixture_type)) {
        ui.horizontal(|ui| {
            if let Some(pack) = &mut state.pack {
                let mut chosen = pack.files.contains(&found.path);
                if ui.checkbox(&mut chosen, "").changed() {
                    if chosen {
                        pack.files.insert(found.path.clone());
                    } else {
                        pack.files.remove(&found.path);
                    }
                }
            }
            if ui.button("Ouvrir").on_hover_text("La lire, la corriger ou en faire une copie").clicked() {
                open = Some(Open::of_sheet(&found.sheet, Some(&found.path)));
            }
            // The packs that come with softlight are only read.
            if found.path.starts_with(own) && crate::widgets::icon_button(ui, icon::TRASH, "Retirer de la bibliothèque : son fichier est gardé à côté, sous un autre nom", false).clicked() {
                aside = Some(found.path.clone());
            }
            line(ui, found);
        });
    }
    if library.is_reading() {
        ui.label(RichText::new("Lecture de la bibliothèque…").color(theme::TEXT_FAINT));
    } else if library.found().is_empty() {
        ui.label(RichText::new("Vide pour l'instant. « Nouveau projecteur » en décrit un à partir de sa notice ; « Importer… » prend un pack ou une fiche.").color(theme::TEXT_FAINT));
    }
    if let Some(path) = aside {
        library.ask(Work::SetAside(path));
    }
    open
}

/// A type of the library on one line: its name, what it has, its pack.
fn line(ui: &mut Ui, found: &Found) {
    let fixture_type = &found.sheet.fixture_type;
    ui.label(format!("{} {}", fixture_type.manufacturer, fixture_type.name)).on_hover_text(about(found));
    ui.label(RichText::new(sl_library::summary(fixture_type)).small().color(theme::TEXT_MUTED));
    if let Some(card) = &found.pack {
        ui.label(RichText::new(format!("· {}", card.name)).small().color(theme::TEXT_FAINT));
        let (tried, color) = if card.tested { ("essayé en vrai", theme::OK) } else { ("pas tout essayé en vrai", theme::TEXT_FAINT) };
        ui.label(RichText::new(tried).small().color(color));
    }
}
