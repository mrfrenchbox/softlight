//! The editor's right column: what the chosen channel does along its
//! course, as the manual's table says it: « 0 à 9 : fermé, 10 à 199 :
//! strobe… ». One only says where a range begins (`sl_library::ranges`).
//! A range can be cut in notches (« Gobo 1 », « Gobo 2 »), those of a
//! colour wheel with their colour. A course whose ranges depend on another
//! channel, as some makers' files have, is only shown.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_library::draft::{Draft, Line};
use sl_library::names::{self, Doing};
use sl_library::ranges;
use sl_show::fixture_type::Resolution;
use sl_show::functions::{Function, Functions, NamedRange, Span, Unit};

use super::Open;
use crate::theme;
use crate::widgets::icon_button;

/// Notches a range is cut in at first.
const FIRST_NOTCHES: u8 = 8;
/// Width of a range's name, in points.
const NAME: f32 = 128.0;

/// What a click or a field asks, for one range (`at`).
enum Change {
    Course(Functions),
    Color { at: usize, notch: usize, color: [u8; 3] },
}

/// The column.
pub fn column(ui: &mut Ui, open: &mut Open) {
    let picked = open.chosen.and_then(|place| Some((place, open.mode()?.line(place)?.clone(), open.mode()?)));
    let Some((place, line, mode)) = picked else {
        ui.label(RichText::new("Choisis un canal (son numéro) pour dire ce qu'il fait selon sa valeur.").color(theme::TEXT_FAINT));
        return;
    };
    // The course is the channel's, wherever its fine byte was clicked.
    let place = mode.places().into_iter().find(|p| p.pixel == place.pixel && matches!(mode.row(*p), Some(sl_library::draft::Row::Channel(l)) if l.id == line.id)).unwrap_or(place);
    let resolution = mode.resolution(place);
    ui.label(RichText::new(format!("Canal {} · {}", mode.first(place) + 1, names::french(line.gdtf()))).strong());
    let change = if line.functions.is_empty() {
        plain(ui, &line)
    } else if ranges::editable(&line.functions) {
        edited(ui, &open.draft, &line, resolution)
    } else {
        read_only(ui, &line.functions);
        None
    };
    match change {
        Some(Change::Course(functions)) => {
            if let Some(mode) = open.draft.modes.get_mut(open.mode) {
                mode.set_course(place, functions);
            }
        }
        Some(Change::Color { at, notch, color }) => open.draft.set_color(open.mode, place, at, notch, color),
        None => {}
    }
}

/// A channel that does one thing from end to end.
fn plain(ui: &mut Ui, line: &Line) -> Option<Change> {
    ui.label(RichText::new("Il fait une seule chose, de 0 à 255. Si sa notice donne un tableau de plages (« 0-9 fermé, 10-199 strobe »), décris-les.").color(theme::TEXT_MUTED));
    let first = names::doings(&line.attribute).first();
    let (attribute, name) = first.map_or((line.gdtf(), names::french(line.gdtf())), |d| (d.gdtf, d.french));
    ui.button("Décrire des plages").clicked().then(|| Change::Course(ranges::whole(attribute, name)))
}

/// A course that depends on another channel.
fn read_only(ui: &mut Ui, functions: &Functions) {
    ui.label(RichText::new("Ses plages dépendent d'un autre canal : softlight les garde telles quelles, sans les changer ici.").small().color(theme::TEXT_MUTED));
    for f in functions.all() {
        let master = f.depends_on.as_ref().map_or_else(String::new, |m| format!(" (selon {m})"));
        ui.label(format!("{} à {} : {}{master}", ranges::shown(f.range.from), ranges::shown(f.range.to), f.name));
    }
}

/// The ranges, each on its lines.
fn edited(ui: &mut Ui, draft: &Draft, line: &Line, resolution: Resolution) -> Option<Change> {
    let functions = &line.functions;
    let mut change = None;
    for (at, function) in functions.all().iter().enumerate() {
        ui.push_id(at, |ui| {
            let asked = range_line(ui, line, at, function, resolution).or_else(|| speeds(ui, functions, at, function)).map(Change::Course);
            let asked = asked.or_else(|| notches(ui, draft, functions, at, resolution));
            change = asked.or(change.take());
        });
    }
    ui.add_space(theme::UNIT * 0.5);
    ui.horizontal(|ui| {
        let last = functions.all().len().saturating_sub(1);
        if ui.button(format!("{} Plage", icon::PLUS)).on_hover_text("Coupe la dernière plage en deux : règle ensuite où commence la nouvelle").clicked() {
            change = Some(Change::Course(ranges::split(functions, last, "Nouvelle plage", resolution)));
        }
        if ui.button("Ne plus décrire").on_hover_text("Le canal fait une seule chose, de 0 à 255").clicked() {
            change = Some(Change::Course(Functions::default()));
        }
    });
    change
}

