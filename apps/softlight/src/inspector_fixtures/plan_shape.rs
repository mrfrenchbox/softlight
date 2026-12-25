//! The « Sur le plan » section of a fixed fixture selected alone (a LED
//! bar, a tube, a PAR): its angle and length in figures, and « Inverser le
//! sens » for its pixels (pixel 1 on the left by default, before the bar
//! is turned; the plan shows a small « 1 » beside it). The plan's handles
//! do the same with the mouse (`canvas/bar_handles.rs`); the thickness is
//! only changed there, by a corner. Greyed in Live and while the fixture or
//! its group is locked: the plan does not move during the show.
//!
//! `section` is drawn by `inspector_fixtures::fixtures_panel` every frame
//! while one fixture is selected, on the window's thread.

use egui::{DragValue, Ui};

use crate::edit_rules::PlanItem;
use crate::model::{Bar, Kind, Show};
use crate::theme;
use crate::widgets::{LABEL_WIDTH, section_header};

/// Degrees per point when the angle field is dragged.
const ANGLE_SPEED: f64 = 1.0;
/// Metres per point when the length field is dragged.
const LENGTH_SPEED: f64 = 0.01;

/// The section, for fixture `index` if it is a fixed fixture.
pub fn section(ui: &mut Ui, show: &mut Show, index: usize) {
    let Some(element) = show.elements.get(index).filter(|e| e.kind == Kind::LedBar) else { return };
    let before = element.bar;
    let mut bar = before;
    let editable = show.layout_editable() && !show.is_locked(PlanItem::Fixture(index));
    section_header(ui, "Sur le plan", None);
    crate::inspector_surface::moved_note(ui, show.element_move(index));
    ui.add_enabled_ui(editable, |ui| {
        ui.horizontal(|ui| {
            ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new("Angle"))
                .on_hover_text("En degrés, dans le sens des aiguilles d'une montre. La poignée ronde sur le plan le fait à la souris");
            ui.add(DragValue::new(&mut bar.angle).range(-180.0..=180.0).speed(ANGLE_SPEED).max_decimals(1).suffix(" °"));
        });
        ui.horizontal(|ui| {
            ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new("Longueur"))
                .on_hover_text("D'un bout à l'autre, autour de son centre. Les coins sur le plan l'étirent à la souris");
            ui.add(DragValue::new(&mut bar.length).range(Bar::MIN_SIDE..=Bar::MAX_SIDE).speed(LENGTH_SPEED).max_decimals(2).suffix(" m"));
        });
        ui.checkbox(&mut bar.reversed, "Inverser le sens des pixels")
            .on_hover_text("Par défaut le pixel 1 est au bout gauche du tube (avant de le tourner). Coché, il passe à l'autre bout. Le petit « 1 » sur le plan montre où il est");
    });
    if bar != before
        && let Some(element) = show.elements.get_mut(index)
    {
        element.bar = bar.repaired();
    }
}
