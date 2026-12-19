//! Bottom panel, left side: the scenes (whole states, launched one at a
//! time, Go plays the next) and the cues (a few settings or an animation,
//! played on top). The right side shows the timeline of the chosen one.
//!
//! `bottom_panel` is drawn by `panels::bottom_panel` while « Scènes · Cues
//! · Timelines » is chosen, every frame, on the window's thread.

use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::midi_list::assign_menu;
use crate::model::{Clip, Focus, MidiTarget, Show, TriggerMode};
use crate::theme;
use crate::timeline_ui;

/// Width of the scene and cue lists.
const LIST_WIDTH: f32 = 330.0;
/// Height of a scene or cue card.
const CARD_HEIGHT: f32 = 34.0;

/// Scene and cue lists on the left, the timeline editor on the right, each
/// scrolling on its own.
pub fn bottom_panel(ui: &mut Ui, show: &mut Show) {
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(LIST_WIDTH);
            egui::ScrollArea::vertical()
                .id_salt("clips")
                .auto_shrink(false)
                .show(ui, |ui| {
                    scenes(ui, show);
                    ui.add_space(theme::UNIT);
                    cues(ui, show);
                });
        });
        ui.separator();
        ui.vertical(|ui| {
            egui::ScrollArea::vertical()
                .id_salt("timeline")
                .auto_shrink(false)
                .show(ui, |ui| timeline_ui::timeline_editor(ui, show));
        });
    });
}

/// The scenes, under Go, « Mettre à jour » and « Enregistrer ». A click
/// launches one; a double-click or right-click opens it in the inspector
/// and the timeline.
fn scenes(ui: &mut Ui, show: &mut Show) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("SCÈNES")
                .small()
                .strong()
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let go = egui::Button::new(RichText::new(format!("{}  Go", icon::PLAY)).strong())
                .fill(theme::ACCENT_SOFT);
            let go = ui.add(go).on_hover_text("Scène suivante du conducteur (G) · clic droit : l'assigner au MIDI");
            if go.clicked() {
                show.go();
            }
            assign_menu(&go, show, MidiTarget::go);
            let modified = show.scene_modified();
            if ui
                .add_enabled(
                    modified,
                    egui::Button::new(format!("{}  Mettre à jour", icon::FLOPPY_DISK)),
                )
                .on_hover_text("Écrire les changements dans la scène en cours (Ctrl+U)")
                .clicked()
            {
                show.update_scene();
            }
            if ui
                .button(format!("{}  Enregistrer", icon::PLUS))
                .on_hover_text("Mémoriser tout ce qui joue comme nouvelle scène (Ctrl+Alt+S)")
                .clicked()
            {
                show.store_scene();
            }
        });
    });
    for index in 0..show.scenes.len() {
        let current = show.current_scene == Some(index);
        let scene = &show.scenes[index];
        let lanes = scene.timeline.lanes.len();
        let mut detail = if lanes > 0 {
            format!("{} timeline · {lanes} réglage(s)", icon::WAVE_SINE)
        } else {
            "fixe".to_owned()
        };
        if scene.skip_auto {
            detail.push_str(" · hors auto");
        }
        let modified = current && show.scene_modified();
        let response = card(
            ui,
            &format!("{}  {}", index + 1, scene.name),
            &detail,
            (current, show.clip == Some(Clip::Scene(index))),
            modified,
        );
        if response.clicked() {
            show.launch_scene(index);
        }
        if response.secondary_clicked() || response.double_clicked() {
            show.clip = Some(Clip::Scene(index));
            show.focus = Focus::Scene(index);
        }
        assign_menu(&response, show, || MidiTarget::scene(index));
        response.on_hover_text("Clic : lancer · Double-clic : régler et voir sa timeline · Clic droit : l'assigner au MIDI");
    }
}

