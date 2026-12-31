//! Command palette (Ctrl+K) and help sheet (F1). The palette lists every
//! action with its shortcut, so nothing has to be memorised: type a few
//! letters, Enter runs it.
//!
//! `palette` and `help` are called by `DesignApp::frame` (`main.rs`) every
//! frame, before the panels, on the window's thread; each returns at once
//! while closed. While open, the palette lists every action again each
//! frame (one more per scene, cue, group and fixture model): cheap. The
//! action chosen is run by `DesignApp::run`, with those of the keyboard
//! shortcuts.

use egui::{Key, RichText, Ui};
use egui_phosphor::regular as icon;

use crate::model::{Kind, Mode, Show};
use crate::theme;

/// Something the user can do from the palette or a shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Launches a scene: index in `show.scenes` (keys 1 to 9 for the
    /// first nine).
    LaunchScene(usize),
    /// Go: the scene after the current one (G).
    NextScene,
    /// Blackout on or off. Its key, Ctrl+B, never comes here: it is
    /// answered first, in every state (`safety_shortcuts`, `main.rs`).
    ToggleBlackout,
    /// The "Vidéo" button: outputs on their screens, or not.
    ToggleVideo,
    /// The "DMX" button: light sent to the fixtures, or not.
    ToggleDmx,
    /// The « Laser » switch off: every laser cut. Offered only while it is
    /// on; nothing here turns it on (`laser_ui.rs`).
    CutLasers,
    /// Edit (E) or Live (L) mode.
    SetMode(Mode),
    /// Selects a group's fixtures: index in `show.groups`.
    SelectGroup(usize),
    /// Selects every fixture of one model (`fixture_models::same_model`),
    /// named by one of them: index in `show.elements`.
    SelectModel(usize),
    /// Every fixture (Ctrl+A).
    SelectAll,
    /// The selected fixtures (or the focused surface) back to what the
    /// current scene says (`Show::revert_selection`).
    Release,
    /// Nothing selected any more (Escape).
    Deselect,
    /// « Tout voir »: the stage and everything placed, even beside it,
    /// framed in the canvas (Home, also while drawing point by point).
    ShowAll,
    /// Opens the help sheet (F1).
    Help,
    /// Opens the Performances window (`perf_window.rs`), also opened by a
    /// click on the status bar's « N img/s ».
    Performances,
    /// Opens the « Donner mon avis » window (`feedback.rs`), also in the ☰
    /// menu.
    Feedback,
    /// A new quad surface (Q); Edit mode only.
    AddQuad,
    /// The drawing tool, for a quad clicked corner by corner (Shift+Q);
    /// Edit mode only.
    DrawQuad,
    /// The drawing tool, for a free shape (P); Edit mode only.
    DrawShape,
    /// The pointer, the selection and the outline being drawn, shown on
    /// the outputs too (C).
    ToggleOutputCursor,
    /// Surfaces from an SVG file picked in a dialog; Edit mode only.
    ImportSvg,
    /// Every surface to an SVG file picked in a dialog.
    ExportSvg,
    /// Opens the « Vue 3D » window (`view_3d.rs`).
    View3d,
    /// The plan's fixtures to an MVR file picked in a dialog.
    ExportPlan,
    /// What is live, kept as a new scene (Ctrl+Alt+S).
    StoreScene,
    /// What is live, written into the current scene (Ctrl+U).
    UpdateScene,
    /// Starts or stops a cue: index in `show.cues`.
    ToggleCue(usize),
    /// Starts a big timeline: index in `show.timelines`.
    StartTimeline(usize),
    /// Pauses the big timeline in place, or goes on
    /// (`Show::play_or_pause`).
    PlayTimeline,
    /// Takes it out.
    StopTimeline,
    /// Duplicates, deletes or changes an output (`outputs::ops`); offered
    /// for the output open in the inspector.
    Output(crate::outputs::ops::OutputAction),
    /// Tap tempo (T).
    Tap,
    /// Undoes the last step of the show (Ctrl+Z, `history.rs`).
    Undo,
    /// Redoes the last step undone (Ctrl+Y or Ctrl+Maj+Z).
    Redo,
    /// Deletes the selected fixtures from the plan and the patch (Suppr or
    /// ⌫ on the plan), after the question if it is on (`fixture_delete`).
    DeleteFixtures,
}

/// Whether the palette and the help sheet are open, and what the palette
/// was asked. Kept by the window (`DesignApp::palette`).
#[derive(Debug, Default)]
pub struct PaletteState {
    /// The palette is shown (Ctrl+K, or the search button of the top bar).
    pub open: bool,
    /// The help sheet is shown (F1).
    pub help_open: bool,
    /// What was typed in the palette's field; cleared once an action is
    /// chosen, kept when the palette is only closed.
    query: String,
    /// The highlighted row among the matches: arrow keys move it, Enter
    /// runs it.
    cursor: usize,
}

