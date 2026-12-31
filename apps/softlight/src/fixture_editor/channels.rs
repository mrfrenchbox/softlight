//! The editor's table: one line per DMX channel, in order, with what it is
//! for, 8 or 16 bits, where it rests, how many ranges it has, and its
//! fader while the channels are tried. The pixels of a bar are one block
//! of lines, with how many there are.
//!
//! Only the lines in sight are drawn (`ScrollArea::show_rows`): a bar with
//! its 170 pixels written out has 510 of them. A click asks for one
//! change, made once the table is drawn.

use egui::{RichText, Ui, Vec2};
use egui_phosphor::regular as icon;
use sl_library::draft::{DraftMode, Line, Place, Row};
use sl_library::{names, ranges};
use sl_show::Attribute;
use sl_show::fixture_type::{Home, Resolution};

use super::Open;
use crate::theme;
use crate::widgets::icon_button;

/// The table never gets narrower than this, in points.
pub const LEAST_WIDTH: f32 = 420.0;
const LINE: f32 = 24.0;
/// Widths of the columns, in points.
const NUMBER: f32 = 64.0;
const FUNCTION: f32 = 176.0;
const BITS: f32 = 48.0;
const REST: f32 = 48.0;
const RANGES: f32 = 72.0;
/// Pixels a bar is given at first.
const FIRST_PIXELS: u16 = 8;

/// A line of the table.
#[derive(Debug, Clone, Copy)]
enum Item {
    Channel(Place),
    /// The title of the block of pixels.
    Pixels,
}

/// A change asked by a click.
enum Change {
    Choose(Place),
    Is(Place, String),
    Fine(Place, bool),
    Rest(Place, u8),
    Level(Place, u8),
    Move(Place, bool),
    Remove(Place),
    Count(u16),
    Unfold,
}

/// The table and, under it, what adds to it.
pub fn table(ui: &mut Ui, open: &mut Open) {
    add_row(ui, open);
    let Some(mode) = open.mode() else { return };
    let items = items(mode);
    titles(ui, open.trying.is_on());
    let mut change = None;
    egui::ScrollArea::both().id_salt("canaux").auto_shrink([false, false]).show_rows(ui, LINE, items.len(), |ui, seen| {
        for item in items.get(seen).unwrap_or_default() {
            let asked = ui.horizontal(|ui| {
                ui.set_height(LINE);
                match item {
                    Item::Pixels => pixels_title(ui, mode),
                    Item::Channel(place) => line(ui, open, mode, *place),
                }
            });
            change = asked.inner.or(change.take());
        }
    });
    if let Some(change) = change {
        make(open, change);
    }
}

fn items(mode: &DraftMode) -> Vec<Item> {
    let mut items = Vec::new();
    for place in mode.places() {
        if place == (Place { pixel: true, row: 0 }) {
            items.push(Item::Pixels);
        }
        items.push(Item::Channel(place));
    }
    items
}

fn titles(ui: &mut Ui, trying: bool) {
    ui.horizontal(|ui| {
        let last = if trying { "Essai" } else { "" };
        for (text, width) in [("Canal", NUMBER), ("Fonction", FUNCTION), ("16 bits", BITS), ("Repos", REST), ("Plages", RANGES), (last, 100.0)] {
            cell(ui, width, |ui| ui.label(RichText::new(text).small().strong().color(theme::TEXT_MUTED)));
        }
    });
}

/// A cell of the table: always as wide, whatever is in it.
fn cell<R>(ui: &mut Ui, width: f32, draw: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(Vec2::new(width, ui.available_height().min(LINE)), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(width);
        draw(ui)
    })
    .inner
}

/// « Pixels 1 à 16 », their number, and the way back to plain lines.
fn pixels_title(ui: &mut Ui, mode: &DraftMode) -> Option<Change> {
    let pixels = mode.pixels.as_ref()?;
    let mut count = pixels.count;
    ui.label(RichText::new(format!("{} Un pixel, répété", icon::DOTS_NINE)).color(theme::ACCENT));
    let most = u16::try_from(sl_dmx::DMX_SLOTS / pixels.rows.len().max(1)).unwrap_or(u16::MAX).max(1);
    let changed = ui.add(egui::DragValue::new(&mut count).range(1..=most).suffix(" fois")).changed();
    let unfold = ui.small_button("Écrire tous les pixels").on_hover_text("Une ligne par canal de chaque pixel, pour une barre dont les pixels ne sont pas tous pareils").clicked();
    if unfold { Some(Change::Unfold) } else { changed.then_some(Change::Count(count)) }
}

