//! The map of a DMX universe, above the Patch view's table: its 512
//! channels on 8 rows, a block for each fixture with its name (its number
//! where the name is too long), the free channels between them, and in red
//! those several fixtures take (a show written elsewhere: softlight
//! refuses such an address). To look at and to choose, not to change: a
//! click on a block selects its fixture everywhere, like its row in the
//! table. It shows the universe of what was selected last, or the one
//! picked with its button.
//!
//! Drawn by `patch_view::patch_view` every frame the Patch view is shown,
//! on the window's thread, and worked out each time from the patch: a few
//! dozen fixtures per universe.

use std::collections::BTreeSet;

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;
use sl_dmx::DMX_SLOT_COUNT;
use sl_show::{Address, Fixture, FixtureId, Patch};

use super::{OnPlan, adding, span_text};
use crate::model::{Kind, Show};
use crate::theme;
use crate::widgets::choice_button;

/// Channels on a row, and rows of a universe.
const COLUMNS: u16 = 64;
const ROWS: u16 = DMX_SLOT_COUNT / COLUMNS;
/// A channel's width, in points: what the view leaves, between these.
const NARROWEST: f32 = 9.0;
const WIDEST: f32 = 18.0;
/// A row's height, in points, and what is left between two blocks.
const ROW_HEIGHT: f32 = 20.0;
const GAP: f32 = 2.0;
/// The room on the left, for the number of each row's first channel, and
/// on the right.
const MARGIN: f32 = 28.0;

/// Blocks of the fixtures in Lyres, in Fixes, and on no plan. Dark enough
/// for the names, and told apart by colour-blind eyes too.
const MOVING: Color32 = Color32::from_rgb(0x1D, 0x73, 0x6C);
const FIXED: Color32 = Color32::from_rgb(0x6F, 0x58, 0xB8);
const ON_NO_PLAN: Color32 = Color32::from_rgb(0x4A, 0x4D, 0x54);

/// What the map keeps between frames.
#[derive(Debug, Default)]
pub struct MapState {
    /// The universe shown.
    universe: u16,
    /// The selection it went to last.
    followed: BTreeSet<usize>,
}

impl MapState {
    /// Goes to the universe of what was just selected, unless some of it is
    /// in the one shown; always one of `used`.
    fn follow(&mut self, show: &Show, patch: &Patch, used: &BTreeSet<u16>) {
        if self.followed != show.selection {
            self.followed.clone_from(&show.selection);
            let numbers = show.selection.iter().filter_map(|i| show.elements.get(*i)?.fixture);
            let universes: Vec<u16> = numbers.filter_map(|n| patch.fixture(FixtureId(n))?.address).map(|a| a.universe).collect();
            if !universes.contains(&self.universe) {
                self.universe = universes.first().copied().unwrap_or(self.universe);
            }
        }
        if !used.contains(&self.universe) {
            self.universe = used.first().copied().unwrap_or(1);
        }
    }
}

/// Channels side by side taken by the same fixtures, or free.
struct Run {
    first: u16,
    last: u16,
    /// The fixtures there, by index in the patch: none when it is free,
    /// several when they clash.
    holders: Vec<usize>,
}

/// `universe` from its first channel to its last.
fn runs(patch: &Patch, universe: u16) -> Vec<Run> {
    let inside = |channel: u32| u16::try_from(channel).unwrap_or(u16::MAX);
    let taken = |(index, fixture)| {
        let (first, last) = patch.taken(fixture, universe)?;
        // A show written elsewhere may start at 0 or run past 512.
        let (first, last) = (inside(first).max(1), inside(last).min(DMX_SLOT_COUNT));
        (first <= last).then_some((index, first, last))
    };
    let blocks: Vec<(usize, u16, u16)> = patch.fixtures.iter().enumerate().filter_map(taken).collect();
    // A run starts where a fixture does, and just after its last channel.
    let starts: BTreeSet<u16> = blocks.iter().flat_map(|(_, first, last)| [*first, last + 1]).chain([1, DMX_SLOT_COUNT + 1]).collect();
    let run = |(first, next): (&u16, &u16)| {
        let here = blocks.iter().filter(|(_, from, to)| (from..=to).contains(&first));
        Run { first: *first, last: next - 1, holders: here.map(|(index, ..)| *index).collect() }
    };
    starts.iter().zip(starts.iter().skip(1)).map(run).collect()
}

