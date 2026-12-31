//! A fixture type being made or corrected in the fixture editor: the same
//! as a `FixtureType`, laid out as a manual does, one line per DMX
//! channel. Lines are moved, added and taken away without ever leaving a
//! hole or two channels on one number: the numbers are the lines' places.
//! The pixels of a bar are described once and counted.
//!
//! A line is a channel (`Line`) or the fine byte of one (`Row::Fine`),
//! which may sit further down: many heads send Pan, Tilt, then their two
//! fine channels.
//!
//! `Draft::of` opens a type, `Draft::build` gives it back, `problems` says
//! what keeps it from being used. Pure data, on the caller's thread.

use sl_gdtf::attributes;
use sl_gdtf::motion::Motion;
use sl_show::fixture_type::{Channel, Home, Mode, Resolution};
use sl_show::functions::{Function, Functions, Slot, Wheel};
use sl_show::{Attribute, FixtureType};

use crate::course::{UNUSED, short};
use crate::ranges;

/// DMX channels a mode can take.
const MOST_CHANNELS: usize = sl_dmx::DMX_SLOTS;
/// Modes a type can have here: the richest real ones have about thirty.
const MOST_MODES: usize = 100;
/// Wheels a type can have and slots a wheel can have, as many as a show
/// file holds (`sl-store`).
const MOST_WHEELS: usize = 32;
const MOST_SLOTS: usize = 256;

/// A type being edited.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub manufacturer: String,
    pub name: String,
    pub modes: Vec<DraftMode>,
    pub wheels: Vec<Wheel>,
    pub laser: bool,
    /// How far and fast it turns, as its first file said.
    pub motion: Motion,
}

/// A mode being edited.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DraftMode {
    pub name: String,
    /// The lines of the whole fixture, in order.
    pub rows: Vec<Row>,
    /// Its pixels, when they all have the same channels.
    pub pixels: Option<Pixels>,
    /// Its place in the type it was opened from: how fixtures already in a
    /// show find it again, even renamed.
    pub was: Option<usize>,
}

/// The pixels of a bar: the same lines, `count` times.
#[derive(Debug, Clone, PartialEq)]
pub struct Pixels {
    /// How many lines of the whole fixture come before.
    pub after: usize,
    pub count: u16,
    pub rows: Vec<Row>,
}

/// One DMX channel.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Channel(Line),
    /// The fine byte of the line with this `id`.
    Fine(u32),
}

/// A channel of a mode.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Its own in the mode.
    pub id: u32,
    pub attribute: Attribute,
    pub home: Home,
    pub functions: Functions,
    /// The pixel it belongs to, when they are not all alike; 0: none.
    pub cell: u16,
}

impl Line {
    /// The GDTF name of what it is for, « ColorAdd_WW » for a warm white.
    #[must_use]
    pub fn gdtf(&self) -> &str {
        match self.functions.all() {
            [only] if attributes::attribute(&only.attribute) == self.attribute => &only.attribute,
            _ => attributes::name(&self.attribute),
        }
    }
}

/// Where a line is: among the pixel's lines or the whole fixture's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub pixel: bool,
    pub row: usize,
}

impl Draft {
    /// A new type with one mode of one dimmer channel.
    #[must_use]
    pub fn new() -> Self {
        let mut mode = DraftMode { name: "Mode 1".to_owned(), ..DraftMode::default() };
        mode.add(None, &Attribute::Dimmer);
        Self { modes: vec![mode], ..Self::default() }
    }

    /// Opens a type.
    #[must_use]
    pub fn of(fixture_type: &FixtureType, laser: bool, motion: Motion) -> Self {
        let modes = fixture_type.modes.iter().enumerate().map(|(i, m)| DraftMode { was: Some(i), ..DraftMode::of(m) }).collect();
        Self { manufacturer: fixture_type.manufacturer.clone(), name: fixture_type.name.clone(), modes, wheels: fixture_type.wheels.clone(), laser, motion }
    }

