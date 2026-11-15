//! Inspector of one output: where it is sent (a display of this computer,
//! full screen), its resolution, and its calibration — test pattern,
//! rotation and flips, soft edges between projectors, level and delay.
//! The preview at the top is exactly what is sent.

use egui::{RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::canvas_draw::{Scene, Transform};
use crate::layers::Layers;
use crate::model::Show;
use crate::output_window::Monitor;
use crate::outputs::{Destination, Output, Pattern, RESOLUTIONS};
use crate::theme;
use crate::widgets::{choice_button, section_header};

/// Width of the display menu: fixed, so the panel does not grow.
const DESTINATION_WIDTH: f32 = 250.0;

pub fn output_panel(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers, monitors: &[Monitor]) {
    let Some(output) = show.outputs.get(index).cloned() else { return };
    ui.label(RichText::new(format!("{}  {}", output.kind.icon(), output.kind.label())).heading());
    hint(ui, "Une sortie diffuse la zone du plan encadrée en bleu, avec toutes les surfaces qui s'y trouvent. Déplace ou redimensionne le cadre sur le plan.");
    preview(ui, show, layers, &output);
    let editable = show.layout_editable();
    let o = &mut show.outputs[index];
    ui.add(egui::TextEdit::singleline(&mut o.name).desired_width(f32::INFINITY));
    ui.checkbox(&mut o.locked, "Verrouiller le cadre sur le plan");
    destination(ui, o, monitors);
    // Resolution and calibration stay fixed during a show (Live mode).
    ui.add_enabled_ui(editable, |ui| {
        resolution(ui, o, monitors);
        calibration(ui, o);
    });
    quality(ui, show);
}

/// How finely the mock-up computes pictures: sharper costs more CPU.
fn quality(ui: &mut Ui, show: &mut Show) {
    section_header(ui, "Qualité de l'image (maquette)", None);
    ui.horizontal(|ui| {
        for quality in crate::render::Quality::ALL {
            let (w, h) = quality.size();
            if ui.add(choice_button(show.render_quality == quality, quality.label())).on_hover_text(format!("{w} × {h} par surface")).clicked() {
                show.render_quality = quality;
            }
        }
    });
    hint(ui, "La maquette calcule les images sur le processeur : « Haute » est plus nette mais plus lente. Le vrai logiciel calculera tout sur la carte graphique, en pleine résolution.");
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::TEXT_FAINT));
}

fn preview(ui: &mut Ui, show: &Show, layers: &Layers, output: &Output) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, width / output.screen_aspect().max(0.1)), Sense::hover());
    let scene = Scene { show, layers, t: Transform { origin: egui::Pos2::ZERO, zoom: 1.0 }, time: ui.input(|i| i.time) };
    crate::output_view::draw(ui.painter(), &scene, output, rect);
    crate::outputs::preview_frame(ui.painter(), rect);
}

fn destination(ui: &mut Ui, o: &mut Output, monitors: &[Monitor]) {
    section_header(ui, "Diffusion", None);
    let label = |d: Destination| match d {
        Destination::Monitor(i) => monitors.get(i).map_or_else(|| d.label(), |m| m.label(i)),
        other => other.label(),
    };
    let mut chosen = o.destination;
    let mut refresh = false;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("destination")
            .selected_text(label(o.destination))
            .width(DESTINATION_WIDTH)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut chosen, Destination::Preview, label(Destination::Preview));
                ui.selectable_value(&mut chosen, Destination::Window, label(Destination::Window));
                for i in 0..monitors.len() {
                    ui.selectable_value(&mut chosen, Destination::Monitor(i), label(Destination::Monitor(i)));
                }
            });
        refresh = crate::widgets::icon_button(ui, icon::ARROWS_CLOCKWISE, "Relire la liste des écrans (après avoir branché le projecteur)", false).clicked();
    });
    if refresh {
        // Listed again by the main loop on the next frame, for every
        // output at once, so none of them ends up on another screen.
        ui.ctx().data_mut(|d| d.insert_temp(crate::output_window::relist_now(), true));
    }
    if let (Destination::Preview, Some(awaited)) = (o.destination, &o.awaited_screen) {
        ui.label(egui::RichText::new(format!("En attente de l'écran « {} » : elle y retourne dès qu'il est branché.", awaited.name)).color(theme::WARN));
    }
    if chosen != o.destination {
        o.destination = chosen;
        o.awaited_screen = None;
        o.enabled = true;
        // A screen shows its own number of pixels: the output takes it.
        if let Destination::Monitor(i) = chosen
            && let Some(m) = monitors.get(i)
        {
            o.set_resolution((m.width, m.height));
        }
    }
    let sending = o.enabled && o.destination != Destination::Preview;
    let text = if sending { format!("{}  Diffusion en cours · Échap sur la sortie pour l'arrêter", icon::BROADCAST) } else { "Choisis l'écran du projecteur pour diffuser en plein écran.".to_owned() };
    ui.label(RichText::new(text).small().color(if sending { crate::outputs::FRAME } else { theme::TEXT_FAINT }));
    if let Destination::Monitor(i) = o.destination
        && monitors.get(i).is_some_and(|m| m.primary)
    {
        ui.label(RichText::new("Attention : c'est l'écran principal, la sortie va recouvrir l'interface. Échap pour la fermer.").small().color(theme::DANGER));
    }
    ui.checkbox(&mut o.enabled, "Sortie active");
}

