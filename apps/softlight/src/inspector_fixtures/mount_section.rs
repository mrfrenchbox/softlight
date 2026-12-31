//! « En 3D »: how the selected fixtures are fixed in the room, which the
//! plan, seen from above, does not show: height, hung or standing, which
//! way they lean or are turned (`model/mount.rs`). Only the export to a 3D
//! program uses it, also offered here (`export_3d.rs`); the light and the
//! plan do not change. What is changed goes to every selected fixture,
//! that one setting only; locked fixtures keep theirs. Greyed in Live.
//!
//! `section` is drawn by `inspector_fixtures::fixtures_panel` every frame
//! the section is open, on the window's thread.

use egui::{DragValue, RichText, Ui};
use egui_phosphor::regular as icon;

use crate::edit_rules::PlanItem;
use crate::model::{Kind, Mount, Show};
use crate::theme;
use crate::widgets::{LABEL_WIDTH, choice_button};

/// Metres per point when the height is dragged.
const HEIGHT_SPEED: f64 = 0.02;
/// Degrees per point when an angle is dragged.
const ANGLE_SPEED: f64 = 1.0;

/// The settings of the `selected` fixtures: the first one's are shown.
pub fn section(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    let Some(shown) = selected.first().and_then(|i| show.elements.get(*i)).map(|e| e.mount) else { return };
    let any = |show: &Show, kind: Kind| selected.iter().any(|i| show.elements.get(*i).is_some_and(|e| e.kind == kind));
    let (heads, fixed) = (any(show, Kind::MovingHead), any(show, Kind::LedBar));
    let editable = show.layout_editable() && selected.iter().any(|i| !show.is_locked(PlanItem::Fixture(*i)));
    let mut mount = shown;
    ui.add_enabled_ui(editable, |ui| {
        number(ui, "Hauteur", "Du sol au projecteur", |ui| ui.add(DragValue::new(&mut mount.height).range(0.0..=Mount::MAX_HEIGHT).speed(HEIGHT_SPEED).max_decimals(2).suffix(" m")));
        ui.horizontal(|ui| {
            ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new("Accroche"));
            for (standing, label, tip) in [(false, "Accroché", "Sous une structure : au repos, sa lumière part vers le bas"), (true, "Posé", "Au sol ou sur un support : au repos, sa lumière part vers le haut")] {
                if ui.add(choice_button(mount.standing == standing, label)).on_hover_text(tip).clicked() {
                    mount.standing = standing;
                }
            }
        });
        if fixed {
            let tip = "Pour les projecteurs fixes. 0° : droit vers le bas (accroché) ou vers le haut (posé). 90° : à l'horizontale, vers le public si le projecteur n'est pas tourné sur le plan";
            number(ui, "Inclinaison", tip, |ui| ui.add(degrees(&mut mount.tilt)));
        }
        if heads {
            let tip = "Pour les lyres. Dans le sens des aiguilles d'une montre, vu de dessus : à régler si la lyre de la 3D regarde ailleurs que la vraie";
            number(ui, "Tournée de", tip, |ui| ui.add(degrees(&mut mount.turn)));
        }
    });
    if mount != shown {
        give(show, selected, shown, mount);
    }
    let differ = selected.iter().any(|i| show.elements.get(*i).is_some_and(|e| e.mount != mount));
    let note = if differ { "Réglages différents dans la sélection : ceux du premier sont montrés, ce que tu changes va à tous." } else { "Pour la vue 3D seulement : ne change ni la lumière, ni le plan." };
    ui.label(RichText::new(note).small().color(theme::TEXT_FAINT));
    if ui.button(format!("{}  Vue 3D", icon::CUBE_FOCUS)).on_hover_text(crate::view_3d::TIP).clicked() {
        crate::view_3d::ask(ui.ctx());
    }
    if ui.button(format!("{}  Exporter en 3D (MVR)…", icon::CUBE)).on_hover_text("Tous les projecteurs du plan, pour BlenderDMX ou un autre programme de 3D").clicked() {
        crate::export_3d::export_with_dialog(ui.ctx());
    }
}

/// An angle's field.
fn degrees(value: &mut f32) -> DragValue<'_> {
    DragValue::new(value).range(-180.0..=180.0).speed(ANGLE_SPEED).max_decimals(1).suffix(" °")
}

/// A row: its name, then its field.
fn number(ui: &mut Ui, label: &str, tip: &str, field: impl FnOnce(&mut Ui) -> egui::Response) {
    ui.horizontal(|ui| {
        ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(label)).on_hover_text(tip);
        field(ui);
    });
}

/// Gives what changed from `shown` to `wanted` to every selected fixture
/// that is not locked; the settings that did not change stay each one's.
fn give(show: &mut Show, selected: &[usize], shown: Mount, wanted: Mount) {
    for index in selected {
        if show.is_locked(PlanItem::Fixture(*index)) {
            continue;
        }
        let Some(element) = show.elements.get_mut(*index) else { continue };
        let own = element.mount;
        let pick = |shown: f32, wanted: f32, own: f32| if (shown - wanted).abs() > 0.0 { wanted } else { own };
        element.mount = Mount {
            height: pick(shown.height, wanted.height, own.height),
            standing: if shown.standing == wanted.standing { own.standing } else { wanted.standing },
            tilt: pick(shown.tilt, wanted.tilt, own.tilt),
            turn: pick(shown.turn, wanted.turn, own.turn),
        }
        .repaired();
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn only_what_changed_goes_to_the_others_and_never_to_a_locked_one() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        show.elements[1].mount = Mount { height: 2.0, standing: true, ..Mount::DEFAULT };
        show.elements[2].locked = true;
        let shown = show.elements[0].mount;
        give(&mut show, &[0, 1, 2], shown, Mount { height: 6.0, ..shown });
        assert_eq!(show.elements[0].mount, Mount { height: 6.0, ..Mount::DEFAULT });
        assert_eq!(show.elements[1].mount, Mount { height: 6.0, standing: true, ..Mount::DEFAULT }, "still standing");
        assert_eq!(show.elements[2].mount, Mount::DEFAULT, "locked");
    }

    #[test]
    fn images_of_the_3d_section() {
        let fresh = || {
            let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
            show.elements[0].mount = Mount { height: 5.5, turn: 90.0, ..Mount::DEFAULT };
            show
        };
        let show = fresh();
        let of = |kind: Kind| (0..show.elements.len()).filter(|i| show.elements[*i].kind == kind).take(2).collect::<Vec<usize>>();
        let (heads, bars) = (of(Kind::MovingHead), of(Kind::LedBar));
        for (name, selected) in [("en-3d-lyres", heads.clone()), ("en-3d-barre", bars[..1].to_vec()), ("en-3d-melange", [heads, bars].concat())] {
            let mut show = fresh();
            crate::off_screen::picture(name, egui::Vec2::new(340.0, 230.0), &[], |ui| section(ui, &mut show, &selected));
        }
    }
}