/// One channel.
fn line(ui: &mut Ui, open: &Open, mode: &DraftMode, place: Place) -> Option<Change> {
    let line = mode.line(place)?;
    let fine = matches!(mode.row(place), Some(Row::Fine(_)));
    let mut change = None;
    let number = mode.first(place) + 1;
    let text = if place.pixel { format!("{number}…") } else { number.to_string() };
    cell(ui, NUMBER, |ui| {
        let chosen = open.chosen == Some(place);
        let tip = if place.pixel { "Sur le premier pixel ; les autres suivent" } else { "Montrer ce que fait ce canal, à droite" };
        if ui.selectable_label(chosen, text).on_hover_text(tip).clicked() {
            change = Some(Change::Choose(place));
        }
        if line.cell > 0 {
            ui.label(RichText::new(format!("px {}", line.cell)).small().color(theme::TEXT_FAINT));
        }
    });
    if fine {
        cell(ui, FUNCTION + BITS + REST + RANGES + ui.spacing().item_spacing.x * 3.0, |ui| {
            ui.label(RichText::new(format!("{} (octet fin)", names::french(line.gdtf()))).color(theme::TEXT_FAINT));
        });
    } else {
        change = cells(ui, mode, place, line).or(change);
    }
    if open.trying.is_on() {
        let mut level = open.trying.level(mode, place);
        ui.spacing_mut().slider_width = 110.0;
        if ui.add(egui::Slider::new(&mut level, 0..=255)).changed() {
            change = Some(Change::Level(place, level));
        }
    }
    if icon_button(ui, icon::ARROW_UP, "Un canal plus tôt", false).clicked() {
        change = Some(Change::Move(place, false));
    }
    if icon_button(ui, icon::ARROW_DOWN, "Un canal plus tard", false).clicked() {
        change = Some(Change::Move(place, true));
    }
    let tip = if fine { "Retirer l'octet fin : la fonction reste, sur 8 bits" } else { "Retirer ce canal" };
    if icon_button(ui, icon::TRASH, tip, false).clicked() {
        change = Some(Change::Remove(place));
    }
    change
}

/// What a channel is for, its bits, its resting value and its ranges.
fn cells(ui: &mut Ui, mode: &DraftMode, place: Place, line: &Line) -> Option<Change> {
    let mut change = None;
    cell(ui, FUNCTION, |ui| {
        let called = names::french(line.gdtf()).to_owned();
        ui.menu_button(called, |ui| change = function_menu(ui, line).map(|name| Change::Is(place, name))).response.on_hover_text(line.gdtf());
    });
    cell(ui, BITS, |ui| {
        let mut fine = mode.resolution(place) == Resolution::Fine;
        if ui.checkbox(&mut fine, "").on_hover_text("Sur deux canaux : le second, l'octet fin, donne un mouvement plus doux. Il se déplace comme un canal").changed() {
            change = Some(Change::Fine(place, fine));
        }
    });
    cell(ui, REST, |ui| {
        let mut rest = ranges::shown(line.home.raw());
        if ui.add(egui::DragValue::new(&mut rest).range(0..=255u8)).on_hover_text("La valeur envoyée quand rien ne pilote ce canal, de 0 à 255. 128 : le milieu").changed() {
            change = Some(Change::Rest(place, rest));
        }
    });
    cell(ui, RANGES, |ui| {
        let count = line.functions.all().iter().map(|f| f.sets.len().max(1)).sum::<usize>();
        let text = match count {
            0 => "décrire".to_owned(),
            1 => "1 plage".to_owned(),
            n => format!("{n} plages"),
        };
        if ui.small_button(text).on_hover_text("Ce que fait le canal selon sa valeur : ouvert, strobe, gobo 3…").clicked() {
            change = Some(Change::Choose(place));
        }
    });
    change
}

/// The menu of what a channel can be for, by family, and any GDTF name.
/// Returns the GDTF name picked.
fn function_menu(ui: &mut Ui, line: &Line) -> Option<String> {
    let mut picked = None;
    for (family, all) in names::FAMILIES {
        ui.menu_button(family, |ui| {
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for (gdtf, french) in all {
                    if ui.selectable_label(line.gdtf() == *gdtf, *french).clicked() {
                        picked = Some((*gdtf).to_owned());
                        ui.close();
                    }
                }
            });
        });
    }
    ui.menu_button("Autre…", |ui| {
        ui.label(RichText::new("Son nom GDTF, en anglais : Blade1Rot, Gobo3…").small().color(theme::TEXT_MUTED));
        let id = ui.id().with("nom gdtf");
        let mut typed = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        ui.add(egui::TextEdit::singleline(&mut typed).char_limit(sl_library::course::MAX_NAME));
        let name = typed.trim().to_owned();
        ui.data_mut(|d| d.insert_temp(id, typed));
        if ui.add_enabled(!name.is_empty(), egui::Button::new("Choisir")).clicked() {
            picked = Some(name);
            ui.close();
        }
    });
    if picked.is_some() {
        ui.close();
    }
    picked
}

