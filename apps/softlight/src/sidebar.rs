//! Left column: one tab per kind of thing, so it is obvious what is used —
//! Surfaces, Lyres, Wash, Barres LED, Sorties, Médias. Each tab only lists
//! its own elements, with what they are doing right now.

use egui::{Color32, CornerRadius, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::fixtures::Attribute;
use crate::layers::Layers;
use crate::media::Category;
use crate::model::{Focus, Kind, Show, Tab};
use crate::state::Setting;
use crate::theme;
use crate::widgets::{choice_button, section_header};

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

const TABS: [(Tab, &str, &str); 7] = [
    (Tab::Surfaces, icon::SQUARES_FOUR, "Surfaces"),
    (Tab::Spots, icon::FLASHLIGHT, "Lyres"),
    (Tab::Washes, icon::LIGHTBULB, "Wash"),
    (Tab::Bars, icon::LINE_SEGMENT, "Barres LED"),
    (Tab::Groups, icon::STACK, "Groupes"),
    (Tab::Outputs, icon::MONITOR, "Sorties"),
    (Tab::Media, icon::FILM_STRIP, "Médias"),
];

#[must_use]
pub const fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Spot => icon::FLASHLIGHT,
        Kind::Wash => icon::LIGHTBULB,
        Kind::LedBar => icon::LINE_SEGMENT,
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
    tab_bar(ui, show);
    ui.add_space(theme::UNIT * 0.5);
    ui.add(
        egui::TextEdit::singleline(&mut state.search)
            .hint_text(format!("{}  Rechercher", icon::MAGNIFYING_GLASS))
            .desired_width(f32::INFINITY),
    );
    ui.separator();
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| match show.tab {
            Tab::Surfaces => crate::surfaces::surface_list(ui, show),
            Tab::Spots => fixture_list(ui, show, Kind::Spot, &state.search),
            Tab::Washes => fixture_list(ui, show, Kind::Wash, &state.search),
            Tab::Bars => fixture_list(ui, show, Kind::LedBar, &state.search),
            Tab::Groups => crate::inspector_groups::group_list(ui, show),
            Tab::Outputs => crate::outputs::output_list(ui, show),
            Tab::Media => library(ui, show, state, layers),
        });
}

/// MadMapper-style tab bar: icons only, the active tab also shows its name;
/// every icon has a tooltip with the name and what is in it.
fn tab_bar(ui: &mut Ui, show: &mut Show) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(3.0);
        for (tab, glyph, label) in TABS {
            let active = show.tab == tab;
            let count = tab_count(show, tab);
            let text = if active {
                format!("{glyph}  {label}")
            } else {
                glyph.to_owned()
            };
            let button = choice_button(active, &text).min_size(Vec2::new(30.0, 28.0));
            if ui
                .add(button)
                .on_hover_text(format!("{label} · {count}"))
                .clicked()
            {
                show.tab = tab;
            }
        }
    });
}

fn tab_count(show: &Show, tab: Tab) -> usize {
    match tab {
        Tab::Surfaces => show.surfaces.len(),
        Tab::Spots => show.kind_members(Kind::Spot).count(),
        Tab::Washes => show.kind_members(Kind::Wash).count(),
        Tab::Bars => show.kind_members(Kind::LedBar).count(),
        Tab::Groups => show.groups.len(),
        Tab::Outputs => show.outputs.len(),
        Tab::Media => show.library.len(),
    }
}

/// One tab per fixture kind: its groups (the patch group and any block
/// made from a selection), a button to make a new block, then every
/// fixture with its live state.
fn fixture_list(ui: &mut Ui, show: &mut Show, kind: Kind, search: &str) {
    if ui.button(format!("{}  Ajouter des projecteurs", icon::PLUS)).on_hover_text("Dans le patch (type intégré ou fichier GDTF, adresses) et dans cet onglet").clicked() {
        crate::add_fixtures::request(ui.ctx(), kind);
    }
    let needle = search.to_lowercase();
    let groups: Vec<usize> = (0..show.groups.len()).filter(|g| group_of_kind(show, *g, kind)).collect();
    section_header(ui, "Groupes", Some(groups.len()));
    for group in groups {
        group_row(ui, show, group);
    }
    let picked: Vec<usize> = show.selection_in_order().into_iter().filter(|i| show.elements[*i].kind == kind).collect();
    let label = format!("{}  Nouveau groupe avec la sélection ({})", icon::PLUS, picked.len());
    if ui
        .add_enabled(!picked.is_empty(), egui::Button::new(label))
        .on_hover_text("Un bloc de projecteurs (par exemple les wash côté jardin) pour lui donner ses propres réglages et effets")
        .on_disabled_hover_text("Sélectionne d'abord des projecteurs de cet onglet (clic, Maj + clic, lasso)")
        .clicked()
    {
        let name = format!("{} {}", kind_name(kind), show.groups.iter().filter(|g| g.kind == Some(kind)).count() + 1);
        let members = picked.into_iter().map(crate::model::Member::Fixture).collect();
        show.groups.push(crate::model::Group { name, kind: Some(kind), members, locked: false });
        show.select_group(show.groups.len() - 1);
    }
    let fixtures: Vec<usize> = show.kind_members(kind).filter(|i| show.elements[*i].name.to_lowercase().contains(&needle)).collect();
    section_header(ui, kind_name(kind), Some(fixtures.len()));
    for index in fixtures {
        fixture_row(ui, show, index);
    }    let hint = match kind {
        Kind::LedBar => {
            "Les barres LED peuvent prendre l'image des surfaces sous elles : réglage « Pixel mapping » dans l'inspecteur."
        }
        Kind::Wash => "Les wash peuvent aussi suivre l'image du canevas (pixel mapping).",
        Kind::Spot => {
            "Clic : sélectionner · Maj + clic : ajouter · Double-clic sur le plan : tout le groupe."
        }
    };
    ui.label(RichText::new(hint).small().color(theme::TEXT_FAINT));
}

