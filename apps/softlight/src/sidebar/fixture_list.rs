//! The two fixture tabs of the left column, Lyres and Fixes: add fixtures,
//! the tab's groups, a new block from the selection, then the fixtures by
//! model. A row of chips (« Tout 48 · MegaPointe 16 · … », like the Médias
//! filter) shows one model only; it never changes the selection, and the
//! name search still applies. Under « Tout » every model has its heading
//! with « Sélectionner les N », which selects exactly what is listed.
//! Listing by model changes only the display: the show's order of
//! fixtures (groups, effect waves) does not move. A right-click on a
//! fixture opens the same actions as on the plan, « Supprimer » included
//! (`fixture_menu`, opened by the rule of `right_click`).
//!
//! `fixture_list` is drawn by `sidebar::side_bar` every frame while a
//! fixture tab is open, on the window's thread. The models are found again
//! each frame (`fixture_models`): cheap for a few hundred fixtures.

use egui::{Color32, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use super::SidebarState;
use crate::fixture_models::{self, Model, ModelKey};
use crate::fixtures::Attribute;
use crate::model::{Focus, Kind, Show};
use crate::state::Setting;
use crate::theme;
use crate::widgets::{choice_button, section_header};

/// One fixture tab: a button to add fixtures (the add dialog,
/// `add_fixtures`), the model chips, its groups (those made when adding,
/// any block made from a selection, any group of only its fixtures:
/// `patch_bridge::groups_in_tab`), a button to make a new block, then its
/// fixtures by model, with their live state.
pub fn fixture_list(ui: &mut Ui, show: &mut Show, kind: Kind, state: &mut SidebarState) {
    let add = egui::Button::new(format!("{}  Ajouter des projecteurs", icon::PLUS));
    if ui
        .add_enabled(show.patch_editable(), add)
        .on_hover_text("Dans le patch (type intégré ou fichier GDTF, adresses) et dans cet onglet")
        .on_disabled_hover_text(crate::edit_rules::PATCH_LOCKED)
        .clicked()
    {
        crate::add_fixtures::request(ui.ctx(), kind);
    }
    let models = fixture_models::models_in(show, kind);
    let mut filter = current_filter(state, show, &models);
    if models.len() >= 2
        && let Some(picked) = model_chips(ui, &models, filter, show.kind_members(kind).count())
    {
        state.model = picked.map(|key| (show.tab, key));
        filter = picked;
    }
    let groups = crate::patch_bridge::groups_in_tab(show, kind);
    section_header(ui, "Groupes", Some(groups.len()));
    for group in groups {
        group_row(ui, show, group);
    }
    new_block_button(ui, show, kind);
    let shown = fixture_models::shown(show, &models, filter, &state.search);
    if shown.is_empty() {
        section_header(ui, crate::patch_bridge::kind_label(kind), Some(0));
    }
    // Right-click on a row: the target is chosen at the press, the menu
    // opens at the release (`right_click`), drawn from the next frame.
    let button = crate::right_click::Button::read(ui.ctx());
    let mut pressed = None;
    for (model, members) in shown {
        model_heading(ui, show, model, &members);
        for index in members {
            let menu = RowMenu { open: state.menu_for == Some(index), pressed: button.pressed };
            if fixture_row(ui, show, index, menu) {
                pressed = Some(index);
            }
        }
    }
    if let Some(index) = pressed {
        crate::fixture_menu::select_for_menu(show, index);
    }
    state.menu_for = state.right.follow(button, || pressed);
    let hint = match kind {
        Kind::LedBar => "Les barres LED peuvent prendre l'image des surfaces sous elles : réglage « Pixel mapping » dans l'inspecteur.",
        Kind::MovingHead => "Clic : sélectionner · Maj + clic : ajouter · Clic droit : actions, Supprimer · Double-clic sur le plan : tout le groupe.",
    };
    ui.label(RichText::new(hint).small().color(theme::TEXT_FAINT));
}

/// The model chosen for this tab, if it is still in it; otherwise the
/// filter goes back to « Tout » (forgotten).
fn current_filter(state: &mut SidebarState, show: &Show, models: &[Model]) -> Option<ModelKey> {
    let chosen = state.model.filter(|(tab, _)| *tab == show.tab).map(|(_, key)| key);
    let filter = fixture_models::active_filter(models, chosen);
    if filter != chosen {
        state.model = None;
    }
    filter
}

/// « Tout N », then one chip per model with its count (maker, model, mode
/// and channels in the tooltip). Returns the filter clicked this frame:
/// `Some(None)` for « Tout ».
fn model_chips(ui: &mut Ui, models: &[Model], filter: Option<ModelKey>, total: usize) -> Option<Option<ModelKey>> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        if ui.add(choice_button(filter.is_none(), &format!("Tout {total}"))).on_hover_text("Tous les modèles de cet onglet").clicked() {
            picked = Some(None);
        }
        for model in models {
            let label = format!("{} {}", model.label, model.members.len());
            if ui.add(choice_button(filter == Some(model.key), &label)).on_hover_text(&model.tooltip).clicked() {
                picked = Some(Some(model.key));
            }
        }
    });
    picked
}