/// The actions every show has: action, label, shortcut.
const GENERAL: [(Action, &str, &str); 26] = [
    (Action::NextScene, "Go : scène suivante", "G"),
    (Action::Tap, "Tap tempo", "T"),
    (Action::Undo, "Annuler", "Ctrl+Z"),
    (Action::Redo, "Refaire", "Ctrl+Y"),
    (Action::StoreScene, "Enregistrer une nouvelle scène", "Ctrl+Alt+S"),
    (Action::UpdateScene, "Mettre à jour la scène en cours", "Ctrl+U"),
    (Action::ToggleBlackout, "Noir général", "Ctrl+B"),
    (Action::ToggleVideo, "Envoyer ou arrêter la vidéo sur les écrans", ""),
    (Action::ToggleDmx, "Envoyer ou arrêter le DMX (lumières)", ""),
    (Action::SetMode(Mode::Live), "Passer en mode Live", "L"),
    (Action::SetMode(Mode::Edit), "Passer en mode Édition", "E"),
    (Action::SelectAll, "Tout sélectionner", "Ctrl+A"),
    (Action::Release, "Revenir à la scène (sélection)", ""),
    (Action::Deselect, "Tout désélectionner", "Échap"),
    (Action::ShowAll, "Tout voir", "Origine"),
    (Action::Help, "Aide et raccourcis", "F1"),
    (Action::Performances, "Performances (carte graphique, temps par image)", ""),
    (Action::Feedback, "Donner mon avis (idée, problème, essai)", ""),
    (Action::AddQuad, "Ajouter une surface (quad)", "Q"),
    (Action::DrawQuad, "Dessiner un quad point par point (4 clics)", "Maj+Q"),
    (Action::DrawShape, "Dessiner une forme libre point par point", "P"),
    (Action::ToggleOutputCursor, "Curseur et sélection visibles sur les sorties", "C"),
    (Action::ImportSvg, "Importer des formes SVG", ""),
    (Action::ExportSvg, "Exporter les surfaces en SVG", ""),
    (Action::View3d, "Voir les projecteurs en 3D", ""),
    (Action::ExportPlan, "Exporter les projecteurs en 3D (MVR)", ""),
];

