//! The « Palettes » panel of the bottom panel: every tile the fixtures of
//! the show offer (`tiles.rs`), family by family, line by line, with the
//! user's own palettes after them. A click applies a tile to the
//! selection; with nothing selected, to every fixture: the header then
//! says so in red, and beams at the audience, more than half intensity
//! and strobes are asked first (`confirm.rs`). « Tout relâcher » lets go
//! of every fixture (back to the scene, the cues pass again). A movement
//! tile clicked again, or « Stop mouvement », stops the movement
//! smoothly. The Position family has how the heads hang, the Mouvements
//! family the movements' size, speed and spread (saved with the show,
//! `Show::tile_choices`). Usable in Edit and in Live alike: it only plays
//! settings, never the plan or the patch.
//!
//! `palettes_panel` is drawn by `panels::bottom_panel` every frame it is
//! chosen, on the window's thread, under the application's lock. The
//! tiles are read again only when the fixtures' types or the palettes
//! change (`tiles::Catalogue`), and a tile's badge is worked out only
//! while it is on screen. The family shown, the catalogue and the question
//! waiting are kept in egui's memory (UI state only).

use egui::{Id, RichText, Ui};
use egui_phosphor::regular as icon;

use crate::model::Show;
use crate::motion::fit::{beats_label, doubled, halved};
use crate::theme;
use crate::tiles::moves::{Pattern, Spread};
use crate::tiles::{self, Action, Catalogue, Choices, DEGREES_RANGE, Family, Tile};
use crate::widgets::{choice_button, empty_state};

/// « Tous les projecteurs ? ».
mod confirm;
/// The tile's drawing.
mod tile;

use tile::{Look, tile_button};

/// Whether the « Tous les projecteurs ? » question is on screen: the
/// window then runs no shortcut (`DesignApp::frame`).
#[must_use]
pub fn asking(ctx: &egui::Context) -> bool {
    confirm::asking(ctx)
}

/// The key of the family shown (`None`: all) in egui's memory.
fn family_id() -> Id {
    Id::new("softlight-palettes-famille")
}

/// The key of the tiles read (`tiles::Catalogue`) in egui's memory.
fn catalogue_id() -> Id {
    Id::new("softlight-palettes-catalogue")
}

/// The Palettes panel.
pub fn palettes_panel(ui: &mut Ui, show: &mut Show) {
    let all = ui.data_mut(|d| d.get_temp_mut_or_default::<Catalogue>(catalogue_id()).tiles(show));
    if all.is_empty() {
        empty_state(ui, icon::SWATCHES, "Aucun projecteur", "Ajoute des projecteurs (onglet Lyres ou Fixes) : leurs couleurs, gobos, positions et mouvements apparaissent ici, prêts à jouer.");
        return;
    }
    let targets = tiles::targets(show);
    if let Some(tile) = confirm::serve(ui.ctx()) {
        play(show, &targets, &tile);
    }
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
    let Some(tile) = clicked else { return };
    if tiles::needs_confirmation(&tile.action, show.selection.is_empty()) {
        confirm::ask(ui.ctx(), tile, targets.len());
    } else {
        play(show, &targets, &tile);
    }
}

