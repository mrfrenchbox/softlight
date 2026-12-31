//! Inspector of one output: its type, where it is sent (a display of this
//! computer, full screen, or a test window), its picture size, and its
//! calibration — test pattern, rotation and flips, level, delay; for a
//! projector, keystone, soft edges and black level (`projector`); for an
//! LED wall, its cabinets, pitch and place in its processor's picture
//! (`led`); for a laser, its box, speed and forbidden zones (`laser`). The preview at the top is exactly what is sent; a projector's
//! keystone corners are dragged there (`preview`). At the bottom, the
//! actions on the whole output, then the picture quality of every surface,
//! for the whole show.
//!
//! `output_panel` is drawn by `inspector::inspector` while an output has
//! the focus (`Focus::Output`), every frame, on the window's thread. Its
//! preview draws the output's whole picture each frame, with the same
//! code as the output windows (`output_view::draw`).

mod laser;
mod led;
mod network;
mod preview;
mod projector;

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use crate::layers::Layers;
use crate::model::Show;
use crate::output_window::Monitor;
use crate::outputs::ops::{self, OutputAction};
use crate::outputs::{Destination, Output, OutputKind, Pattern, RESOLUTIONS};
use crate::theme;
use crate::widgets::{choice_button, section_header};

/// Width of the display menu: fixed, so the panel does not grow.
const DESTINATION_WIDTH: f32 = 250.0;

/// The panel of one output (`index` in `show.outputs`). `monitors`: the
/// displays, for its destination and its resolution.
pub fn output_panel(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers, monitors: &[Monitor]) {
    let Some(output) = show.outputs.get(index).cloned() else { return };
    ui.label(RichText::new(format!("{}  {}", output.kind.icon(), output.kind.label())).heading());
    hint(ui, "Une sortie diffuse la zone du plan encadrée en bleu, avec toutes les surfaces qui s'y trouvent. Déplace ou redimensionne le cadre sur le plan.");
    let editable = show.layout_editable();
    kind_choice(ui, show, index, output.kind);
    preview::preview(ui, show, layers, index);
    let video_on = show.video_on;
    // The zone keeps its shape in Live mode and while its frame is locked:
    // resolution and rotation would reshape it, and a newly chosen screen
    // does not resize it then (the warning below says the sizes differ).
    let reshapable = editable && !show.is_locked(crate::edit_rules::PlanItem::Output(index));
    let Some(o) = show.outputs.get_mut(index) else { return };
    ui.add(egui::TextEdit::singleline(&mut o.name).desired_width(f32::INFINITY));
    ui.checkbox(&mut o.locked, "Verrouiller le cadre sur le plan");
    if o.kind == OutputKind::Laser {
        laser::device(ui, show, index);
    } else {
        destination(ui, o, monitors, video_on, reshapable);
        network::network(ui, o, video_on, show.ndi_outputs.get(&output.id));
    }
    let Some(o) = show.outputs.get_mut(index) else { return };
    // Sizes and calibration stay fixed during a show (Live mode).
    ui.add_enabled_ui(editable, |ui| {
        match o.kind {
            OutputKind::Projector => {
                ui.add_enabled_ui(reshapable, |ui| resolution(ui, o, monitors));
            }
            OutputKind::LedScreen => led::wall(ui, o, monitors, reshapable),
            OutputKind::Laser => {}
        }
        calibration(ui, o, reshapable);
    });
    ui.add_enabled_ui(editable, |ui| match show.outputs.get(index).map(|o| o.kind) {
        Some(OutputKind::Projector) => projector::calibration(ui, show, index),
        Some(OutputKind::LedScreen) => led::projector_leftovers(ui, show, index),
        Some(OutputKind::Laser) => laser::zones(ui, show, index),
        None => {}
    });
    actions(ui, show, index);
    if output.kind != OutputKind::Laser {
        quality(ui, show);
    }
}

