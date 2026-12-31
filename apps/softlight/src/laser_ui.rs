//! What the screen shows of the lasers (`laser.rs` holds the rules): the
//! « Laser » switch of the top bar, only in a show that has one, and its
//! question; « C'est un laser » in the right-click menu; the inspector's
//! state line and the names it gives a laser's channels; the add dialog's
//! table of channels, to compare with the laser's manual.
//!
//! The switch is off at launch: « Laser coupé ». A click asks first
//! (« Allumer les lasers ? »: nobody in the beams, the laser's key or
//! emergency stop at hand); only « Allumer les lasers » turns it on, never
//! Enter, so a key held for something else cannot. On, it is orange
//! (« Laser allumé ») and one click cuts it, at once. Its right-click
//! assigns a MIDI key or a pad button that only cuts it (« Couper les
//! lasers », `Drives::LaserCut`); a phone has the same button while they
//! are lit. The blackout cuts it too (`Show::follow_lasers`): during one, the question says to lift the
//! blackout first and its button is greyed. While the question is on
//! screen (`asking`) the window runs no shortcut, palette entry nor
//! action; Ctrl+B still answers first. The question waits in egui's
//! memory (UI state only).
//!
//! `top_button` is drawn by `bars::top_bar` and `serve` right after it,
//! every frame of the main window; the others while their panel or menu
//! is drawn. All on the window's thread, under the application's lock.

use egui::{Id, Key, RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::Attribute as Real;

use crate::model::{MidiTarget, Show};
use crate::theme;

/// The question's width, in points.
const WIDTH: f32 = 400.0;

/// Why the lasers cannot be switched on during a blackout.
const BLACKOUT_FIRST: &str = "Le noir d'urgence a coupé les lasers. Relève d'abord le noir (Ctrl+B), puis rallume-les ici (une question est posée avant).";

/// Where the question waits for its answer.
fn pending_id() -> Id {
    Id::new("softlight-allumer-les-lasers")
}

/// Asks « Allumer les lasers ? »: shown by `serve` from the next frame.
pub fn ask(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(pending_id(), true));
}

/// Whether « Allumer les lasers ? » is on screen.
#[must_use]
pub fn asking(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.get_temp::<bool>(pending_id()).is_some())
}

/// The switch of the top bar, when the show has a laser: « Laser coupé »
/// (a click asks before turning it on) or, orange, « Laser allumé » (a
/// click cuts it); its right-click assigns « Couper les lasers » to a
/// control. `short`: « Laser » alone, its icon and colour saying which.
pub fn top_button(ui: &mut Ui, show: &mut Show, short: bool) {
    if !show.has_laser() {
        return;
    }
    let (text, fill, color, hint) = if show.laser_on {
        let held = if show.master <= 0.0 { "\nRetenus pour l'instant par le master à 0 : ils reviennent quand il remonte." } else { "" };
        (format!("{} {}", icon::SPARKLE, if short { "Laser" } else { "Laser allumé" }), theme::WARN, theme::BG_CANVAS, format!("Les lasers s'allument dès que les scènes, les cues ou les timelines le demandent.{held}\nLe noir d'urgence les coupe pour de bon.\nCliquer pour les couper, tout de suite."))
    } else if show.blackout {
        (format!("{} {}", icon::PROHIBIT, if short { "Laser" } else { "Laser coupé" }), theme::BG_CARD, theme::TEXT, BLACKOUT_FIRST.to_owned())
    } else {
        (format!("{} {}", icon::PROHIBIT, if short { "Laser" } else { "Laser coupé" }), theme::BG_CARD, theme::TEXT, "Les lasers sont coupés : rien ne sort, quoi que demande le show. Cliquer pour les allumer (une question est posée avant).".to_owned())
    };
    let hint = format!("{hint}\nClic droit : une touche MIDI ou un bouton de la manette pour les couper (jamais pour les allumer).");
    let button = ui.add(egui::Button::new(RichText::new(text).color(color)).fill(fill)).on_hover_text(hint);
    if button.clicked() {
        if show.laser_on {
            show.cut_lasers();
        } else {
            ask(ui.ctx());
        }
    }
    crate::midi_list::assign_menu(&button, show, MidiTarget::laser_cut);
}