/// Who a click reaches (in red when it is every fixture), « Tout
/// relâcher », and the family chips.
fn header(ui: &mut Ui, show: &mut Show, targets: &[usize], shown: &mut Option<Family>) {
    ui.horizontal_wrapped(|ui| {
        if show.selection.is_empty() {
            ui.label(RichText::new(format!("{}  Tous les projecteurs ({})", icon::WARNING, targets.len())).strong().color(theme::DANGER))
                .on_hover_text("Rien n'est sélectionné : un clic joue sur tous les projecteurs qui savent le faire");
        } else {
            ui.label(RichText::new(format!("Un clic joue sur les {} projecteur(s) sélectionné(s)", targets.len())).small().color(theme::TEXT_MUTED));
        }
        if ui.button(format!("{}  Tout relâcher", icon::ARROW_COUNTER_CLOCKWISE)).on_hover_text("Tous les projecteurs reviennent à la scène : ce que les tuiles et l'inspecteur tiennent à la main est relâché, les cues repassent devant").clicked() {
            show.revert_all_fixtures();
        }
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

/// How the heads hang, and whether their pan or tilt turns the other way.
fn mounting(ui: &mut Ui, choices: &mut Choices) {
    ui.add_space(theme::UNIT);
    for (floor, label, tip) in [(false, "Accrochées", "Lyres en hauteur, tête en bas"), (true, "Au sol", "Lyres posées au sol, tête en haut")] {
        if ui.add(choice_button(choices.floor == floor, label)).on_hover_text(tip).clicked() {
            choices.floor = floor;
        }
    }
    ui.checkbox(&mut choices.pan_reversed, "Pan inversé").on_hover_text("À cocher si les lyres tournent du mauvais côté pour « Centre scène »");
    ui.checkbox(&mut choices.tilt_reversed, "Tilt inversé").on_hover_text("À cocher si les lyres penchent du mauvais côté (vers le lointain pour « Public »)");
}

/// Size, speed and spread of the movements, and « Stop mouvement ». A
/// change re-plays the movement running on the targets, if any (it blends
/// into the new one).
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
    let stop = ui.add_enabled(!stops.is_empty(), egui::Button::new(format!("{}  Stop mouvement", icon::STOP))).on_hover_text("Arrête doucement les mouvements de la sélection (de tous les projecteurs sans sélection), d'où qu'ils viennent");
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
            let look = || {
                let changes = tiles::changes(show, targets, &tile.action, show.tile_choices);
                if changes.is_empty() {
                    Look::Unreachable
                } else if tiles::is_active(show, &changes) {
                    Look::Active
                } else {
                    Look::Idle
                }
            };
            let (response, look) = tile_button(ui, tile, look);
            let Some(look) = look else { continue };
            let response = response.on_hover_text(hint(tile, look));
            if response.clicked() && look != Look::Unreachable {
                clicked = Some(*tile);
            }
        }
    });
    clicked
}

/// What a tile's tooltip says.
fn hint(tile: &Tile, look: Look) -> String {
    let what = match (look, &tile.action) {
        (Look::Unreachable, _) => format!("{} : aucun de ces projecteurs ne sait le faire", tile.label),
        (Look::Active, Action::Move(_)) => format!("{} : en cours · clic : arrêter doucement", tile.label),
        (_, Action::Move(_)) => format!("{} : lancer ce mouvement au tempo, réparti sur chaque groupe", tile.label),
        (_, Action::Position(_)) => format!("{} : viser depuis la place de chaque lyre sur le plan, par le plus court chemin", tile.label),
        (Look::Active, _) => format!("{} : déjà en place", tile.label),
        _ => format!("{} : appliquer (chaque projecteur à sa façon)", tile.label),
    };
    match guess(&tile.action) {
        Some(note) => format!("{what}\n{note}"),
        None => what,
    }
}

/// What softlight supposes for a fixture whose file does not describe the
/// channel, said in the tooltip of the tiles concerned.
fn guess(action: &Action) -> Option<&'static str> {
    match action {
        Action::Zoom(_) => Some("Sans angles dans le fichier du projecteur : le bas du canal est pris pour serré, le haut pour large."),
        Action::Prism(_) => Some("Sans description dans le fichier : 0 % sans prisme, 50 % prisme, 100 % prisme tournant."),
        Action::Frost(_) => Some("Sans description dans le fichier : 0 % sans frost, 100 % frost."),
        _ => None,
    }
}

/// A click on `tile` (answered « Oui, tous » when it was asked): a
/// running movement stops, anything else applies.
fn play(show: &mut Show, targets: &[usize], tile: &Tile) {
    let changes = tiles::changes(show, targets, &tile.action, show.tile_choices);
    if matches!(tile.action, Action::Move(_)) && tiles::is_active(show, &changes) {
        let stops = tiles::stop_moves(show, targets);
        tiles::give(show, stops);
        return;
    }
    tiles::give(show, changes);
}