/// Makes the change a click asked for.
fn make(open: &mut Open, change: Change) {
    let index = open.mode;
    let Some(mode) = open.draft.modes.get_mut(index) else { return };
    match change {
        Change::Choose(place) => open.chosen = Some(place),
        Change::Is(place, name) => mode.set_attribute(place, &name),
        Change::Fine(place, fine) => mode.set_fine(place, fine),
        Change::Rest(place, value) => {
            let resolution = mode.resolution(place);
            if let Some(line) = mode.line_mut(place) {
                // The exact middle on 16 bits, as a head's pan rests.
                line.home = if value == 128 { Home::HALF } else { Home::exact(ranges::begins(value, resolution)) };
            }
        }
        Change::Level(place, level) => open.trying.set(mode, place, level),
        Change::Move(place, down) => {
            let to = mode.shift(place, down);
            open.chosen = open.chosen.map(|c| if c == place { to } else if c == to { place } else { c });
        }
        Change::Remove(place) => {
            mode.remove(place);
            open.chosen = None;
        }
        Change::Count(count) => {
            if let Some(pixels) = &mut mode.pixels {
                pixels.count = count;
            }
        }
        Change::Unfold => {
            mode.unfold();
            open.chosen = None;
        }
    }
}

/// « + Canal », after the one chosen or at the end; and the pixels.
fn add_row(ui: &mut Ui, open: &mut Open) {
    let chosen = open.chosen;
    let Some(mode) = open.draft.modes.get_mut(open.mode) else { return };
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} canaux", mode.count())).strong());
        let tip = if chosen.is_some() { "Après le canal choisi" } else { "À la fin" };
        if ui.button(format!("{} Canal", icon::PLUS)).on_hover_text(tip).clicked() {
            open.chosen = Some(mode.add(chosen, &Attribute::Other(sl_library::course::UNUSED.to_owned())));
        }
        ui.menu_button(format!("{} Plusieurs", icon::PLUS), |ui| {
            for (label, attributes) in SETS {
                if ui.button(label).clicked() {
                    let mut after = chosen;
                    for attribute in attributes {
                        let place = mode.add(after, &Attribute::Dimmer);
                        mode.set_attribute(place, attribute);
                        // At the end, each one goes after the others.
                        after = chosen.map(|_| place);
                    }
                    ui.close();
                }
            }
        });
        if mode.pixels.is_none() && mode.count() > 0 {
            ui.menu_button(format!("{} Pixels", icon::DOTS_NINE), |ui| repeat_menu(ui, mode)).response.on_hover_text("Pour une barre : dire quels canaux sont ceux d'un pixel, et combien il y en a");
        }
    });
}

/// Channels that usually come together.
const SETS: [(&str, &[&str]); 5] = [
    ("Rouge, vert, bleu", &["ColorAdd_R", "ColorAdd_G", "ColorAdd_B"]),
    ("Rouge, vert, bleu, blanc", &["ColorAdd_R", "ColorAdd_G", "ColorAdd_B", "ColorAdd_W"]),
    ("Rouge, vert, bleu, blanc, ambre, UV", &["ColorAdd_R", "ColorAdd_G", "ColorAdd_B", "ColorAdd_W", "ColorAdd_A", "ColorAdd_UV"]),
    ("Pan, tilt, vitesse", &["Pan", "Tilt", "PositionMSpeed"]),
    ("Intensité, obturateur", &["Dimmer", "Shutter1"]),
];

/// « Canaux 2 à 4, répétés 16 fois ».
fn repeat_menu(ui: &mut Ui, mode: &mut DraftMode) {
    let id = ui.id().with("pixels");
    let last = mode.count();
    let (mut from, mut to, mut count) = ui.data(|d| d.get_temp::<(usize, usize, u16)>(id)).unwrap_or((1, last.min(3), FIRST_PIXELS));
    (from, to) = (from.clamp(1, last), to.clamp(1, last));
    ui.label("Les canaux d'un pixel :");
    ui.horizontal(|ui| {
        ui.label("du");
        ui.add(egui::DragValue::new(&mut from).range(1..=last));
        ui.label("au");
        ui.add(egui::DragValue::new(&mut to).range(1..=last));
        ui.label(", répétés");
        ui.add(egui::DragValue::new(&mut count).range(1..=512u16).suffix(" fois"));
    });
    ui.data_mut(|d| d.insert_temp(id, (from, to, count)));
    let mut tried = mode.clone();
    let whole = from <= to && tried.repeat(from - 1, to - 1, count);
    let fits = tried.count() <= sl_dmx::DMX_SLOTS;
    let why = if whole && !fits { "Ça ferait plus de 512 canaux" } else { "Un canal sur 16 bits doit garder son octet fin avec lui" };
    if ui.add_enabled(whole && fits, egui::Button::new("Répéter")).on_disabled_hover_text(why).clicked() {
        *mode = tried;
        ui.close();
    }
}
