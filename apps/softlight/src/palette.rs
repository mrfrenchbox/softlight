//! Command palette (Ctrl+K) and help sheet (F1). The palette lists every
//! action with its shortcut, so nothing has to be memorised: type a few
//! letters, Enter runs it.

use egui::{Key, RichText, Ui};
use egui_phosphor::regular as icon;

use crate::model::{Mode, Show};
use crate::theme;

/// Something the user can do from the palette or a shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    LaunchScene(usize),
    NextScene,
    ToggleBlackout,
    SetMode(Mode),
    SelectGroup(usize),
    SelectAll,
    Release,
    Deselect,
    ResetView,
    Help,
    AddQuad,
    DrawQuad,
    DrawShape,
    ToggleOutputCursor,
    ImportSvg,
    ExportSvg,
    StoreScene,
    UpdateScene,
    ToggleCue(usize),
}

#[derive(Debug, Default)]
pub struct PaletteState {
    pub open: bool,
    pub help_open: bool,
    query: String,
    cursor: usize,
}

/// Every action with its label and shortcut, for the current show.
#[must_use]
pub fn actions(show: &Show) -> Vec<(Action, String, &'static str)> {
    let mut list: Vec<(Action, String, &'static str)> = vec![
        (Action::NextScene, "Go : scène suivante".to_owned(), "G"),
        (
            Action::StoreScene,
            "Enregistrer une nouvelle scène".to_owned(),
            "Ctrl+Alt+S",
        ),
        (
            Action::UpdateScene,
            "Mettre à jour la scène en cours".to_owned(),
            "Ctrl+U",
        ),
        (Action::ToggleBlackout, "Noir général".to_owned(), "Ctrl+B"),
        (
            Action::SetMode(Mode::Live),
            "Passer en mode Live".to_owned(),
            "L",
        ),
        (
            Action::SetMode(Mode::Edit),
            "Passer en mode Édition".to_owned(),
            "E",
        ),
        (Action::SelectAll, "Tout sélectionner".to_owned(), "Ctrl+A"),
        (Action::Release, "Revenir à la scène (sélection)".to_owned(), ""),
        (Action::Deselect, "Tout désélectionner".to_owned(), "Échap"),
        (Action::ResetView, "Recadrer la scène".to_owned(), "Origine"),
        (Action::Help, "Aide et raccourcis".to_owned(), "F1"),
        (
            Action::AddQuad,
            "Ajouter une surface (quad)".to_owned(),
            "Q",
        ),
        (Action::DrawQuad, "Dessiner un quad point par point (4 clics)".to_owned(), "Maj+Q"),
        (Action::DrawShape, "Dessiner une forme libre point par point".to_owned(), "P"),
        (Action::ToggleOutputCursor, "Curseur et sélection visibles sur les sorties".to_owned(), "C"),
        (Action::ImportSvg, "Importer des formes SVG".to_owned(), ""),
        (
            Action::ExportSvg,
            "Exporter les surfaces en SVG".to_owned(),
            "",
        ),
    ];
    for (index, scene) in show.scenes.iter().enumerate() {
        list.push((
            Action::LaunchScene(index),
            format!("Lancer la scène {}", scene.name),
            SCENE_KEYS.get(index).copied().unwrap_or(""),
        ));
    }
    for (index, cue) in show.cues.iter().enumerate() {
        list.push((
            Action::ToggleCue(index),
            format!("Lancer / arrêter la cue {}", cue.name),
            "",
        ));
    }
    for (index, group) in show.groups.iter().enumerate() {
        list.push((
            Action::SelectGroup(index),
            format!("Sélectionner {}", group.name),
            "",
        ));
    }
    list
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
        let canvas: Vec<(String, String)> = CANVAS_KEYS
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

const IDEAS: [(&str, &str, &str); 5] = [
    (
        icon::CURSOR,
        "Sélectionner puis régler.",
        "Clique un projecteur ou un groupe, règle-le à droite.",
    ),
    (
        icon::PIANO_KEYS,
        "Tout est assignable.",
        "Clique le piano à droite d'un réglage, puis bouge un bouton du contrôleur ; le métronome le fait bouger au tempo.",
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

const CANVAS_KEYS: [(&str, &str); 5] = [
    ("Molette", "Zoomer sur le plan"),
    ("Espace + glisser", "Déplacer la vue"),
    ("Glisser dans le vide", "Sélection au lasso"),
    ("Maj + clic", "Ajouter à la sélection"),
    ("Double-clic", "Sélectionner tout le groupe"),
];