/// Says why a laser box just cut the lasers (`laser_output`). Shows
/// « Allumer les lasers ? » while it waits; turns them on when
/// « Allumer les lasers » is clicked. Dropped by « Annuler », Escape, a
/// click beside it, or a show that has no laser any more.
pub fn serve(ctx: &egui::Context, show: &mut Show) {
    if let Some(why) = show.laser_boxes.take_cut() {
        crate::files::notify(ctx, why, true);
    }
    if !asking(ctx) {
        return;
    }
    if !show.has_laser() || show.laser_on {
        ctx.data_mut(|d| d.remove::<bool>(pending_id()));
        return;
    }
    let (mut yes, mut no) = (false, false);
    let modal = egui::Modal::new(Id::new("softlight-allumer-les-lasers-question")).show(ctx, |ui| {
        ui.set_width(WIDTH);
        ui.heading("Allumer les lasers ?");
        ui.add_space(theme::UNIT * 0.5);
        ui.label("Les lasers du show s'allumeront dès que les scènes, les cues ou les timelines le demandent.");
        ui.add_space(theme::UNIT * 0.5);
        ui.label(RichText::new("Avant : personne dans les faisceaux ni dans leur direction, la clé ou l'arrêt d'urgence du laser à portée de main. softlight n'est pas un dispositif de sécurité.").color(theme::WARN));
        if show.blackout {
            ui.add_space(theme::UNIT * 0.5);
            ui.label(RichText::new(BLACKOUT_FIRST).strong());
        }
        ui.add_space(theme::UNIT);
        ui.horizontal(|ui| {
            let light = egui::Button::new(RichText::new(format!("{}  Allumer les lasers", icon::SPARKLE)).color(theme::BG_CANVAS)).fill(theme::WARN);
            yes = ui.add_enabled(!show.blackout, light).on_disabled_hover_text("Relève d'abord le noir d'urgence (Ctrl+B).").clicked();
            no = ui.add(egui::Button::new("Annuler").shortcut_text("Échap")).clicked();
        });
    });
    let escape = ctx.input(|i| i.key_pressed(Key::Escape));
    if yes && !escape {
        show.light_lasers();
    }
    if yes || no || escape || modal.should_close() {
        ctx.data_mut(|d| d.remove::<bool>(pending_id()));
    }
}

/// « C'est un laser », ticked while fixture `index` is one, in its menu:
/// marks or unmarks `fixtures` (those the menu acts on). Greyed in Live.
pub fn menu_entry(ui: &mut Ui, show: &mut Show, index: usize, fixtures: &[usize]) {
    let mut ticked = show.is_laser(index);
    let entry = ui
        .add_enabled(show.patch_editable(), egui::Checkbox::new(&mut ticked, format!("C'est un laser ({})", fixtures.len())))
        .on_hover_text("Un laser reste coupé tant que le bouton « Laser » de la barre du haut n'est pas allumé, quoi que demande le show. Son obturateur suit son intensité.")
        .on_disabled_hover_text(crate::edit_rules::PATCH_LOCKED);
    if entry.changed() {
        show.set_laser(fixtures, ticked);
        ui.close();
    }
}

/// The inspector's line about the lasers among the `selected` fixtures:
/// cut, on, or held by the blackout or the master. Nothing when none is a
/// laser.
pub fn state_line(ui: &mut Ui, show: &Show, selected: &[usize]) {
    let lasers = selected.iter().filter(|i| show.is_laser(**i)).count();
    if lasers == 0 {
        return;
    }
    let which = if lasers == selected.len() { String::new() } else { format!(" ({lasers} sur {})", selected.len()) };
    let (text, color) = match (show.laser_on, show.lasers_armed()) {
        (false, _) if show.blackout => (format!("{} Laser coupé{which} par le noir d'urgence : une fois le noir levé, rallume-le avec le bouton « Laser coupé » en haut.", icon::PROHIBIT), theme::TEXT_MUTED),
        (false, _) => (format!("{} Laser coupé{which} : rien ne sort. Pour l'allumer : bouton « Laser coupé » en haut.", icon::PROHIBIT), theme::TEXT_MUTED),
        (true, true) => (format!("{} Laser allumé{which} : il s'allume avec son intensité.", icon::SPARKLE), theme::WARN),
        (true, false) => (format!("{} Laser allumé{which}, retenu par le master à 0.", icon::SPARKLE), theme::TEXT_MUTED),
    };
    ui.label(RichText::new(text).small().color(color));
}

