//! The banks, in the bottom panel: the scenes in a column at the left (one
//! plays at a time), and at the right the table of cues (one plays per
//! column) or, instead, the timeline of the chosen scene or cue. Above
//! them the bank's menu, « Banques | Timeline », and Go.
//!
//! The rules (which cue replaces which, what Go launches, the places) are
//! in `model/banks.rs` and `model/playback.rs`; how a cell looks in
//! `bank_cells.rs`.
//!
//! `bottom_panel` is drawn by `panels::bottom_panel` while « Scènes · Cues
//! · Timelines » is chosen, every frame, on the window's thread.

use egui::{Align2, Rect, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::bank_cells::{self, Look};
use crate::midi_list::{assign_menu, entries};
use crate::model::{BANK_COLUMNS, Clip, Focus, MidiTarget, Show, TriggerMode};
use crate::theme;
use crate::timeline_ui;

/// Width of the scenes' column.
const SCENES_WIDTH: f32 = 190.0;
const CELL_HEIGHT: f32 = 44.0;
/// A column of cues never gets narrower: the table scrolls instead.
const COLUMN_MIN_WIDTH: f32 = 84.0;
const GAP: f32 = 5.0;
/// Height of the columns' numbers.
const HEAD_HEIGHT: f32 = 16.0;
/// Under this width the header's buttons lose their words.
const WORDS_MIN_WIDTH: f32 = 880.0;
/// Empty lines kept under the last cue, and under the last scene.
const SPARE_ROWS: usize = 2;

const SCENE_HELP: &str = "Clic : lancer · Double-clic : sa timeline · Clic droit : la régler, l'assigner au MIDI · Glisser : la ranger (pas en Live)";
const CUE_HELP: &str = "Clic : lancer / arrêter (elle remplace celle de sa colonne) · Double-clic : son animation · Clic droit : la régler, l'assigner au MIDI · Glisser : la ranger (pas en Live)";

/// The header, the scenes at the left, the cues or the timeline at the
/// right, each scrolling on its own.
pub fn bottom_panel(ui: &mut Ui, show: &mut Show) {
    header(ui, show);
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(SCENES_WIDTH);
            egui::ScrollArea::vertical().id_salt("scenes").auto_shrink(false).show(ui, |ui| scenes(ui, show));
        });
        ui.separator();
        ui.vertical(|ui| {
            if show.bank_view.timeline {
                egui::ScrollArea::vertical().id_salt("timeline").auto_shrink(false).show(ui, |ui| timeline_ui::timeline_editor(ui, show));
            } else {
                egui::ScrollArea::both().id_salt("cues").auto_shrink(false).show(ui, |ui| cues(ui, show));
            }
        });
    });
}

fn header(ui: &mut Ui, show: &mut Show) {
    let words = ui.available_width() >= WORDS_MIN_WIDTH;
    ui.horizontal(|ui| {
        bank_menu(ui, show);
        if ui.button(icon::PLUS).on_hover_text("Nouvelle banque, vide").clicked() {
            show.add_bank();
        }
        ui.separator();
        ui.selectable_value(&mut show.bank_view.timeline, false, format!("{}  Banques", icon::GRID_FOUR));
        ui.selectable_value(&mut show.bank_view.timeline, true, format!("{}  Timeline", icon::WAVE_SINE));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go_button(ui, show);
            scene_buttons(ui, show, words);
            if ui
                .button(label(icon::LIGHTNING, "Nouvelle cue", words))
                .on_hover_text("Nouvelle cue avec les réglages des projecteurs ou de la surface sélectionnés, dans la première case libre")
                .clicked()
            {
                show.new_cue_from_selection();
            }
        });
    });
}

/// A button's sign, with its words when there is room.
fn label(sign: &str, text: &str, words: bool) -> String {
    if words { format!("{sign}  {text}") } else { sign.to_owned() }
}

