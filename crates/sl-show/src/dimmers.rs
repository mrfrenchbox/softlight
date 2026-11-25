//! Which channels of a mode dim its light, so that whatever dims the whole
//! fixture (the master here, the fixture's intensity in the application)
//! is counted once. The light of a cell goes through the cell's own dimmer,
//! then through the whole fixture's: dimming both, or a dimmer and the
//! colours behind it, would dim twice.
//!
//! The rule (`Dimmers::dims`):
//! - with a dimmer for the whole fixture: that one alone;
//! - otherwise, each cell's own dimmer;
//! - a colour only when no dimmer stands after it: none in its cell, none
//!   for the whole fixture. A colour of the whole fixture seen through the
//!   cells' dimmers (cells without colours of their own) has one after it.
//!
//! Made by `render` for each fixture, at every tick (a walk of the mode's
//! channels, no allocation), and by the application once per type.

use crate::fixture_type::{Attribute, Channel, MAX_CELLS, Mode};

/// Words of a set of cells (0 to `MAX_CELLS`).
const WORDS: usize = MAX_CELLS as usize / 64 + 1;

/// Where a mode has dimmers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dimmers {
    /// The cells that have a dimmer, as bits; bit 0 is the whole fixture.
    with_dimmer: [u64; WORDS],
    /// Some cell (not the whole fixture) has a dimmer.
    in_cells: bool,
    /// Some cell (not the whole fixture) has a colour or a white of its own.
    coloured_cells: bool,
}

impl Dimmers {
    /// Where `mode` has dimmers.
    #[must_use]
    pub fn of(mode: &Mode) -> Self {
        let mut found = Self { with_dimmer: [0; WORDS], in_cells: false, coloured_cells: false };
        for channel in &mode.channels {
            let of_a_cell = channel.cell > 0;
            if channel.attribute == Attribute::Dimmer {
                found.in_cells |= of_a_cell;
                // A cell beyond `MAX_CELLS` is refused by `Mode::check`.
                if let Some(word) = found.with_dimmer.get_mut(usize::from(channel.cell / 64)) {
                    *word |= 1 << (channel.cell % 64);
                }
            } else {
                found.coloured_cells |= of_a_cell && channel.attribute.is_intensity();
            }
        }
        found
    }

    /// Whether `cell` (0: the whole fixture) has a dimmer of its own.
    #[must_use]
    pub fn has(&self, cell: u16) -> bool {
        self.with_dimmer.get(usize::from(cell / 64)).is_some_and(|word| word & (1 << (cell % 64)) != 0)
    }

    /// Whether the whole fixture's colours are seen through its cells'
    /// dimmers: the cells have dimmers, and no colour of their own.
    #[must_use]
    pub const fn through_cells(&self) -> bool {
        self.in_cells && !self.coloured_cells
    }

    /// Whether what dims the whole fixture acts on the dimmer of `cell`.
    #[must_use]
    pub fn dims_dimmer(&self, cell: u16) -> bool {
        cell == 0 || !self.has(0)
    }

    /// Whether what dims the whole fixture acts on the colours of `cell`.
    #[must_use]
    pub fn dims_colors(&self, cell: u16) -> bool {
        let behind_cells = cell == 0 && self.through_cells();
        !self.has(0) && !self.has(cell) && !behind_cells
    }

    /// Whether what dims the whole fixture acts on `channel`.
    #[must_use]
    pub fn dims(&self, channel: &Channel) -> bool {
        match channel.attribute {
            Attribute::Dimmer => self.dims_dimmer(channel.cell),
            ref other => other.is_intensity() && self.dims_colors(channel.cell),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture_type::{Home, Resolution};

    fn mode(channels: &[(u16, Attribute)]) -> Mode {
        let channels = (0u16..).zip(channels).map(|(offset, (cell, attribute))| Channel { attribute: attribute.clone(), offset, resolution: Resolution::Coarse, home: Home::ZERO, cell: *cell }).collect();
        Mode { name: "M".to_owned(), channels }
    }

    #[test]
    fn every_cell_up_to_the_last_can_have_a_dimmer() {
        let found = Dimmers::of(&mode(&[(0, Attribute::Red), (63, Attribute::Dimmer), (64, Attribute::Dimmer), (MAX_CELLS, Attribute::Dimmer)]));
        assert!(found.has(63) && found.has(64) && found.has(MAX_CELLS));
        assert!(!found.has(0) && !found.has(65) && !found.has(u16::MAX));
    }

    #[test]
    fn a_colour_of_the_whole_is_behind_the_cells_dimmers_only_without_theirs() {
        let seen_through = Dimmers::of(&mode(&[(0, Attribute::Red), (1, Attribute::Dimmer)]));
        assert!(seen_through.through_cells());
        let another_light = Dimmers::of(&mode(&[(0, Attribute::Red), (1, Attribute::Dimmer), (1, Attribute::Red)]));
        assert!(!another_light.through_cells());
        assert!(!Dimmers::of(&mode(&[(0, Attribute::Dimmer), (1, Attribute::Pan)])).through_cells());
    }
}