/// Where `channel` is in the map's `area`.
fn cell(area: Rect, channel: u16) -> Rect {
    let (row, column) = ((channel - 1) / COLUMNS, (channel - 1) % COLUMNS);
    let size = Vec2::new(area.width() / f32::from(COLUMNS), ROW_HEIGHT);
    Rect::from_min_size(area.min + Vec2::new(f32::from(column), f32::from(row)) * size, size)
}

/// Where `run` is: one piece per row it crosses.
fn pieces(area: Rect, run: &Run) -> Vec<Rect> {
    let rows = (run.first - 1) / COLUMNS..=(run.last - 1) / COLUMNS;
    rows.map(|row| cell(area, run.first.max(row * COLUMNS + 1)).union(cell(area, run.last.min((row + 1) * COLUMNS)))).collect()
}

/// The fixtures of `run`, each as `said`: « Lyre 1, Lyre 2 ».
fn list(patch: &Patch, run: &Run, said: impl Fn(&Fixture) -> String) -> String {
    run.holders.iter().filter_map(|i| patch.fixtures.get(*i)).map(said).collect::<Vec<_>>().join(", ")
}

/// What the tooltip of `channel`, in `run`, says.
fn says(patch: &Patch, run: &Run, channel: u16) -> String {
    let names = list(patch, run, |f| f.name.clone());
    match run.holders.len() {
        0 => format!("Canal {channel} : libre ({})", span_text(Some(Address { universe: 1, channel: run.first }), run.last - run.first + 1)),
        1 => format!("Canal {channel} : {names}"),
        _ => format!("Canal {channel} : {names} (sur les mêmes canaux)"),
    }
}

/// What can be written in the block of `run`, the best first: its names,
/// its numbers in the table, nothing. Where several clash, a warning too.
fn labels(patch: &Patch, run: &Run) -> [String; 3] {
    let sign = if run.holders.len() > 1 { icon::WARNING } else { "" };
    let said = [list(patch, run, |f| f.name.clone()), list(patch, run, |f| f.id.0.to_string()), String::new()];
    said.map(|text| format!("{sign} {text}").trim().to_owned())
}

/// The map, under a title that folds it: the universe and how full it is,
/// a button per universe when there are several, then its channels.
pub fn universe_map(ui: &mut Ui, show: &mut Show, patch: &Patch, plan: &OnPlan, state: &mut MapState) {
    let used: BTreeSet<u16> = patch.fixtures.iter().filter_map(|f| f.address).map(|a| a.universe).collect();
    state.follow(show, patch, &used);
    let runs = runs(patch, state.universe);
    let taken: u16 = runs.iter().filter(|r| !r.holders.is_empty()).map(|r| r.last - r.first + 1).sum();
    let plural = if taken > 1 { "canaux pris" } else { "canal pris" };
    let title = format!("Univers {} : {taken} {plural} sur {DMX_SLOT_COUNT}", state.universe);
    egui::CollapsingHeader::new(title).id_salt("carte-univers").default_open(true).show(ui, |ui| {
        if used.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for universe in &used {
                    if ui.add(choice_button(state.universe == *universe, &format!("U{universe}"))).clicked() {
                        state.universe = *universe;
                    }
                }
            });
        }
        channels(ui, show, patch, plan, &runs);
    });
}

