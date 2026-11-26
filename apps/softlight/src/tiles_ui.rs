//! The « Palettes » panel of the bottom panel: every tile the fixtures of
//! the show offer (`tiles.rs`), family by family, line by line, with the
//! user's own palettes after them. A click applies a tile to the
//! selection, or to every fixture when nothing is selected; a movement
//! tile clicked again, or « Stop mouvement », stops the movement
//! smoothly. The Position family has how the heads hang, the Mouvements
//! family the movements' size, speed and spread (saved with the show,
//! `Show::tile_choices`). Usable in Edit and in Live alike: it only plays
//! settings, never the plan or the patch.
//!
//! `palettes_panel` is drawn by `panels::bottom_panel` every frame it is
//! chosen, on the window's thread, under the application's lock. The
//! family shown is kept in egui's memory (UI state only).

use egui::{Id, RichText, Ui};
use egui_phosphor::regular as icon;

use crate::model::Show;
use crate::motion::fit::{beats_label, doubled, halved};
use crate::theme;
use crate::tiles::moves::{Pattern, Spread};
use crate::tiles::{self, Action, Choices, DEGREES_RANGE, Family, Tile};
use crate::widgets::{choice_button, empty_state};

/// The tile's drawing.
mod tile;

use tile::{Look, tile_button};

/// The key of the family shown (`None`: all) in egui's memory.
fn family_id() -> Id {
    Id::new("softlight-palettes-famille")
}

/// The Palettes panel.
pub fn palettes_panel(ui: &mut Ui, show: &mut Show) {
    let all = tiles::tiles(show);
    if all.is_empty() {
        empty_state(ui, icon::SWATCHES, "Aucun projecteur", "Ajoute des projecteurs (onglet Lyres ou Fixes) : leurs couleurs, gobos, positions et mouvements apparaissent ici, prêts à jouer.");
        return;
    }
    let targets = tiles::targets(show);
    let mut shown: Option<Family> = ui.data(|d| d.get_temp(family_id())).flatten();
    header(ui, show, &targets, &mut shown);
    ui.data_mut(|d| d.insert_temp(family_id(), shown));
    ui.separator();
    let mut clicked: Option<Tile> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for family in Family::ALL.into_iter().filter(|f| shown.is_none_or(|s| s == *f)) {
            let family_tiles: Vec<&Tile> = all.iter().filter(|t| t.family == family).collect();
            if family_tiles.is_empty() {
                continue;
            }
            family_heading(ui, show, family, &targets);
            for row in rows(&family_tiles) {
                if let Some(tile) = tile_row(ui, show, &targets, &row) {
                    clicked = Some(tile.clone());
                }
            }
        }
    });
    if let Some(tile) = clicked {
        play(show, &targets, &tile);
    }
}

/// Who a click reaches, and the family chips.
fn header(ui: &mut Ui, show: &Show, targets: &[usize], shown: &mut Option<Family>) {
    ui.horizontal_wrapped(|ui| {
        let who = if show.selection.is_empty() { format!("Rien de sélectionné : un clic joue sur tous les projecteurs ({})", targets.len()) } else { format!("Un clic joue sur les {} projecteur(s) sélectionné(s)", targets.len()) };
        ui.label(RichText::new(who).small().color(theme::TEXT_MUTED));
        ui.separator();
        if ui.add(choice_button(shown.is_none(), "Tout")).clicked() {
            *shown = None;
        }
        for family in Family::ALL {
            if ui.add(choice_button(*shown == Some(family), family.label())).clicked() {
                *shown = Some(family);
            }
        }
    });
}

/// A family's title, with its own controls (Position, Mouvements).
fn family_heading(ui: &mut Ui, show: &mut Show, family: Family, targets: &[usize]) {
    ui.add_space(theme::UNIT * 0.5);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(family.label().to_uppercase()).small().strong().color(theme::TEXT_MUTED));
        match family {
            Family::Position => mounting(ui, &mut show.tile_choices),
            Family::Movement => movement_controls(ui, show, targets),
            _ => {}
        }
    });
}

/// How the heads hang, and whether their pan turns the other way.
fn mounting(ui: &mut Ui, choices: &mut Choices) {
    ui.add_space(theme::UNIT);
    for (floor, label, tip) in [(false, "Accrochées", "Lyres en hauteur, tête en bas"), (true, "Au sol", "Lyres posées au sol, tête en haut")] {
        if ui.add(choice_button(choices.floor == floor, label)).on_hover_text(tip).clicked() {
            choices.floor = floor;
        }
    }
    ui.checkbox(&mut choices.pan_reversed, "Pan inversé").on_hover_text("À cocher si les lyres tournent du mauvais côté pour « Centre scène »");
}

