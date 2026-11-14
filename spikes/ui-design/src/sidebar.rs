//! Left side bar: surfaces (projection shapes, in layer order), the show's
//! fixtures as a searchable tree of groups, and the media library sorted by
//! category with live thumbnails. Library entries can be dragged onto a
//! grid cell or onto a surface on the canvas.

use egui::{RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::layers::Layers;
use crate::media::Category;
use crate::model::{Focus, Kind, Show};
use crate::theme;
use crate::widgets::{icon_button, section_header};

/// Drag-and-drop payload: index of an entry in the library.
#[derive(Debug, Clone, Copy)]
pub struct MediaDrag(pub usize);

/// Size of a library thumbnail on screen.
const THUMB: Vec2 = Vec2::new(48.0, 27.0);

/// Side bar state that is only about display.
#[derive(Debug, Default)]
pub struct SidebarState {
    pub search: String,
    /// Library filter; `None` shows every category.
    pub category: Option<Category>,
}

#[must_use]
pub const fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Spot => icon::FLASHLIGHT,
        Kind::Wash => icon::LIGHTBULB,
        Kind::LedBar => icon::LINE_SEGMENT,
        Kind::Screen => icon::MONITOR,
    }
}

#[must_use]
pub const fn category_icon(category: Category) -> &'static str {
    match category {
        Category::Image => icon::IMAGE,
        Category::Video => icon::FILM_STRIP,
        Category::Material => icon::SPARKLE,
        Category::Live => icon::VIDEO_CAMERA,
        Category::Effect => icon::MAGIC_WAND,
    }
}

pub fn side_bar(ui: &mut Ui, show: &mut Show, state: &mut SidebarState, layers: &Layers) {
    ui.add(
        egui::TextEdit::singleline(&mut state.search)
            .hint_text(format!("{}  Rechercher", icon::MAGNIFYING_GLASS))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(theme::UNIT * 0.5);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            crate::surfaces::surface_list(ui, show);
            ui.add_space(theme::UNIT);
            section_header(ui, "Projecteurs", Some(show.elements.len()));
            for group in 0..show.groups.len() {
                group_row(ui, show, group, &state.search);
            }
            ui.add_space(theme::UNIT);
            library(ui, show, state, layers);
        });
}

fn library(ui: &mut Ui, show: &mut Show, state: &mut SidebarState, layers: &Layers) {
    section_header(ui, "Bibliothèque", Some(show.library.len()));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        if ui
            .add(crate::widgets::choice_button(
                state.category.is_none(),
                "Tout",
            ))
            .clicked()
        {
            state.category = None;
        }
        for category in Category::ALL {
            let count = show
                .library
                .iter()
                .filter(|m| m.category == category)
                .count();
            let label = format!("{} {}", category_icon(category), count);
            let selected = state.category == Some(category);
            if ui
                .add(crate::widgets::choice_button(selected, &label))
                .on_hover_text(format!("{} : {}", category.label(), category.explanation()))
                .clicked()
            {
                state.category = Some(category);
            }
        }
    });
    if let Some(category) = state.category {
        ui.label(
            RichText::new(category.explanation())
                .small()
                .color(theme::TEXT_FAINT),
        );
    }
    ui.add_space(theme::UNIT * 0.5);
    let needle = state.search.to_lowercase();
    for category in Category::ALL
        .into_iter()
        .filter(|c| state.category.is_none_or(|f| f == *c))
    {
        let items: Vec<usize> = (0..show.library.len())
            .filter(|i| {
                show.library[*i].category == category
                    && show.library[*i].name.to_lowercase().contains(&needle)
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        if state.category.is_none() {
            ui.label(
                RichText::new(format!("{}  {}", category_icon(category), category.label()))
                    .small()
                    .color(theme::TEXT_MUTED),
            );
        }
        for index in items {
            media_row(ui, show, index, layers);
        }
    }
    ui.add_space(theme::UNIT);
    ui.label(RichText::new("Glisse un élément sur une case de la grille ou sur une surface du plan. Glisse tes propres images, vidéos ou SVG dans la fenêtre pour les importer.").small().color(theme::TEXT_FAINT));
}

fn media_row(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers) {
    let selected = show.focus == Focus::Media(index);
    let media = &show.library[index];
    let id = ui.id().with(("media", index));
    let response = ui
        .dnd_drag_source(id, MediaDrag(index), |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(THUMB, Sense::hover());
                if let Some(texture) = layers.thumbnail(index) {
                    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
                    ui.painter().image(texture, rect, uv, egui::Color32::WHITE);
                }
                let color = if selected {
                    theme::ACCENT
                } else {
                    theme::TEXT_MUTED
                };
                ui.label(RichText::new(&media.name).color(color));
            });
        })
        .response;
    let tip = format!(
        "{}\nClic : voir et régler · Glisser : utiliser",
        media.explanation()
    );
    if response.on_hover_text(tip).clicked() {
        show.focus = Focus::Media(index);
    }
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
        show.focus = Focus::Fixtures;
    }
}
