//! Right side bar: everything about what is in focus — the selected
//! fixtures, a library entry, a look of the grid, or a surface. Fixture
//! values set here are "manual" and win over the grid until released.

use egui::{Color32, CornerRadius, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::layers::Layers;
use crate::media::Category;
use crate::model::{Focus, Kind, Show, Source};
use crate::sidebar::{category_icon, kind_icon};
use crate::surfaces::{self, Content};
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
const POSITIONS: [&str; 6] = ["Public", "Centre", "Ciel", "Croisés", "Batterie", "Chant"];
const SHAPES: [&str; 4] = ["Aucun", "Cercle", "Vague", "Ballyhoo"];
const SPEEDS: [&str; 5] = ["1/4", "1/2", "1", "2", "4"];
/// Side of a colour swatch.
const SWATCH: f32 = 24.0;
/// Width of a label column, so values line up.
const LABEL_WIDTH: f32 = 84.0;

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

pub fn inspector(ui: &mut Ui, show: &mut Show, state: &mut InspectorState, layers: &Layers) {
    let now = ui.input(|i| i.time);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| match show.focus {
            Focus::Media(index) => media_panel(ui, show, index, layers, now),
            Focus::Look(track, scene) => look_panel(ui, show, (track, scene), layers),
            Focus::Surface(index) => surface_panel(ui, show, index),
            Focus::Fixtures => fixtures_panel(ui, show, state),
        });
}

// ---------------------------------------------------------------- media

fn media_panel(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers, now: f64) {
    let Some(media) = show.library.get(index) else {
        return;
    };
    let category = media.category;
    ui.label(RichText::new(format!("{}  {}", category_icon(category), media.name)).heading());
    chip(ui, category.label(), theme::TEXT_MUTED);
    preview(ui, layers);
    ui.label(RichText::new(media.explanation()).color(theme::TEXT_MUTED));
    let sliders = media.sliders();
    if !sliders.is_empty() {
        section_header(ui, "Réglages", None);
        for (param, label) in sliders {
            let value = show.library[index].params.get_mut(param);
            ui.horizontal(|ui| {
                ui.add_sized(
                    [LABEL_WIDTH * 1.4, theme::ROW_HEIGHT],
                    egui::Label::new(RichText::new(label).color(theme::TEXT_MUTED)).truncate(),
                );
                ui.add(egui::Slider::new(value, 0.0..=1.0).show_value(false));
            });
        }
    }
    section_header(ui, "Utiliser", None);
    if category == Category::Effect {
        ui.label(
            RichText::new(
                "Glisse cet effet sur une case de la grille pour l'ajouter à sa pile, ou :",
            )
            .small()
            .color(theme::TEXT_FAINT),
        );
        for track in 0..show.tracks.len() {
            let Some(scene) = show.tracks[track].active else {
                continue;
            };
            if ui
                .button(format!(
                    "{}  Ajouter au look joué sur {}",
                    icon::PLUS,
                    show.tracks[track].name
                ))
                .clicked()
            {
                show.add_effect(track, scene, index);
            }
        }
    } else {
        ui.label(
            RichText::new("Glisse-le sur une case de la grille ou sur une surface, ou :")
                .small()
                .color(theme::TEXT_FAINT),
        );
        for track in [0, 3] {
            let name = show
                .tracks
                .get(track)
                .map(|t| t.name.clone())
                .unwrap_or_default();
            if ui
                .button(format!("{}  Jouer maintenant sur {name}", icon::PLAY))
                .clicked()
            {
                show.play_media(track, index, now);
            }
        }
    }
}

fn preview(ui: &mut Ui, layers: &Layers) {
    let Some(texture) = layers.preview() else {
        return;
    };
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, width * 9.0 / 16.0), Sense::hover());
    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    ui.painter()
        .rect_filled(rect, CornerRadius::same(theme::RADIUS), Color32::BLACK);
    ui.painter().image(texture, rect, uv, Color32::WHITE);
}

// ---------------------------------------------------------------- look