fn go_button(ui: &mut Ui, show: &mut Show) {
    let next = show.next_scene().and_then(|i| show.scenes.get(i)).map_or_else(|| "aucune scène".to_owned(), |s| format!("« {} »", s.name));
    let go = egui::Button::new(RichText::new(format!("{}  Go", icon::PLAY)).strong()).fill(theme::ACCENT_SOFT);
    let go = ui.add(go).on_hover_text(format!("Scène suivante de la banque : {next} (G) · clic droit : l'assigner au MIDI"));
    if go.clicked() {
        show.go();
    }
    assign_menu(&go, show, MidiTarget::go);
}

fn scene_buttons(ui: &mut Ui, show: &mut Show, words: bool) {
    let modified = show.scene_modified();
    if ui
        .add_enabled(modified, egui::Button::new(label(icon::FLOPPY_DISK, "Mettre à jour", words)))
        .on_hover_text("Mettre à jour : écrire les changements dans la scène en cours (Ctrl+U)")
        .clicked()
    {
        show.update_scene();
    }
    if ui
        .button(label(icon::FILM_SLATE, "Nouvelle scène", words))
        .on_hover_text("Nouvelle scène de cette banque, avec tout ce qui joue (Ctrl+Alt+S)")
        .clicked()
    {
        show.store_scene();
    }
}

/// The bank looked at: choose another (nothing starts nor stops), rename
/// it, delete it once empty. ▶ marks the banks where something plays.
fn bank_menu(ui: &mut Ui, show: &mut Show) {
    let viewed = show.viewed_bank();
    let plays = |show: &Show, bank: usize| {
        let mut playing = show.current_scene.map(Clip::Scene).into_iter().chain(show.active_cues.iter().map(|(i, _)| Clip::Cue(*i)));
        playing.any(|clip| show.cell(clip).is_some_and(|c| c.bank == bank))
    };
    let title = format!("{}  {}  {}", icon::SQUARES_FOUR, show.banks.get(viewed).map_or("?", String::as_str), icon::CARET_DOWN);
    // Typing the name must not close it.
    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    egui::containers::menu::MenuButton::new(RichText::new(title).strong()).config(config).ui(ui, |ui| {
        for bank in 0..show.banks.len() {
            let mark = if plays(show, bank) { icon::PLAY } else { "    " };
            if ui.selectable_label(bank == viewed, format!("{mark}  {}", show.banks[bank])).clicked() {
                show.bank_view.bank = bank;
                ui.close();
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Nom :");
            if let Some(name) = show.banks.get_mut(viewed) {
                ui.add(egui::TextEdit::singleline(name).desired_width(140.0));
            }
        });
        let deletable = show.banks.len() > 1 && show.bank_is_empty(viewed);
        let delete = egui::Button::new(RichText::new(format!("{}  Supprimer cette banque", icon::TRASH)).color(theme::DANGER));
        if ui.add_enabled(deletable, delete).on_disabled_hover_text("Seulement une banque vide, et pas la dernière").clicked() {
            show.delete_bank(viewed);
            ui.close();
        }
    });
}

/// The scenes of the bank looked at, one cell per line.
fn scenes(ui: &mut Ui, show: &mut Show) {
    let bank = show.viewed_bank();
    let by_row: std::collections::BTreeMap<usize, usize> = show.bank_scenes(bank).into_iter().filter_map(|i| Some((show.scenes[i].cell?.row, i))).collect();
    let rows = by_row.keys().last().map_or(0, |last| last + 1) + SPARE_ROWS;
    let table = Table::new(ui, (1, rows), SCENES_WIDTH - 12.0, "SCÈNES");
    let mut dropped = None;
    for (_, row, rect) in table.seen(ui) {
        let response = match by_row.get(&row) {
            Some(index) => scene(ui, show, rect, *index),
            None => bank_cells::empty(ui, rect, ("no scene", 0, row)),
        };
        if let Some(clip) = bank_cells::dropped(ui, &response, |c| matches!(c, Clip::Scene(_))) {
            dropped = Some((clip, row));
        }
    }
    if let Some((clip, row)) = dropped {
        show.move_cell(clip, 0, row);
    }
}

