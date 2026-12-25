//! The banks: scenes and cues laid out in one table of cells, mixed as
//! the user likes (decided by the user on 24 December). The place of each
//! is kept on the scene or the cue itself (`Scene::cell`, `Cue::cell`).
//! `Show::scenes` and `Show::cues` keep their order: MIDI, the running
//! cues and the timeline name them by index.
//!
//! - One scene plays at a time, wherever it is. In one column of one bank,
//!   a single cue plays: starting one stops the others there
//!   (`Show::start_cue`). Columns, and banks, play together. A scene and
//!   the cues never stop each other.
//! - Go and the « Enchaînement auto » stay in the bank of the scene that
//!   plays (`Show::playing_scenes`), line by line, from left to right.
//! - Looking at another bank starts and stops nothing.
//! - A show from before the banks opens in a first bank, the scenes in
//!   the first column and each cue in a column of its own, so that it plays as it did (`Show::settle_cells`).

use std::collections::{BTreeMap, BTreeSet};

use super::*;

/// The columns a bank always shows.
pub const COLUMNS: usize = 10;
/// Cells read from a file further than this are laid out again.
const FURTHEST: usize = 999;

/// Where a scene or a cue is in the banks, and its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Cell {
    /// Index into `Show::banks`.
    pub bank: usize,
    /// From the left.
    pub column: usize,
    /// From the top.
    pub row: usize,
    /// Its colour, by index into the panel's list; `None`: the plain one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
}

impl Cell {
    fn at(self) -> (usize, usize, usize) {
        (self.bank, self.column, self.row)
    }
}

/// The names of the banks of a show that has only the first one.
#[must_use]
pub fn first_bank() -> Vec<String> {
    vec!["Banque 1".to_owned()]
}

/// Whether the banks are those of a new show (then not written).
#[must_use]
pub fn is_first_bank(banks: &[String]) -> bool {
    banks == first_bank()
}

/// What the bottom panel shows of the banks (never saved).
#[derive(Debug, Clone, Default)]
pub struct BankView {
    /// The bank looked at.
    pub bank: usize,
    /// The timeline in place of the cues.
    pub timeline: bool,
}

impl Show {
    /// The bank looked at: always one that exists.
    #[must_use]
    pub fn viewed_bank(&self) -> usize {
        self.bank_view.bank.min(self.banks.len().saturating_sub(1))
    }

    /// Where a scene or a cue is.
    #[must_use]
    pub fn cell(&self, clip: Clip) -> Option<Cell> {
        match clip {
            Clip::Scene(i) => self.scenes.get(i)?.cell,
            Clip::Cue(i) => self.cues.get(i)?.cell,
        }
    }

    /// The scene's or the cue's cell, to change it.
    pub fn cell_mut(&mut self, clip: Clip) -> Option<&mut Cell> {
        match clip {
            Clip::Scene(i) => self.scenes.get_mut(i)?.cell.as_mut(),
            Clip::Cue(i) => self.cues.get_mut(i)?.cell.as_mut(),
        }
    }

    /// The scenes of `bank`, line by line; those with no place yet come
    /// last in the first bank, in the show's order.
    #[must_use]
    pub fn bank_scenes(&self, bank: usize) -> Vec<usize> {
        let place = |i: &usize| self.scenes[*i].cell.map_or((0, usize::MAX, 0), |c| (c.bank, c.row, c.column));
        let mut scenes: Vec<usize> = (0..self.scenes.len()).filter(|i| place(i).0 == bank).collect();
        scenes.sort_by_key(place);
        scenes
    }

    /// What `bank` holds, scenes and cues, by (column, row).
    #[must_use]
    pub fn bank_clips(&self, bank: usize) -> BTreeMap<(usize, usize), Clip> {
        let scenes = self.scenes.iter().enumerate().map(|(i, s)| (s.cell, Clip::Scene(i)));
        let cues = self.cues.iter().enumerate().map(|(i, c)| (c.cell, Clip::Cue(i)));
        scenes.chain(cues).filter_map(|(cell, clip)| cell.filter(|c| c.bank == bank).map(|c| ((c.column, c.row), clip))).collect()
    }

    /// Where the running order is: the scene that launched the big timeline
    /// in place, whatever the scenes that one plays; otherwise the scene
    /// that plays.
    #[must_use]
    pub fn scene_in_order(&self) -> Option<usize> {
        self.running_timeline().and_then(Running::launched_by).or(self.current_scene)
    }

    /// The scenes Go and the rotation go through: the bank of the scene
    /// that plays; with none playing the bank looked at, or the first
    /// bank that has scenes.
    #[must_use]
    pub fn playing_scenes(&self) -> Vec<usize> {
        if let Some(scene) = self.scene_in_order().and_then(|i| self.scenes.get(i)) {
            return self.bank_scenes(scene.cell.map_or(0, |c| c.bank));
        }
        std::iter::once(self.viewed_bank()).chain(0..self.banks.len()).map(|bank| self.bank_scenes(bank)).find(|scenes| !scenes.is_empty()).unwrap_or_default()
    }

    /// The other running cues of the column cue `index` is in.
    pub(super) fn running_in_column(&self, index: usize) -> Vec<usize> {
        let column = |i: usize| self.cues.get(i).and_then(|c| c.cell).map(|c| (c.bank, c.column));
        let Some(mine) = column(index) else { return Vec::new() };
        self.active_cues.iter().map(|(i, _)| *i).filter(|i| *i != index && column(*i) == Some(mine)).collect()
    }