    /// The type as it is now, even when something is missing (`problems`).
    #[must_use]
    pub fn build(&self) -> FixtureType {
        let modes = self.modes.iter().map(DraftMode::build).collect();
        FixtureType { manufacturer: short(&self.manufacturer), name: short(&self.name), modes, wheels: self.wheels.clone() }
    }

    /// What keeps the type from being used, in French, one line each.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if short(&self.manufacturer).is_empty() {
            problems.push("il manque la marque".to_owned());
        }
        if short(&self.name).is_empty() {
            problems.push("il manque le modèle".to_owned());
        }
        if self.modes.is_empty() {
            problems.push("il faut au moins un mode".to_owned());
        }
        if self.modes.len() > MOST_MODES {
            problems.push(format!("plus de {MOST_MODES} modes"));
        }
        for (i, mode) in self.modes.iter().enumerate() {
            let name = short(&mode.name);
            if name.is_empty() {
                problems.push(format!("le mode {} n'a pas de nom", i + 1));
            } else if self.modes.iter().take(i).any(|m| short(&m.name) == name) {
                problems.push(format!("deux modes s'appellent « {name} »"));
            }
            match mode.count() {
                0 => problems.push(format!("le mode « {name} » n'a aucun canal")),
                count if count > MOST_CHANNELS => problems.push(format!("le mode « {name} » prend {count} canaux, un univers en a {MOST_CHANNELS}")),
                _ => problems.extend(mode.build().check().err().map(|e| format!("mode « {name} » : {e}"))),
            }
        }
        problems
    }

    /// The mode, in the type `from`, of a fixture that uses this place of
    /// the type it was opened from; else the mode of the same name.
    #[must_use]
    pub fn mode_for(&self, mode: usize, name: &str, opened_from_it: bool) -> Option<usize> {
        let followed = self.modes.iter().position(|m| opened_from_it && m.was == Some(mode));
        followed.or_else(|| self.modes.iter().position(|m| short(&m.name) == name))
    }

    /// The colour a notch shows, if its wheel says one.
    #[must_use]
    pub fn color(&self, wheel: Option<u16>, slot: Option<u16>) -> Option<[u8; 3]> {
        self.wheels.get(usize::from(wheel?))?.slots.get(usize::from(slot?))?.color
    }

    /// Gives a notch of a wheel's range a colour: the wheel is made if the
    /// range has none, and the notch's slot too.
    pub fn set_color(&mut self, mode: usize, place: Place, range: usize, notch: usize, color: [u8; 3]) {
        let Some(line) = self.modes.get(mode).and_then(|m| m.line(place)) else { return };
        let Some(function) = line.functions.all().get(range) else { return };
        let Some(set) = function.sets.get(notch) else { return };
        // Another range of the channel may already turn the wheel.
        let known = function.wheel.or_else(|| line.functions.all().iter().find_map(|f| f.wheel));
        let name = set.name.clone();
        let mut slot = set.slot.filter(|_| function.wheel.is_some());
        let wheel = match known {
            Some(wheel) => wheel,
            None => {
                let Some(wheel) = u16::try_from(self.wheels.len()).ok().filter(|_| self.wheels.len() < MOST_WHEELS) else { return };
                self.wheels.push(Wheel { name: format!("Roue {}", wheel + 1), slots: Vec::new() });
                wheel
            }
        };
        let Some(slots) = self.wheels.get_mut(usize::from(wheel)).map(|w| &mut w.slots) else { return };
        if let Some(shown) = slot.and_then(|s| slots.get_mut(usize::from(s))) {
            shown.color = Some(color);
        } else {
            let Some(next) = u16::try_from(slots.len()).ok().filter(|_| slots.len() < MOST_SLOTS) else { return };
            slots.push(Slot { name, color: Some(color), image: None });
            slot = Some(next);
        }
        if let Some(line) = self.modes.get_mut(mode).and_then(|m| m.line_mut(place)) {
            line.functions = ranges::with(&line.functions, range, |f| {
                f.wheel = Some(wheel);
                if let Some(set) = f.sets.get_mut(notch) {
                    set.slot = slot;
                }
            });
        }
    }
}