/// Every action with its label and shortcut, for the current show: the
/// general ones, then one per scene, cue, group and fixture model.
#[must_use]
pub fn actions(show: &Show) -> Vec<(Action, String, &'static str)> {
    let mut list: Vec<(Action, String, &'static str)> = GENERAL.iter().map(|(action, label, keys)| (*action, (*label).to_owned(), *keys)).collect();
    show_actions(show, &mut list);
    list
}

/// The actions of this show's own scenes, cues, groups and models.
fn show_actions(show: &Show, list: &mut Vec<(Action, String, &'static str)>) {
    let on_keys = show.bank_scenes(show.viewed_bank());
    for (index, scene) in show.scenes.iter().enumerate() {
        list.push((
            Action::LaunchScene(index),
            format!("Lancer la scène {}", scene.name),
            on_keys.iter().position(|i| *i == index).and_then(|key| SCENE_KEYS.get(key)).copied().unwrap_or(""),
        ));
    }
    for (index, cue) in show.cues.iter().enumerate() {
        list.push((
            Action::ToggleCue(index),
            format!("Lancer / arrêter la cue {}", cue.name),
            "",
        ));
    }
    for (index, timeline) in show.timelines.iter().enumerate() {
        list.push((Action::StartTimeline(index), format!("Lancer la grande timeline {}", timeline.name), ""));
    }
    if show.running_timeline().is_some() {
        list.push((Action::PlayTimeline, "Grande timeline : pause / reprendre".to_owned(), ""));
        list.push((Action::StopTimeline, "Grande timeline : arrêter".to_owned(), ""));
    }
    for (index, group) in show.groups.iter().enumerate() {
        list.push((
            Action::SelectGroup(index),
            format!("Sélectionner {}", group.name),
            "",
        ));
    }
    for kind in [Kind::MovingHead, Kind::LedBar] {
        for model in crate::fixture_models::models_in(show, kind) {
            if let Some(&first) = model.members.first() {
                list.push((Action::SelectModel(first), format!("Sélectionner les {} ({})", model.label, model.members.len()), ""));
            }
        }
    }
    list.extend(crate::outputs::ops::palette_entries(show).into_iter().map(|(action, label)| (Action::Output(action), label, "")));
    if show.laser_on {
        list.push((Action::CutLasers, "Couper les lasers".to_owned(), ""));
    }
    // Like the Delete key: the selection, where fixtures are shown.
    if crate::keys::deletes_fixtures(show) {
        list.push((Action::DeleteFixtures, format!("Supprimer les projecteurs sélectionnés ({})", show.selection.len()), "Suppr"));
    }
}

/// Shortcut labels for scenes 1 to 9.
const SCENE_KEYS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

/// Shows the palette if open; returns the action chosen this frame.
pub fn palette(ctx: &egui::Context, show: &Show, state: &mut PaletteState) -> Option<Action> {
    if !state.open {
        return None;
    }
    let needle = state.query.to_lowercase();
    let matches: Vec<_> = actions(show)
        .into_iter()
        .filter(|(_, label, _)| label.to_lowercase().contains(&needle))
        .collect();
    state.cursor = state.cursor.min(matches.len().saturating_sub(1));
    let mut chosen = None;
    let modal = egui::Modal::new(egui::Id::new("palette")).show(ctx, |ui| {
        ui.set_width(460.0);
        let edit = ui.add(
            egui::TextEdit::singleline(&mut state.query)
                .hint_text(format!("{}  Que veux-tu faire ?", icon::MAGNIFYING_GLASS))
                .desired_width(f32::INFINITY),
        );
        edit.request_focus();
        ui.add_space(theme::UNIT * 0.5);
        chosen = palette_list(ui, &matches, state);
    });
    if modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.open = false;
    }
    if chosen.is_some() {
        state.open = false;
        state.query.clear();
    }
    chosen
}

/// The matching actions; arrow keys move the highlight, Enter or a click
/// chooses.
fn palette_list(
    ui: &mut Ui,
    matches: &[(Action, String, &str)],
    state: &mut PaletteState,
) -> Option<Action> {
    let (down, up, enter) = ui.input(|i| {
        (
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::Enter),
        )
    });
    if down {
        state.cursor = (state.cursor + 1).min(matches.len().saturating_sub(1));
    }
    if up {
        state.cursor = state.cursor.saturating_sub(1);
    }
    let mut chosen = None;
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            for (row, (action, label, keys)) in matches.iter().enumerate() {
                let selected = row == state.cursor;
                if palette_row(ui, label, keys, selected).clicked() || (selected && enter) {
                    chosen = Some(*action);
                }
            }
            if matches.is_empty() {
                ui.label(RichText::new("Aucune action ne correspond.").color(theme::TEXT_MUTED));
            }
        });
    chosen
}

/// Help sheet: the few ideas that unlock the interface, and the shortcuts.
pub fn help(ctx: &egui::Context, show: &Show, state: &mut PaletteState) {
    if !state.help_open {
        return;
    }
    let modal = egui::Modal::new(egui::Id::new("help")).show(ctx, |ui| {
        ui.set_width(640.0);
        ui.heading("Prise en main");
        ui.add_space(theme::UNIT);
        for (glyph, title, text) in IDEAS {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(glyph).size(18.0).color(theme::ACCENT));
                ui.label(RichText::new(title).strong());
                ui.label(RichText::new(text).color(theme::TEXT_MUTED));
            });
            ui.add_space(theme::UNIT * 0.5);
        }
        ui.separator();
        ui.label(RichText::new("Raccourcis").strong());
        let general: Vec<(String, String)> = actions(show)
            .into_iter()
            .filter(|(a, _, k)| !k.is_empty() && !matches!(a, Action::LaunchScene(_)))
            .map(|(_, label, keys)| (keys.to_owned(), label))
            .chain(std::iter::once((
                "1 à 9".to_owned(),
                "Lancer une scène".to_owned(),
            )))
            .collect();
        let canvas: Vec<(String, String)> = canvas_keys()
            .iter()
            .map(|(k, l)| ((*k).to_owned(), (*l).to_owned()))
            .collect();
        ui.columns(2, |columns| {
            shortcut_list(&mut columns[0], "general", &general);
            shortcut_list(&mut columns[1], "canvas", &canvas);
        });
    });
    if modal.should_close() {
        state.help_open = false;
    }
}

/// One palette entry: action on the left, shortcut on the right.
fn palette_row(ui: &mut Ui, label: &str, keys: &str, selected: bool) -> egui::Response {
    let size = egui::vec2(ui.available_width(), theme::ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let fill = if selected {
        theme::ACCENT_SOFT
    } else if response.hovered() {
        theme::BG_HOVER
    } else {
        egui::Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(theme::RADIUS), fill);
    let text_color = if selected { theme::ACCENT } else { theme::TEXT };
    let inner = rect.shrink2(egui::vec2(theme::UNIT, 0.0));
    painter.text(
        inner.left_center(),
        egui::Align2::LEFT_CENTER,
        label,
        theme::body_font(),
        text_color,
    );
    painter.text(
        inner.right_center(),
        egui::Align2::RIGHT_CENTER,
        keys,
        egui::FontId::monospace(12.0),
        theme::TEXT_FAINT,
    );
    response
}

/// Keys on the left, what they do on the right.
fn shortcut_list(ui: &mut Ui, id: &str, rows: &[(String, String)]) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([theme::UNIT * 1.5, 4.0])
        .show(ui, |ui| {
            for (keys, label) in rows {
                ui.label(RichText::new(keys).monospace().color(theme::ACCENT));
                ui.label(RichText::new(label).color(theme::TEXT_MUTED));
                ui.end_row();
            }
        });
}