/// Whether a group holds only fixtures of `kind` (and at least one).
fn group_of_kind(show: &Show, group: usize, kind: Kind) -> bool {
    let g = &show.groups[group];
    g.kind == Some(kind)
        || (!g.members.is_empty()
            && g.members.iter().all(|m| matches!(m, crate::model::Member::Fixture(i) if show.elements.get(*i).is_some_and(|e| e.kind == kind))))
}

/// A group in a fixture tab: select it (to set or animate it as a block),
/// open it, lock it.
fn group_row(ui: &mut Ui, show: &mut Show, group: usize) {
    let members: Vec<usize> = show.group_members(group).collect();
    let all = !members.is_empty() && members.iter().all(|i| show.selection.contains(i)) && members.len() == show.selection.len() && show.focus == Focus::Fixtures;
    ui.horizontal(|ui| {
        let name = format!("{}  {} ({})", icon::SELECTION, show.groups[group].name, members.len());
        if ui.add(choice_button(all, &name)).on_hover_text("Sélectionner ce groupe : l'inspecteur règle et anime tout le bloc").clicked() {
            show.select_group(group);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            crate::widgets::lock_button(ui, &mut show.groups[group].locked);
            if crate::widgets::icon_button(ui, icon::PENCIL_SIMPLE, "Renommer, ordre des membres…", false).clicked() {
                show.focus = Focus::Group(group);
            }
        });
    });
}

const fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Spot => "Lyres spot",
        Kind::Wash => "Wash",
        Kind::LedBar => "Barres LED",
    }
}
fn fixture_row(ui: &mut Ui, show: &mut Show, index: usize) {
    let selected = show.focus == Focus::Fixtures && show.selection.contains(&index);
    let level = show.fixture_level(index);
    let color = show.fixture_color(index);
    let mapped = show.output.flag(Setting::FixturePixelMap(index));
    let moving = [Attribute::Pan, Attribute::Tilt]
        .into_iter()
        .any(|a| show.output.effect(Setting::AttrFx(index, a)).is_some());
    let mut locked = show.elements[index].locked;
    let e = &show.elements[index];
    let response = ui
        .horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
            let shown = if mapped {
                Color32::from_rgb(0x8B, 0x7C, 0xF6)
            } else {
                theme::dim(color, level.max(0.15))
            };
            ui.painter().circle_filled(dot.center(), 5.0, shown);
            let text =
                RichText::new(&e.name).color(if selected { theme::ACCENT } else { theme::TEXT });
            let r = ui.add(egui::Button::selectable(selected, text));
            ui.label(
                RichText::new(format!("{} · {:.0} %", e.address, level * 100.0))
                    .small()
                    .color(theme::TEXT_FAINT),
            );
            if mapped {
                ui.label(
                    RichText::new(icon::FILM_STRIP)
                        .small()
                        .color(theme::TEXT_MUTED),
                )
                .on_hover_text("Prend l'image du canevas (pixel mapping)");
            }
            if moving {
                ui.label(
                    RichText::new(icon::ARROWS_CLOCKWISE)
                        .small()
                        .color(theme::TEXT_MUTED),
                )
                .on_hover_text("Mouvement en cours");
            }
            crate::widgets::lock_button(ui, &mut locked);
            r
        })
        .inner;
    show.elements[index].locked = locked;
    if response.clicked() {
        let additive = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        if !additive || show.focus != Focus::Fixtures {
            show.selection.clear();
        }
        if !show.selection.insert(index) {
            show.selection.remove(&index);
        }
        show.focus = Focus::Fixtures;
    }
}

fn library(ui: &mut Ui, show: &mut Show, state: &mut SidebarState, layers: &Layers) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        if ui
            .add(choice_button(state.category.is_none(), "Tout"))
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
                .add(choice_button(selected, &label))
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
        section_header(
            ui,
            &format!("{}  {}", category_icon(category), category.label()),
            Some(items.len()),
        );
        for index in items {
            media_row(ui, show, index, layers);
        }
    }
    ui.add_space(theme::UNIT);
    crate::inspector_library::library_tools(ui, show);
    ui.label(RichText::new("Glisse un média ou un effet sur une surface du plan. Glisse tes propres images, vidéos ou SVG dans la fenêtre pour les importer.").small().color(theme::TEXT_FAINT));
}

fn media_row(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers) {
    let selected = show.focus == Focus::Media(index);
    let media = &show.library[index];
    let id = ui.id().with(("media", index));
    let response = ui
        .dnd_drag_source(id, MediaDrag(index), |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(THUMB, Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(3), Color32::BLACK);
                if let Some(texture) = layers.thumbnail(index) {
                    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
                    ui.painter().image(texture, rect, uv, Color32::WHITE);
                }
                let color = if selected {
                    theme::ACCENT
                } else {
                    theme::TEXT_MUTED
                };
                ui.label(RichText::new(&media.name).color(color));
                if media.error().is_some() {
                    ui.label(RichText::new(icon::WARNING).color(theme::DANGER)).on_hover_text(media.error().unwrap_or_default());
                } else if media.user_file().is_some() {
                    ui.label(RichText::new(icon::PENCIL_SIMPLE).small().color(theme::TEXT_FAINT)).on_hover_text("Ton matériau (fichier modifiable)");
                }
            });
        })
        .response;
    let tip = format!(
        "{}\nClic : voir et régler · Glisser sur une surface : jouer",
        media.explanation()
    );
    if response.on_hover_text(tip).clicked() {
        show.focus = Focus::Media(index);
    }
}