fn look_panel(ui: &mut Ui, show: &mut Show, (track, scene): (usize, usize), layers: &Layers) {
    let track_name = show
        .tracks
        .get(track)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    let scene_name = show.scenes.get(scene).cloned().unwrap_or_default();
    let Some(look) = show.look_mut(track, scene) else {
        empty_state(
            ui,
            icon::SQUARES_FOUR,
            "Case vide",
            "Glisse un média ou un effet de la bibliothèque sur cette case.",
        );
        return;
    };
    ui.label(
        RichText::new(format!(
            "{}  Look · {track_name} · {scene_name}",
            icon::SQUARES_FOUR
        ))
        .heading(),
    );
    ui.add(egui::TextEdit::singleline(&mut look.name).desired_width(f32::INFINITY));
    let has_media = look.media.is_some();
    if has_media {
        preview(ui, layers);
    }
    ui.label(RichText::new("Un look = une image (média) + une pile d'effets appliqués de haut en bas. Pour les projecteurs : une couleur, ou « suivre l'écran ».").small().color(theme::TEXT_FAINT));
    section_header(ui, "Image", None);
    media_picker(ui, show, (track, scene));
    if has_media {
        effect_stack(ui, show, (track, scene));
    } else {
        fixture_look(ui, show, (track, scene));
    }
}

fn media_picker(ui: &mut Ui, show: &mut Show, (track, scene): (usize, usize)) {
    let current = show.look(track, scene).and_then(|l| l.media);
    let label = current
        .and_then(|m| show.library.get(m))
        .map_or("Aucune (couleur)".to_owned(), |m| m.name.clone());
    let mut chosen: Option<Option<usize>> = None;
    egui::ComboBox::from_id_salt(("media-pick", track, scene))
        .selected_text(label)
        .width(ui.available_width() - 8.0)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(current.is_none(), "Aucune (couleur)")
                .clicked()
            {
                chosen = Some(None);
            }
            for category in [
                Category::Image,
                Category::Video,
                Category::Material,
                Category::Live,
            ] {
                ui.label(
                    RichText::new(category.label())
                        .small()
                        .color(theme::TEXT_FAINT),
                );
                for (index, media) in show
                    .library
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.category == category)
                {
                    if ui
                        .selectable_label(current == Some(index), &media.name)
                        .clicked()
                    {
                        chosen = Some(Some(index));
                    }
                }
            }
        });
    if let (Some(choice), Some(look)) = (chosen, show.look_mut(track, scene)) {
        look.media = choice;
    }
}