impl DraftMode {
    fn of(mode: &Mode) -> Self {
        let rows = lay_out(mode);
        let (rows, pixels) = match alike(&rows, mode.cells()) {
            Some((rows, pixels)) => (rows, Some(pixels)),
            None => (rows, None),
        };
        Self { name: mode.name.clone(), rows, pixels, was: None }
    }

    /// The mode as it is now.
    #[must_use]
    pub fn build(&self) -> Mode {
        let mut channels = Vec::with_capacity(self.count());
        let whole = |rows: &[Row], channels: &mut Vec<Channel>| place_channels(rows, &|row| self.first(Place { pixel: false, row }), None, channels);
        whole(&self.rows, &mut channels);
        if let Some(pixels) = &self.pixels {
            for pixel in 0..usize::from(pixels.count) {
                let start = pixels.after.min(self.rows.len()) + pixel * pixels.rows.len();
                place_channels(&pixels.rows, &|row| start + row, u16::try_from(pixel + 1).ok(), &mut channels);
            }
        }
        channels.sort_by_key(|c| c.offset);
        Mode { name: short(&self.name), channels }
    }

    /// DMX channels it takes.
    #[must_use]
    pub fn count(&self) -> usize {
        self.rows.len() + self.pixels.as_ref().map_or(0, |p| p.rows.len() * usize::from(p.count))
    }

    /// The channel (0 for the first) a line is on; for a pixel's line, on
    /// the first pixel.
    #[must_use]
    pub fn first(&self, place: Place) -> usize {
        match &self.pixels {
            Some(pixels) if place.pixel => pixels.after.min(self.rows.len()) + place.row,
            Some(pixels) if place.row >= pixels.after => place.row + pixels.rows.len() * usize::from(pixels.count),
            _ => place.row,
        }
    }

    fn list(&self, pixel: bool) -> &[Row] {
        if pixel { self.pixels.as_ref().map_or(&[], |p| p.rows.as_slice()) } else { &self.rows }
    }

    fn list_mut(&mut self, pixel: bool) -> Option<&mut Vec<Row>> {
        if pixel { self.pixels.as_mut().map(|p| &mut p.rows) } else { Some(&mut self.rows) }
    }

    /// Every line, as it goes out, a pixel's once.
    #[must_use]
    pub fn places(&self) -> Vec<Place> {
        let whole = |rows: std::ops::Range<usize>| rows.map(|row| Place { pixel: false, row });
        let after = self.pixels.as_ref().map_or(self.rows.len(), |p| p.after.min(self.rows.len()));
        let pixels = (0..self.list(true).len()).map(|row| Place { pixel: true, row });
        whole(0..after).chain(pixels).chain(whole(after..self.rows.len())).collect()
    }

    /// What is at `place`.
    #[must_use]
    pub fn row(&self, place: Place) -> Option<&Row> {
        self.list(place.pixel).get(place.row)
    }

    /// The channel at `place`, or the one whose fine byte is there.
    #[must_use]
    pub fn line(&self, place: Place) -> Option<&Line> {
        match self.row(place)? {
            Row::Channel(line) => Some(line),
            Row::Fine(id) => find(self.list(place.pixel), *id),
        }
    }

    /// The channel at `place`, to change it; not through its fine byte.
    pub fn line_mut(&mut self, place: Place) -> Option<&mut Line> {
        match self.list_mut(place.pixel)?.get_mut(place.row)? {
            Row::Channel(line) => Some(line),
            Row::Fine(_) => None,
        }
    }

    /// How a channel is sent, from where its fine byte is.
    #[must_use]
    pub fn resolution(&self, place: Place) -> Resolution {
        let rows = self.list(place.pixel);
        let Some(Row::Channel(line)) = rows.get(place.row) else { return Resolution::Coarse };
        if rows.contains(&Row::Fine(line.id)) { Resolution::Fine } else { Resolution::Coarse }
    }