/// Where a range begins and ends, what it does, its name.
fn range_line(ui: &mut Ui, line: &Line, at: usize, function: &Function, resolution: Resolution) -> Option<Functions> {
    let functions = &line.functions;
    let mut changed = None;
    ui.horizontal(|ui| {
        if let Some(value) = begin_field(ui, function.range.from, function.range.to, at > 0) {
            changed = Some(ranges::begin_at(functions, at, value, resolution));
        }
        if let Some(doing) = doing_menu(ui, line, function) {
            changed = Some(ranges::with(functions, at, |f| take_up(f, doing)));
        }
        let mut name = function.name.clone();
        if ui.add(egui::TextEdit::singleline(&mut name).desired_width(NAME).char_limit(sl_library::course::MAX_NAME)).changed() {
            changed = Some(ranges::with(functions, at, |f| f.name = name));
        }
        if icon_button(ui, icon::SPLIT_HORIZONTAL, "Couper cette plage en deux", false).clicked() {
            changed = Some(ranges::split(functions, at, "Nouvelle plage", resolution));
        }
        if icon_button(ui, icon::TRASH, "Retirer cette plage : sa voisine prend sa place", false).clicked() {
            changed = Some(ranges::remove(functions, at));
        }
    });
    changed
}

/// « 10 à 199 »: the start, which can move, and the end, which follows.
fn begin_field(ui: &mut Ui, from: u16, to: u16, movable: bool) -> Option<u8> {
    let mut value = ranges::shown(from);
    let field = ui.add_enabled(movable, egui::DragValue::new(&mut value).range(0..=255u8));
    let changed = field.on_hover_text("Où elle commence ; elle va jusqu'à la suivante").on_disabled_hover_text("La première commence toujours à 0").changed();
    ui.label(RichText::new(format!("à {:<3}", ranges::shown(to))).monospace().color(theme::TEXT_MUTED));
    changed.then_some(value)
}

/// What a range does, among what such a channel can do. Nothing to choose
/// for a channel that only does what it is for.
fn doing_menu(ui: &mut Ui, line: &Line, function: &Function) -> Option<Doing> {
    let offered = names::doings(&line.attribute);
    if offered.is_empty() {
        return None;
    }
    let is = |d: &&Doing| d.gdtf == function.attribute;
    let current = offered.iter().find(|d| is(d) && d.french == function.name).or_else(|| offered.iter().find(is));
    let mut picked = None;
    egui::ComboBox::from_id_salt("ce qu'elle fait").selected_text(current.map_or("Autre", |d| d.french)).width(118.0).show_ui(ui, |ui| {
        let nothing = Doing { french: "Rien", gdtf: sl_library::course::UNUSED, unit: Unit::None };
        for doing in offered.iter().copied().chain([nothing]) {
            if ui.selectable_label(current == Some(&doing), doing.french).clicked() {
                picked = Some(doing);
            }
        }
    });
    picked
}

/// A range starts doing something else: named after it, since softlight
/// tells an open shutter from a closed one by that name.
fn take_up(function: &mut Function, doing: Doing) {
    doing.gdtf.clone_into(&mut function.attribute);
    doing.french.clone_into(&mut function.name);
    if function.unit != doing.unit {
        function.unit = doing.unit;
        function.physical = None;
    }
}

/// « de 1 à 20 Hz »: the physical course of a range that has a unit.
fn speeds(ui: &mut Ui, functions: &Functions, at: usize, function: &Function) -> Option<Functions> {
    if function.unit == Unit::None {
        return None;
    }
    let mut changed = None;
    ui.horizontal(|ui| {
        ui.add_space(theme::UNIT * 3.0);
        let mut known = function.physical.is_some();
        let label = match function.unit {
            Unit::Frequency => "Vitesse, si la notice la donne :",
            Unit::Angle => "Angle, si la notice le donne :",
            _ => "Mesure, si la notice la donne :",
        };
        if ui.checkbox(&mut known, RichText::new(label).small()).changed() {
            changed = Some(ranges::with(functions, at, |f| f.physical = if known { first_course(f.unit) } else { None }));
        }
        let Some(Span { mut from, mut to }) = function.physical else { return };
        let speed = if function.unit == Unit::Frequency { 0.05 } else { 1.0 };
        ui.label("de");
        let first = ui.add(egui::DragValue::new(&mut from).speed(speed).max_decimals(2)).changed();
        ui.label("à");
        let last = ui.add(egui::DragValue::new(&mut to).speed(speed).max_decimals(2).suffix(format!(" {}", function.unit.symbol()))).changed();
        if first || last {
            changed = Some(ranges::with(functions, at, |f| f.physical = Span::new(from, to)));
        }
    });
    changed
}

