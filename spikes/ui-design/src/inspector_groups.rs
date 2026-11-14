//! Groups: any mix of surfaces and fixtures, in a chosen order. A group
//! lets you play one media on all its surfaces (or spread one picture over
//! all of them), and run effects along its fixtures in that order.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use crate::model::{Focus, Group, Member, Show};
use crate::sidebar::kind_icon;
use crate::state::{Setting, Value};
use crate::theme;
use crate::widgets::{choice_button, icon_button, section_header};

/// Width of drop-down menus: fixed, so the panel does not grow.
const COMBO_WIDTH: f32 = 240.0;

/// Groupes tab: every group with what it holds.
pub fn group_list(ui: &mut Ui, show: &mut Show) {
    section_header(ui, "Groupes", Some(show.groups.len()));
    ui.label(RichText::new("Un groupe peut mélanger surfaces et projecteurs. L'ordre des membres est celui que suivent les effets.").small().color(theme::TEXT_FAINT));
    for index in 0..show.groups.len() {
        let selected = show.focus == Focus::Group(index);
        let group = &show.groups[index];
        let (surfaces, fixtures) = counts(group);
        let glyph = group.kind.map_or(icon::STACK, kind_icon);
        let text = RichText::new(format!("{glyph}  {}", group.name)).color(if selected { theme::ACCENT } else { theme::TEXT });
        ui.horizontal(|ui| {
            if ui.add(egui::Button::selectable(selected, text)).clicked() {
                show.focus = Focus::Group(index);
            }
            ui.label(RichText::new(summary(surfaces, fixtures)).small().color(theme::TEXT_FAINT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::widgets::lock_button(ui, &mut show.groups[index].locked);
            });
        });
    }
    ui.add_space(theme::UNIT * 0.5);
    if ui
        .button(format!("{}  Nouveau groupe", icon::PLUS))
        .on_hover_text("Avec les projecteurs sélectionnés, ou la surface sélectionnée")
        .clicked()
    {
        new_group(show);
    }
}

fn counts(group: &Group) -> (usize, usize) {
    let surfaces = group.members.iter().filter(|m| matches!(m, Member::Surface(_))).count();
    (surfaces, group.members.len() - surfaces)
}

fn summary(surfaces: usize, fixtures: usize) -> String {
    match (surfaces, fixtures) {
        (0, f) => format!("{f} projecteur(s)"),
        (s, 0) => format!("{s} surface(s)"),
        (s, f) => format!("{s} surface(s) · {f} projecteur(s)"),
    }
}

fn new_group(show: &mut Show) {
    let mut members: Vec<Member> = show.selection_in_order().into_iter().map(Member::Fixture).collect();
    if let Focus::Surface(s) = show.focus {
        members = vec![Member::Surface(s)];
    }
    show.groups.push(Group { name: format!("Groupe {}", show.groups.len() + 1), kind: None, members, locked: false });
    show.focus = Focus::Group(show.groups.len() - 1);
}

/// Inspector of one group.
pub fn group_panel(ui: &mut Ui, show: &mut Show, index: usize) {
    let Some(group) = show.groups.get_mut(index) else { return };
    ui.label(RichText::new(format!("{}  Groupe", icon::STACK)).heading());
    ui.add(egui::TextEdit::singleline(&mut group.name).desired_width(f32::INFINITY));
    ui.checkbox(&mut group.locked, "Verrouiller tout le groupe sur le plan")
        .on_hover_text("Aucun membre ne peut être déplacé ou déformé par accident");
    members_section(ui, show, index);
    let surfaces: Vec<usize> = show.group_surfaces(index).collect();
    if !surfaces.is_empty() {
        surfaces_section(ui, show, index, &surfaces);
    }
    let fixtures: Vec<usize> = show.group_members(index).collect();
    if !fixtures.is_empty() {
        section_header(ui, "Projecteurs du groupe", Some(fixtures.len()));
        ui.label(RichText::new("Sélectionne-les pour régler leurs attributs par familles et lancer des effets répartis dans l'ordre du groupe.").small().color(theme::TEXT_FAINT));
        if ui.button(format!("{}  Sélectionner les projecteurs", icon::SELECTION)).clicked() {
            show.select_group(index);
        }
    }
}

