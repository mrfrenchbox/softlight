//! The curves of a big timeline, one row per setting (`curve_editor.rs`
//! draws and edits each), and the menu that adds one for what is chosen
//! on the plan or in the lists.
//!
//! Drawn every frame by `timelines_ui.rs`, on the window's thread. Nothing
//! changes in Live.

use egui::{CornerRadius, RichText, Ui};
use egui_phosphor::regular as icon;

use super::{Frame, ROW_HEIGHT};
use crate::curve_editor::{Rules, curve};
use crate::model::Show;
use crate::theme;

/// Every curve of the timeline.
pub fn rows(ui: &mut Ui, show: &mut Show, frame: &Frame) {
    let Some(timeline) = show.timelines.get(frame.index) else { return };
    let names: Vec<String> = timeline.lanes.iter().map(|l| show.setting_label(l.setting)).collect();
    let Some(timeline) = show.timelines.get_mut(frame.index) else { return };
    let stage = show.stage.size();
    let snap = |at: f64| frame.catch(at, None);
    let moment = |at: f64| frame.moment(at);
    let rules = Rules { length: frame.length, snap: &snap, moment: &moment, editable: frame.editable, stage };
    let mut delete = None;
    for (index, (lane, name)) in timeline.lanes.iter_mut().zip(&names).enumerate() {
        let (row, area) = frame.row(ui, ROW_HEIGHT, name);
        ui.painter().rect_filled(area.shrink2(egui::vec2(0.0, 1.0)), CornerRadius::same(3), theme::BG_CARD);
        curve(ui, area.shrink2(egui::vec2(0.0, 1.0)), frame.scale, lane, &row, &rules);
        let row = row.on_hover_text(if frame.editable { format!("{name}\nDouble-clic : ajouter une clé · Clic droit : options") } else { name.clone() });
        if !frame.editable {
            continue;
        }
        row.context_menu(|ui| {
            ui.checkbox(&mut lane.only_between, "Seulement entre sa première et sa dernière clé").on_hover_text("En dehors, la scène donne ce réglage. Sinon la courbe le tient du début à la fin.");
            if ui.button(format!("{}  Supprimer cette courbe", icon::TRASH)).clicked() {
                delete = Some(index);
                ui.close();
            }
        });
    }
    if let Some(index) = delete {
        timeline.lanes.remove(index);
    }
}

/// « Animer un réglage »: a curve for a setting of what is chosen, with a
/// key at `at` that holds its value of now.
pub fn add_menu(ui: &mut Ui, show: &mut Show, index: usize, at: f64) {
    let places = show.place_settings();
    let candidates: Vec<_> = places.into_iter().chain(show.animatable_settings()).map(|s| (s, show.setting_label(s), show.current_value(s))).collect();
    let left_out = crate::timeline_ui::fixtures_left_out(show);
    let mut chosen = None;
    ui.menu_button(format!("{}  Animer un réglage", icon::WAVE_SINE), |ui| {
        ui.set_min_width(220.0);
        if candidates.is_empty() {
            ui.label("Sélectionne d'abord une surface, des projecteurs ou un média.");
        }
        if let Some(note) = &left_out {
            ui.label(RichText::new(note).small().color(theme::TEXT_FAINT));
        }
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (setting, label, value) in candidates {
                if ui.button(label).clicked() {
                    chosen = Some((setting, value));
                    ui.close();
                }
            }
        });
    });
    if let Some((setting, value)) = chosen {
        if let Some(timeline) = show.timelines.get_mut(index) {
            timeline.set_key(setting, at, value);
        }
        // Held by hand, it would hide the curve.
        show.set_held(setting, false);
    }
}
