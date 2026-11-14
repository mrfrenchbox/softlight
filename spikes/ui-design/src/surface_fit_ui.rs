//! "Fit" actions on a surface, in its right-click menu and in its
//! inspector, as in MadMapper: how the picture meets the surface
//! (stretch, fill, whole), the surface's shape (the media's proportions,
//! an output's zone, straight), and spreading one picture over a group.
//! They change the shared layout, so they are locked in Live mode.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use crate::layers::Layers;
use crate::model::{Member, Show};
use crate::state::{Setting, Value};
use crate::surfaces::Fit;
use crate::theme;
use crate::widgets::choice_button;

/// Every fit action for one surface. `in_menu` closes the menu after a click.
pub fn fit_actions(ui: &mut Ui, show: &mut Show, layers: &Layers, index: usize, in_menu: bool) {
    let editable = show.layout_editable();
    ui.add_enabled_ui(editable, |ui| {
        picture_fit(ui, show, index, in_menu);
        shape_fit(ui, show, layers, index, in_menu);
        group_spread(ui, show, index, in_menu);
    });
}

fn picture_fit(ui: &mut Ui, show: &mut Show, index: usize, in_menu: bool) {
    let Some(current) = show.surfaces.get(index).map(|s| s.frame.fit) else { return };
    ui.label(RichText::new("Image dans la surface").small().color(theme::TEXT_MUTED));
    ui.horizontal(|ui| {
        for fit in Fit::ALL {
            if ui.add(choice_button(current == fit, fit.label())).on_hover_text(fit.explanation()).clicked() {
                if let Some(s) = show.surfaces.get_mut(index) {
                    s.frame.fit = fit;
                }
                if in_menu {
                    ui.close();
                }
            }
        }
    });
}

fn shape_fit(ui: &mut Ui, show: &mut Show, layers: &Layers, index: usize, in_menu: bool) {
    ui.label(RichText::new("Forme de la surface").small().color(theme::TEXT_MUTED));
    let media = show.live.media(Setting::SurfaceMedia(index)).and_then(|m| show.library.get(m));
    let aspect = media.map(|m| layers.media_aspect(m));
    let tip = aspect.map_or_else(|| "La surface ne joue pas de média".to_owned(), |a| format!("Rectangle aux proportions du média ({a:.2} : 1), même centre et même largeur"));
    if ui.add_enabled(aspect.is_some(), egui::Button::new(format!("{}  Au format du média", icon::FRAME_CORNERS))).on_hover_text(tip).clicked() {
        if let Some(a) = aspect {
            show.shape_surface_like_media(index, a);
        }
        if in_menu {
            ui.close();
        }
    }
    if let Some(output) = show.output_of_surface(index) {
        let name = show.outputs[output].name.clone();
        if ui.button(format!("{}  Remplir « {name} »", icon::ARROWS_OUT)).on_hover_text("La surface couvre exactement la zone de cette sortie").clicked() {
            show.fit_surface_to_output(index, output);
            if in_menu {
                ui.close();
            }
        }
    }
    let names: Vec<String> = show.outputs.iter().map(|o| o.name.clone()).collect();
    ui.menu_button(format!("{}  Remplir une autre sortie", icon::MONITOR), |ui| {
        for (output, name) in names.iter().enumerate() {
            if ui.button(name).clicked() {
                show.fit_surface_to_output(index, output);
                ui.close();
            }
        }
    });
    if ui.button(format!("{}  Remettre droite", icon::SQUARE)).on_hover_text("Un rectangle bien droit autour de la forme actuelle").clicked() {
        show.straighten_surface(index);
        if in_menu {
            ui.close();
        }
    }
}

fn group_spread(ui: &mut Ui, show: &mut Show, index: usize, in_menu: bool) {
    let groups: Vec<(usize, String)> = show
        .groups
        .iter()
        .enumerate()
        .filter(|(_, g)| g.members.contains(&Member::Surface(index)))
        .map(|(g, group)| (g, group.name.clone()))
        .collect();
    if groups.is_empty() {
        return;
    }
    ui.label(RichText::new("Groupe").small().color(theme::TEXT_MUTED));
    for (group, name) in groups {
        let surfaces: Vec<usize> = show.group_surfaces(group).collect();
        let spread = surfaces.iter().all(|s| show.live.index(Setting::SurfaceSpan(*s)) == Some(group));
        let label = if spread { format!("{}  Ne plus étaler sur « {name} »", icon::FRAME_CORNERS) } else { format!("{}  Étaler une image sur « {name} »", icon::FRAME_CORNERS) };
        if ui.button(label).on_hover_text("Toutes les surfaces du groupe montrent chacune leur partie d'une même image").clicked() {
            for s in surfaces {
                if spread {
                    show.live.remove(Setting::SurfaceSpan(s));
                } else {
                    show.live.set(Setting::SurfaceSpan(s), Value::Index(Some(group)));
                }
            }
            if in_menu {
                ui.close();
            }
        }
    }
}