/// The cues, and a new one from the selection. A click starts or stops
/// one; a double-click or right-click opens it.
fn cues(ui: &mut Ui, show: &mut Show) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("CUES")
                .small()
                .strong()
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(format!("{}  Depuis la sélection", icon::PLUS))
                .on_hover_text(
                    "Nouvelle cue avec les réglages des projecteurs ou de la surface sélectionnés",
                )
                .clicked()
            {
                show.new_cue_from_selection();
            }
        });
    });
    for index in 0..show.cues.len() {
        let running = show.cue_running(index);
        // Lis tout ce qu'il faut de la cue avant toute modification mutable de show.
        let (trigger, state_len, has_animation, cue_name, is_clip_cue) = {
            let cue = &show.cues[index];
            (
                cue.trigger,
                cue.state.len(),
                !cue.timeline.lanes.is_empty(),
                cue.name.clone(),
                show.clip == Some(Clip::Cue(index)),
            )
        };
        let mut detail = if trigger == TriggerMode::Held {
            format!("{} réglage(s) · tenue", state_len)
        } else {
            format!("{} réglage(s)", state_len)
        };
        if has_animation {
            detail.push_str(&format!(" · {} animation", icon::WAVE_SINE));
        }
        let response = card(
            ui,
            &format!("{}  {}", icon::LIGHTNING, cue_name),
            &detail,
            (running, is_clip_cue),
            false,
        );
        // Une cue tenue se lance quand le clic commence sur sa carte et
        // s'arrête au relâché, même si la souris a quitté la carte entre-
        // temps (`DesignApp::frame` arrête aussi tout relâché vu
        // quand ce panneau n'est pas affiché : `Show::release_mouse_cues`).
        let pointer_down = response.is_pointer_button_down_on();
        let was_pressed = show.mouse_pressed_cues.contains(&index);
        if pointer_down && !was_pressed && trigger == TriggerMode::Held {
            show.start_cue(index);
            show.mouse_pressed_cues.insert(index);
        }
        if !pointer_down && was_pressed && trigger == TriggerMode::Held {
            show.stop_cue(index);
            show.mouse_pressed_cues.remove(&index);
        }
        if trigger != TriggerMode::Held {
            show.mouse_pressed_cues.remove(&index);
        }
        if response.clicked() && trigger != TriggerMode::Held {
            show.toggle_cue(index);
            if let Some(note) = show.covered_cue_note(index) {
                crate::files::notify(ui.ctx(), note, false);
            }
        }
        if response.secondary_clicked() || response.double_clicked() {
            show.clip = Some(Clip::Cue(index));
            show.focus = Focus::Cue(index);
        }
        assign_menu(&response, show, || MidiTarget::cue(index));
        response
            .on_hover_text("Clic : lancer / arrêter · Double-clic : régler et voir son animation · Clic droit : l'assigner au MIDI");
    }
    ui.label(RichText::new("Une cue s'ajoute par-dessus la scène sans l'effacer ; si deux cues touchent le même réglage, la plus récente gagne.").small().color(theme::TEXT_FAINT));
}

/// A clickable card: title, detail, lit when active, outlined when edited.
fn card(
    ui: &mut Ui,
    title: &str,
    detail: &str,
    (active, editing): (bool, bool),
    modified: bool,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), CARD_HEIGHT), Sense::click());
    let painter = ui.painter();
    let fill = if active {
        theme::ACCENT_SOFT
    } else if response.hovered() {
        theme::BG_HOVER
    } else {
        theme::BG_CARD
    };
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
    if editing {
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme::RADIUS),
            Stroke::new(1.0, theme::TEXT_MUTED),
            StrokeKind::Inside,
        );
    }
    let color = if active { theme::ACCENT } else { theme::TEXT };
    painter.text(
        rect.left_center() + Vec2::new(10.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        theme::body_font(),
        color,
    );
    painter.text(
        rect.right_center() - Vec2::new(10.0, 0.0),
        Align2::RIGHT_CENTER,
        detail,
        theme::small_font(),
        theme::TEXT_FAINT,
    );
    if modified {
        let dot = Rect::from_center_size(rect.right_top() + Vec2::new(-8.0, 8.0), Vec2::splat(6.0));
        painter.circle_filled(dot.center(), 3.0, Color32::from_rgb(0xD2, 0x99, 0x22));
    }
    ui.add_space(4.0);
    response
}
