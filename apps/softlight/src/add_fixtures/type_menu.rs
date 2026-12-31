//! The add dialog's type: a menu of the show's types, the built-in ones a
//! show saved before them lacks, then the fixture library and the packs,
//! with a search; and « Fichier… », for a maker's GDTF file or a sheet of
//! another program. A type picked outside the show joins it.
//!
//! Drawn by `add_fixtures::contents` every frame the dialog is open. The
//! list is only made while the menu is open. The button only asks: the
//! file dialog opens once the frame is drawn, and the file is read,
//! without the application's lock (`deferred.rs`); `sheet_read` then adds
//! the type.

use std::path::Path;

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_library::Sheet;
use sl_library::pack::Found;
use sl_show::{Command, FixtureType};

use super::AddDialog;
use crate::fixture_library::{FixtureLibrary, same};
use crate::model::Show;
use crate::theme;

/// More types than this, and the menu has a search.
const SEARCH_FROM: usize = 10;
/// Height of the menu's list, in points.
const LIST_HEIGHT: f32 = 380.0;

/// What was picked in the menu.
enum Picked {
    /// A type of the show, by its place.
    InShow(usize),
    /// A built-in type the show lacks.
    BuiltIn(FixtureType),
    /// A type of the library.
    Library(Box<Sheet>),
}

/// « Marque — Modèle ».
fn label(fixture_type: &FixtureType) -> String {
    format!("{} — {}", fixture_type.manufacturer, fixture_type.name)
}

/// The type menu and the file button. Returns why a type could not join
/// the show, for the user.
pub fn row(ui: &mut Ui, dialog: &mut AddDialog, show: &mut Show, patch: &mut sl_show::Show, library: &mut FixtureLibrary) -> Option<(String, bool)> {
    library.look();
    let mut picked = None;
    ui.horizontal(|ui| {
        let current = patch.patch().types.get(dialog.fixture_type).map(label).unwrap_or_default();
        egui::ComboBox::from_id_salt("type").selected_text(current).width(320.0).height(LIST_HEIGHT).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
            picked = menu(ui, dialog, patch, library);
            if picked.is_some() {
                ui.close();
            }
        });
        if ui.button(format!("{} Fichier…", icon::FILE_ARROW_DOWN)).on_hover_text("Lire une fiche : le fichier .gdtf du fabricant (gdtf-share.com), une fiche .json d'Open Fixture Library ou une fiche .qxf de QLC+").clicked() {
            crate::deferred::ask(ui.ctx(), crate::deferred::Ask::Gdtf);
        }
    });
    let taken = match picked? {
        Picked::InShow(index) => {
            dialog.choose_type(patch, index);
            dialog.warnings.clear();
            Ok(())
        }
        Picked::BuiltIn(fixture_type) => take_type(dialog, patch, fixture_type),
        Picked::Library(sheet) => take_sheet(dialog, show, patch, *sheet),
    };
    taken.err().map(|why| (why, true))
}

/// The menu's lists. Returns what was clicked.
fn menu(ui: &mut Ui, dialog: &AddDialog, patch: &sl_show::Show, library: &FixtureLibrary) -> Option<Picked> {
    let types = &patch.patch().types;
    let new_ones = missing_built_ins(patch);
    let known = |t: &FixtureType| types.iter().any(|known| same(known, t));
    let others: Vec<&Found> = library.found().iter().filter(|f| !known(&f.sheet.fixture_type)).collect();
    let wanted = if types.len() + new_ones.len() + others.len() > SEARCH_FROM { search(ui) } else { String::new() };
    let shown = |t: &FixtureType| matches(&wanted, t);
    let mut picked = None;
    let built_in = sl_show::builtin::types();
    // The simple types of softlight last: there are many, always the same.
    let (simple, own): (Vec<_>, Vec<_>) = types.iter().enumerate().filter(|(_, t)| shown(t)).partition(|(_, t)| built_in.iter().any(|b| same(b, t)));
    let in_show = |ui: &mut Ui, list: Vec<(usize, &FixtureType)>| list.into_iter().filter(|(index, t)| ui.selectable_label(*index == dialog.fixture_type, label(t)).clicked()).last().map(|(index, _)| Picked::InShow(index));
    if !own.is_empty() {
        title(ui, "Dans ce show");
        picked = in_show(ui, own);
    }
    let mut group = None;
    for found in others.iter().filter(|f| shown(&f.sheet.fixture_type)) {
        let here = found.pack.as_ref().map_or("Ma bibliothèque", |card| card.name.as_str());
        if group != Some(here) {
            title(ui, here);
            group = Some(here);
        }
        let fixture_type = &found.sheet.fixture_type;
        if ui.selectable_label(false, label(fixture_type)).on_hover_text(about(found)).clicked() {
            picked = Some(Picked::Library(Box::new(found.sheet.clone())));
        }
    }
    if library.is_reading() {
        ui.label(RichText::new("Lecture de la bibliothèque…").small().color(theme::TEXT_FAINT));
    }
    title(ui, "Projecteurs simples");
    picked = in_show(ui, simple).or(picked);
    for fixture_type in new_ones.into_iter().filter(|t| shown(t)) {
        if ui.selectable_label(false, label(&fixture_type)).clicked() {
            picked = Some(Picked::BuiltIn(fixture_type));
        }
    }
    picked
}

