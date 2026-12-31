//! The laser drawings in the inspector and the library: their preview, the
//! words of a text, « Texte laser », and what a surface that plays one
//! should know.
//!
//! Drawn while their panel is, on the window's thread, under the
//! application's lock.

use egui::{RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::laser_media::{Drawing, media_of, text_name};
use crate::media::Category;
use crate::model::{Focus, Show};
use crate::outputs::OutputKind;
use crate::theme;
use crate::widgets::section_header;

/// The words of a new text.
const FIRST_WORDS: &str = "SOFTLIGHT";
/// Most characters kept: far beyond what a laser draws without flicker.
const MOST_CHARACTERS: usize = 200;

/// The drawing of library entry `index`, moving, in a 16:9 frame.
pub fn preview(ui: &mut Ui, show: &Show, index: usize) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, width * 9.0 / 16.0), Sense::hover());
    crate::laser_draw::draw_media(&ui.painter_at(rect), rect, show, index);
}

/// The words of a laser text, to change; where a file is.
pub fn drawing_section(ui: &mut Ui, show: &mut Show, index: usize) {
    let Some(media) = show.library.get_mut(index) else { return };
    let named = |text: &str| text_name(text);
    match media.laser().map(|l| &l.drawing) {
        Some(Drawing::Text(text)) => {
            let (mut words, own_name) = (text.clone(), media.name == named(text));
            section_header(ui, "Texte", None);
            let field = egui::TextEdit::multiline(&mut words).desired_rows(2).desired_width(f32::INFINITY).char_limit(MOST_CHARACTERS);
            if ui.add(field).changed() {
                let name = if own_name { named(&words) } else { media.name.clone() };
                // Its settings stay.
                media.source = media_of(&name, Drawing::Text(words.clone())).source;
                media.name = name;
            }
            let unknown = sl_laser::text::unknown(&words);
            if !unknown.is_empty() {
                let list: String = unknown.iter().flat_map(|c| [*c, ' ']).collect();
                ui.label(RichText::new(format!("Pas dans l'alphabet du laser, laissés de côté : {}", list.trim_end())).small().color(theme::WARN));
            }
        }
        Some(Drawing::File(path)) => drop(ui.label(RichText::new(path.display().to_string()).small().color(theme::TEXT_FAINT))),
        _ => {}
    }
}

/// « Texte laser », in a show that has lasers to draw with.
pub fn new_text_button(ui: &mut Ui, show: &mut Show) {
    let used = show.outputs.iter().any(|o| o.kind == OutputKind::Laser) || show.library.iter().any(|m| m.category == Category::Laser);
    if used && ui.button(format!("{}  Texte laser", icon::TEXT_T)).on_hover_text("Un texte que le laser trace : à poser sur une surface").clicked() {
        show.library.push(media_of(&text_name(FIRST_WORDS), Drawing::Text(FIRST_WORDS.to_owned())));
        show.focus = Focus::Media(show.library.len() - 1);
    }
}

/// For a surface `index` that plays the laser drawing `media`: when no laser
/// output would draw it, and what does not change it.
pub fn surface_notes(ui: &mut Ui, show: &Show, index: usize, media: usize) {
    if show.library.get(media).is_none_or(|m| m.category != Category::Laser) {
        return;
    }
    ui.label(RichText::new("Le laser trace des lignes : les effets, le cadrage, la fusion et les couleurs de l'image n'y changent rien. L'opacité, oui.").small().color(theme::TEXT_FAINT));
    if !crate::laser_draw::is_sent(show, index) {
        ui.label(RichText::new(format!("{}  Aucune sortie « Laser » ne couvre cette surface : ce dessin se voit sur le plan seulement (onglet Sorties).", icon::INFO)).small().color(theme::WARN));
    }
}
