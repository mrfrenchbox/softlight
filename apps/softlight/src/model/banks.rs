//! The banks: scenes and cues laid out in cells. A bank has one column of
//! scenes and a table of cues; the place of each is kept on the scene or
//! the cue itself (`Scene::cell`, `Cue::cell`). `Show::scenes` and
//! `Show::cues` keep their order: MIDI, the running cues and the timeline
//! name them by index.
//!
//! - In one column of one bank, a single cue plays: starting one stops the
//!   others there (`Show::start_cue`). Columns, and banks, play together.
//! - Go and the « Enchaînement auto » stay in the bank of the scene that
//!   plays (`Show::playing_scenes`).
//! - Looking at another bank starts and stops nothing.
//! - A show from before the banks opens in a first bank, each cue in a
//!   column of its own, so that it plays as it did (`Show::settle_cells`).

use std::collections::{BTreeMap, BTreeSet};

use super::*;

/// The columns of cues a bank always shows.
pub const COLUMNS: usize = 10;
/// Cells read from a file further than this are laid out again.
const FURTHEST: usize = 999;

/// Where a scene or a cue is in the banks, and its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Cell {
    /// Index into `Show::banks`.
    pub bank: usize,
    /// From the left; always 0 for a scene.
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

    /// The scenes of `bank`, from top to bottom; those with no place yet
    /// come last in the first bank, in the show's order.
    #[must_use]
    pub fn bank_scenes(&self, bank: usize) -> Vec<usize> {
        let place = |i: &usize| self.scenes[*i].cell.map_or((0, usize::MAX), |c| (c.bank, c.row));
        let mut scenes: Vec<usize> = (0..self.scenes.len()).filter(|i| place(i).0 == bank).collect();
        scenes.sort_by_key(|i| place(i).1);
        scenes
    }

    /// The cues of `bank`, by (column, row).
    #[must_use]
    pub fn bank_cues(&self, bank: usize) -> BTreeMap<(usize, usize), usize> {
        self.cues.iter().enumerate().filter_map(|(i, cue)| cue.cell.filter(|c| c.bank == bank).map(|c| ((c.column, c.row), i))).collect()
    }

    /// The scenes Go and the rotation go through: the bank of the scene
    /// that plays; with none playing the bank looked at, or the first
    /// bank that has scenes.
    #[must_use]
    pub fn playing_scenes(&self) -> Vec<usize> {
        if let Some(scene) = self.current_scene.and_then(|i| self.scenes.get(i)) {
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

    /// The place a new scene takes: under the last one of the bank looked at.
    pub(super) fn new_scene_cell(&self) -> Cell {
        let bank = self.viewed_bank();
        Cell { bank, row: self.under_the_scenes(bank), ..Cell::default() }
    }

    /// The place a new cue takes: the first free cell of the bank looked
    /// at, line by line.
    pub(super) fn new_cue_cell(&self) -> Cell {
        self.free_cue_cell(self.viewed_bank())
    }

    fn under_the_scenes(&self, bank: usize) -> usize {
        self.scenes.iter().filter_map(|s| s.cell).filter(|c| c.bank == bank).map(|c| c.row + 1).max().unwrap_or(0)
    }

    fn free_cue_cell(&self, bank: usize) -> Cell {
        let taken = self.bank_cues(bank);
        // One more cell than there are cues: one is free.
        let free = (0..=taken.len()).map(|n| (n % COLUMNS, n / COLUMNS)).find(|at| !taken.contains_key(at));
        let (column, row) = free.unwrap_or_default();
        Cell { bank, column, row, color: None }
    }

    /// Moves a scene or a cue to (column, row) of the bank it is in; what
    /// was there takes its place. Nothing starts or stops.
    pub fn move_cell(&mut self, clip: Clip, column: usize, row: usize) {
        let Some(from) = self.cell(clip) else { return };
        let column = if matches!(clip, Clip::Scene(_)) { 0 } else { column };
        let to = Cell { column, row, ..from };
        let there = match clip {
            Clip::Scene(_) => (0..self.scenes.len()).map(Clip::Scene).find(|c| self.cell(*c).is_some_and(|c| c.at() == to.at())),
            Clip::Cue(_) => self.bank_cues(from.bank).get(&(column, row)).copied().map(Clip::Cue),
        };
        if let Some(other) = there.and_then(|other| self.cell_mut(other)) {
            (other.column, other.row) = (from.column, from.row);
        }
        if let Some(cell) = self.cell_mut(clip) {
            *cell = to;
        }
    }

    /// Moves a scene or a cue to a free cell of another bank.
    pub fn move_to_bank(&mut self, clip: Clip, bank: usize) {
        if bank >= self.banks.len() || self.cell(clip).is_none_or(|c| c.bank == bank) {
            return;
        }
        let to = match clip {
            Clip::Scene(_) => Cell { bank, row: self.under_the_scenes(bank), ..Cell::default() },
            Clip::Cue(_) => self.free_cue_cell(bank),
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
        self.bank_scenes(bank).is_empty() && self.bank_cues(bank).is_empty()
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
    /// cannot be: in no bank, too far, or already taken. Scenes go under
    /// the others, each cue in a column of its own (even past the tenth):
    /// it plays with the others, as before the banks. The others keep
    /// their place. Does nothing when all have theirs.
    pub fn settle_cells(&mut self) {
        if self.banks.is_empty() {
            self.banks = first_bank();
        }
        let banks = self.banks.len();
        for cell in self.scenes.iter_mut().filter_map(|s| s.cell.as_mut()) {
            cell.column = 0;
        }
        settle(self.scenes.iter_mut().map(|s| &mut s.cell), banks, |cell, taken| Cell { row: taken.iter().filter(|t| t.0 == cell.bank).map(|t| t.2 + 1).max().unwrap_or(0), column: 0, ..cell });
        settle(self.cues.iter_mut().map(|c| &mut c.cell), banks, |cell, taken| Cell { column: taken.iter().filter(|t| t.0 == cell.bank).map(|t| t.1 + 1).max().unwrap_or(0), row: 0, ..cell });
    }
}

/// `Show::settle_cells` for one list: `free` finds a place in the cell's
/// bank, given those taken.
fn settle<'a>(cells: impl Iterator<Item = &'a mut Option<Cell>>, banks: usize, free: impl Fn(Cell, &BTreeSet<(usize, usize, usize)>) -> Cell) {
    let mut taken = BTreeSet::new();
    let mut homeless = Vec::new();
    for cell in cells {
        match cell {
            Some(c) if c.bank < banks && c.column <= FURTHEST && c.row <= FURTHEST && taken.insert(c.at()) => {}
            _ => homeless.push(cell),
        }
    }
    for cell in homeless {
        let wanted = cell.unwrap_or_default();
        let bank = if wanted.bank < banks { wanted.bank } else { 0 };
        let placed = free(Cell { bank, ..wanted }, &taken);
        taken.insert(placed.at());
        *cell = Some(placed);
    }
}

#[cfg(test)]
mod tests;