/// « Vidéoprojecteur » or « Écran LED »: changes the type, keeping the
/// zone, the picture size and every setting.
fn kind_choice(ui: &mut Ui, show: &mut Show, index: usize, current: OutputKind) {
    let mut chosen = None;
    ui.add_enabled_ui(show.layout_editable(), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Type").color(theme::TEXT_MUTED));
            for kind in OutputKind::ALL {
                if ui.add(choice_button(kind == current, &format!("{}  {}", kind.icon(), kind.label()))).clicked() {
                    chosen = Some(kind);
                }
            }
        });
    });
    if let Some(kind) = chosen.filter(|k| *k != current) {
        ops::run(ui.ctx(), show, OutputAction::SetKind(index, kind));
    }
}

/// Duplicate and delete, as in the list's right-click menu.
fn actions(ui: &mut Ui, show: &mut Show, index: usize) {
    section_header(ui, "Sortie", None);
    let mut chosen = None;
    ui.horizontal(|ui| {
        let duplicate = OutputAction::Duplicate(index);
        if ui.add_enabled(ops::refusal(show, duplicate).is_none(), egui::Button::new(format!("{}  Dupliquer", icon::COPY))).clicked() {
            chosen = Some(duplicate);
        }
        let delete = OutputAction::Delete(index);
        let refused = ops::refusal(show, delete);
        if ui
            .add_enabled(refused.is_none(), egui::Button::new(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::DANGER)))
            .on_disabled_hover_text(refused.unwrap_or_default())
            .clicked()
        {
            chosen = Some(delete);
        }
    });
    if let Some(action) = chosen {
        ops::run(ui.ctx(), show, action);
    }
}

/// How finely surface pictures are computed, for the whole show
/// (`Show::render_quality`, a size per surface): sharper costs the
/// graphics card more video memory and time per frame.
fn quality(ui: &mut Ui, show: &mut Show) {
    section_header(ui, "Qualité de l'image", None);
    ui.horizontal(|ui| {
        for quality in crate::render::Quality::ALL {
            let (w, h) = quality.size();
            if ui.add(choice_button(show.render_quality == quality, quality.label())).on_hover_text(format!("{w} × {h} par surface")).clicked() {
                show.render_quality = quality;
            }
        }
    });
    hint(ui, "Taille à laquelle la carte graphique calcule l'image de chaque surface : elle va jusqu'à « 4K », pour des vidéos 4K sur des sorties 4K. Plus elle est nette, plus elle demande à la carte (mémoire et temps de calcul), surtout avec plusieurs surfaces. Les vidéos sont décodées à cette taille au plus.");
}

/// Below this many times a second, a delayed picture moves by steps: the
/// inspector says how often it is renewed (`output_delay::rate`).
const SMOOTH_RATE: f64 = 50.0;

/// What the inspector says under « Retard » for an output of `resolution`
/// delayed by `latency_ms`, when its picture moves by steps.
fn delay_note(latency_ms: u32, resolution: (u32, u32)) -> Option<String> {
    let rate = crate::output_delay::rate(latency_ms, resolution).filter(|rate| *rate < SMOOTH_RATE)?;
    Some(format!("Image retardée renouvelée environ {rate:.0} fois par seconde : la carte graphique garde moins d'images pour une sortie de cette taille."))
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::TEXT_FAINT));
}

/// The screen the output goes to. It is shown there only while the
/// "Vidéo" button of the top bar is on (`video_on`). `reshapable`: whether
/// a chosen screen may give a projector its resolution (and so reshape the
/// zone); not in Live mode nor on a locked frame. An LED wall keeps its
/// size: the screen is its processor's picture.
fn destination(ui: &mut Ui, o: &mut Output, monitors: &[Monitor], video_on: bool, reshapable: bool) {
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
        choose_destination(o, chosen, monitors, reshapable);
    }
    let (text, color) = sending_state(o, video_on);
    ui.label(RichText::new(text).small().color(color));
    if let Destination::Monitor(i) = o.destination
        && monitors.get(i).is_some_and(|m| m.primary)
    {
        ui.label(RichText::new("Attention : c'est l'écran principal, la sortie va recouvrir l'interface. Échap pour la fermer.").small().color(theme::DANGER));
    }
    ui.checkbox(&mut o.enabled, "Sortie active");
}