/// A scene's cell. A click launches it.
fn scene(ui: &Ui, show: &mut Show, rect: Rect, index: usize) -> egui::Response {
    let clip = Clip::Scene(index);
    let playing = show.current_scene == Some(index);
    let modified = playing && show.scene_modified();
    let scene = &show.scenes[index];
    let mut signs = Vec::new();
    let mut detail = format!("{} · fondu {:.1} s", scene.name, scene.fade);
    if !scene.timeline.lanes.is_empty() {
        signs.push(icon::WAVE_SINE);
        detail.push_str(" · avec timeline");
    }
    if scene.skip_auto {
        signs.push(icon::SKIP_FORWARD);
        detail.push_str(" · hors de l'enchaînement auto");
    }
    if modified {
        detail.push_str(" · changée depuis son enregistrement");
    }
    let look = Look { name: &scene.name, signs, playing, open: show.clip == Some(clip), modified };
    let response = bank_cells::filled(ui, rect, show, clip, &look);
    if response.clicked() {
        show.launch_scene(index);
    }
    opened(&response, show, clip);
    clip_menu(&response, show, clip);
    response.on_hover_text(format!("{detail}\n{SCENE_HELP}"))
}

/// The table of cues of the bank looked at.
fn cues(ui: &mut Ui, show: &mut Show) {
    let bank = show.viewed_bank();
    let cells = show.bank_cues(bank);
    let columns = cells.keys().map(|(column, _)| column + 1).max().unwrap_or(0).max(BANK_COLUMNS);
    let rows = cells.keys().map(|(_, row)| row + 1).max().unwrap_or(0) + SPARE_ROWS;
    let width = ui.available_width() - 12.0;
    let table = Table::new(ui, (columns, rows), width, "");
    let mut dropped = None;
    for (column, row, rect) in table.seen(ui) {
        let response = match cells.get(&(column, row)) {
            Some(index) => cue(ui, show, rect, *index),
            None => empty_cue(ui, show, rect, (column, row)),
        };
        if let Some(clip) = bank_cells::dropped(ui, &response, |c| matches!(c, Clip::Cue(_))) {
            dropped = Some((clip, column, row));
        }
    }
    if let Some((clip, column, row)) = dropped {
        show.move_cell(clip, column, row);
    }
}

/// A cue's cell. A click starts or stops it.
fn cue(ui: &Ui, show: &mut Show, rect: Rect, index: usize) -> egui::Response {
    let clip = Clip::Cue(index);
    let cue = &show.cues[index];
    let trigger = cue.trigger;
    let mut signs = Vec::new();
    let mut detail = format!("{} · {} réglage(s)", cue.name, cue.state.len());
    if !cue.timeline.lanes.is_empty() {
        signs.push(icon::WAVE_SINE);
        detail.push_str(" · avec animation");
    }
    if trigger == TriggerMode::Held {
        signs.push(icon::HAND_TAP);
        detail.push_str(" · tenue : joue tant qu'on appuie");
    }
    let look = Look { name: &cue.name, signs, playing: show.cue_running(index), open: show.clip == Some(clip), modified: false };
    let response = bank_cells::filled(ui, rect, show, clip, &look);
    if trigger == TriggerMode::Held {
        hold(&response, show, index);
    } else {
        show.mouse_pressed_cues.remove(&index);
        if response.clicked() {
            show.toggle_cue(index);
            if let Some(note) = show.covered_cue_note(index) {
                crate::files::notify(ui.ctx(), note, false);
            }
        }
    }
    opened(&response, show, clip);
    clip_menu(&response, show, clip);
    response.on_hover_text(format!("{detail}\n{CUE_HELP}"))
}

/// A held cue starts when the press begins on its cell and stops when it
/// ends, even if the pointer left the cell meanwhile (`DesignApp::frame`
/// also stops it when this panel is no longer shown:
/// `Show::release_mouse_cues`).
fn hold(response: &egui::Response, show: &mut Show, index: usize) {
    let down = response.is_pointer_button_down_on();
    let was_down = show.mouse_pressed_cues.contains(&index);
    if down && !was_down {
        show.start_cue(index);
        show.mouse_pressed_cues.insert(index);
    }
    if !down && was_down {
        show.stop_cue(index);
        show.mouse_pressed_cues.remove(&index);
    }
}