fn members_section(ui: &mut Ui, show: &mut Show, index: usize) {
    let members = show.groups[index].members.clone();
    section_header(ui, "Membres, dans l'ordre", Some(members.len()));
    let mut remove = None;
    let mut raise = None;
    for (position, member) in members.iter().enumerate() {
        let (glyph, name) = match member {
            Member::Fixture(i) => (show.elements.get(*i).map_or(icon::QUESTION, |e| kind_icon(e.kind)), show.elements.get(*i).map_or("?", |e| e.name.as_str())),
            Member::Surface(i) => (icon::SQUARES_FOUR, show.surfaces.get(*i).map_or("?", |s| s.name.as_str())),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}.", position + 1)).small().color(theme::TEXT_FAINT));
            ui.label(format!("{glyph}  {name}"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, icon::X, "Retirer du groupe", false).clicked() {
                    remove = Some(position);
                }
                if position > 0 && icon_button(ui, icon::ARROW_UP, "Avancer dans l'ordre", false).clicked() {
                    raise = Some(position);
                }
            });
        });
    }
    let group = &mut show.groups[index];
    if let Some(position) = remove {
        // A surface leaving the group stops showing part of its picture.
        if let Member::Surface(surface) = group.members.remove(position)
            && show.live.index(Setting::SurfaceSpan(surface)) == Some(index)
        {
            show.live.remove(Setting::SurfaceSpan(surface));
        }
    }
    let group = &mut show.groups[index];
    if let Some(position) = raise {
        group.members.swap(position, position - 1);
    }
    add_members(ui, show, index);
}

fn add_members(ui: &mut Ui, show: &mut Show, index: usize) {
    let selection = show.selection_in_order();
    ui.horizontal_wrapped(|ui| {
        if !selection.is_empty() && ui.button(format!("{}  Ajouter les {} projecteur(s) sélectionné(s)", icon::PLUS, selection.len())).clicked() {
            let members = &mut show.groups[index].members;
            for fixture in &selection {
                if !members.contains(&Member::Fixture(*fixture)) {
                    members.push(Member::Fixture(*fixture));
                }
            }
        }
        let names: Vec<(usize, String)> = show.surfaces.iter().enumerate().filter(|(_, s)| !s.mask).map(|(i, s)| (i, s.name.clone())).collect();
        egui::ComboBox::from_id_salt(("group-add-surface", index))
            .selected_text(format!("{}  Ajouter une surface", icon::PLUS))
            .show_ui(ui, |ui| {
                for (surface, name) in names {
                    let present = show.groups[index].members.contains(&Member::Surface(surface));
                    if ui.add_enabled(!present, egui::Button::selectable(false, name)).clicked() {
                        // Joining a group spread over one picture: take your part of it.
                        let spread = show.group_surfaces(index).next().is_some_and(|s| show.live.index(Setting::SurfaceSpan(s)) == Some(index));
                        show.groups[index].members.push(Member::Surface(surface));
                        if spread {
                            show.live.set(Setting::SurfaceSpan(surface), Value::Index(Some(index)));
                        }
                    }
                }
            });
    });
}

fn surfaces_section(ui: &mut Ui, show: &mut Show, index: usize, surfaces: &[usize]) {
    section_header(ui, "Surfaces du groupe", Some(surfaces.len()));
    let current = show.live.media(Setting::SurfaceMedia(surfaces[0]));
    let label = current.and_then(|m| show.library.get(m)).map_or("Choisir un média pour toutes".to_owned(), |m| m.name.clone());
    let mut chosen = None;
    egui::ComboBox::from_id_salt(("group-media", index))
        .selected_text(label)
        .width(COMBO_WIDTH)
        .show_ui(ui, |ui| {
            for (m, media) in show.library.iter().enumerate().filter(|(_, m)| m.category != crate::media::Category::Effect) {
                if ui.selectable_label(current == Some(m), &media.name).clicked() {
                    chosen = Some(m);
                }
            }
        });
    if let Some(media) = chosen {
        for surface in surfaces {
            show.live.set(Setting::SurfaceMedia(*surface), Value::Media(Some(media)));
        }
    }
    let spread = surfaces.iter().all(|s| show.live.index(Setting::SurfaceSpan(*s)) == Some(index));
    let mut wanted = spread;
    ui.checkbox(&mut wanted, "Étaler une seule image sur tout le groupe")
        .on_hover_text("Chaque surface montre sa partie de la même image, comme un seul grand écran");
    if wanted != spread {
        for surface in surfaces {
            if wanted {
                show.live.set(Setting::SurfaceSpan(*surface), Value::Index(Some(index)));
            } else {
                show.live.remove(Setting::SurfaceSpan(*surface));
            }
        }
    }
    let mut opacity = show.live.number(Setting::SurfaceOpacity(surfaces[0]), 1.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Opacité de toutes").color(theme::TEXT_MUTED));
        if ui.add(egui::Slider::new(&mut opacity, 0.0..=1.0).show_value(false)).changed() {
            for surface in surfaces {
                show.live.set(Setting::SurfaceOpacity(*surface), Value::Number(opacity));
            }
        }
    });
    let effects: Vec<(usize, String)> = show.library.iter().enumerate().filter(|(_, m)| m.category == crate::media::Category::Effect).map(|(i, m)| (i, m.name.clone())).collect();
    egui::ComboBox::from_id_salt(("group-effect", index))
        .selected_text(format!("{}  Ajouter un effet à toutes", icon::MAGIC_WAND))
        .show_ui(ui, |ui| {
            for (effect, name) in effects {
                if ui.add(choice_button(false, &name)).clicked() {
                    for surface in surfaces {
                        show.set_surface_media(*surface, effect);
                    }
                }
            }
        });
}