fn resolution(ui: &mut Ui, o: &mut Output, monitors: &[Monitor]) {
    let native = match o.destination {
        Destination::Monitor(i) => monitors.get(i).map(|m| (m.width, m.height)),
        _ => None,
    };
    let mut chosen = o.resolution;
    ui.horizontal(|ui| {
        ui.add_sized([crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new("Résolution").color(theme::TEXT_MUTED)));
        let text = |(w, h): (u32, u32)| if Some((w, h)) == native { format!("{w} × {h} · écran") } else { format!("{w} × {h}") };
        egui::ComboBox::from_id_salt("resolution")
            .selected_text(text(o.resolution))
            .show_ui(ui, |ui| {
                for size in native.into_iter().chain(RESOLUTIONS) {
                    ui.selectable_value(&mut chosen, size, text(size));
                }
            });
    });
    ui.horizontal(|ui| {
        ui.add_sized([crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new("Sur mesure").color(theme::TEXT_MUTED)))
            .on_hover_text("Pour un mur LED : sa taille en pixels (par exemple 2304 × 800)");
        ui.add(egui::DragValue::new(&mut chosen.0).range(16..=16384).suffix(" px"));
        ui.label("×");
        ui.add(egui::DragValue::new(&mut chosen.1).range(16..=16384).suffix(" px"));
    });
    if chosen != o.resolution {
        o.set_resolution(chosen);
    }
    if native.is_some_and(|n| n != o.resolution) {
        ui.label(RichText::new("La résolution n'est pas celle de l'écran : l'image est mise à l'échelle, avec des bandes noires si la forme diffère.").small().color(theme::WARN));
    }
    hint(ui, &format!("Zone diffusée : {:.1} × {:.1} m, toujours de la même forme que l'image.", o.region.width(), o.region.height()));
}
fn calibration(ui: &mut Ui, o: &mut Output) {
    let mut turned = false;
    let s = &mut o.settings;
    section_header(ui, "Calage", None);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Mire").color(theme::TEXT_MUTED));
        for pattern in Pattern::ALL {
            if ui.add(choice_button(s.pattern == pattern, pattern.label())).clicked() {
                s.pattern = pattern;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Rotation").color(theme::TEXT_MUTED));
        for (turns, label) in [(0, "0°"), (1, "90°"), (2, "180°"), (3, "270°")] {
            if ui.add(choice_button(s.quarter_turns == turns, label)).clicked() {
                s.quarter_turns = turns;
                turned = true;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut s.flip_h, "Miroir horizontal").on_hover_text("Rétroprojection");
        ui.checkbox(&mut s.flip_v, "Miroir vertical").on_hover_text("Projecteur accroché à l'envers");
    });
    slider(ui, "Luminosité", &mut s.brightness, 0.0..=1.0, "Pour égaliser des projecteurs de puissances différentes");
    section_header(ui, "Fondu de bord (recouvrement)", None);
    hint(ui, "Là où deux projecteurs se recouvrent, chacun s'estompe pour que la somme reste uniforme.");
    slider(ui, "Gauche", &mut s.blend_left, 0.0..=0.5, "Largeur du fondu à gauche, en part de l'image");
    slider(ui, "Droite", &mut s.blend_right, 0.0..=0.5, "Largeur du fondu à droite, en part de l'image");
    slider(ui, "Gamma", &mut s.blend_gamma, 1.0..=3.0, "Courbe du fondu : à régler pour qu'on ne voie plus la bande de recouvrement");
    ui.horizontal(|ui| {
        ui.add_sized([crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new("Retard").color(theme::TEXT_MUTED)));
        ui.add(egui::DragValue::new(&mut s.latency_ms).range(0..=500).suffix(" ms"))
            .on_hover_text("Pour caler cette sortie sur une autre plus lente (processeur LED…). Pas encore appliqué dans la maquette.");
    });
    if turned {
        o.fit_region_to_aspect();
    }
}

fn slider(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, tip: &str) {
    ui.horizontal(|ui| {
        ui.add_sized([crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new(label).color(theme::TEXT_MUTED)));
        ui.add(egui::Slider::new(value, range).max_decimals(2)).on_hover_text(tip);
    });
}
