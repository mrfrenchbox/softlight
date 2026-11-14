//! Right side bar: everything about the current selection, in collapsible
//! sections ordered by how often they are used live. Values set here are
//! "manual" and win over the grid until released.

use egui::{Color32, CornerRadius, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{Kind, Show, Source};
use crate::sidebar::kind_icon;
use crate::theme;
use crate::widgets::{chip, choice_button, empty_state, param_row, section_header};

/// Colour presets offered as swatches.
const SWATCHES: [(&str, Color32); 8] = [
    ("Blanc", Color32::from_rgb(0xF4, 0xF1, 0xEA)),
    ("Ambre", Color32::from_rgb(0xFF, 0x9A, 0x2E)),
    ("Rouge", Color32::from_rgb(0xFF, 0x2E, 0x3A)),
    ("Magenta", Color32::from_rgb(0xE0, 0x2E, 0xD0)),
    ("Violet", Color32::from_rgb(0x7A, 0x3C, 0xFF)),
    ("Bleu", Color32::from_rgb(0x2E, 0x6B, 0xFF)),
    ("Cyan", Color32::from_rgb(0x2E, 0xD8, 0xFF)),
    ("Vert", Color32::from_rgb(0x3C, 0xE0, 0x6A)),
];
/// Position presets offered as buttons.
const POSITIONS: [&str; 6] = ["Public", "Centre", "Ciel", "Croisés", "Batterie", "Chant"];
/// Movement shapes offered for moving heads.
const SHAPES: [&str; 4] = ["Aucun", "Cercle", "Vague", "Ballyhoo"];
/// Movement speeds, in bars.
const SPEEDS: [&str; 5] = ["1/4", "1/2", "1", "2", "4"];
/// Side of a colour swatch.
const SWATCH: f32 = 24.0;

/// Inspector values that are not stored per element in the mock-up.
#[derive(Debug, Clone)]
pub struct InspectorState {
    intensity: f32,
    size: f32,
    spread: f32,
    shape: usize,
    speed: usize,
    position: Option<usize>,
}

impl Default for InspectorState {
    fn default() -> Self {
        Self {
            intensity: 1.0,
            size: 0.4,
            spread: 0.5,
            shape: 0,
            speed: 2,
            position: None,
        }
    }
}

pub fn inspector(ui: &mut Ui, show: &mut Show, state: &mut InspectorState) {
    if show.selection.is_empty() {
        empty_state(
            ui,
            icon::CURSOR,
            "Rien de sélectionné",
            "Clique un projecteur sur le plan, ou un groupe dans la liste.",
        );
        return;
    }
    header(ui, show);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            intensity_section(ui, show, state);
            color_section(ui, show);
            if selection_has(show, Kind::Spot) {
                position_section(ui, state);
                movement_section(ui, show, state);
            }
        });
}

fn header(ui: &mut Ui, show: &mut Show) {
    let first = show
        .selection
        .iter()
        .next()
        .and_then(|i| show.elements.get(*i));
    let (glyph, title) = match (first, show.selection.len()) {
        (Some(e), 1) => (kind_icon(e.kind), e.name.clone()),
        (Some(e), n) => (
            kind_icon(e.kind),
            format!("{} · {n} éléments", show.groups[e.group].name),
        ),
        (None, _) => (icon::CURSOR, String::new()),
    };
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{glyph}  {title}"))
                .heading()
                .color(theme::TEXT),
        );
    });
    if show.selection_has_manual() {
        ui.horizontal(|ui| {
            chip(ui, "Réglé à la main", theme::ACCENT).on_hover_text(
                "Ces valeurs passent avant la grille jusqu'à ce que tu les relâches",
            );
            if ui
                .small_button("Relâcher")
                .on_hover_text("Rendre la main à la grille (Échap)")
                .clicked()
            {
                show.release_selection();
            }
        });
    }
    ui.separator();
}

fn intensity_section(ui: &mut Ui, show: &mut Show, state: &mut InspectorState) {
    section_header(ui, "Intensité", None);
    let before = state.intensity;
    let source = if show.selection_has_manual() {
        Source::Manual
    } else {
        Source::Look
    };
    param_row(ui, show, "Intensité", &mut state.intensity, source);
    if (state.intensity - before).abs() > f32::EPSILON {
        for index in show.selection.clone() {
            if let Some(e) = show.elements.get_mut(index) {
                e.manual_intensity = Some(state.intensity);
            }
        }
    }
}

