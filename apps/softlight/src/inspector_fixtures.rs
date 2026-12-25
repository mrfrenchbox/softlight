//! Inspector for the selected fixtures, organised by feature families as on
//! a lighting console (Dimmer, Position, Couleur, Gobo, Faisceau, Focus),
//! each a folding section that remembers whether it is open (egui's memory:
//! UI state only, never saved). A patched fixture shows what its real type
//! has (`Show::real_types`, the same table as the DMX); a fixture « hors
//! patch » shows its saved profile. A mixed selection shows every attribute
//! any of them has, each row acting only on the fixtures that have it, with
//! a count (« 2/3 ») when not all do (`rules.rs`). Each attribute has a
//! slider, its origin chip, a MIDI button and a tempo button that runs an
//! effect spread along those fixtures; a channel its GDTF file describes
//! gets named buttons instead (`course.rs`: functions, named ranges, gobo
//! pictures, colour swatches, shutter in hertz, rotations). The header
//! (`header.rs`) names the real type or the models of the selection; the
//! colour section and the folded « Autres canaux » list are in `color.rs`;
//! the palettes line of four sections in `palettes.rs`; the confirmed
//! control commands (reset…) in `controls.rs`; a fixed fixture selected
//! alone gets « Sur le plan » (`plan_shape.rs`: angle, length, pixel order). Since the Palettes panel
//! (`tiles_ui.rs`) plays the looks, the rows of every channel but the
//! intensity and the shutter are kept under « Valeurs manuelles », folded
//! by default, for channel tests. A selection of lasers has them in a
//! « Laser » section instead, open (pattern, rotation, size, the other
//! channels of its table: what a laser plays with), under a line saying
//! whether the « Laser » switch lets them light up (`laser_ui.rs`).
//!
//! With nothing selected it shows the stage's « Plateau » section instead
//! (`inspector_stage.rs`).
//!
//! `fixtures_panel` is drawn by `inspector::inspector` while fixtures have
//! the focus (`Focus::Fixtures`), every frame, on the window's thread.

