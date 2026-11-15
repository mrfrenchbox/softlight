//! The DMX monitor: the 512 channels of one universe as they are sent
//! (blackout included), 32 per row. Hovering a channel tells which
//! fixture and attribute it belongs to.

use egui::{Align2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use sl_dmx::DmxFrame;
use sl_engine::Frames;
use sl_show::Show;

use super::UiState;
use super::attributes::describe;
use crate::theme;

const COLUMNS: u16 = 32;
const ROWS: u16 = sl_dmx::DMX_SLOT_COUNT / COLUMNS;
/// Room for the channel numbers at the start of each row.
const ROW_LABEL: f32 = 34.0;

pub fn dmx_monitor(ui: &mut Ui, show: &Show, frames: &Frames, state: &mut UiState, blackout: bool) {
    let universes = super::outputs_panel::universes(show);
    let shown = state.universe.filter(|u| universes.contains(u)).or_else(|| universes.first().copied());
    ui.horizontal(|ui| {
        ui.label(RichText::new("Moniteur DMX").strong());
        for universe in &universes {
            if ui.selectable_label(shown == Some(*universe), format!("Univers {universe}")).clicked() {
                state.universe = Some(*universe);
            }
        }
        if blackout {
            ui.label(RichText::new("noir d'urgence : intensités à zéro").color(theme::DANGER));
        }
    });
    let Some(universe) = shown else {
        ui.label(RichText::new("Aucun univers à montrer : patche des projecteurs.").color(theme::TEXT_FAINT));
        return;
    };
    let mut levels = frames.universe(universe).map_or_else(DmxFrame::default, |u| u.levels.clone());
    if blackout && let Some(frame) = frames.universe(universe) {
        frame.blacked_out_into(&mut levels);
    }
    let intensities = frames.universe(universe).map(|u| &u.intensities);
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let area = response.rect;
    let cell = vec2((area.width() - ROW_LABEL) / f32::from(COLUMNS), area.height() / f32::from(ROWS));
    for channel in 1..=sl_dmx::DMX_SLOT_COUNT {
        let (row, column) = ((channel - 1) / COLUMNS, (channel - 1) % COLUMNS);
        let rect = Rect::from_min_size(area.min + vec2(ROW_LABEL + f32::from(column) * cell.x, f32::from(row) * cell.y), cell).shrink(1.0);
        let value = levels.get(channel).unwrap_or(0);
        let tint = if intensities.is_some_and(|m| m.contains(channel)) { theme::ACCENT } else { theme::TEXT };
        painter.rect(rect, 2.0, theme::dim(tint, f32::from(value) / 255.0), Stroke::new(1.0, theme::BG_CARD), egui::StrokeKind::Inside);
        // Numbers only where they fit in the cell; the hover tells the rest.
        if cell.x > 22.0 && cell.y >= 14.0 && value > 0 {
            let text = if value > 140 { theme::BG_CANVAS } else { theme::TEXT };
            painter.text(rect.center(), Align2::CENTER_CENTER, value.to_string(), theme::small_font(), text);
        }
        // Row numbers need about 13 points; skip every other one if tighter.
        if column == 0 && (cell.y >= 13.0 || row % 2 == 0) {
            painter.text(pos2(area.left() + ROW_LABEL - 4.0, rect.center().y), Align2::RIGHT_CENTER, channel.to_string(), theme::small_font(), theme::TEXT_FAINT);
        }
        if response.hover_pos().is_some_and(|p| rect.contains(p)) {
            response.clone().on_hover_text(owner(show, universe, channel).map_or_else(|| format!("Canal {channel} : {value}"), |o| format!("Canal {channel} : {value} — {o}")));
        }
    }
}

/// "projecteur 101, Gradateur" for a channel, if a fixture uses it.
fn owner(show: &Show, universe: u16, channel: u16) -> Option<String> {
    show.patch().fixtures.iter().find_map(|fixture| {
        let address = fixture.address.filter(|a| a.universe == universe)?;
        let mode = show.patch().mode_of(fixture).ok()?;
        let offset = channel.checked_sub(address.channel)?;
        let used = mode.channels.iter().find(|c| offset >= c.offset && offset < c.offset.saturating_add(c.resolution.width()))?;
        let part = if used.resolution == sl_show::Resolution::Fine { if offset == used.offset { " (gros)" } else { " (fin)" } } else { "" };
        Some(format!("projecteur {}, {}{part}", fixture.id.0, describe(&used.attribute).1))
    })
}