/// The help sheet's first part: icon, idea, one sentence about it.
const IDEAS: [(&str, &str, &str); 5] = [
    (
        icon::CURSOR,
        "Sélectionner puis régler.",
        "Clique un projecteur ou un groupe, règle-le à droite.",
    ),
    (
        icon::PIANO_KEYS,
        "Tout est assignable.",
        "Clic droit sur un réglage : « Assigner au MIDI », puis bouge un bouton du contrôleur ; « Effet au tempo » le fait bouger au tempo ; « Épingler en haut » le garde en tête de l'inspecteur.",
    ),
    (
        icon::FILM_SLATE,
        "Régler, puis enregistrer une scène.",
        "Tout ce qui joue devient une scène (Ctrl+Alt+S) ; « Mettre à jour » la réécrit.",
    ),
    (
        icon::LIGHTNING,
        "Les cues passent par-dessus.",
        "Une cue change quelques réglages sans effacer la scène ; la plus récente gagne.",
    ),
    (
        icon::LOCK,
        "Le mode Live protège le plan.",
        "En Live, ni surfaces, ni découpes, ni sorties ne bougent par erreur ; les scènes et les cues restent jouables.",
    ),
];

/// Mouse and trackpad gestures of the canvas, for the help sheet's second
/// column: on a Mac, two fingers move the plan and a pinch zooms; a mouse
/// wheel zooms everywhere (`canvas::view::sort_scrolls`).
fn canvas_keys() -> &'static [(&'static str, &'static str)] {
    if cfg!(target_os = "macos") { &MAC_CANVAS_KEYS } else { &CANVAS_KEYS }
}

/// The canvas gestures on Windows (and Linux).
const CANVAS_KEYS: [(&str, &str); 8] = [
    ("Clic droit", "Actions sur ce qui est sous le pointeur"),
    ("Suppr ou ⌫", "Supprimer les projecteurs sélectionnés"),
    ("Molette", "Zoomer sur le plan"),
    ("Espace + glisser", "Déplacer la vue"),
    ("Molette enfoncée", "Déplacer la vue"),
    ("Glisser dans le vide", "Sélection au lasso"),
    ("Maj + clic", "Ajouter à la sélection"),
    ("Double-clic", "Sélectionner tout le groupe"),
];

/// The canvas gestures on a Mac, trackpad first. A Magic Mouse scrolls
/// like a trackpad: it moves the plan too.
const MAC_CANVAS_KEYS: [(&str, &str); 9] = [
    ("Clic droit", "Actions sur ce qui est sous le pointeur"),
    ("⌫", "Supprimer les projecteurs sélectionnés"),
    ("Deux doigts", "Déplacer la vue (trackpad)"),
    ("Pincer", "Zoomer sur le plan (trackpad)"),
    ("Molette", "Zoomer sur le plan (souris)"),
    ("Espace + glisser", "Déplacer la vue"),
    ("Glisser dans le vide", "Sélection au lasso"),
    ("Maj + clic", "Ajouter à la sélection"),
    ("Double-clic", "Sélectionner tout le groupe"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_1_to_9_are_the_scenes_of_the_bank_looked_at() {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        show.store_scene();
        show.add_bank();
        show.store_scene();
        show.store_scene();
        show.move_cell(crate::model::Clip::Scene(2), 0, 0);
        let keys: Vec<&str> = actions(&show).iter().filter(|(a, _, _)| matches!(a, Action::LaunchScene(_))).map(|(_, _, key)| *key).collect();
        assert_eq!(keys, ["", "2", "1"]);
    }

    #[test]
    fn deleting_fixtures_is_offered_only_where_the_selection_is_shown() {
        let offered = |show: &Show| actions(show).iter().any(|(action, _, _)| matches!(action, Action::DeleteFixtures));
        let mut show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
        assert!(!offered(&show), "nothing selected");
        show.selection = [1, 4].into_iter().collect();
        assert!(offered(&show));
        show.view = crate::model::View::Patch;
        assert!(offered(&show), "one selection for the plan and the patch");
        show.view = crate::model::View::Outputs;
        assert!(!offered(&show));
    }
}