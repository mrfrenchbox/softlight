//! Collects the channels of one DMX mode as they are read: those of the
//! whole fixture, and those of its cells (an LED bar's pixels), each
//! described once and placed again by every `GeometryReference` that
//! repeats it. Keeps count of what was left out, for the warnings shown
//! to the user.
//!
//! Made and filled by `description::read_mode`, once per mode, on the
//! caller's thread.

use sl_show::fixture_type::{Channel, Resolution};

use crate::geometry::Reference;

/// Channels a mode can hold without two of them sharing a slot: past
/// this, repeating cells stops (the mode is refused anyway).
const MOST_CHANNELS: usize = sl_dmx::DMX_SLOTS + 1;

/// A channel's `DMXBreak`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelBreak {
    /// A break by its number (1, the fixture's address, when missing).
    Number(u32),
    /// Placed by the reference that repeats its geometry.
    Overwrite,
    /// Anything else.
    Unreadable,
}

impl ChannelBreak {
    /// Reads a `DMXBreak` attribute.
    #[must_use]
    pub fn read(text: Option<&str>) -> Self {
        match text.map(str::trim) {
            None => Self::Number(1),
            Some(t) if t.eq_ignore_ascii_case("overwrite") => Self::Overwrite,
            Some(t) => t.parse().map_or(Self::Unreadable, Self::Number),
        }
    }
}

/// One repetition: its channels, in file order.
#[derive(Debug, Default)]
struct Cell {
    channels: Vec<Channel>,
    /// One of its channels falls outside the 512: the whole cell goes.
    cut: bool,
}

impl Cell {
    /// The first DMX slot of its channels.
    fn first_offset(&self) -> u16 {
        self.channels.iter().flat_map(Channel::slots).min().unwrap_or(u16::MAX)
    }
}

/// The channels of a mode being read.
#[derive(Debug)]
pub struct Cells {
    whole: Vec<Channel>,
    /// One per reference of the mode, in file order.
    cells: Vec<Cell>,
    /// Channels placed so far, cells included.
    produced: usize,
    /// Channels of the whole fixture (or a cell) on another DMX break.
    pub other_breaks: usize,
    /// Channels of the whole fixture past slot 512: the mode is refused.
    pub beyond: usize,
    /// Cell channels without an address: no `Break`, or an unreadable one.
    pub unplaced: usize,
    /// Channels marked "Overwrite" outside any reference.
    pub overwrite_alone: usize,
}

impl Cells {
    /// Nothing read yet, for a mode with `references` repetitions.
    #[must_use]
    pub fn new(references: usize) -> Self {
        let cells = std::iter::repeat_with(Cell::default).take(references).collect();
        Self { whole: Vec::new(), cells, produced: 0, other_breaks: 0, beyond: 0, unplaced: 0, overwrite_alone: 0 }
    }

    /// Whether a channel of the whole fixture on this break is read: only
    /// the first break is (an "Overwrite" alone counts as it).
    pub fn reads_whole(&mut self, on: ChannelBreak) -> bool {
        match on {
            ChannelBreak::Number(1) => true,
            ChannelBreak::Overwrite => {
                self.overwrite_alone += 1;
                true
            }
            ChannelBreak::Number(_) | ChannelBreak::Unreadable => {
                self.other_breaks += 1;
                false
            }
        }
    }

    /// Adds a channel of the whole fixture, unless it falls past slot 512.
    pub fn add_whole(&mut self, channel: Channel) {
        if fits(&channel) {
            self.produced += 1;
            self.whole.push(channel);
        } else {
            self.beyond += 1;
        }
    }

    /// Places a channel of the geometry `geometry` in each cell that
    /// repeats it.
    pub fn repeat(&mut self, channel: &Channel, on: ChannelBreak, geometry: &str, references: &[Reference<'_>]) {
        let wanted = match on {
            ChannelBreak::Overwrite => None,
            ChannelBreak::Number(number) => Some(number),
            ChannelBreak::Unreadable => {
                self.other_breaks += 1;
                return;
            }
        };
        for (index, reference) in references.iter().enumerate().filter(|(_, r)| r.geometry == geometry) {
            if self.produced >= MOST_CHANNELS {
                return;
            }
            let Some(cell) = self.cells.get_mut(index) else { return };
            let Some(place) = reference.placement(wanted) else {
                self.unplaced += 1;
                continue;
            };
            if place.dmx_break != 1 {
                self.other_breaks += 1;
                continue;
            }
            match place.offset.map(|start| moved(channel, start)) {
                Some(Some(channel)) => {
                    cell.channels.push(channel);
                    self.produced += 1;
                }
                Some(None) => cell.cut = true,
                None => self.unplaced += 1,
            }
        }
    }

    /// Cells one of whose channels falls past slot 512: left out whole.
    #[must_use]
    pub fn cut_cells(&self) -> usize {
        self.cells.iter().filter(|c| c.cut).count()
    }

    /// The whole fixture's channels in file order, then each whole cell's,
    /// numbered from 1 in the order of their DMX addresses, whatever the
    /// order of the references in the file (those without channels, or cut,
    /// skipped): pixel 1 of a bar is the one at its first address.
    #[must_use]
    pub fn finish(self) -> Vec<Channel> {
        let mut cells: Vec<Cell> = self.cells.into_iter().filter(|c| !c.cut && !c.channels.is_empty()).collect();
        // Stable: cells at the same address keep the file's order.
        cells.sort_by_key(Cell::first_offset);
        let numbered = cells.into_iter().zip(1u16..).flat_map(|(cell, number)| cell.channels.into_iter().map(move |channel| Channel { cell: number, ..channel }));
        self.whole.into_iter().chain(numbered).collect()
    }
}

/// Whether a channel stays within the 512 of a universe.
fn fits(channel: &Channel) -> bool {
    channel.slots().all(|slot| slot < sl_dmx::DMX_SLOT_COUNT)
}

/// The channel placed in a cell starting at `start` (1-based): `None` when
/// it falls past slot 512.
fn moved(channel: &Channel, start: u32) -> Option<Channel> {
    let shift = u16::try_from(start.checked_sub(1)?).ok()?;
    let offset = channel.offset.checked_add(shift)?;
    let resolution = match channel.resolution {
        Resolution::Split(fine) => Resolution::Split(fine.checked_add(shift)?),
        side_by_side => side_by_side,
    };
    let channel = Channel { offset, resolution, ..channel.clone() };
    fits(&channel).then_some(channel)
}