fn effect_stack(ui: &mut Ui, show: &mut Show, (track, scene): (usize, usize)) {
    section_header(ui, "Effets, de haut en bas", None);
    let names: Vec<String> = show
        .look(track, scene)
        .map(|l| {
            l.effects
                .iter()
                .map(|e| {
                    show.library
                        .get(e.media)
                        .map(|m| m.name.clone())
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default();
    let mut remove = None;
    let mut swap = None;
    if let Some(look) = show.look_mut(track, scene) {
        for (index, (slot, name)) in look.effects.iter_mut().zip(&names).enumerate() {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [LABEL_WIDTH, theme::ROW_HEIGHT],
                    egui::Label::new(RichText::new(name).color(theme::TEXT)).truncate(),
                );
                ui.add(egui::Slider::new(&mut slot.amount, 0.0..=1.0).show_value(false));
                if crate::widgets::icon_button(ui, icon::ARROW_UP, "Passer avant", false).clicked()
                    && index > 0
                {
                    swap = Some(index);
                }
                if crate::widgets::icon_button(ui, icon::TRASH, "Retirer l'effet", false).clicked()
                {
                    remove = Some(index);
                }
            });
        }
        if let Some(index) = remove {
            look.effects.remove(index);
        }
        if let Some(index) = swap {
            look.effects.swap(index, index - 1);
        }
        if look.effects.is_empty() {
            ui.label(
                RichText::new(
                    "Aucun effet. Ajoute-en un ci-dessous ou glisse-le depuis la bibliothèque.",
                )
                .small()
                .color(theme::TEXT_FAINT),
            );
        }
    }
    let effects: Vec<(usize, String)> = show
        .library
        .iter()
        .enumerate()
        .filter(|(_, m)| m.category == Category::Effect)
        .map(|(i, m)| (i, m.name.clone()))
        .collect();
    egui::ComboBox::from_id_salt(("add-effect", track, scene))
        .selected_text(format!("{}  Ajouter un effet", icon::PLUS))
        .show_ui(ui, |ui| {
            for (index, name) in effects {
                if ui.selectable_label(false, name).clicked() {
                    show.add_effect(track, scene, index);
                }
            }
        });
}

fn fixture_look(ui: &mut Ui, show: &mut Show, (track, scene): (usize, usize)) {
    let Some(look) = show.look_mut(track, scene) else {
        return;
    };
    section_header(ui, "Projecteurs", None);
    ui.horizontal_wrapped(|ui| {
        for (name, color) in SWATCHES {
            if swatch(ui, color, name) {
                look.color = color;
                look.follows_video = false;
            }
        }
    });
    ui.checkbox(
        &mut look.follows_video,
        "Suivre l'image de l'écran (pixel mapping)",
    );
    ui.checkbox(&mut look.moving, "Mouvement (cercle calé sur le tempo)");
    ui.add(egui::Slider::new(&mut look.intensity, 0.0..=1.0).text("Intensité"));
}

// ---------------------------------------------------------------- surface

fn surface_panel(ui: &mut Ui, show: &mut Show, index: usize) {
    let tracks: Vec<String> = show.tracks.iter().map(|t| t.name.clone()).collect();
    let pictures: Vec<(usize, String)> = show
        .library
        .iter()
        .enumerate()
        .filter(|(_, m)| m.category != Category::Effect)
        .map(|(i, m)| (i, m.name.clone()))
        .collect();
    let Some(surface) = show.surfaces.get_mut(index) else {
        return;
    };
    ui.label(
        RichText::new(format!(
            "{}  {}",
            surface.shape.icon(),
            surface.shape.kind_label()
        ))
        .heading(),
    );
    ui.add(egui::TextEdit::singleline(&mut surface.name).desired_width(f32::INFINITY));
    ui.label(RichText::new("Une surface est une forme posée sur le plan qui affiche une image. Glisse ses poignées rondes pour l'ajuster exactement au mur, à l'écran ou à l'objet réel. Les surfaces du haut de la liste passent devant.").small().color(theme::TEXT_FAINT));
    section_header(ui, "Affiche", None);
    let label = match surface.content {
        Content::Track(t) => format!("Piste {}", tracks.get(t).cloned().unwrap_or_default()),
        Content::Media(m) => pictures
            .iter()
            .find(|(i, _)| *i == m)
            .map_or_else(String::new, |(_, n)| n.clone()),
        Content::Color(_) => "Couleur unie".to_owned(),
    };
    egui::ComboBox::from_id_salt(("surface-content", index))
        .selected_text(label)
        .width(ui.available_width() - 8.0)
        .show_ui(ui, |ui| {
            ui.label(
                RichText::new("Ce qui joue sur une piste de la grille")
                    .small()
                    .color(theme::TEXT_FAINT),
            );
            for (t, name) in tracks.iter().enumerate() {
                if ui
                    .selectable_label(
                        surface.content == Content::Track(t),
                        format!("Piste {name}"),
                    )
                    .clicked()
                {
                    surface.content = Content::Track(t);
                }
            }
            ui.label(
                RichText::new("Un média fixe")
                    .small()
                    .color(theme::TEXT_FAINT),
            );
            for (m, name) in &pictures {
                if ui
                    .selectable_label(surface.content == Content::Media(*m), name)
                    .clicked()
                {
                    surface.content = Content::Media(*m);
                }
            }
        });
    ui.add(
        egui::Slider::new(&mut surface.opacity, 0.0..=1.0)
            .text("Opacité")
            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0)),
    );
    ui.checkbox(
        &mut surface.mask,
        "Masque (cache en noir ce qui est dessous)",
    );
    ui.checkbox(&mut surface.locked, "Verrouiller (plus de déplacement)");
    ui.label(
        RichText::new(format!(
            "{} poignée(s) · glisse-les sur le plan en mode Édition",
            surface.shape.handles().len()
        ))
        .small()
        .color(theme::TEXT_FAINT),
    );
    section_header(ui, "Actions", None);
    surface_actions(ui, show, index);
}