fn color_section(ui: &mut Ui, show: &mut Show) {
    section_header(ui, "Couleur", None);
    ui.horizontal_wrapped(|ui| {
        for (name, color) in SWATCHES {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), color);
            if response.hovered() {
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(theme::RADIUS),
                    egui::Stroke::new(1.5, theme::TEXT),
                    egui::StrokeKind::Outside,
                );
            }
            if response.on_hover_text(format!("Preset {name}")).clicked() {
                set_manual_color(show, Some(color));
            }
        }
    });
    let follows = show
        .selection
        .iter()
        .filter_map(|i| show.elements.get(*i))
        .any(|e| e.follows_video);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Source").color(theme::TEXT_MUTED));
        let (text, color) =
            crate::widgets::source_style(if follows { Source::Video } else { Source::Look });
        chip(ui, text, color);
        if ui
            .small_button(format!("{}  Suivre la vidéo", icon::FILM_STRIP))
            .on_hover_text("La couleur suit l'image sous le projecteur sur le canevas")
            .clicked()
        {
            set_manual_color(show, None);
        }
    });
}

fn set_manual_color(show: &mut Show, color: Option<egui::Color32>) {
    for index in show.selection.clone() {
        if let Some(e) = show.elements.get_mut(index) {
            e.manual_color = color;
        }
    }
}

fn position_section(ui: &mut Ui, state: &mut InspectorState) {
    section_header(ui, "Position", None);
    egui::Grid::new("positions")
        .num_columns(3)
        .spacing(Vec2::splat(theme::UNIT * 0.5))
        .show(ui, |ui| {
            for (index, name) in POSITIONS.iter().enumerate() {
                let button = choice_button(state.position == Some(index), name)
                    .min_size(Vec2::new(78.0, theme::ROW_HEIGHT));
                if ui
                    .add(button)
                    .on_hover_text("Rappeler cette position (preset lié)")
                    .clicked()
                {
                    state.position = Some(index);
                }
                if index % 3 == 2 {
                    ui.end_row();
                }
            }
        });
    if ui
        .small_button(format!("{}  Mémoriser la position actuelle", icon::PLUS))
        .clicked()
    {
        state.position = None;
    }
}

fn movement_section(ui: &mut Ui, show: &mut Show, state: &mut InspectorState) {
    section_header(ui, "Mouvement", None);
    // Without a hand-set choice, show what the playing look does.
    let moving = show
        .selection
        .iter()
        .filter_map(|i| show.elements.get(*i))
        .any(|e| e.is_moving());
    let manual = show
        .selection
        .iter()
        .filter_map(|i| show.elements.get(*i))
        .any(|e| e.manual_moving.is_some());
    let shown = if manual {
        state.shape
    } else {
        usize::from(moving)
    };
    ui.horizontal(|ui| {
        for (index, name) in SHAPES.iter().enumerate() {
            if ui.add(choice_button(shown == index, name)).clicked() {
                state.shape = index;
                for i in show.selection.clone() {
                    if let Some(e) = show.elements.get_mut(i) {
                        e.manual_moving = Some(index != 0);
                    }
                }
            }
        }
    });
    param_row(ui, show, "Taille", &mut state.size, Source::Effect);
    param_row(ui, show, "Décalage", &mut state.spread, Source::Effect);
    ui.horizontal(|ui| {
        ui.add_sized(
            [84.0, theme::ROW_HEIGHT],
            egui::Label::new(RichText::new("Vitesse").color(theme::TEXT_MUTED)),
        );
        for (index, name) in SPEEDS.iter().enumerate() {
            if ui
                .add(choice_button(state.speed == index, name))
                .on_hover_text("Durée d'un cycle, en mesures, calée sur le tempo")
                .clicked()
            {
                state.speed = index;
            }
        }
    });
}

fn selection_has(show: &Show, kind: Kind) -> bool {
    show.selection
        .iter()
        .filter_map(|i| show.elements.get(*i))
        .any(|e| e.kind == kind)
}
