//! The fixture inspector's colour section and its « Autres canaux » list.
//!
//! The colour line names the real colour system of the selection (« RGBW »,
//! « CMY + roue », « Roue de couleurs »…; the profile's text « hors
//! patch »). The swatches colour every selected fixture on the plan, and
//! reach the DMX through red, green, blue, white and amber emitters and
//! CMY flags: a note says when some fixtures cannot follow them (a colour
//! wheel alone, no colour). With pixel mapping on, others say which
//! fixtures do not take the picture in DMX (a wheel alone) or only its
//! brightness (a dimmer alone, white). An amber without red, green and
//! blue stays at its resting value and is listed with the other channels.
//!
//! « Autres canaux », folded at first, lists by name the channels
//! softlight cannot set yet (blades, such an amber…): read only.
//!
//! Drawn by `fixtures_panel` every frame while fixtures have the focus, on
//! the window's thread.

use egui::{Color32, CornerRadius, RichText, Sense, Ui, Vec2};

use super::{folding_section, rules};
use crate::model::Show;
use crate::state::{Setting, Value};
use crate::theme;
use crate::widgets::origin_chip;

/// Colour presets offered as swatches.
pub const SWATCHES: [(&str, Color32); 8] = [
    ("Blanc", Color32::from_rgb(0xF4, 0xF1, 0xEA)),
    ("Ambre", Color32::from_rgb(0xFF, 0x9A, 0x2E)),
    ("Rouge", Color32::from_rgb(0xFF, 0x2E, 0x3A)),
    ("Magenta", Color32::from_rgb(0xE0, 0x2E, 0xD0)),
    ("Violet", Color32::from_rgb(0x7A, 0x3C, 0xFF)),
    ("Bleu", Color32::from_rgb(0x2E, 0x6B, 0xFF)),
    ("Cyan", Color32::from_rgb(0x2E, 0xD8, 0xFF)),
    ("Vert", Color32::from_rgb(0x3C, 0xE0, 0x6A)),
];
/// Side of a colour swatch.
const SWATCH: f32 = 24.0;
/// The name `real_types` gives an amber channel among the other channels.
const AMBER: &str = "Amber";

/// The colour line and its notes, the swatches (a swatch also stops pixel
/// mapping) and the pixel mapping switch.
pub fn color_section(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    let Some(&first) = selected.first() else { return };
    faint(ui, &rules::color_labels(show, selected).join(" · "));
    let beyond = rules::beyond_swatches(show, selected);
    if beyond > 0 {
        faint(ui, &swatch_note(beyond, selected.len()));
    }
    if rules::other_channels(show, selected).iter().any(|(name, _)| name == AMBER) {
        faint(ui, "L'ambre reste à sa valeur de repos (voir « Autres canaux »).");
    }
    ui.horizontal_wrapped(|ui| {
        for (name, color) in SWATCHES {
            if swatch(ui, color, name) {
                for i in selected {
                    show.set_by_hand(Setting::FixtureColor(*i), Value::Color(color));
                    show.set_by_hand(Setting::FixturePixelMap(*i), Value::Flag(false));
                }
            }
        }
        origin_chip(ui, show, Setting::FixtureColor(first));
    });
    let mut mapped = show.live.flag(Setting::FixturePixelMap(first));
    if ui.checkbox(&mut mapped, "Pixel mapping : prendre l'image des surfaces sous le projecteur").changed() {
        for i in selected {
            show.set_by_hand(Setting::FixturePixelMap(*i), Value::Flag(mapped));
        }
    }
    if mapped {
        for note in picture_notes(show, selected) {
            faint(ui, &note);
        }
    }
}

/// With pixel mapping on, the notes for the selected fixtures of the patch
/// whose DMX does not take the picture's colour.
fn picture_notes(show: &Show, selected: &[usize]) -> Vec<String> {
    let total = selected.len();
    let beyond = rules::beyond_picture(show, selected);
    let brightness = rules::brightness_only(show, selected);
    let mut notes = Vec::new();
    if beyond > 0 {
        notes.push(format!("L'image ne part pas en DMX vers {} (roue de couleurs seule) : seul le plan la prend.", rules::fixtures_text(beyond, total)));
    }
    if brightness > 0 {
        notes.push(format!("Vers {}, seule la luminosité de l'image part en DMX (pas de couleur).", rules::fixtures_text(brightness, total)));
    }
    notes
}

/// The note for `beyond` of the `total` selected fixtures that the
/// swatches do not reach in DMX.
fn swatch_note(beyond: usize, total: usize) -> String {
    format!("Les pastilles ne partent pas en DMX vers {} (roue de couleurs seule ou pas de couleur) : seul le plan prend la couleur.", rules::fixtures_text(beyond, total))
}

/// The folded, read-only list of the channels softlight cannot set yet,
/// when the selection's real types have some.
pub fn other_channels(ui: &mut Ui, show: &Show, selected: &[usize]) {
    let others = rules::other_channels(show, selected);
    if others.is_empty() {
        return;
    }
    folding_section(ui, "Autres canaux", &format!("Autres canaux ({})", others.len()), false, None, |ui| {
        faint(ui, "Pas encore réglables ici : ils restent à leur valeur de repos.");
        for (name, count) in &others {
            let text = if *count < selected.len() { format!("{name} · {count}/{}", selected.len()) } else { name.clone() };
            ui.label(RichText::new(text).color(theme::TEXT_MUTED));
        }
    });
}

/// A small grey line of text.
fn faint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::TEXT_FAINT));
}

/// One colour square; returns whether it was clicked.
fn swatch(ui: &mut Ui, color: Color32, name: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), color);
    if response.hovered() {
        painter.rect_stroke(rect, CornerRadius::same(theme::RADIUS), egui::Stroke::new(1.5, theme::TEXT), egui::StrokeKind::Outside);
    }
    response.on_hover_text(format!("Preset {name}")).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_notes_say_who_does_not_take_its_colour() {
        use crate::model::Kind;
        use crate::patch_bridge::{GroupChoice, add};
        use sl_show::{Fixture, FixtureId, Position, builtin};
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        let types = [builtin::MOVING_HEAD, builtin::DIMMER, builtin::RGB, builtin::LED_BAR_RGB_8];
        let fixtures = (1u32..).zip(types).map(|(id, ty)| Fixture { id: FixtureId(id), name: "P".to_owned(), fixture_type: ty, mode: 0, address: None, position: Position::default() }).collect();
        add(&mut show, &mut patch, fixtures, Kind::LedBar, &GroupChoice::Without).unwrap();
        crate::real_types::sync(&mut show, &patch);
        assert!(picture_notes(&show, &[2, 3]).is_empty(), "colours follow");
        let notes = picture_notes(&show, &[0, 1, 2, 3]);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].contains("1 des 4 projecteurs") && notes[0].contains("roue de couleurs seule"), "{notes:?}");
        assert!(notes[1].contains("luminosité"), "{notes:?}");
        assert!(picture_notes(&show, &[1])[0].contains("ce projecteur"));
    }

    #[test]
    fn the_swatch_note_says_how_many_cannot_follow() {
        assert!(swatch_note(1, 1).contains("vers ce projecteur"));
        assert!(swatch_note(16, 40).contains("vers 16 des 40 projecteurs"));
    }
}