/// The channels of a universe: what each says, and the click that selects
/// the fixtures there.
fn channels(ui: &mut Ui, show: &mut Show, patch: &Patch, plan: &OnPlan, runs: &[Run]) {
    let width = ((ui.available_width() - MARGIN * 2.0) / f32::from(COLUMNS)).clamp(NARROWEST, WIDEST) * f32::from(COLUMNS);
    let (whole, response) = ui.allocate_exact_size(Vec2::new(MARGIN + width, ROW_HEIGHT * f32::from(ROWS)), Sense::click());
    let area = whole.with_min_x(whole.min.x + MARGIN);
    draw(ui, area, runs, |run| (labels(patch, run), colour(show, plan, patch, run)));
    let Some(at) = response.interact_pointer_pos().or_else(|| response.hover_pos()) else { return };
    let Some(channel) = (1..=DMX_SLOT_COUNT).find(|c| cell(area, *c).contains(at)) else { return };
    let Some(run) = runs.iter().find(|r| (r.first..=r.last).contains(&channel)) else { return };
    let driving = driving(plan, patch, run);
    if response.clicked() && !driving.is_empty() {
        show.click_fixtures(&driving, adding(ui));
    }
    response.on_hover_text_at_pointer(says(patch, run, channel));
}

/// The plan's fixtures that drive those of `run`.
fn driving(plan: &OnPlan, patch: &Patch, run: &Run) -> Vec<usize> {
    run.holders.iter().filter_map(|i| plan.get(&patch.fixtures.get(*i)?.id.0)).flatten().copied().collect()
}

/// The colour of a block and of its name: a clash, else selected, else by
/// where the fixture is on the plan.
fn colour(show: &Show, plan: &OnPlan, patch: &Patch, run: &Run) -> (Color32, Color32) {
    if run.holders.len() > 1 {
        return (theme::DANGER, theme::BG_CANVAS);
    }
    let driving = driving(plan, patch, run);
    if driving.iter().any(|i| show.is_selected(*i)) {
        return (theme::ACCENT, theme::BG_CANVAS);
    }
    let fill = match driving.first().and_then(|i| show.elements.get(*i)).map(|e| e.kind) {
        Some(Kind::MovingHead) => MOVING,
        Some(Kind::LedBar) => FIXED,
        None => ON_NO_PLAN,
    };
    (fill, theme::TEXT)
}

/// Draws the channels: the number of each row's first one, the free ones
/// one by one, the others in blocks as `block` names and colours them.
fn draw(ui: &Ui, area: Rect, runs: &[Run], block: impl Fn(&Run) -> ([String; 3], (Color32, Color32))) {
    let painter = ui.painter();
    let fill = |place: Rect, colour| painter.rect_filled(place.shrink(GAP / 2.0), CornerRadius::same(2), colour);
    for first in (1..=DMX_SLOT_COUNT).step_by(usize::from(COLUMNS)) {
        let at = Pos2::new(area.min.x - GAP * 2.0, cell(area, first).center().y);
        painter.text(at, Align2::RIGHT_CENTER, first, theme::small_font(), theme::TEXT_FAINT);
    }
    for run in runs {
        if run.holders.is_empty() {
            (run.first..=run.last).for_each(|channel| _ = fill(cell(area, channel), theme::BG_CARD));
            continue;
        }
        let (labels, (colour, ink)) = block(run);
        let pieces = pieces(area, run);
        pieces.iter().for_each(|piece| _ = fill(*piece, colour));
        let Some(widest) = pieces.into_iter().reduce(|a, b| if b.width() > a.width() { b } else { a }) else { continue };
        let place = widest.shrink2(Vec2::new(GAP * 1.5, 0.0));
        let mut texts = labels.into_iter().map(|text| painter.layout_no_wrap(text, theme::small_font(), ink));
        if let Some(text) = texts.find(|text| text.size().x <= place.width()) {
            painter.galley(Align2::LEFT_CENTER.align_size_within_rect(text.size(), place).min, text, ink);
        }
    }
}

#[cfg(test)]
mod tests;