/// A model's heading in the list: its name and how many are shown, and
/// « Sélectionner les N », which selects exactly those (show order kept).
fn model_heading(ui: &mut Ui, show: &mut Show, model: &Model, members: &[usize]) {
    ui.add_space(theme::UNIT * 0.5);
    ui.horizontal(|ui| {
        ui.label(RichText::new(model.label.to_uppercase()).small().strong().color(theme::TEXT_MUTED)).on_hover_text(&model.tooltip);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let button = ui.small_button(format!("Sélectionner les {}", members.len())).on_hover_text("Sélectionne exactement les projecteurs listés ici");
            if button.clicked() {
                show.selection = members.iter().copied().collect();
                show.focus = Focus::Fixtures;
            }
        });
    });
    ui.add_space(theme::UNIT * 0.25);
}

/// « Nouveau groupe avec la sélection »: a block of the selected fixtures
/// of this tab, named after their model when there is one
/// (`fixture_models::new_block_name`).
fn new_block_button(ui: &mut Ui, show: &mut Show, kind: Kind) {
    let picked: Vec<usize> = show.selection_in_order().into_iter().filter(|i| show.elements.get(*i).is_some_and(|e| e.kind == kind)).collect();
    let label = format!("{}  Nouveau groupe avec la sélection ({})", icon::PLUS, picked.len());
    if ui
        .add_enabled(!picked.is_empty(), egui::Button::new(label))
        .on_hover_text("Un bloc de projecteurs (par exemple les wash côté jardin) pour lui donner ses propres réglages et effets")
        .on_disabled_hover_text("Sélectionne d'abord des projecteurs de cet onglet (clic, Maj + clic, lasso)")
        .clicked()
    {
        let name = fixture_models::new_block_name(show, kind, &picked);
        let group = crate::inspector_groups::new_fixture_group(show, name, Some(kind), &picked);
        show.select_group(group);
    }
}

/// A group in a fixture tab: select it (to set or animate it as a block),
/// open it, lock it.
fn group_row(ui: &mut Ui, show: &mut Show, group: usize) {
    let members: Vec<usize> = show.group_members(group).collect();
    let all = !members.is_empty() && members.iter().all(|i| show.selection.contains(i)) && members.len() == show.selection.len() && show.focus == Focus::Fixtures;
    let Some(group_name) = show.groups.get(group).map(|g| g.name.as_str()) else { return };
    let name = format!("{}  {group_name} ({})", icon::SELECTION, members.len());
    ui.horizontal(|ui| {
        if ui.add(choice_button(all, &name)).on_hover_text("Sélectionner ce groupe : l'inspecteur règle et anime tout le bloc").clicked() {
            show.select_group(group);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(locked) = show.groups.get_mut(group).map(|g| &mut g.locked) {
                crate::widgets::lock_button(ui, locked);
            }
            if crate::widgets::icon_button(ui, icon::PENCIL_SIMPLE, "Renommer, ordre des membres…", false).clicked() {
                show.focus = Focus::Group(group);
            }
        });
    });
}

/// What a row's right-click menu does this frame.
#[derive(Debug, Clone, Copy)]
struct RowMenu {
    /// It opens (the release of a right press on this row).
    open: bool,
    /// The right button went down this frame, somewhere.
    pressed: bool,
}

/// One fixture (`index` in `show.elements`): a dot of its colour at its
/// level (violet while it takes the picture), name, address and level,
/// lock. A click selects it alone; Shift or Ctrl adds or removes it; a
/// right-click opens the same actions as on the plan, « Supprimer »
/// included (`fixture_menu`). Returns whether the right button went down
/// on it.
fn fixture_row(ui: &mut Ui, show: &mut Show, index: usize, menu: RowMenu) -> bool {
    let selected = show.focus == Focus::Fixtures && show.selection.contains(&index);
    let level = show.fixture_level(index);
    let color = show.fixture_color(index);
    let mapped = show.output.flag(Setting::FixturePixelMap(index));
    let moving = [Attribute::Pan, Attribute::Tilt].into_iter().any(|a| show.output.effect(Setting::AttrFx(index, a)).is_some());
    let Some(e) = show.elements.get(index) else { return false };
    let mut locked = e.locked;
    let response = ui
        .horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
            let shown = if mapped { Color32::from_rgb(0x8B, 0x7C, 0xF6) } else { theme::dim(color, level.max(0.15)) };
            ui.painter().circle_filled(dot.center(), 5.0, shown);
            let text = RichText::new(&e.name).color(if selected { theme::ACCENT } else { theme::TEXT });
            let r = ui.add(egui::Button::selectable(selected, text));
            ui.label(RichText::new(format!("{} · {:.0} %", e.address, level * 100.0)).small().color(theme::TEXT_FAINT));
            if mapped {
                ui.label(RichText::new(icon::FILM_STRIP).small().color(theme::TEXT_MUTED)).on_hover_text("Prend l'image du canevas (pixel mapping)");
            }
            if moving {
                ui.label(RichText::new(icon::ARROWS_CLOCKWISE).small().color(theme::TEXT_MUTED)).on_hover_text("Mouvement en cours");
            }
            crate::widgets::lock_button(ui, &mut locked);
            r
        })
        .inner;
    if let Some(e) = show.elements.get_mut(index) {
        e.locked = locked;
    }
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
    let pressed_here = menu.pressed && response.hovered();
    let command = crate::right_click::menu_command(menu.open, pressed_here, response.clicked());
    crate::right_click::menu(&response, command, |ui| crate::fixture_menu::fixture_menu(ui, show, index));
    pressed_here
}
