//! Left side bar: the show's elements as a searchable tree of groups, and the
//! media library. Media can be dragged onto an empty cell of the grid.

use egui::{CornerRadius, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{Kind, MediaKind, Show};
use crate::theme;
use crate::widgets::{icon_button, section_header};

/// Drag-and-drop payload: index of a media in the library.
#[derive(Debug, Clone, Copy)]
pub struct MediaDrag(pub usize);

/// Size of the media thumbnail swatch.
const THUMB: Vec2 = Vec2::new(36.0, 22.0);

#[must_use]
pub const fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Spot => icon::FLASHLIGHT,
        Kind::Wash => icon::LIGHTBULB,
        Kind::LedBar => icon::LINE_SEGMENT,
        Kind::Screen => icon::MONITOR,
    }
}

const fn media_icon(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Video => icon::FILM_STRIP,
        MediaKind::Shader => icon::SPARKLE,
        MediaKind::Camera => icon::VIDEO_CAMERA,
    }
}

pub fn side_bar(ui: &mut Ui, show: &mut Show, search: &mut String) {
    ui.add(
        egui::TextEdit::singleline(search)
            .hint_text(format!("{}  Rechercher", icon::MAGNIFYING_GLASS))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(theme::UNIT * 0.5);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            section_header(ui, "Éléments", Some(show.elements.len()));
            for group in 0..show.groups.len() {
                group_row(ui, show, group, search);
            }
            ui.add_space(theme::UNIT);
            section_header(ui, "Médias", Some(show.media.len()));
            for index in 0..show.media.len() {
                media_row(ui, show, index, search);
            }
            ui.add_space(theme::UNIT);
            ui.label(
                RichText::new("Glisse un média sur une case vide de la grille.")
                    .small()
                    .color(theme::TEXT_FAINT),
            );
        });
}

fn group_row(ui: &mut Ui, show: &mut Show, group: usize, search: &str) {
    let needle = search.to_lowercase();
    let members: Vec<usize> = show
        .group_members(group)
        .filter(|i| needle.is_empty() || show.elements[*i].name.to_lowercase().contains(&needle))
        .collect();
    let name_matches = show.groups[group].name.to_lowercase().contains(&needle);
    if members.is_empty() && !name_matches {
        return;
    }
    let all_selected = !members.is_empty() && members.iter().all(|i| show.selection.contains(i));
    ui.horizontal(|ui| {
        let g = &mut show.groups[group];
        let caret = if g.expanded || !search.is_empty() {
            icon::CARET_DOWN
        } else {
            icon::CARET_RIGHT
        };
        if icon_button(ui, caret, "Déplier / replier", false).clicked() {
            g.expanded = !g.expanded;
        }
        let text = RichText::new(format!("{}  {}", kind_icon(g.kind), g.name)).color(theme::TEXT);
        let label = ui.add(
            egui::Button::selectable(all_selected, text)
                .min_size(Vec2::new(0.0, theme::ROW_HEIGHT)),
        );
        if label
            .on_hover_text("Clic : sélectionner tout le groupe")
            .clicked()
        {
            show.select_group(group);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let g = &mut show.groups[group];
            let lock = if g.locked {
                icon::LOCK
            } else {
                icon::LOCK_OPEN
            };
            if icon_button(ui, lock, "Verrouiller la position sur le plan", g.locked).clicked() {
                g.locked = !g.locked;
            }
            let eye = if g.visible {
                icon::EYE
            } else {
                icon::EYE_SLASH
            };
            if icon_button(ui, eye, "Afficher / masquer sur le plan", false).clicked() {
                g.visible = !g.visible;
            }
            ui.label(
                RichText::new(members.len().to_string())
                    .small()
                    .color(theme::TEXT_FAINT),
            );
        });
    });
    if show.groups[group].expanded || !search.is_empty() {
        ui.indent(("members", group), |ui| {
            for index in members {
                element_row(ui, show, index);
            }
        });
    }
}

fn element_row(ui: &mut Ui, show: &mut Show, index: usize) {
    let selected = show.selection.contains(&index);
    let element = &show.elements[index];
    let text = RichText::new(&element.name).color(if selected {
        theme::TEXT
    } else {
        theme::TEXT_MUTED
    });
    let response = ui
        .add(egui::Button::selectable(selected, text))
        .on_hover_text(format!("Adresse {}", element.address));
    if response.clicked() {
        let additive = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        if !additive {
            show.selection.clear();
        }
        if !show.selection.insert(index) {
            show.selection.remove(&index);
        }
    }
}

fn media_row(ui: &mut Ui, show: &Show, index: usize, search: &str) {
    let media = &show.media[index];
    if !search.is_empty() && !media.name.to_lowercase().contains(&search.to_lowercase()) {
        return;
    }
    let id = ui.id().with(("media", index));
    let response = ui
        .dnd_drag_source(id, MediaDrag(index), |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(THUMB, Sense::hover());
                draw_thumbnail(ui, rect, media.hue, ui.input(|i| i.time));
                ui.label(
                    RichText::new(format!("{}  {}", media_icon(media.kind), media.name))
                        .color(theme::TEXT_MUTED),
                );
            });
        })
        .response;
    response.on_hover_text("Glisser vers une case vide de la grille");
}

/// A tiny animated preview standing in for the media's real thumbnail.
pub fn draw_thumbnail(ui: &Ui, rect: egui::Rect, hue: f32, time: f64) {
    #[allow(clippy::cast_possible_truncation)] // animation phase only
    let t = time as f32 * 0.1;
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(4),
        crate::model::hue_color(hue + t, 0.55),
    );
    let inner = rect.shrink2(Vec2::new(rect.width() * 0.3, rect.height() * 0.25));
    painter.rect_filled(
        inner,
        CornerRadius::same(3),
        crate::model::hue_color(hue + 0.15 + t, 0.9),
    );
}