/// Size, speed and spread of the movements, and « Stop mouvement ». A
/// change re-plays the movement running on the targets, if any.
fn movement_controls(ui: &mut Ui, show: &mut Show, targets: &[usize]) {
    let before = show.tile_choices;
    let choices = &mut show.tile_choices;
    ui.add_space(theme::UNIT);
    ui.label(RichText::new("Taille").small().color(theme::TEXT_FAINT));
    ui.spacing_mut().slider_width = 90.0;
    ui.add(egui::Slider::new(&mut choices.degrees, DEGREES_RANGE).suffix("°").integer());
    ui.label(RichText::new("Cycle").small().color(theme::TEXT_FAINT));
    if ui.small_button("÷2").on_hover_text("Deux fois plus vite").clicked() {
        choices.beats = halved(choices.beats);
    }
    ui.label(RichText::new(beats_label(choices.beats)).monospace());
    if ui.small_button("×2").on_hover_text("Deux fois plus lent").clicked() {
        choices.beats = doubled(choices.beats);
    }
    for spread in Spread::ALL {
        if ui.add(choice_button(choices.spread == spread, spread.label())).on_hover_text("Répartition le long du groupe, dans son ordre").clicked() {
            choices.spread = spread;
        }
    }
    *choices = choices.repaired();
    let stops = tiles::stop_moves(show, targets);
    let stop = ui.add_enabled(!stops.is_empty(), egui::Button::new(format!("{}  Stop mouvement", icon::STOP))).on_hover_text("Arrête doucement les mouvements de la sélection (de tous les projecteurs sans sélection)");
    if stop.clicked() {
        tiles::give(show, stops);
    } else if show.tile_choices != before {
        replay_running(show, targets, before);
    }
}

/// The movement running on `targets` (with the choices `before`), played
/// again with the new choices.
fn replay_running(show: &mut Show, targets: &[usize], before: Choices) {
    let running = Pattern::ALL.into_iter().find(|p| tiles::is_active(show, &tiles::changes(show, targets, &Action::Move(*p), before)));
    if let Some(pattern) = running {
        let changes = tiles::changes(show, targets, &Action::Move(pattern), show.tile_choices);
        tiles::give(show, changes);
    }
}

/// A family's tiles by line, lines in the order first met.
fn rows<'a>(tiles: &[&'a Tile]) -> Vec<Vec<&'a Tile>> {
    let mut rows: Vec<Vec<&Tile>> = Vec::new();
    for tile in tiles {
        match rows.iter_mut().find(|r| r.first().is_some_and(|f| f.row == tile.row)) {
            Some(row) => row.push(tile),
            None => rows.push(vec![tile]),
        }
    }
    rows
}

/// One line of tiles under its name; the tile clicked, if any.
fn tile_row<'a>(ui: &mut Ui, show: &Show, targets: &[usize], row: &[&'a Tile]) -> Option<&'a Tile> {
    let name = row.first().map_or("", |t| t.row.as_str());
    ui.label(RichText::new(name).small().color(theme::TEXT_FAINT));
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        for tile in row {
            let changes = tiles::changes(show, targets, &tile.action, show.tile_choices);
            let look = if changes.is_empty() {
                Look::Unreachable
            } else if tiles::is_active(show, &changes) {
                Look::Active
            } else {
                Look::Idle
            };
            if tile_button(ui, tile, look).on_hover_text(hint(tile, look)).clicked() {
                clicked = Some(*tile);
            }
        }
    });
    clicked
}

/// What a tile's tooltip says.
fn hint(tile: &Tile, look: Look) -> String {
    match (look, &tile.action) {
        (Look::Unreachable, _) => format!("{} : aucun de ces projecteurs ne sait le faire", tile.label),
        (Look::Active, Action::Move(_)) => format!("{} : en cours · clic : arrêter doucement", tile.label),
        (_, Action::Move(_)) => format!("{} : lancer ce mouvement au tempo, réparti sur chaque groupe", tile.label),
        (_, Action::Position(_)) => format!("{} : viser depuis la place de chaque lyre sur le plan", tile.label),
        (Look::Active, _) => format!("{} : déjà en place", tile.label),
        _ => format!("{} : appliquer (chaque projecteur à sa façon)", tile.label),
    }
}

/// A click on `tile`: a running movement stops, anything else applies.
fn play(show: &mut Show, targets: &[usize], tile: &Tile) {
    let changes = tiles::changes(show, targets, &tile.action, show.tile_choices);
    if matches!(tile.action, Action::Move(_)) && tiles::is_active(show, &changes) {
        let stops = tiles::stop_moves(show, targets);
        tiles::give(show, stops);
        return;
    }
    tiles::give(show, changes);
}
