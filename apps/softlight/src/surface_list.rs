//! The Surfaces tab: the layers from the top one, which hides the others,
//! down to the lowest, with what each plays, its order, its padlock and
//! its eye; then the buttons that add, import and export surfaces.
//!
//! `surface_list` is drawn by `sidebar::side_bar` every frame while its tab
//! is open, on the window's thread.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use crate::model::{Focus, Show};
use crate::state::{Setting, Value};
use crate::surfaces::{add_surface, move_layer};
use crate::theme;
use crate::widgets::{icon_button, list_line, lock_button, section_header};

/// The whole tab.
pub fn surface_list(ui: &mut Ui, show: &mut Show) {
    section_header(ui, "Surfaces · calques (le haut passe devant)", Some(show.surfaces.len()));
    let mut moved = None;
    for index in (0..show.surfaces.len()).rev() {
        if let Some(direction) = layer(ui, show, index) {
            moved = Some((index, direction));
        }
    }
    let editable = show.layout_editable();
    if let Some((index, direction)) = moved.filter(|_| editable) {
        move_layer(show, index, direction);
    }
    ui.add_space(theme::UNIT * 0.5);
    ui.add_enabled_ui(editable, |ui| ui.horizontal(|ui| tools(ui, show)));
    ui.label(RichText::new("Glisse un média de l'onglet Médias sur une surface du plan pour le jouer dessus.").small().color(theme::TEXT_FAINT));
}

/// One layer. Returns where its arrows ask it to go: 1 up, -1 down.
fn layer(ui: &mut Ui, show: &mut Show, index: usize) -> Option<i32> {
    let surface = show.surfaces.get(index)?;
    let (glyph, name) = (surface.shape.icon(), surface.name.clone());
    let plays = if surface.mask {
        "masque".to_owned()
    } else {
        let media = show.live.media(Setting::SurfaceMedia(index)).and_then(|m| show.library.get(m));
        media.map_or_else(|| "vide".to_owned(), |m| m.name.clone())
    };
    let selected = show.focus == Focus::Surface(index);
    let mut asked = None;
    let line = list_line(ui, selected, (glyph, &name), (&plays, theme::TEXT_FAINT), "Clic : sélectionner et régler", |ui| {
        let visible = show.live.get(Setting::SurfaceVisible(index)) != Some(&Value::Flag(false));
        let eye = if visible { icon::EYE } else { icon::EYE_SLASH };
        if icon_button(ui, eye, "Afficher / masquer (mémorisé dans la scène)", false).clicked() {
            show.set_by_hand(Setting::SurfaceVisible(index), Value::Flag(!visible));
        }
        if let Some(surface) = show.surfaces.get_mut(index) {
            lock_button(ui, &mut surface.locked);
        }
        if icon_button(ui, icon::ARROW_DOWN, "Descendre d'un calque", false).clicked() {
            asked = Some(-1);
        }
        if icon_button(ui, icon::ARROW_UP, "Monter d'un calque", false).clicked() {
            asked = Some(1);
        }
    });
    if line.clicked() {
        show.focus = Focus::Surface(index);
    }
    asked
}

/// New surfaces, SVG import and export.
fn tools(ui: &mut Ui, show: &mut Show) {
    for (kind, glyph, tip) in [("quad", icon::SQUARE, "Ajouter un quad (Q)"), ("triangle", icon::TRIANGLE, "Ajouter un triangle"), ("cercle", icon::CIRCLE, "Ajouter un cercle")] {
        if icon_button(ui, glyph, tip, false).clicked() {
            add_surface(show, kind);
        }
    }
    if icon_button(ui, icon::FILE_ARROW_DOWN, "Importer des formes SVG", false).clicked() {
        crate::svg::import_with_dialog(ui.ctx());
    }
    if icon_button(ui, icon::FILE_ARROW_UP, "Exporter les surfaces en SVG", false).clicked() {
        crate::svg::export_with_dialog(ui.ctx());
    }
}