/// The name a laser's row takes in the inspector: its pattern, the
/// pattern's rotation, its size and its colour have no gobo, zoom or
/// wheel on a laser. `None`: the attribute keeps its own.
#[must_use]
pub const fn row_name(attribute: crate::fixtures::Attribute) -> Option<&'static str> {
    use crate::fixtures::Attribute as A;
    match attribute {
        A::Gobo1 => Some("Motif"),
        A::Gobo1Rotation => Some("Rotation"),
        A::Zoom => Some("Taille"),
        A::ColorWheel => Some("Couleur"),
        _ => None,
    }
}

/// A patch channel's use, in French, as a laser's manual would name it.
fn channel_name(attribute: &Real) -> String {
    let name = match attribute {
        Real::Dimmer => "Intensité",
        Real::Shutter => "Obturateur (marche, arrêt)",
        Real::Pan => "Pan",
        Real::Tilt => "Tilt",
        Real::PanTiltSpeed => "Vitesse pan et tilt",
        Real::Red => "Rouge",
        Real::Green => "Vert",
        Real::Blue => "Bleu",
        Real::White => "Blanc",
        Real::Amber => "Ambre",
        Real::Cto => "Température de couleur",
        Real::ColorWheel => "Couleur",
        Real::Gobo1 => "Motif",
        Real::Gobo1Rotation => "Rotation du motif",
        Real::Gobo2 => "Second motif",
        Real::Prism => "Prisme",
        Real::PrismRotation => "Rotation du prisme",
        Real::Iris => "Iris",
        Real::Frost => "Diffusion",
        Real::Zoom => "Taille",
        Real::Focus => "Netteté",
        Real::Control => "Commandes",
        Real::Other(name) if name == "NoFeature" => "Laissé à 0",
        Real::Other(name) => name.as_str(),
    };
    name.to_owned()
}

/// The add dialog's table for a laser: each channel of `mode` in order,
/// its use and its named ranges in 0..255, to compare with the laser's own
/// manual before patching it.
pub fn channel_table(ui: &mut Ui, mode: &sl_show::Mode) {
    ui.label(RichText::new("Compare avec la notice du laser : même ordre, mêmes valeurs. Sinon, choisis un autre mode.").small().color(theme::TEXT_FAINT));
    egui::ScrollArea::vertical().max_height(220.0).id_salt("canaux-du-laser").show(ui, |ui| {
        egui::Grid::new("canaux-laser").num_columns(3).striped(true).spacing([theme::UNIT * 1.5, theme::UNIT * 0.5]).show(ui, |ui| {
            for channel in &mode.channels {
                ui.label(RichText::new(format!("{}", channel.offset + 1)).monospace().color(theme::TEXT_MUTED));
                ui.label(channel_name(&channel.attribute));
                let parts: Vec<String> = channel.functions.all().iter().map(|f| format!("{} {}–{}", f.name, f.range.from / 257, f.range.to / 257)).collect();
                ui.label(RichText::new(parts.join(" · ")).small().color(theme::TEXT_MUTED));
                ui.end_row();
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_channel_of_the_built_in_lasers_has_a_french_name() {
        let types = sl_show::builtin::types();
        let lasers = [&types[sl_show::builtin::LASER], &types[sl_show::builtin::SHOWNET]];
        for channel in lasers.iter().flat_map(|t| &t.modes).flat_map(|m| &m.channels) {
            let name = channel_name(&channel.attribute);
            assert!(!name.is_empty() && !name.contains("Gobo") && !name.contains("Zoom") && name != "NoFeature", "{name}");
        }
        assert_eq!(row_name(crate::fixtures::Attribute::Gobo1), Some("Motif"));
        assert_eq!(row_name(crate::fixtures::Attribute::Pan), None);
    }
}
