//! What only a video projector has, in the output inspector: the keystone's
//! corners in pixels, soft edges on four sides (width and curve each, from
//! the overlap with the other projectors if asked), and the black level.
//!
//! Drawn by `output_panel` every frame, on the window's thread; disabled in
//! Live mode by the panel.

use egui::{Grid, RichText, Ui};
use egui_phosphor::regular as icon;

use super::{hint, label, slider};
use crate::model::Show;
use crate::outputs::ops::{self, OutputAction};
use crate::outputs::{CURVES, GAMMAS, Keystone, MAX_BLACK_LEVEL, MAX_EDGE, OutputSettings, Side};
use crate::theme;
use crate::widgets::section_header;

/// Part of the picture in one percent of a slider.
const PERCENT: f32 = 100.0;

/// Keystone, soft edges and black level of the projector at `index`.
pub(super) fn calibration(ui: &mut Ui, show: &mut Show, index: usize) {
    if let Some(output) = show.outputs.get_mut(index) {
        let size = output.pixels();
        keystone(ui, &mut output.settings, size);
        edges(ui, &mut output.settings);
        black_level(ui, &mut output.settings);
    }
    if ui
        .button(format!("{}  Calculer depuis le recouvrement", icon::ARROWS_IN_LINE_HORIZONTAL))
        .on_hover_text("Prend la largeur des fondus dans le recouvrement des cadres des vidéoprojecteurs sur le plan. Les bords sans recouvrement n'en ont plus.")
        .clicked()
    {
        ops::run(ui.ctx(), show, OutputAction::EdgesFromOverlap(index));
    }
}


/// The four corners, in pixels: dragged in the preview, or typed here.
fn keystone(ui: &mut Ui, s: &mut OutputSettings, size: egui::Vec2) {
    section_header(ui, "Trapèze", None);
    hint(ui, "Glisse les coins colorés dans l'aperçu. Touche C : ils se voient aussi sur la vraie projection.");
    let mut moved = s.keystone;
    Grid::new("keystone").num_columns(3).show(ui, |ui| {
        for (i, name) in Keystone::LABELS.into_iter().enumerate() {
            ui.label(RichText::new(icon::CIRCLE).color(crate::output_view::CORNER_COLORS[i]));
            ui.label(name);
            let Some(corner) = moved.corners.get_mut(i) else { continue };
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut corner.x).speed(1.0).fixed_decimals(0).prefix("x ").suffix(" px"));
                ui.add(egui::DragValue::new(&mut corner.y).speed(1.0).fixed_decimals(0).prefix("y ").suffix(" px"));
            });
            ui.end_row();
        }
    });
    if moved != s.keystone && moved.fits(size) {
        s.keystone = moved;
    }
    if ui.add_enabled(!s.keystone.is_flat(), egui::Button::new("Remettre à plat")).clicked() {
        s.keystone = Keystone::default();
    }
}

/// Soft edges on the four sides, and the projector's gamma.
fn edges(ui: &mut Ui, s: &mut OutputSettings) {
    section_header(ui, "Fondu de bord (recouvrement)", None);
    hint(ui, "Là où deux projecteurs se recouvrent, chacun s'estompe pour que la somme reste uniforme. Les côtés sont ceux de l'image envoyée.");
    for side in Side::ALL {
        let edge = s.edges.get_mut(side);
        ui.horizontal(|ui| {
            label(ui, side.label());
            let mut percent = edge.width * PERCENT;
            if ui
                .add(egui::Slider::new(&mut percent, 0.0..=MAX_EDGE * PERCENT).clamping(egui::SliderClamping::Edits).suffix(" %").max_decimals(1))
                .on_hover_text("Largeur du fondu de ce côté, en part de l'image")
                .changed()
            {
                edge.width = percent / PERCENT;
            }
            ui.add_enabled(edge.width > 0.0, egui::DragValue::new(&mut edge.curve).speed(0.05).range(CURVES).clamp_existing_to_range(false).prefix("courbe "))
                .on_hover_text("Courbe du fondu : 1, rampe droite ; 2, douce aux deux bouts (conseillée)");
        });
    }
    slider(ui, "Gamma", &mut s.blend_gamma, GAMMAS, "Gamma du vidéoprojecteur : à régler pour qu'on ne voie plus la bande de recouvrement");
}

/// How much black is raised outside the soft edges.
fn black_level(ui: &mut Ui, s: &mut OutputSettings) {
    section_header(ui, "Niveau de noir", None);
    ui.horizontal(|ui| {
        label(ui, "Niveau");
        let mut percent = s.black_level * PERCENT;
        if ui
            .add(egui::Slider::new(&mut percent, 0.0..=MAX_BLACK_LEVEL * PERCENT).clamping(egui::SliderClamping::Edits).suffix(" %").max_decimals(1))
            .on_hover_text("Relève le noir hors des zones de fondu, pour que le recouvrement ne se voie pas sur une image sombre. Le blanc ne change pas.")
            .changed()
        {
            s.black_level = percent / PERCENT;
        }
    });
    if s.black_level > 0.0 && !s.edges.any() {
        ui.label(RichText::new("Sans fondu de bord, tout le noir de l'image est relevé.").small().color(theme::WARN));
    }
}