    /// Makes the channel at `place` another one, by its GDTF name. Its
    /// ranges that did what it was for do what it is for now.
    pub fn set_attribute(&mut self, place: Place, gdtf: &str) {
        let Some(line) = self.line_mut(place) else { return };
        let was = std::mem::replace(&mut line.attribute, attributes::attribute(gdtf));
        if line.functions.is_empty() {
            line.home = resting(&line.attribute);
            // « Blanc chaud » is a white to softlight: only a range says
            // which one.
            if attributes::name(&line.attribute) != gdtf {
                line.functions = ranges::whole(gdtf, crate::names::french(gdtf));
            }
            return;
        }
        let renamed = line.functions.all().iter().cloned().map(|f| if attributes::attribute(&f.attribute) == was { Function { attribute: gdtf.to_owned(), ..f } } else { f });
        line.functions = Functions::new(renamed.collect());
    }

    /// Gives the channel at `place` another course. A shutter left at 0,
    /// where most are closed, rests open as soon as the course says where:
    /// closed at rest, the fixture would never light.
    pub fn set_course(&mut self, place: Place, functions: Functions) {
        let Some(line) = self.line_mut(place) else { return };
        line.functions = functions;
        if line.attribute == Attribute::Shutter && line.home == Home::ZERO {
            line.home = crate::course::resting(&line.attribute, &line.functions);
        }
    }

    fn next_id(&self) -> u32 {
        let ids = self.rows.iter().chain(self.list(true)).filter_map(|r| if let Row::Channel(l) = r { Some(l.id) } else { None });
        ids.max().map_or(0, |id| id.saturating_add(1))
    }

    /// Adds a channel after `place` (at the end of the whole fixture's for
    /// `None`), resting where such a channel usually does. Returns its
    /// place.
    pub fn add(&mut self, after: Option<Place>, attribute: &Attribute) -> Place {
        let line = Line { id: self.next_id(), attribute: attribute.clone(), home: resting(attribute), functions: Functions::default(), cell: 0 };
        let pixel = after.is_some_and(|p| p.pixel);
        let Some(rows) = self.list_mut(pixel) else { return Place { pixel: false, row: 0 } };
        let row = after.map_or(rows.len(), |p| (p.row + 1).min(rows.len()));
        rows.insert(row, Row::Channel(line));
        if after.is_some() && !pixel {
            self.push_pixels(row);
        }
        Place { pixel, row }
    }

    /// A line of the whole fixture came at `row`, after another one: the
    /// pixels stay after both if they were after that one.
    fn push_pixels(&mut self, row: usize) {
        if let Some(pixels) = self.pixels.as_mut().filter(|p| row <= p.after) {
            pixels.after += 1;
        }
    }

    /// Takes a line away: a channel goes with its fine byte; a fine byte
    /// alone leaves its channel on 8 bits.
    pub fn remove(&mut self, place: Place) {
        match self.row(place) {
            Some(Row::Fine(id)) => {
                let id = *id;
                let rows = self.list(place.pixel);
                let Some(row) = rows.iter().position(|r| matches!(r, Row::Channel(l) if l.id == id)) else { return };
                self.set_fine(Place { row, ..place }, false);
            }
            Some(Row::Channel(line)) => {
                let id = line.id;
                self.set_fine(place, false);
                // Its fine byte may have been before it.
                if let Some(row) = self.list(place.pixel).iter().position(|r| matches!(r, Row::Channel(l) if l.id == id)) {
                    self.take_row(Place { row, ..place });
                }
            }
            None => {}
        }
    }

    fn take_row(&mut self, place: Place) {
        let Some(rows) = self.list_mut(place.pixel) else { return };
        if place.row >= rows.len() {
            return;
        }
        rows.remove(place.row);
        if let Some(pixels) = self.pixels.as_mut().filter(|p| !place.pixel && place.row < p.after) {
            pixels.after -= 1;
        }
    }