/// Sends the output to `chosen`. A projector takes its screen's own number
/// of pixels, unless its zone may not change shape now (`reshapable`); an
/// LED wall never changes size: the screen becomes its processor's
/// picture.
fn choose_destination(o: &mut Output, chosen: Destination, monitors: &[Monitor], reshapable: bool) {
    o.destination = chosen;
    o.awaited_screen = None;
    o.enabled = true;
    let Destination::Monitor(i) = chosen else { return };
    let Some(m) = monitors.get(i) else { return };
    match o.kind {
        OutputKind::Projector if reshapable => o.set_resolution((m.width, m.height)),
        // A wall the user chose to scale stays scaled; one from an older
        // show is placed pixel for pixel from now on.
        OutputKind::LedScreen if o.led.is_none() => o.set_wall(crate::outputs::LedWall { pixel_exact: true, ..o.wall() }),
        _ => {}
    }
    o.screen_is((m.width, m.height));
}

/// What the output does now, and its colour: shown on its screen, ready
/// but waiting for the "Vidéo" button, or not assigned to a screen (the
/// network then says how it is doing, `network`).
fn sending_state(o: &Output, video_on: bool) -> (String, egui::Color32) {
    let assigned = o.enabled && o.destination != Destination::Preview;
    match (assigned, video_on) {
        (true, true) => (format!("{}  Diffusion en cours · Échap sur la sortie pour l'arrêter (hors mode Live)", icon::BROADCAST), crate::outputs::FRAME),
        (true, false) => (format!("{}  Prête : la vidéo est arrêtée, bouton « Vidéo » en haut pour l'afficher sur son écran", icon::PAUSE), theme::WARN),
        (false, _) => ("Choisis l'écran du projecteur pour diffuser en plein écran.".to_owned(), theme::TEXT_FAINT),
    }
}

/// A projector's size in pixels: its screen's own, a common one, or typed.
/// The zone on the plan keeps the picture's proportions.
fn resolution(ui: &mut Ui, o: &mut Output, monitors: &[Monitor]) {
    let native = match o.destination {
        Destination::Monitor(i) => monitors.get(i).map(|m| (m.width, m.height)),
        _ => None,
    };
    let mut chosen = o.resolution;
    ui.horizontal(|ui| {
        label(ui, "Résolution");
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
        label(ui, "Sur mesure");
        ui.add(egui::DragValue::new(&mut chosen.0).range(16..=16384).clamp_existing_to_range(false).suffix(" px"));
        ui.label("×");
        ui.add(egui::DragValue::new(&mut chosen.1).range(16..=16384).clamp_existing_to_range(false).suffix(" px"));
    });
    if chosen != o.resolution {
        o.set_resolution(chosen);
    }
    if native.is_some_and(|n| n != o.resolution) {
        ui.label(RichText::new("La résolution n'est pas celle de l'écran : l'image est mise à l'échelle, avec des bandes noires si la forme diffère.").small().color(theme::WARN));
    }
    hint(ui, &format!("Zone diffusée : {:.1} × {:.1} m, toujours de la même forme que l'image.", o.region.width(), o.region.height()));
}

/// A row's name, in the inspector's label column.
fn label(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add_sized([crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new(text).color(theme::TEXT_MUTED)))
}

