//! "Fit" actions on a surface, in its right-click menu and in its
//! inspector, as in MadMapper: how the picture meets the surface
//! (stretch, fill, whole), the surface's shape (the media's proportions,
//! an output's zone, straight), and spreading one picture over a group.
//! In the inspector only, « Tourner la surface »: its angle in figures and
//! by steps, as the round handle of the plan turns it with the mouse
//! (`canvas/turn_handle.rs`).
//! All are locked in Live mode: they change the layout shared by every
//! scene, but for the spread, a scene setting (`SurfaceSpan`, in the live
//! state), kept with « Mettre à jour » like the others.
//!
//! `fit_actions` is drawn by `canvas::surface_menu` while that menu is
//! open, and by `inspector::surface_panel` every frame a surface is
//! inspected, with `turn_row`; on the window's thread.

use egui::{DragValue, RichText, Ui};
use egui_phosphor::regular as icon;

use crate::edit_rules::PlanItem;
use crate::layers::Layers;
use crate::model::{Member, Show};
use crate::state::{Setting, Value};
use crate::surfaces::Fit;
use crate::theme;
use crate::widgets::choice_button;

/// The turns one click makes, in degrees clockwise.
const TURNS: [(&str, f32); 4] = [("−90°", -90.0), ("−15°", -15.0), ("+15°", 15.0), ("+90°", 90.0)];
/// Degrees per point when the angle is dragged.
const TURN_SPEED: f64 = 1.0;

/// « Tourner la surface »: its angle, a turn by steps, or back to 0°.
/// Greyed in Live and while its shape is locked.
pub fn turn_row(ui: &mut Ui, show: &mut Show, index: usize) {
    let Some(turn) = show.surfaces.get(index).map(|s| s.turn) else { return };
    let mut wanted = None;
    let reshapable = show.layout_editable() && !show.is_locked(PlanItem::Surface(index));
    ui.label(RichText::new("Tourner la surface").small().color(theme::TEXT_MUTED));
    ui.add_enabled_ui(reshapable, |ui| {
        ui.horizontal_wrapped(|ui| {
            let mut angle = turn;
            let field = DragValue::new(&mut angle).range(-180.0..=180.0).speed(TURN_SPEED).max_decimals(1).suffix(" °");
            let tip = "L'angle, dans le sens des aiguilles d'une montre : l'image et les découpes tournent avec la forme. Le rond au-dessus de la surface, sur le plan, le fait à la souris";
            if ui.add(field).on_hover_text(tip).changed() {
                wanted = Some(angle);
            }
            for (label, by) in TURNS {
                if ui.button(label).clicked() {
                    wanted = Some(turn + by);
                }
            }
            if ui.button("Droit").on_hover_text("Revenir à 0° ; la surface garde sa forme").clicked() {
                wanted = Some(0.0);
            }
        });
    });
    if let Some(angle) = wanted {
        show.turn_surface(index, angle);
    }
}

/// Every fit action for one surface. `in_menu` closes the menu after a click.
pub fn fit_actions(ui: &mut Ui, show: &mut Show, layers: &Layers, index: usize, in_menu: bool) {
    let editable = show.layout_editable();
    // A locked shape (its padlock or its group's) is not reshaped by one
    // click either; how the picture sits in it still changes.
    let reshapable = editable && !show.is_locked(PlanItem::Surface(index));
    ui.add_enabled_ui(editable, |ui| picture_fit(ui, show, index, in_menu));
    ui.add_enabled_ui(reshapable, |ui| shape_fit(ui, show, layers, index, in_menu));
    if editable && !reshapable {
        ui.label(RichText::new("Forme verrouillée (surface ou groupe)").small().color(theme::TEXT_FAINT));
    }
    ui.add_enabled_ui(editable, |ui| group_spread(ui, show, index, in_menu));
}

/// How the picture meets the surface, one button per `Fit`.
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

/// New shapes for the surface: the media's proportions, the zone of the
/// output it sits in or of another one, or a straight rectangle.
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

/// For each group holding the surface: spread one picture over all its
/// surfaces, or stop.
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
                    show.unset_by_hand(Setting::SurfaceSpan(s));
                } else {
                    show.set_by_hand(Setting::SurfaceSpan(s), Value::Index(Some(group)));
                }
            }
            if in_menu {
                ui.close();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Focus, Mode};
    use egui::{Context, Vec2};

    /// The width the window gives the inspector at first (`main_panels.rs`).
    const COLUMN: Vec2 = Vec2::new(340.0, 1100.0);

    /// The demonstration's wall, selected.
    fn wall() -> Show {
        let mut show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
        show.focus = Focus::Surface(1);
        show
    }

    /// A click on the button `text` of the row.
    fn click(show: &mut Show, text: &str) {
        let at = crate::off_screen::place_of(COLUMN, text, |ui| turn_row(ui, show, 1)).unwrap();
        let ctx = Context::default();
        theme::apply(&ctx);
        for events in std::iter::once(Vec::new()).chain(crate::off_screen::click(at)) {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, COLUMN)), events, ..Default::default() };
            ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(10.0)).show(ui, |ui| turn_row(ui, show, 1));
            })
            .textures_delta
            .clear();
        }
    }

    #[test]
    fn each_button_turns_the_surface_and_droit_brings_it_back() {
        let mut show = wall();
        let before = show.surfaces[1].clone();
        for (button, angle) in [("+15°", 15.0), ("+90°", 105.0), ("+90°", -165.0), ("−15°", 180.0), ("−90°", 90.0), ("Droit", 0.0)] {
            click(&mut show, button);
            assert!((show.surfaces[1].turn - angle).abs() < 1e-3, "{button}: {} instead of {angle}", show.surfaces[1].turn);
        }
        for (a, b) in show.surfaces[1].shape.handles().iter().zip(before.shape.handles()) {
            assert!(a.distance(b) < 1e-4, "its own shape, leaning: {a:?} {b:?}");
        }
    }

    #[test]
    fn nothing_turns_in_live_nor_under_a_padlock() {
        for lock in [(|s: &mut Show| s.mode = Mode::Live) as fn(&mut Show), |s| s.surfaces[1].locked = true] {
            let mut show = wall();
            lock(&mut show);
            let before = show.surfaces[1].clone();
            click(&mut show, "+15°");
            assert_eq!(show.surfaces[1], before);
        }
    }

    /// To look at them: `SOFTLIGHT_IMAGES=<folder> cargo test -p softlight images_of`.
    #[test]
    fn images_of_the_surface_inspector() {
        for (name, prepare) in [("mur", (|s: &mut Show| s.turn_surface(1, 30.0)) as fn(&mut Show)), ("masque", |s| s.surfaces[1].mask = true), ("verrou", |s| (s.surfaces[1].mask, s.surfaces[1].locked) = (true, true))] {
            let (mut show, layers, mut pins) = (wall(), Layers::default(), crate::inspector_fixtures::pins::Pins::default());
            prepare(&mut show);
            crate::off_screen::picture(&format!("inspecteur-{name}"), COLUMN, &[], |ui| crate::inspector::inspector(ui, &mut show, &mut sl_show::Show::new(), &mut pins, &layers, &[]));
        }
    }
}