    /// The place a new scene takes in `bank`: the first free cell under
    /// its last scene, so that Go plays it last; the first free cell when
    /// there is no scene.
    pub(super) fn new_scene_cell(&self, bank: usize) -> Cell {
        let taken = self.bank_clips(bank);
        let last = self.bank_scenes(bank).last().and_then(|i| self.scenes[*i].cell);
        let Some(last) = last else { return self.new_cue_cell(bank) };
        let row = (last.row + 1..).find(|row| !taken.contains_key(&(last.column, *row))).unwrap_or_default();
        Cell { bank, column: last.column, row, color: None }
    }

    /// The place a new cue takes in `bank`: the first free cell, line by
    /// line.
    pub(super) fn new_cue_cell(&self, bank: usize) -> Cell {
        let taken = self.bank_clips(bank);
        // One more cell than there are clips: one is free.
        let free = (0..=taken.len()).map(|n| (n % COLUMNS, n / COLUMNS)).find(|at| !taken.contains_key(at));
        let (column, row) = free.unwrap_or_default();
        Cell { bank, column, row, color: None }
    }

    /// Moves a scene or a cue to (column, row) of the bank it is in; what
    /// was there takes its place. Nothing starts or stops.
    pub fn move_cell(&mut self, clip: Clip, column: usize, row: usize) {
        let Some(from) = self.cell(clip) else { return };
        let there = self.bank_clips(from.bank).get(&(column, row)).copied();
        if let Some(other) = there.and_then(|other| self.cell_mut(other)) {
            (other.column, other.row) = (from.column, from.row);
        }
        if let Some(cell) = self.cell_mut(clip) {
            (cell.column, cell.row) = (column, row);
        }
    }

    /// Moves a scene or a cue to a free cell of another bank.
    pub fn move_to_bank(&mut self, clip: Clip, bank: usize) {
        if bank >= self.banks.len() || self.cell(clip).is_none_or(|c| c.bank == bank) {
            return;
        }
        let to = match clip {
            Clip::Scene(_) => self.new_scene_cell(bank),
            Clip::Cue(_) => self.new_cue_cell(bank),
        };
        if let Some(cell) = self.cell_mut(clip) {
            *cell = Cell { color: cell.color, ..to };
        }
    }

    /// Adds an empty bank and looks at it.
    pub fn add_bank(&mut self) {
        let name = (self.banks.len() + 1..).map(|n| format!("Banque {n}")).find(|name| !self.banks.contains(name));
        self.banks.push(name.unwrap_or_default());
        self.bank_view.bank = self.banks.len() - 1;
    }

    /// Whether `bank` holds nothing.
    #[must_use]
    pub fn bank_is_empty(&self, bank: usize) -> bool {
        self.bank_scenes(bank).is_empty() && self.bank_clips(bank).is_empty()
    }

    /// Deletes an empty bank; there is always one left. A bank that holds
    /// something stays: nothing is ever deleted with it.
    pub fn delete_bank(&mut self, bank: usize) {
        if self.banks.len() < 2 || bank >= self.banks.len() || !self.bank_is_empty(bank) {
            return;
        }
        self.banks.remove(bank);
        let cells = self.scenes.iter_mut().map(|s| &mut s.cell).chain(self.cues.iter_mut().map(|c| &mut c.cell));
        for cell in cells.flatten().filter(|c| c.bank > bank) {
            cell.bank -= 1;
        }
        if self.bank_view.bank > bank {
            self.bank_view.bank -= 1;
        }
    }

    /// Gives a place to every scene and cue that has none, or one that
    /// cannot be: in no bank, too far, or already taken. Scenes go down
    /// the first column, then each cue in a column of its own (even past
    /// the tenth): it plays with the others, as before the banks. The
    /// others keep their place. Does nothing when all have theirs.
    pub fn settle_cells(&mut self) {
        if self.banks.is_empty() {
            self.banks = first_bank();
        }
        let banks = self.banks.len();
        let mut taken = Taken::new();
        let scenes = homeless(self.scenes.iter_mut().map(|s| &mut s.cell), banks, &mut taken);
        let cues = homeless(self.cues.iter_mut().map(|c| &mut c.cell), banks, &mut taken);
        settle(scenes, banks, &mut taken, |cell, taken| Cell { column: 0, row: after(taken.iter().filter(|t| (t.0, t.1) == (cell.bank, 0)).map(|t| t.2)), ..cell });
        settle(cues, banks, &mut taken, |cell, taken| Cell { column: after(taken.iter().filter(|t| t.0 == cell.bank).map(|t| t.1)), row: 0, ..cell });
    }
}

/// The places taken: (bank, column, row).
type Taken = BTreeSet<(usize, usize, usize)>;

/// The first place after all of `places`.
fn after(places: impl Iterator<Item = usize>) -> usize {
    places.max().map_or(0, |last| last + 1)
}

/// The cells with no possible place; the places of the others are `taken`.
fn homeless<'a>(cells: impl Iterator<Item = &'a mut Option<Cell>>, banks: usize, taken: &mut Taken) -> Vec<&'a mut Option<Cell>> {
    cells.filter(|cell| !cell.is_some_and(|c| c.bank < banks && c.column <= FURTHEST && c.row <= FURTHEST && taken.insert(c.at()))).collect()
}

/// Gives each of `cells` the place `free` finds in its bank.
fn settle(cells: Vec<&mut Option<Cell>>, banks: usize, taken: &mut Taken, free: impl Fn(Cell, &Taken) -> Cell) {
    for cell in cells {
        let wanted = cell.unwrap_or_default();
        let bank = if wanted.bank < banks { wanted.bank } else { 0 };
        let placed = free(Cell { bank, ..wanted }, taken);
        taken.insert(placed.at());
        *cell = Some(placed);
    }
}

#[cfg(test)]
mod tests;