fn title(ui: &mut Ui, text: &str) {
    ui.add_space(theme::UNIT * 0.5);
    ui.label(RichText::new(text).small().strong().color(theme::TEXT_MUTED));
}

/// The menu's search field; what is typed, in lower case, forgotten once
/// the menu has closed.
fn search(ui: &mut Ui) -> String {
    let id = ui.id().with("chercher un type");
    let frame = ui.ctx().cumulative_frame_nr();
    // Seen in the frame before: the menu was already open.
    let (mut text, seen) = ui.data(|d| d.get_temp::<(String, u64)>(id)).filter(|(_, seen)| seen + 1 >= frame).unwrap_or_default();
    let field = ui.add(egui::TextEdit::singleline(&mut text).hint_text("Chercher une marque, un modèle…").desired_width(f32::INFINITY));
    if seen == 0 {
        field.request_focus();
    }
    let wanted = text.to_lowercase();
    ui.data_mut(|d| d.insert_temp(id, (text, frame)));
    wanted
}

/// Whether a type holds every word of `wanted` (in lower case).
#[must_use]
pub fn matches(wanted: &str, fixture_type: &FixtureType) -> bool {
    let whole = format!("{} {}", fixture_type.manufacturer, fixture_type.name).to_lowercase();
    wanted.split_whitespace().all(|word| whole.contains(word))
}

/// What the pointer on a type of the library says.
#[must_use]
pub fn about(found: &Found) -> String {
    let modes = sl_library::summary(&found.sheet.fixture_type);
    match &found.pack {
        None => modes,
        Some(card) => {
            let by = if card.author.is_empty() { String::new() } else { format!(" de {}", card.author) };
            let tried = if card.tested { "essayé sur le vrai matériel" } else { "pas entièrement essayé sur le vrai matériel" };
            let licence = if card.licence.is_empty() { String::new() } else { format!("\nLicence {}", card.licence) };
            let about = if card.description.is_empty() { String::new() } else { format!("\n{}", card.description) };
            format!("{modes}\nPack « {} »{by}, {tried}{about}{licence}", card.name)
        }
    }
}

/// The built-in types a patch does not have, by maker and name: those that
/// came to softlight after its show was saved. Worked out only while the
/// type menu is open.
pub(super) fn missing_built_ins(patch: &sl_show::Show) -> Vec<FixtureType> {
    sl_show::builtin::types().into_iter().filter(|t| !patch.patch().types.iter().any(|p| same(p, t))).collect()
}

/// Adds a type to the patch and picks it in the dialog.
pub(super) fn take_type(dialog: &mut AddDialog, patch: &mut sl_show::Show, fixture_type: FixtureType) -> Result<(), String> {
    patch.apply(Command::AddType(fixture_type)).map_err(|e| e.to_string())?;
    dialog.choose_type(patch, patch.patch().types.len().saturating_sub(1));
    dialog.warnings.clear();
    Ok(())
}