    /// Sends the channel at `place` on 16 bits, its fine byte right after
    /// it, or on 8.
    pub fn set_fine(&mut self, place: Place, fine: bool) {
        let was = self.resolution(place) == Resolution::Fine;
        let Some(id) = self.line_mut(place).map(|l| l.id) else { return };
        if was == fine {
            return;
        }
        let resolution = if fine { Resolution::Fine } else { Resolution::Coarse };
        if let Some(line) = self.line_mut(place) {
            line.functions = ranges::rescaled(&line.functions, resolution);
            if !fine && line.home != Home::HALF {
                line.home = Home::exact(ranges::begins(ranges::shown(line.home.raw()), Resolution::Coarse));
            }
        }
        if fine {
            let row = place.row + 1;
            if let Some(rows) = self.list_mut(place.pixel) {
                rows.insert(row, Row::Fine(id));
            }
            if !place.pixel {
                self.push_pixels(row);
            }
        } else if let Some(row) = self.list(place.pixel).iter().position(|r| *r == Row::Fine(id)) {
            self.take_row(Place { row, ..place });
        }
    }

    /// Moves a line one place up or down; returns where it is then. Past
    /// the pixels, the whole block is jumped over.
    pub fn shift(&mut self, place: Place, down: bool) -> Place {
        let len = self.list(place.pixel).len();
        if !place.pixel
            && let Some(pixels) = &mut self.pixels
        {
            if down && place.row + 1 == pixels.after {
                pixels.after -= 1;
                return place;
            }
            if !down && place.row == pixels.after {
                pixels.after += 1;
                return place;
            }
        }
        let to = if down { place.row + 1 } else { place.row.wrapping_sub(1) };
        if to >= len || place.row >= len {
            return place;
        }
        if let Some(rows) = self.list_mut(place.pixel) {
            rows.swap(place.row, to);
        }
        Place { row: to, ..place }
    }

    /// Makes the whole fixture's lines from `from` to `to`, both included,
    /// the lines of one pixel, `count` times. Refused, `false`, when a
    /// channel would be parted from its fine byte, or with pixels already.
    pub fn repeat(&mut self, from: usize, to: usize, count: u16) -> bool {
        if self.pixels.is_some() || from > to || to >= self.rows.len() || count == 0 {
            return false;
        }
        let rows: Vec<Row> = self.rows.get(from..=to).unwrap_or_default().to_vec();
        let whole = rows.iter().all(|r| match r {
            Row::Fine(id) => find(&rows, *id).is_some(),
            Row::Channel(line) => rows.contains(&Row::Fine(line.id)) || !self.rows.contains(&Row::Fine(line.id)),
        });
        if whole {
            self.rows.drain(from..=to);
            self.pixels = Some(Pixels { after: from, count, rows: rows.into_iter().map(without_cell).collect() });
        }
        whole
    }

    /// Writes every pixel out, line by line, each with its pixel number.
    pub fn unfold(&mut self) {
        let mode = self.build();
        self.rows = lay_out(&mode);
        self.pixels = None;
    }

    /// The levels at rest, one per DMX channel.
    #[must_use]
    pub fn resting(&self) -> Vec<u8> {
        let mode = self.build();
        let mut levels = vec![0; usize::from(mode.footprint())];
        for channel in &mode.channels {
            let [coarse, fine] = channel.home.raw().to_be_bytes();
            let byte = if channel.resolution == Resolution::Coarse { rounded(channel.home) } else { coarse };
            for (slot, value) in channel.slots().zip([byte, fine]) {
                if let Some(level) = levels.get_mut(usize::from(slot)) {
                    *level = value;
                }
            }
        }
        levels
    }
}

/// A resting value on 8 bits, as the show sends it.
fn rounded(home: Home) -> u8 {
    u8::try_from((u32::from(home.raw()) + 128) / 257).unwrap_or(u8::MAX)
}

/// Where a channel usually rests: in the middle for a movement, full for
/// an iris (shut, it would never light), else at 0.
fn resting(attribute: &Attribute) -> Home {
    match attribute {
        Attribute::Pan | Attribute::Tilt => Home::HALF,
        Attribute::Iris => Home::FULL,
        _ => Home::ZERO,
    }
}

fn find(rows: &[Row], id: u32) -> Option<&Line> {
    rows.iter().find_map(|r| match r {
        Row::Channel(line) if line.id == id => Some(line),
        _ => None,
    })
}

fn without_cell(row: Row) -> Row {
    match row {
        Row::Channel(line) => Row::Channel(Line { cell: 0, ..line }),
        fine @ Row::Fine(_) => fine,
    }
}