/// Test pattern, rotation, mirrors, brightness and delay, for both kinds.
/// A quarter turn reshapes the zone to the turned picture's proportions,
/// so the rotation changes only when `reshapable` (not in Live mode nor
/// on a locked frame).
fn calibration(ui: &mut Ui, o: &mut Output, reshapable: bool) {
    let mut turned = false;
    let kind = o.kind;
    let s = &mut o.settings;
    section_header(ui, "Calage", None);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Mire").color(theme::TEXT_MUTED));
        for pattern in Pattern::offered(kind) {
            if ui.add(choice_button(s.pattern == *pattern, pattern.label())).clicked() {
                s.pattern = *pattern;
            }
        }
    });
    ui.add_enabled_ui(reshapable, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Rotation").color(theme::TEXT_MUTED))
                .on_hover_text("Tourne l'image. Projecteur accroché à l'envers : 180°. Projecteur posé sur le côté : 90° ou 270°.");
            for (turns, label) in [(0, "0°"), (1, "90°"), (2, "180°"), (3, "270°")] {
                if ui.add(choice_button(s.quarter_turns == turns, label)).clicked() {
                    s.quarter_turns = turns;
                    turned = true;
                }
            }
        });
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut s.flip_h, "Miroir horizontal").on_hover_text("Image retournée de gauche à droite. Rétroprojection : projecteur derrière l'écran.");
        ui.checkbox(&mut s.flip_v, "Miroir vertical").on_hover_text("Image retournée de haut en bas. Projecteur accroché à l'envers : Rotation 180°, pas un miroir.");
    });
    let (power, tip) = if kind == OutputKind::Laser { ("Puissance", "Ce que le laser donne au plus. Commence bas pour caler, monte ensuite.") } else { ("Luminosité", "Pour égaliser des projecteurs de puissances différentes") };
    slider(ui, power, &mut s.brightness, 0.0..=1.0, tip);
    if kind == OutputKind::Laser {
        // Neither a delay nor a graphics card's picture: lines, sent at once.
        if turned {
            o.fit_region_to_aspect();
        }
        return;
    }
    ui.horizontal(|ui| {
        label(ui, "Retard");
        ui.add(egui::DragValue::new(&mut s.latency_ms).range(0..=crate::output_delay::MAX_LATENCY_MS).clamp_existing_to_range(false).suffix(" ms")).on_hover_text(
            "Montre l'image de cette sortie plus tard (500 ms au plus), pour la caler sur une autre plus lente : processeur LED, projecteur… L'aperçu n'est pas retardé, le noir d'urgence jamais.",
        );
    });
    if let Some(note) = delay_note(s.latency_ms, o.resolution) {
        hint(ui, &note);
    }
    if turned {
        o.fit_region_to_aspect();
    }
}