/// The usual course of a range in its unit, to start from.
fn first_course(unit: Unit) -> Option<Span> {
    let (from, to) = match unit {
        Unit::Frequency => (1.0, 20.0),
        Unit::Angle => (-270.0, 270.0),
        Unit::AngularSpeed => (10.0, 360.0),
        _ => (0.0, 100.0),
    };
    Span::new(from, to)
}

/// The notches of a range, and what makes them.
fn notches(ui: &mut Ui, draft: &Draft, functions: &Functions, at: usize, resolution: Resolution) -> Option<Change> {
    let function = functions.all().get(at)?;
    let colored = function.attribute.starts_with("Color");
    let mut change = None;
    for (notch, set) in function.sets.iter().enumerate() {
        ui.push_id(notch, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(theme::UNIT * 3.0);
                let asked = notch_line(ui, functions, (at, notch), set, resolution).map(Change::Course);
                let color = if colored { color_button(ui, draft.color(function.wheel, set.slot)) } else { None };
                change = asked.or_else(|| color.map(|color| Change::Color { at, notch, color })).or(change.take());
            });
        });
    }
    ui.horizontal(|ui| {
        ui.add_space(theme::UNIT * 3.0);
        if ui.small_button(format!("{} Cran", icon::PLUS)).on_hover_text("Une valeur qui a son nom dans cette plage : « Gobo 3 », « Rouge »").clicked() {
            let name = format!("Cran {}", function.sets.len() + 1);
            change = Some(Change::Course(ranges::add_notch(functions, at, &name, resolution)));
        }
        ui.menu_button(RichText::new("Crans égaux").small(), |ui| {
            if let Some(count) = even_menu(ui) {
                let name = |n: u8| format!("{} {n}", function.name);
                change = Some(Change::Course(ranges::even_notches(functions, at, count, name, resolution)));
            }
        })
        .response
        .on_hover_text("Coupe la plage en crans de même largeur : une roue de gobos ou de couleurs");
    });
    change
}

/// One notch: where it begins, its name.
fn notch_line(ui: &mut Ui, functions: &Functions, (at, notch): (usize, usize), set: &NamedRange, resolution: Resolution) -> Option<Functions> {
    let mut changed = begin_field(ui, set.range.from, set.range.to, notch > 0).map(|value| ranges::begin_notch_at(functions, at, notch, value, resolution));
    let mut name = set.name.clone();
    if ui.add(egui::TextEdit::singleline(&mut name).desired_width(NAME).char_limit(sl_library::course::MAX_NAME)).changed() {
        changed = Some(ranges::with_notch(functions, at, notch, |s| s.name = name));
    }
    if icon_button(ui, icon::TRASH, "Retirer ce cran", false).clicked() {
        changed = Some(ranges::remove_notch(functions, at, notch));
    }
    changed
}

/// A wheel's colour, to pick from; `None` is said by a grey.
fn color_button(ui: &mut Ui, color: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let mut shown = color.unwrap_or([0x80; 3]);
    let tip = if color.is_some() { "La couleur de ce cran" } else { "Couleur pas encore dite" };
    ui.color_edit_button_srgb(&mut shown).on_hover_text(tip).changed().then_some(shown)
}

/// How many equal notches; `Some` once asked.
fn even_menu(ui: &mut Ui) -> Option<u8> {
    let id = ui.id().with("crans");
    let mut count = ui.data(|d| d.get_temp::<u8>(id)).unwrap_or(FIRST_NOTCHES);
    ui.add(egui::DragValue::new(&mut count).range(1..=128u8).suffix(" crans"));
    ui.data_mut(|d| d.insert_temp(id, count));
    let asked = ui.button("Couper").clicked();
    if asked {
        ui.close();
    }
    asked.then_some(count)
}

/// Shows the chosen channel's course: used by the pictures.
#[cfg(test)]
pub fn choose(open: &mut Open, place: sl_library::draft::Place) {
    open.chosen = Some(place);
}
