//! A laser output's own settings in the inspector: its box (looked for when
//! asked, on a thread of its own), how it is doing, how many points it
//! draws a second and whether the drawing flickers, and its forbidden
//! zones, which its preview shows in red.
//!
//! Drawn by `output_panel` every frame, on the window's thread.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_laser::trace::{FLICKER, STEADY};

use super::{hint, label};
use crate::laser_output::BoxState;
use crate::model::Show;
use crate::outputs::{BoxId, LaserBox, MAX_ZONES, Output, SPEEDS, Zone};
use crate::theme;
use crate::widgets::section_header;

/// Width of the menu of boxes.
const MENU_WIDTH: f32 = 230.0;

/// The box and its speed. The speed stays as it is in Live.
pub(super) fn device(ui: &mut Ui, show: &mut Show, index: usize) {
    section_header(ui, "Boîtier laser", None);
    let Some(output) = show.outputs.get(index) else { return };
    let mut laser = output.laser_box();
    let before = laser.clone();
    let search = show.laser_boxes.search();
    ui.horizontal(|ui| {
        let current = laser.device.as_ref().map_or("Aucun : aperçu seulement", |d| d.name.as_str()).to_owned();
        egui::ComboBox::from_id_salt("boitier-laser").selected_text(current).width(MENU_WIDTH).show_ui(ui, |ui| {
            ui.selectable_value(&mut laser.device, None, "Aucun : aperçu seulement");
            for found in search.found.iter().flatten().flatten() {
                let device = Some(BoxId { id: found.id.clone(), name: found.name.clone() });
                ui.selectable_value(&mut laser.device, device, &found.name);
            }
        });
        if ui.add_enabled(!search.running, egui::Button::new(format!("{}  Chercher", icon::MAGNIFYING_GLASS))).on_hover_text("Cherche les boîtiers branchés en USB et sur le réseau (quelques secondes)").clicked() {
            show.laser_boxes.look();
        }
    });
    match (&search.found, search.running) {
        (_, true) => hint(ui, "Recherche en cours…"),
        (Some(Ok(found)), _) if found.is_empty() => hint(ui, "Aucun boîtier n'a répondu. Vérifie qu'il est allumé et branché, puis cherche encore."),
        (Some(Err(why)), _) => drop(ui.label(RichText::new(why).small().color(theme::WARN))),
        (None, _) => hint(ui, "Boîtiers reconnus : Helios, Ether Dream, LaserCube et ceux qui parlent IDN. Sans boîtier, l'aperçu montre ce que le laser tracerait."),
        _ => {}
    }
    state_line(ui, show, index);
    ui.add_enabled_ui(show.layout_editable(), |ui| speed(ui, &mut laser));
    if let Some(output) = show.outputs.get_mut(index) {
        ui.checkbox(&mut output.enabled, "Sortie active");
        if laser != before {
            output.laser = Some(laser);
        }
    }
    if let Some(output) = show.outputs.get(index) {
        drawing_line(ui, show, output);
    }
}

/// How the box is doing.
fn state_line(ui: &mut Ui, show: &Show, index: usize) {
    let Some(state) = show.outputs.get(index).and_then(|o| show.laser_boxes.state(o)) else { return };
    let (text, color) = match state {
        BoxState::Opening => (format!("{}  Connexion au boîtier…", icon::HOURGLASS), theme::TEXT_MUTED),
        BoxState::Ready if show.lasers_armed() => (format!("{}  Le laser trace", icon::SPARKLE), theme::WARN),
        BoxState::Ready => (format!("{}  Boîtier prêt, laser coupé : bouton « Laser » en haut pour l'allumer", icon::CHECK), theme::TEXT_MUTED),
        BoxState::Waiting => (format!("{}  Boîtier arrivé après coup : coupe puis rallume le bouton « Laser » en haut pour qu'il trace", icon::PAUSE), theme::WARN),
        BoxState::Lost(why) => (format!("{}  {why}", icon::WARNING), theme::DANGER),
        BoxState::Taken => (format!("{}  Ce boîtier est déjà piloté par une autre sortie", icon::WARNING), theme::DANGER),
    };
    ui.label(RichText::new(text).small().color(color));
}

fn speed(ui: &mut Ui, laser: &mut LaserBox) {
    ui.horizontal(|ui| {
        label(ui, "Vitesse");
        ui.add(egui::DragValue::new(&mut laser.speed).range(SPEEDS).speed(100.0).suffix(" points/s"))
            .on_hover_text("Ce que les miroirs du laser savent suivre, d'après sa notice : « 30K » veut dire 30 000. Trop haut, le dessin se déforme et les miroirs s'abîment.");
    });
}

