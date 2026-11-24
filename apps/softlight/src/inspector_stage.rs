//! The inspector's « Plateau » section, shown when nothing is selected (a
//! click in the empty plan, or « Taille du plateau… » in its right-click
//! menu): the stage's « Largeur » and « Profondeur » (1 to 1000 m), the
//! « Point fixe » on a 3 × 3 grid (« axe + nez de scène » first), then
//! « Appliquer » or « Annuler ». What is typed waits in
//! `EditAids::stage_edit` (never saved), and the plan draws the new outline
//! dashed meanwhile. Greyed in Live.
//!
//! `stage_section` is drawn by `inspector_fixtures::fixtures_panel` every
//! frame while nothing is selected, on the window's thread.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use crate::model::{Anchor, Show, Stage, StageEdit};
use crate::theme;
use crate::widgets::{LABEL_WIDTH, choice_button, section_header};

/// Metres per point when a size field is dragged.
const DRAG_SPEED: f64 = 0.1;
/// Size of one cell of the fixed-point grid, in points.
const ANCHOR_CELL: [f32; 2] = [30.0, 22.0];

/// The « Plateau » section: size, fixed point, apply or cancel.
pub fn stage_section(ui: &mut Ui, show: &mut Show) {
    section_header(ui, "Plateau", None);
    let editable = show.layout_editable();
    let current = show.stage;
    let typed = show.aids.stage_edit.unwrap_or_else(|| StageEdit::of(current));
    let mut edit = typed;
    ui.add_enabled_ui(editable, |ui| {
        size_field(ui, "Largeur", &mut edit.width, "De jardin à cour");
        size_field(ui, "Profondeur", &mut edit.depth, "Du nez de scène au lointain");
        anchor_grid(ui, &mut edit.anchor);
    });
    if edit != typed {
        show.aids.stage_edit = Some(edit);
    }
    let changes = show.aids.stage_edit.is_some_and(|e| e.size() != current);
    ui.horizontal(|ui| {
        if ui.add_enabled(editable && changes, egui::Button::new(format!("{}  Appliquer", icon::CHECK))).clicked() {
            apply(ui.ctx(), show, edit);
        }
        if ui.add_enabled(show.aids.stage_edit.is_some(), egui::Button::new(format!("{}  Annuler", icon::X))).on_hover_text("Oublier les valeurs tapées").clicked() {
            show.aids.stage_edit = None;
        }
    });
    hints(ui, show, changes);
}

/// Resizes the stage as typed; the typed values are then forgotten. A
/// refusal is said in the status bar.
fn apply(ctx: &egui::Context, show: &mut Show, edit: StageEdit) {
    match show.resize_stage(edit.size(), edit.anchor) {
        Ok(_) => show.aids.stage_edit = None,
        // Only in Live, where the button is greyed anyway.
        Err(reason) => crate::files::notify(ctx, format!("Plateau non redimensionné : {reason}"), true),
    }
}

/// One size, in metres, kept between the stage's limits.
fn size_field(ui: &mut Ui, label: &str, value: &mut f32, tooltip: &str) {
    ui.horizontal(|ui| {
        ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(label)).on_hover_text(tooltip);
        ui.add(egui::DragValue::new(value).range(Stage::MIN_SIDE..=Stage::MAX_SIDE).speed(DRAG_SPEED).max_decimals(2).suffix(" m"));
    });
}

/// The 3 × 3 grid of fixed points, as seen on the plan (audience below).
fn anchor_grid(ui: &mut Ui, anchor: &mut Anchor) {
    ui.horizontal(|ui| {
        ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new("Point fixe"))
            .on_hover_text("Ce qui reste en place quand la taille change : le reste du plateau grandit ou rétrécit autour");
        egui::Grid::new("stage-anchor").spacing([2.0, 2.0]).show(ui, |ui| {
            for row in 0..3 {
                for column in 0..3 {
                    let cell = Anchor::new(column, row);
                    let glyph = if cell == *anchor { icon::CROSSHAIR_SIMPLE } else { icon::DOT };
                    if ui.add_sized(ANCHOR_CELL, choice_button(cell == *anchor, glyph)).on_hover_text(cell.label()).clicked() {
                        *anchor = cell;
                    }
                }
                ui.end_row();
            }
        });
    });
    ui.label(RichText::new(format!("Point fixe : {}", anchor.label())).small().color(theme::TEXT_MUTED));
}

/// What applying does, or why it cannot be done now.
fn hints(ui: &mut Ui, show: &Show, changes: bool) {
    let faint = |text: String| RichText::new(text).small().color(theme::TEXT_FAINT);
    if !show.layout_editable() {
        ui.label(faint("Plateau verrouillé en Live : repasse en Édition (touche E) pour changer sa taille.".to_owned()));
        return;
    }
    if changes {
        let stage = show.stage;
        ui.label(faint(format!("Aujourd'hui {} × {} m · le nouveau contour est en pointillés sur le plan.", stage.width(), stage.depth())));
    }
    ui.label(faint(
        "Tout ce qui est posé suit le point fixe, même verrouillé : projecteurs, surfaces, cadres des sorties. Les sorties montrent la même image. Pas d'annulation : retape l'ancienne taille avec le même point fixe pour tout remettre."
            .to_owned(),
    ));
}