/// Adds a sheet's type to the patch and picks it in the dialog, with what
/// the sheet says besides: a laser, how far and fast it turns (kept with
/// the show once fixtures of this type are added, `motion::adopt_pending`)
/// and what its reader warned about.
fn take_sheet(dialog: &mut AddDialog, show: &mut Show, patch: &mut sl_show::Show, sheet: Sheet) -> Result<(), String> {
    let Sheet { fixture_type, laser, motion, warnings } = sheet;
    let (maker, model) = (fixture_type.manufacturer.clone(), fixture_type.name.clone());
    take_type(dialog, patch, fixture_type)?;
    show.motion_live.file_read(&maker, &model, motion);
    dialog.laser |= laser;
    dialog.warnings = warnings;
    Ok(())
}

/// A sheet picked from the dialog was read (`read`, or why it could not
/// be): its type joins the patch and is picked. Returns the message for
/// the user: text, and whether it is an error.
pub fn sheet_read(path: &Path, read: Result<Box<Sheet>, String>, dialog: &mut AddDialog, show: &mut Show, patch: &mut sl_show::Show) -> (String, bool) {
    let sheet = match read {
        Ok(sheet) => *sheet,
        Err(e) => return (format!("{} : {e}", path.display()), true),
    };
    let name = sheet.fixture_type.name.clone();
    match take_sheet(dialog, show, patch, sheet) {
        Ok(()) => (format!("« {name} » lu depuis {}", path.display()), false),
        Err(e) => (e, true),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sl_library::pack::Card;
    use sl_show::builtin;

    use super::*;
    use crate::model::Kind;

    fn found(model: &str, pack: Option<&str>) -> Found {
        let fixture_type = FixtureType { manufacturer: "Marque".to_owned(), name: model.to_owned(), ..builtin::types()[builtin::MOVING_HEAD].clone() };
        let sheet = Sheet { fixture_type, laser: false, motion: sl_gdtf::motion::Motion::default(), warnings: vec!["une remarque".to_owned()] };
        Found { path: PathBuf::from(format!("{model}.gdtf")), pack: pack.map(|name| Card { name: name.to_owned(), author: "Quelqu'un".to_owned(), licence: "CC0-1.0".to_owned(), ..Card::default() }), sheet }
    }

    #[test]
    fn a_library_type_picked_joins_the_show_with_its_remarks() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        let mut dialog = AddDialog::new(&patch, Kind::LedBar);
        let before = patch.patch().types.len();
        let sheet = Sheet { laser: true, ..found("Lyre 7", None).sheet };
        take_sheet(&mut dialog, &mut show, &mut patch, sheet).unwrap();
        assert_eq!((patch.patch().types.len(), dialog.fixture_type, dialog.name.as_str()), (before + 1, before, "Lyre 7"));
        assert!(dialog.laser && dialog.warnings == ["une remarque"]);
        assert_eq!(dialog.kind, Kind::MovingHead);
        // Another type afterwards: the remarks were not about it.
        take_type(&mut dialog, &mut patch, found("Autre", None).sheet.fixture_type).unwrap();
        assert!(dialog.warnings.is_empty() && !dialog.laser);
    }

    #[test]
    fn a_search_wants_every_word() {
        let lyre = found("Hero Spot 90", None).sheet.fixture_type;
        assert!(matches("", &lyre) && matches("spot marque", &lyre) && matches("90", &lyre));
        assert!(!matches("spot 91", &lyre));
        assert!(about(&found("X", Some("Pack"))).contains("Quelqu'un, pas entièrement essayé"));
    }

    #[test]
    fn images_of_the_type_menu() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        let mut library = FixtureLibrary::of(vec![found("Lyre 7", None), found("PAR 18", None), found("Barre 24", Some("Pack des amis")), found("Lyre 30", Some("Pack des amis"))]);
        patch.apply(Command::AddType(found("PAR du show", None).sheet.fixture_type)).unwrap();
        let mut open = Some(AddDialog::new(&patch, Kind::LedBar));
        let size = egui::Vec2::new(760.0, 620.0);
        let mut draw = |ui: &mut Ui| {
            super::super::add_dialog(ui.ctx(), &mut open, &mut show, &mut patch, &mut library);
        };
        let at = crate::off_screen::place_of(size, "LED RGB", &mut draw).unwrap();
        crate::off_screen::picture("projecteurs-menu", size, &crate::off_screen::click(at), &mut draw);
    }
}