/// How often the drawing is drawn, and whether that is enough.
fn drawing_line(ui: &mut Ui, show: &Show, output: &Output) {
    let sent = crate::laser_draw::sent(show, output);
    let Some((text, color)) = verdict(sent.rate, sent.left_out) else {
        return hint(ui, "Rien à tracer : pose un dessin laser (onglet Médias) sur une surface de la zone.");
    };
    ui.label(RichText::new(text).small().color(color));
}

/// What is said of a drawing redrawn `rate` times a second, `left_out`
/// lines being too many.
fn verdict(rate: Option<f32>, left_out: usize) -> Option<(String, egui::Color32)> {
    if left_out > 0 && rate.is_none() {
        return Some((format!("{}  Dessin trop long pour un laser : rien n'est tracé. Prends un dessin plus simple, ou un texte plus court.", icon::WARNING), theme::DANGER));
    }
    let rate = rate?;
    let often = format!("Dessin retracé {rate:.0} fois par seconde");
    Some(if left_out > 0 {
        (format!("{}  Trop de traits : {left_out} ne sont pas tracés. Enlève des dessins, ou raccourcis le texte.", icon::WARNING), theme::DANGER)
    } else if rate < FLICKER {
        (format!("{}  {often} : il va scintiller. Enlève des traits, ou raccourcis le texte.", icon::WARNING), theme::WARN)
    } else if rate < STEADY {
        (format!("{often} : léger scintillement possible."), theme::TEXT_MUTED)
    } else {
        (format!("{often} : stable."), theme::TEXT_MUTED)
    })
}

/// The forbidden zones: added, moved by their sides, removed.
pub(super) fn zones(ui: &mut Ui, show: &mut Show, index: usize) {
    let Some(output) = show.outputs.get_mut(index) else { return };
    let mut laser = output.laser_box();
    section_header(ui, "Zones interdites", Some(laser.zones.len()));
    hint(ui, "Le faisceau n'y va jamais, quoi que joue le show. En rouge dans l'aperçu, en parties du champ du laser : elles restent en place si tu bouges les coins. softlight n'est pas un dispositif de sécurité : règle aussi les limites du laser lui-même.");
    let mut removed = None;
    for (i, zone) in laser.zones.iter_mut().enumerate() {
        if zone_row(ui, i, zone) {
            removed = Some(i);
        }
    }
    if let Some(i) = removed {
        laser.zones.remove(i);
    }
    let room = laser.zones.len() < MAX_ZONES;
    if ui.add_enabled(room, egui::Button::new(format!("{}  Zone interdite", icon::PLUS))).on_hover_text("Commence par le tiers du bas, là où se tient le public").clicked() {
        laser.zones.push(Zone::LOW);
    }
    if laser != output.laser_box() {
        output.laser = Some(laser);
    }
}

/// One zone's four sides, in percent. Whether to remove it.
fn zone_row(ui: &mut Ui, index: usize, zone: &mut Zone) -> bool {
    let mut remove = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{}", index + 1)).color(theme::TEXT_MUTED));
        let side = |ui: &mut Ui, name: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>| {
            let mut percent = *value * 100.0;
            let field = egui::DragValue::new(&mut percent).range(range).clamp_existing_to_range(false).max_decimals(0).prefix(format!("{name} ")).suffix(" %");
            if ui.add(field).changed() {
                *value = percent / 100.0;
            }
        };
        let (left, top, right, bottom) = (zone.left * 100.0, zone.top * 100.0, zone.right * 100.0, zone.bottom * 100.0);
        side(ui, "G", &mut zone.left, 0.0..=right - 1.0);
        side(ui, "D", &mut zone.right, left + 1.0..=100.0);
        side(ui, "H", &mut zone.top, 0.0..=bottom - 1.0);
        side(ui, "B", &mut zone.bottom, top + 1.0..=100.0);
        remove = crate::widgets::icon_button(ui, icon::TRASH, "Retirer cette zone", false).clicked();
    });
    remove
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_that_flickers_is_said_so() {
        let said = |rate, left_out| verdict(rate, left_out).map(|(text, _)| text).unwrap_or_default();
        assert!(said(Some(45.0), 0).contains("stable"));
        assert!(said(Some(25.0), 0).contains("léger"));
        assert!(said(Some(12.0), 0).contains("il va scintiller"));
        assert!(said(Some(12.0), 3).contains("3 ne sont pas tracés"));
        assert!(verdict(None, 0).is_none());
    }
}