/// A labelled slider, for the calibration sections. A value past its ends
/// (an older or a hand-edited file) is shown, and changed only by the user.
fn slider(ui: &mut Ui, name: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, tip: &str) {
    ui.horizontal(|ui| {
        label(ui, name);
        ui.add(egui::Slider::new(value, range).clamping(egui::SliderClamping::Edits).max_decimals(2)).on_hover_text(tip);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Rect, Vec2};

    fn screen() -> Vec<Monitor> {
        vec![Monitor { name: "Processeur".to_owned(), width: 1920, height: 1080, primary: false, refresh_hz: 60.0 }]
    }

    #[test]
    fn a_long_delay_on_a_large_output_says_how_often_its_picture_changes() {
        let note = delay_note(500, (3840, 2160)).unwrap_or_default();
        assert!(note.contains("environ 12 fois par seconde"), "{note}");
        assert_eq!(delay_note(500, (1920, 1080)), None, "full HD: every frame at 60 Hz");
        assert_eq!(delay_note(100, (3840, 2160)), None, "a short delay");
        assert_eq!(delay_note(0, (3840, 2160)), None, "no delay");
    }

    #[test]
    fn choosing_a_screen_never_changes_an_led_wall_s_pixels() {
        let mut o = Output::new_led_wall("Mur", Pos2::new(10.0, 5.0));
        let (size, zone) = (o.resolution, o.region);
        choose_destination(&mut o, Destination::Monitor(0), &screen(), true);
        assert_eq!((o.resolution, o.region), (size, zone));
        assert_eq!(o.wall().input, (1920, 1080), "the screen is the processor's picture");
        assert!(o.pixel_exact());
    }

    #[test]
    fn a_wall_the_user_wants_scaled_stays_scaled_on_another_screen() {
        let mut o = Output::new_led_wall("Mur", Pos2::new(10.0, 5.0));
        o.set_wall(crate::outputs::LedWall { pixel_exact: false, ..o.wall() });
        choose_destination(&mut o, Destination::Monitor(0), &screen(), true);
        assert!(!o.pixel_exact(), "« Pixel pour pixel » was unticked by hand");
    }

    #[test]
    fn an_older_wall_is_placed_pixel_for_pixel_once_given_its_processor_s_screen() {
        let mut o = Output::new("Mur", OutputKind::LedScreen, Rect::from_min_size(Pos2::ZERO, Vec2::new(9.6, 4.0)), (960, 400));
        choose_destination(&mut o, Destination::Monitor(0), &screen(), true);
        assert!(o.pixel_exact());
        assert_eq!((o.resolution, o.wall().input), ((960, 400), (1920, 1080)));
    }

    #[test]
    fn a_projector_takes_its_screen_s_pixels_unless_its_zone_may_not_change() {
        let projector = || Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(4.0, 3.0)), (1400, 1050));
        let mut o = projector();
        choose_destination(&mut o, Destination::Monitor(0), &screen(), true);
        assert_eq!(o.resolution, (1920, 1080));
        let mut locked = projector();
        choose_destination(&mut locked, Destination::Monitor(0), &screen(), false);
        assert_eq!(locked.resolution, (1400, 1050));
    }

    /// The panel of every output drawn a few frames, as when the user
    /// clicks through them, without touching anything.
    fn look_at_every_output(show: &mut Show, monitors: &[Monitor]) {
        let (ctx, layers) = (egui::Context::default(), Layers::default());
        for index in 0..show.outputs.len() {
            for _ in 0..3 {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 1600.0))), ..Default::default() };
                let mut full = ctx.run_ui(input, |ui| output_panel(ui, show, index, &layers, monitors));
                // No graphics card here: the font atlas is never uploaded.
                full.textures_delta.clear();
            }
        }
    }

    #[test]
    fn opening_an_output_s_inspector_never_changes_the_show() {
        let mut show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
        // Every sort of output: an older LED screen on a processor's screen
        // and too big for a cabinet, a new wall, and values past the fields'
        // ranges, as an older or a hand-edited file may hold.
        show.outputs[0].destination = Destination::Monitor(0);
        show.outputs.push(Output::new_led_wall("Mur", Pos2::new(4.0, 4.0)));
        let mut odd = Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(4.0, 3.0)), (8, 20_000));
        odd.settings.edges.left = crate::outputs::Edge { width: 0.8, curve: 9.0 };
        odd.settings.blend_gamma = 6.0;
        odd.settings.black_level = 0.9;
        odd.settings.brightness = 1.4;
        odd.settings.latency_ms = 900;
        show.outputs.push(odd);
        let mut wide_pitch = Output::new_led_wall("Grand mur", Pos2::new(4.0, 4.0));
        wide_pitch.led = Some(crate::outputs::LedWall { columns: 200, cabinet: (8, 4096), pitch_mm: 80.0, position: (50_000, 0), ..wide_pitch.wall() });
        show.outputs.push(wide_pitch);
        for mode in [crate::model::Mode::Edit, crate::model::Mode::Live] {
            show.mode = mode;
            let before = crate::document::to_text(&show, &screen()).unwrap();
            look_at_every_output(&mut show, &screen());
            let after = crate::document::to_text(&show, &screen()).unwrap();
            assert!(before == after, "{mode:?} mode: looking changed the show\nbefore {before}\nafter  {after}");
        }
    }
}
