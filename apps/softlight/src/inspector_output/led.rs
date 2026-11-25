//! What only an LED screen has, in the output inspector: its cabinets
//! (which give the wall its size in pixels), its pixel pitch (which gives
//! the zone its real size), and where it sits in its processor's picture.
//! A projector's calibration set before the type changed stays drawn until
//! taken away here.
//!
//! Drawn by `output_panel` every frame, on the window's thread; disabled
//! in Live mode by the panel.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use super::{hint, label};
use crate::model::Show;
use crate::outputs::{CABINET_PIXELS, Destination, LedWall, MAX_CABINETS, MAX_SIDE, Output, PITCHES};
use crate::output_window::Monitor;
use crate::theme;
use crate::widgets::section_header;

/// Cabinets, pitch and placement of the LED wall `o`. `reshapable`:
/// whether the zone may change size now (not on a locked frame).
pub(super) fn wall(ui: &mut Ui, o: &mut Output, monitors: &[Monitor], reshapable: bool) {
    let before = o.wall();
    let mut wall = before;
    cabinets(ui, &mut wall, reshapable);
    pitch(ui, &mut wall, reshapable);
    real_size(ui, o, reshapable);
    placement(ui, &mut wall, o, monitors);
    let changed = wall.repaired();
    // Changing the placement alone never touches the zone.
    if changed != before {
        let resized = changed.size() != before.size() || changed.pitch_mm != before.pitch_mm;
        if resized {
            o.set_wall(changed);
        } else {
            o.led = Some(changed);
        }
    }
}

/// Columns × rows of cabinets and the pixels of each: the wall's size.
fn cabinets(ui: &mut Ui, wall: &mut LedWall, reshapable: bool) {
    section_header(ui, "Mur LED", None);
    ui.add_enabled_ui(reshapable, |ui| {
        ui.horizontal(|ui| {
            label(ui, "Dalles");
            ui.add(egui::DragValue::new(&mut wall.columns).range(1..=MAX_CABINETS).suffix(" colonnes"));
            ui.label("×");
            ui.add(egui::DragValue::new(&mut wall.rows).range(1..=MAX_CABINETS).suffix(" rangées"));
        });
        ui.horizontal(|ui| {
            label(ui, "Par dalle");
            ui.add(egui::DragValue::new(&mut wall.cabinet.0).range(CABINET_PIXELS).clamp_existing_to_range(false).suffix(" px"));
            ui.label("×");
            ui.add(egui::DragValue::new(&mut wall.cabinet.1).range(CABINET_PIXELS).clamp_existing_to_range(false).suffix(" px"));
        });
    });
    let (w, h) = wall.repaired().size();
    hint(ui, &format!("Mur de {w} × {h} px. La mire « Dalles » numérote chaque dalle, pour vérifier le câblage."));
}

/// The pixel pitch, which gives the zone its real size.
fn pitch(ui: &mut Ui, wall: &mut LedWall, reshapable: bool) {
    ui.add_enabled_ui(reshapable, |ui| {
        ui.horizontal(|ui| {
            label(ui, "Pas de pixel");
            ui.add(egui::DragValue::new(&mut wall.pitch_mm).speed(0.05).range(PITCHES).max_decimals(2).suffix(" mm"))
                .on_hover_text("Distance entre deux pixels du mur. 0 : pas donné, la zone se règle sur le plan.");
        });
    });
    match wall.repaired().real_size() {
        Some(size) => hint(ui, &format!("Taille réelle de la zone : {:.2} × {:.2} m.", size.x, size.y)),
        None => hint(ui, "Sans pas de pixel, la zone se redimensionne sur le plan."),
    }
}

/// Says when the frame on the plan is not the wall's real size (it was
/// locked when the output changed type), and gives it that size on request:
/// a wall with a pitch has no corner to drag.
fn real_size(ui: &mut Ui, o: &mut Output, reshapable: bool) {
    if !o.off_real_size() {
        return;
    }
    let size = o.region.size();
    ui.label(RichText::new(format!("{}  Le cadre sur le plan fait {:.2} × {:.2} m : il était verrouillé quand le type a changé.", icon::WARNING, size.x, size.y)).small().color(theme::WARN));
    if ui.add_enabled(reshapable, egui::Button::new("Donner au cadre sa taille réelle")).on_disabled_hover_text("Cadre verrouillé, ou mode Live").clicked() {
        o.fit_region_to_aspect();
    }
}

/// Where the wall sits in the processor's picture.
fn placement(ui: &mut Ui, wall: &mut LedWall, o: &Output, monitors: &[Monitor]) {
    section_header(ui, "Entrée du processeur", None);
    let screen = match o.destination {
        Destination::Monitor(i) => monitors.get(i).map(|m| (m.width, m.height)),
        _ => None,
    };
    if let Some(size) = screen {
        ui.label(RichText::new(format!("{} × {} px, l'écran choisi", size.0, size.1)).small().color(theme::TEXT_MUTED));
    } else {
        ui.horizontal(|ui| {
            label(ui, "Taille");
            ui.add(egui::DragValue::new(&mut wall.input.0).range(1..=MAX_SIDE).suffix(" px"));
            ui.label("×");
            ui.add(egui::DragValue::new(&mut wall.input.1).range(1..=MAX_SIDE).suffix(" px"));
        });
    }
    ui.checkbox(&mut wall.pixel_exact, "Pixel pour pixel")
        .on_hover_text("Chaque pixel du mur reçoit exactement un pixel de l'image, à la position choisie, avec du noir autour. Sinon l'image est mise à l'échelle.");
    // Only a wall sent pixel for pixel uses the processor's picture: opening
    // the panel of an older, scaled wall changes nothing in the show.
    if let Some(size) = screen.filter(|_| wall.pixel_exact) {
        wall.input = size;
    }
    ui.add_enabled_ui(wall.pixel_exact, |ui| {
        ui.horizontal(|ui| {
            label(ui, "Position");
            ui.add(egui::DragValue::new(&mut wall.position.0).range(0..=MAX_SIDE - 1).prefix("x ").suffix(" px"));
            ui.add(egui::DragValue::new(&mut wall.position.1).range(0..=MAX_SIDE - 1).prefix("y ").suffix(" px"));
        })
        .response
        .on_hover_text("Coin haut gauche du mur dans l'entrée du processeur");
    });
    if wall.pixel_exact && !wall.repaired().fits_input(wall.repaired().size()) {
        ui.label(RichText::new(format!("{}  Le mur dépasse l'entrée du processeur : les pixels qui en sortent ne sont pas envoyés.", icon::WARNING)).small().color(theme::WARN));
    }
}

/// A projector's keystone, soft edges or black level set before the type
/// changed: still drawn, until taken away here.
pub(super) fn projector_leftovers(ui: &mut Ui, show: &mut Show, index: usize) {
    let Some(output) = show.outputs.get_mut(index) else { return };
    if !output.settings.has_projector_calibration() {
        return;
    }
    section_header(ui, "Réglages de vidéoprojecteur", None);
    hint(ui, "Trapèze, fondu de bord ou niveau de noir réglés quand cette sortie était un vidéoprojecteur : toujours appliqués à l'image.");
    if ui.button(format!("{}  Les retirer", icon::ERASER)).clicked() {
        output.settings.clear_projector_calibration();
    }
}