use egui::collapsing_header::CollapsingState;
use egui::{RichText, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::fixtures::{AttributeEffect, Family};
use crate::model::{Show, attr_setting};
use crate::state::Setting;
use crate::theme;
use crate::widgets::{LABEL_WIDTH, choice_button, default_effect, effect_editor, empty_state, icon_button, origin_chip, section_header};

/// The colour section, its notes and the « Autres canaux » list.
pub mod color;
/// The header: name, real type or models, lock, « Revenir à la scène ».
mod header;
/// The rules for a (mixed) selection, as pure functions.
pub mod rules;
/// What named buttons give each fixture of a mixed selection.
pub mod course_rules;
/// A row for a channel its GDTF file describes: named buttons.
mod course;
/// The « Contrôle » section: reset, lamp… with confirmation.
mod controls;
/// Thumbnails of the gobo pictures.
pub(crate) mod thumbnails;
/// The palettes line of the Couleur, Gobo, Position and Faisceau sections.
mod palettes;
/// « Sur le plan »: angle, length and pixel order of a fixed fixture.
mod plan_shape;

use rules::Row;

/// Position presets: name, pan, tilt.
const POSITIONS: [(&str, f32, f32); 6] = [
    ("Public", 0.5, 0.95),
    ("Centre", 0.5, 0.55),
    ("Ciel", 0.5, 0.1),
    ("Croisés", 0.3, 0.6),
    ("Batterie", 0.62, 0.45),
    ("Chant", 0.5, 0.75),
];
/// How an effect is spread along the selection: label, part of a cycle.
const SPREADS: [(&str, f32); 3] = [("Ensemble", 0.0), ("Demi-vague", 0.5), ("Vague", 1.0)];

/// The panel for the selected fixtures, in group order; when nothing is
/// selected, the stage's size (`inspector_stage`) and a hint.
pub fn fixtures_panel(ui: &mut Ui, show: &mut Show) {
    if show.selection_in_order().is_empty() {
        crate::inspector_stage::stage_section(ui, show);
        empty_state(ui, icon::CURSOR, "Rien de sélectionné", "Clique un projecteur, une surface ou une sortie sur le plan, ou choisis un onglet à gauche.");
        return;
    }
    header::header(ui, show);
    // The header's model chips may have narrowed the selection.
    let selected = show.selection_in_order();
    if selected.is_empty() {
        return;
    }
    crate::laser_ui::state_line(ui, show, &selected);
    let lasers = selected.iter().all(|i| show.is_laser(*i));
    let rows = rules::rows(show, &selected);
    for family in Family::ALL {
        let family_rows: Vec<&Row> = rows.iter().filter(|r| r.attribute.family() == family).collect();
        // Couleur stays: the swatches colour the plan whatever the type.
        // Focus and Autres have only raw values: under « Valeurs manuelles ».
        // A laser's gobo and beam rows are in « Laser ».
        if (family_rows.is_empty() && family != Family::Color) || matches!(family, Family::Focus | Family::Other) || (lasers && LASER_FAMILIES.contains(&family)) {
            continue;
        }
        folding_section(ui, family.label(), family.label(), true, |ui| {
            if let Some(pool) = crate::fixture_palettes::Pool::of_family(family) {
                palettes::palette_line(ui, show, &selected, pool);
            }
            match family {
                Family::Color => color::color_section(ui, show, &selected),
                Family::Position => {
                    crate::joystick::ui::joystick(ui, show, &selected);
                    position_presets(ui, show, &selected);
                }
                // The intensity and the shutter stay at hand.
                Family::Dimmer => {
                    for row in &family_rows {
                        attr_row(ui, show, selected.len(), row);
                    }
                }
                _ => {}
            }
            if family == Family::Position {
                crate::motion::ui::limits_section(ui, show, &selected);
            }
        });
    }
    if lasers {
        laser_section(ui, show, &rows, selected.len());
    } else {
        manual_values(ui, show, &rows, selected.len());
    }
    controls::controls_section(ui, show, &selected);
    color::other_channels(ui, show, &selected);
    if let [index] = selected[..] {
        plan_shape::section(ui, show, index);
    }
    section_header(ui, "Mémoriser", None);
    if ui
        .button(format!("{}  Nouvelle cue avec ces réglages", icon::LIGHTNING))
        .on_hover_text("Une cue qui ne contient que les réglages de ces projecteurs")
        .clicked()
    {
        show.new_cue_from_selection();
    }
}

/// The families whose rows a selection of lasers has in « Laser ».
const LASER_FAMILIES: [Family; 4] = [Family::Gobo, Family::Beam, Family::Focus, Family::Other];

/// « Laser », open by default, for a selection of lasers: pattern,
/// rotation, size and the other channels of their table, in channel
/// family order.
fn laser_section(ui: &mut Ui, show: &mut Show, rows: &[Row], total: usize) {
    let laser: Vec<&Row> = rows.iter().filter(|r| LASER_FAMILIES.contains(&r.attribute.family())).collect();
    if laser.is_empty() {
        return;
    }
    folding_section(ui, "laser", "Laser", true, |ui| {
        for row in laser {
            attr_row(ui, show, total, row);
        }
    });
}

/// « Valeurs manuelles », folded by default: every channel but the
/// intensity and the shutter, value by value, family by family, to test a
/// channel. To play, the Palettes panel's tiles (bottom panel).
fn manual_values(ui: &mut Ui, show: &mut Show, rows: &[Row], total: usize) {
    let manual: Vec<&Row> = rows.iter().filter(|r| r.attribute.family() != Family::Dimmer).collect();
    if manual.is_empty() {
        return;
    }
    folding_section(ui, "valeurs-manuelles", "Valeurs manuelles", false, |ui| {
        ui.label(RichText::new("Canal par canal, pour tester. Pour jouer : panneau Palettes, en bas.").small().color(theme::TEXT_FAINT));
        for family in Family::ALL {
            let family_rows: Vec<&&Row> = manual.iter().filter(|r| r.attribute.family() == family).collect();
            if family_rows.is_empty() {
                continue;
            }
            ui.label(RichText::new(family.label()).small().strong().color(theme::TEXT_MUTED));
            for row in family_rows {
                attr_row(ui, show, total, row);
            }
        }
    });
}

/// A section with a quiet title that folds; open or closed is remembered
/// by egui under `key` (the same for every selection, whatever the title
/// counts).
fn folding_section(ui: &mut Ui, key: &str, title: &str, open_by_default: bool, add_body: impl FnOnce(&mut Ui)) {
    ui.add_space(theme::UNIT * 0.5);
    let id = ui.make_persistent_id(("fixture-section", key));
    CollapsingState::load_with_default_open(ui.ctx(), id, open_by_default)
        .show_header(ui, |ui| {
            ui.label(RichText::new(title.to_uppercase()).small().strong().color(theme::TEXT_MUTED));
        })
        .body_unindented(add_body);
}

/// One attribute for the fixtures of `row`: slider, value, count when only
/// part of the `total` selected have it, origin, MIDI and tempo buttons,
/// then the effect settings when an effect runs.
fn attr_row(ui: &mut Ui, show: &mut Show, total: usize, row: &Row) {
    let Some(first) = row.first() else { return };
    let attribute = row.attribute;
    // A channel its GDTF file describes: named buttons (`course.rs`).
    if let Some(described) = course_rules::course_of(show, first, attribute).filter(|_| attribute != crate::fixtures::Attribute::Dimmer).cloned() {
        course::course_row(ui, show, total, row, &described);
        return;
    }
    let setting = attr_setting(first, attribute);
    let mut value = show.live.number(setting, show.attr_default(first, attribute));
    let shown = show.output.number(setting, value);
    let label = row_label(show, row);
    let line = ui.horizontal(|ui| {
        ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new(label).color(theme::TEXT_MUTED)).truncate());
        ui.spacing_mut().slider_width = 110.0;
        let changed = ui.add(egui::Slider::new(&mut value, 0.0..=1.0).show_value(false)).changed();
        ui.label(RichText::new(format!("{:>3.0} %", shown * 100.0)).monospace());
        (changed, row_tools(ui, show, (row.having.len(), total), row))
    });
    let (changed, tempo) = line.inner;
    if changed {
        rules::set_value(show, row, value);
    }
    tempo_and_effect(ui, show, row, tempo);
}