/// Actions on one surface, shared by the inspector and the right-click menu.
pub fn surface_actions(ui: &mut Ui, show: &mut Show, index: usize) {
    if ui
        .button(format!("{}  Monter d'un calque", icon::ARROW_UP))
        .clicked()
    {
        surfaces::move_layer(show, index, 1);
        ui.close();
    }
    if ui
        .button(format!("{}  Descendre d'un calque", icon::ARROW_DOWN))
        .clicked()
    {
        surfaces::move_layer(show, index, -1);
        ui.close();
    }
    if ui.button(format!("{}  Dupliquer", icon::COPY)).clicked() {
        surfaces::duplicate_surface(show, index);
        ui.close();
    }
    if ui
        .button(format!(
            "{}  Exporter les surfaces en SVG…",
            icon::FILE_ARROW_UP
        ))
        .clicked()
    {
        crate::svg::export_with_dialog(show);
        ui.close();
    }
    if ui
        .button(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::DANGER))
        .clicked()
    {
        surfaces::delete_surface(show, index);
        ui.close();
    }
}

// ---------------------------------------------------------------- fixtures

fn fixtures_panel(ui: &mut Ui, show: &mut Show, state: &mut InspectorState) {
    if show.selection.is_empty() {
        empty_state(
            ui,
            icon::CURSOR,
            "Rien de sélectionné",
            "Clique un projecteur ou une surface sur le plan, un groupe ou un média dans la liste, ou une case de la grille.",
        );
        return;
    }
    fixtures_header(ui, show);
    intensity_section(ui, show, state);
    color_section(ui, show);
    if selection_has(show, Kind::Spot) {
        position_section(ui, state);
        movement_section(ui, show, state);
    }
}

fn fixtures_header(ui: &mut Ui, show: &mut Show) {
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
    ui.label(
        RichText::new(format!("{glyph}  {title}"))
            .heading()
            .color(theme::TEXT),
    );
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

fn swatch(ui: &mut Ui, color: Color32, name: &str) -> bool {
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
    response.on_hover_text(format!("Preset {name}")).clicked()
}

fn color_section(ui: &mut Ui, show: &mut Show) {
    section_header(ui, "Couleur", None);
    ui.horizontal_wrapped(|ui| {
        for (name, color) in SWATCHES {
            if swatch(ui, color, name) {
                set_manual_color(show, Some(color));
            }
        }
    });
    let follows = show
        .selection
        .iter()
        .filter_map(|i| show.elements.get(*i))
        .any(|e| e.video_track.is_some());
    ui.horizontal(|ui| {
        ui.label(RichText::new("Source").color(theme::TEXT_MUTED));
        let (text, color) =
            crate::widgets::source_style(if follows { Source::Video } else { Source::Look });
        chip(ui, text, color);
        if ui
            .small_button(format!("{}  Rendre à la grille", icon::ARROWS_CLOCKWISE))
            .on_hover_text("La couleur revient à ce que joue la grille (look ou image)")
            .clicked()
        {
            set_manual_color(show, None);
        }
    });
}

fn set_manual_color(show: &mut Show, color: Option<Color32>) {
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
    let selected = || show.selection.iter().filter_map(|i| show.elements.get(*i));
    let moving = selected().any(|e| e.is_moving());
    let manual = selected().any(|e| e.manual_moving.is_some());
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
            [LABEL_WIDTH, theme::ROW_HEIGHT],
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