/// The channels of these lines, each on the number `at` gives its line.
fn place_channels(rows: &[Row], at: &dyn Fn(usize) -> usize, cell: Option<u16>, channels: &mut Vec<Channel>) {
    let offset = |row: usize| u16::try_from(at(row)).unwrap_or(u16::MAX);
    for (row, line) in rows.iter().enumerate().filter_map(|(i, r)| if let Row::Channel(l) = r { Some((i, l)) } else { None }) {
        let fine = rows.iter().position(|r| *r == Row::Fine(line.id)).map(offset);
        let resolution = match fine {
            None => Resolution::Coarse,
            Some(fine) if fine == offset(row).saturating_add(1) => Resolution::Fine,
            Some(fine) => Resolution::Split(fine),
        };
        channels.push(Channel { attribute: line.attribute.clone(), offset: offset(row), resolution, home: line.home, cell: cell.unwrap_or(line.cell), functions: line.functions.clone() });
    }
}

/// A mode's channels as lines, one per DMX channel; one nothing uses is a
/// line too, left at 0.
fn lay_out(mode: &Mode) -> Vec<Row> {
    let mut rows: Vec<Option<Row>> = vec![None; usize::from(mode.footprint()).min(MOST_CHANNELS)];
    for (id, channel) in (0u32..).zip(&mode.channels) {
        let line = Line { id, attribute: channel.attribute.clone(), home: channel.home, functions: channel.functions.clone(), cell: channel.cell };
        for (slot, row) in channel.slots().zip([Row::Channel(line), Row::Fine(id)]) {
            if let Some(place) = rows.get_mut(usize::from(slot)) {
                *place = Some(row);
            }
        }
    }
    let unused = |id| Row::Channel(Line { id, attribute: Attribute::Other(UNUSED.to_owned()), home: Home::ZERO, functions: Functions::default(), cell: 0 });
    let mut next = u32::try_from(mode.channels.len()).unwrap_or(u32::MAX);
    rows.into_iter()
        .map(|row| {
            row.unwrap_or_else(|| {
                next = next.saturating_add(1);
                unused(next)
            })
        })
        .collect()
}

/// The lines of a mode whose `cells` pixels follow each other and are all
/// alike, as the whole fixture's and one pixel's.
fn alike(rows: &[Row], cells: u16) -> Option<(Vec<Row>, Pixels)> {
    let cell = |row: &Row| match row {
        Row::Channel(line) => line.cell,
        Row::Fine(id) => find(rows, *id).map_or(0, |l| l.cell),
    };
    let first = rows.iter().position(|r| cell(r) > 0)?;
    let last = rows.iter().rposition(|r| cell(r) > 0)?;
    let count = usize::from(cells);
    let all = rows.get(first..=last)?;
    if count == 0 || !all.len().is_multiple_of(count) {
        return None;
    }
    let size = all.len() / count;
    let model = all.get(..size)?;
    for (n, pixel) in all.chunks(size).enumerate() {
        let same = pixel.iter().zip(model).all(|(row, other)| usize::from(cell(row)) == n + 1 && same_line(row, pixel, other, model));
        if !same {
            return None;
        }
    }
    let whole = rows.get(..first)?.iter().chain(rows.get(last + 1..)?).cloned().collect();
    Some((whole, Pixels { after: first, count: cells, rows: model.iter().cloned().map(without_cell).collect() }))
}

/// Whether a line of a pixel is the same as that of another, its fine byte
/// at the same place.
fn same_line(row: &Row, pixel: &[Row], other: &Row, model: &[Row]) -> bool {
    let at = |rows: &[Row], id: u32| rows.iter().position(|r| matches!(r, Row::Channel(l) if l.id == id));
    match (row, other) {
        (Row::Channel(a), Row::Channel(b)) => a.attribute == b.attribute && a.home == b.home && a.functions == b.functions,
        (Row::Fine(a), Row::Fine(b)) => at(pixel, *a).is_some() && at(pixel, *a) == at(model, *b),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