/// An empty cell of the table: a right-click makes a cue there.
fn empty_cue(ui: &Ui, show: &mut Show, rect: Rect, (column, row): (usize, usize)) -> egui::Response {
    let response = bank_cells::empty(ui, rect, ("no cue", column, row));
    response.context_menu(|ui| {
        if ui.button(format!("{}  Nouvelle cue ici, depuis la sélection", icon::LIGHTNING)).clicked() {
            show.new_cue_from_selection();
            show.move_cell(Clip::Cue(show.cues.len() - 1), column, row);
            ui.close();
        }
    });
    response
}

/// A right-click opens the scene or the cue in the inspector, a
/// double-click its timeline too.
fn opened(response: &egui::Response, show: &mut Show, clip: Clip) {
    if response.secondary_clicked() || response.double_clicked() {
        show.clip = Some(clip);
        show.focus = match clip {
            Clip::Scene(i) => Focus::Scene(i),
            Clip::Cue(i) => Focus::Cue(i),
        };
    }
    if response.double_clicked() {
        show.bank_view.timeline = true;
    }
}

fn clip_menu(response: &egui::Response, show: &mut Show, clip: Clip) {
    let target = match clip {
        Clip::Scene(i) => MidiTarget::scene(i),
        Clip::Cue(i) => MidiTarget::cue(i),
    };
    response.context_menu(|ui| {
        if ui.button(format!("{}  Voir sa timeline", icon::WAVE_SINE)).clicked() {
            show.clip = Some(clip);
            show.bank_view.timeline = true;
            ui.close();
        }
        if entries(ui, show, &target) {
            ui.close();
        }
    });
}

/// The room a table of cells takes in the panel, and where each cell is.
struct Table {
    origin: egui::Pos2,
    cell: Vec2,
    size: (usize, usize),
}

impl Table {
    /// Takes the room for (columns, rows), as wide as `width` allows, and
    /// writes the heads: `title`, or the columns' numbers when empty.
    fn new(ui: &mut Ui, size: (usize, usize), width: f32, title: &str) -> Self {
        let columns = size.0 as f32;
        let cell = Vec2::new(((width - (columns - 1.0) * GAP) / columns).max(COLUMN_MIN_WIDTH), CELL_HEIGHT);
        let room = Vec2::new(columns * (cell.x + GAP) - GAP, HEAD_HEIGHT + size.1 as f32 * (cell.y + GAP));
        let (rect, _) = ui.allocate_exact_size(room, Sense::hover());
        let table = Self { origin: rect.min + Vec2::new(0.0, HEAD_HEIGHT), cell, size };
        for column in 0..size.0 {
            let head = table.rect(column, 0).center_top() - Vec2::new(0.0, 3.0);
            let text = if title.is_empty() { (column + 1).to_string() } else { title.to_owned() };
            ui.painter().text(head, Align2::CENTER_BOTTOM, text, theme::small_font(), theme::TEXT_MUTED);
        }
        table
    }

    fn rect(&self, column: usize, row: usize) -> Rect {
        let step = self.cell + Vec2::splat(GAP);
        Rect::from_min_size(self.origin + Vec2::new(column as f32 * step.x, row as f32 * step.y), self.cell)
    }

    /// The cells on screen: (column, row, where).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // never negative, kept under the table's size
    fn seen(&self, ui: &Ui) -> Vec<(usize, usize, Rect)> {
        let shown = ui.clip_rect();
        let step = self.cell + Vec2::splat(GAP);
        let range = |from: f32, to: f32, step: f32, count: usize| {
            let first = (from / step).floor().max(0.0) as usize;
            let last = (to / step).ceil().max(0.0) as usize;
            first.min(count)..last.min(count)
        };
        let (from, to) = (shown.min - self.origin, shown.max - self.origin);
        let rows = range(from.y, to.y, step.y, self.size.1);
        rows.flat_map(|row| range(from.x, to.x, step.x, self.size.0).map(move |column| (column, row))).map(|(column, row)| (column, row, self.rect(column, row))).collect()
    }
}

#[cfg(test)]
mod tests;