/// A row's name: the attribute's, except on a patched fixture its strobe,
/// which is its shutter channel (« Shutter »), and its other channels,
/// named by their file (`RealType::extra_label`); a laser's pattern,
/// rotation, size and colour by those names (`laser_ui::row_name`).
fn row_label(show: &Show, row: &Row) -> String {
    let Some(real) = row.first().and_then(|i| show.real_types.of(i)) else { return row.attribute.label().to_owned() };
    match (row.attribute, row.attribute.extra_index()) {
        (crate::fixtures::Attribute::Strobe, _) => "Shutter".to_owned(),
        (_, Some(k)) => real.extra_label(k).unwrap_or_else(|| row.attribute.label().to_owned()),
        (attribute, None) if real.laser => crate::laser_ui::row_name(attribute).unwrap_or_else(|| attribute.label()).to_owned(),
        _ => row.attribute.label().to_owned(),
    }
}

/// The end of a row's line: the count when only `reached` of the `total`
/// selected follow it, the origin chip, the MIDI and tempo buttons. Returns
/// whether the tempo button was clicked.
fn row_tools(ui: &mut Ui, show: &mut Show, (reached, total): (usize, usize), row: &Row) -> bool {
    let Some(first) = row.first() else { return false };
    let attribute = row.attribute;
    let target = rules::midi_target(show, row);
    let key = target.key.clone();
    let learning = show.midi_learning(&key);
    if reached < total {
        ui.label(RichText::new(format!("{reached}/{total}")).small().color(theme::TEXT_FAINT))
            .on_hover_text(format!("Seuls {reached} des {total} projecteurs sélectionnés suivent ce réglage : il ne touche qu'eux"));
    }
    origin_chip(ui, show, attr_setting(first, attribute));
    let midi = show.midi_for(&key);
    let on_pad = show.midi_map.pads.input_of(&key).map(|input| format!(" · manette : {}", input.label())).unwrap_or_default();
    let assigned = midi.is_some() || !on_pad.is_empty();
    let tip = midi.map_or_else(|| "Assigner à un contrôle MIDI ou à la manette (apprendre : bouge le contrôle, ou appuie sur un bouton ou une gâchette)".to_owned(), |c| format!("Assigné à {c}")) + &on_pad;
    if icon_button(ui, icon::PIANO_KEYS, &tip, assigned || learning).clicked() {
        show.midi_learn = Some(target);
    }
    let running = show.live.effect(Setting::AttrFx(first, attribute)).is_some();
    icon_button(ui, icon::METRONOME, "Effet au tempo sur cet attribut, réparti sur la sélection", running).clicked()
}

/// Starts or stops the row's tempo effect when its button was clicked,
/// then shows the effect's settings while one runs.
fn tempo_and_effect(ui: &mut Ui, show: &mut Show, row: &Row, clicked: bool) {
    let Some(first) = row.first() else { return };
    let fx = show.live.effect(Setting::AttrFx(first, row.attribute));
    if clicked {
        let next = if fx.is_some() { None } else { Some(default_effect()) };
        rules::set_effect(show, row, next, 1.0);
        return;
    }
    if let Some(fx) = fx {
        effect_settings(ui, show, row, fx);
    }
}

/// Wave, cycle, amplitude and spread of an effect on the row's fixtures.
fn effect_settings(ui: &mut Ui, show: &mut Show, row: &Row, mut fx: AttributeEffect) {
    let attribute = row.attribute;
    let spread = rules::current_spread(show, row);
    let mut chosen = spread;
    let changed = if crate::motion::ui::moves(attribute) {
        crate::motion::ui::effect_editor(ui, show, &row.having, attribute, &mut fx)
    } else {
        effect_editor(ui, ("attr", attribute, row.first()), &mut fx)
    };
    if row.having.len() > 1 {
        ui.indent(("spread", attribute, row.first()), |ui| {
            ui.horizontal(|ui| {
                for (label, value) in SPREADS {
                    if ui.add(choice_button((spread - value).abs() < 0.05, label)).on_hover_text("Décalage de l'effet d'un projecteur à l'autre, dans l'ordre du groupe").clicked() {
                        chosen = value;
                    }
                }
            });
        });
    }
    if changed || (chosen - spread).abs() > f32::EPSILON {
        rules::set_effect(show, row, Some(fx), chosen);
    }
}

/// Position presets: pan and tilt for the selected fixtures that have
/// them, movements stopped.
fn position_presets(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    ui.horizontal_wrapped(|ui| {
        for (name, pan, tilt) in POSITIONS {
            if ui
                .add(choice_button(false, name).min_size(Vec2::new(70.0, theme::ROW_HEIGHT)))
                .on_hover_text("Rappeler cette position (preset) et arrêter les mouvements")
                .clicked()
            {
                rules::recall_position(show, selected, pan, tilt);
            }
        }
    });
}

#[cfg(test)]
mod tests;
