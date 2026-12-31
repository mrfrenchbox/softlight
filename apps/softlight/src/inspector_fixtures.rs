//! Inspector for the selected fixtures, organised by feature families as on
//! a lighting console (Dimmer, Position, Couleur, Gobo, Faisceau, Focus).
//! Sketch B of the right column, chosen by the user on 25 December 2026:
//! what one touches most is pinned at the top, under « Épinglés » (rows,
//! and whole sections kept open: `pins.rs`, a preference of this
//! computer), and every other section is folded at first; whether it is
//! open is remembered by egui for the session (UI state only, never
//! saved). A click on a section's title opens or folds it, its right-click
//! pins it. A patched fixture shows what its real type has
//! (`Show::real_types`, the same table as the DMX); a fixture « hors
//! patch » shows its saved profile. A mixed selection shows every
//! attribute any of them has, each row acting only on the fixtures that
//! have it, with a count (« 2/3 ») when not all do (`rules.rs`). Each
//! attribute has a slider and its origin chip, a piano and a metronome in
//! front of its name while a control or a tempo effect drives it; its
//! right-click assigns it to MIDI, starts or stops a tempo effect spread
//! along those fixtures and pins it (`row_menu.rs`). A
//! channel its GDTF file describes gets named buttons instead
//! (`course.rs`: functions, named ranges, gobo pictures, colour swatches,
//! shutter in hertz, rotations). The header (`header.rs`) names the real
//! type or the models of the selection; the colour section and the folded
//! « Autres canaux » list are in `color.rs`; the palettes line of four
//! sections in `palettes.rs`; the confirmed control commands (reset…) in
//! `controls.rs`; a fixed fixture selected alone gets « Sur le plan »
//! (`plan_shape.rs`: angle, length, pixel order); « En 3D », folded, says
//! how the selected fixtures are hung (`mount_section.rs`). Since the Palettes panel
//! (`tiles_ui.rs`) plays the looks, the rows of every channel but the
//! intensity and the shutter are kept under « Valeurs manuelles », for
//! channel tests. A selection of lasers has them in a « Laser » section
//! instead (pattern, rotation, size, the other channels of its table: what
//! a laser plays with), under a line saying whether the « Laser » switch
//! lets them light up (`laser_ui.rs`). « Fiche », the first section, is
//! what the fixtures are and where they are in DMX (`card.rs`), open at
//! first in the Patch view.
//!
//! With nothing selected it shows the stage's « Plateau » section instead
//! (`inspector_stage.rs`).
//!
//! `fixtures_panel` is drawn by `inspector::inspector` while fixtures have
//! the focus (`Focus::Fixtures`), every frame, on the window's thread.

use egui::collapsing_header::CollapsingState;
use egui::{Rect, Response, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::fixtures::{AttributeEffect, Family};
use crate::model::{MidiTarget, Show, View, attr_setting};
use crate::row_menu::{self, Offer};
use crate::state::Setting;
use crate::theme;
use crate::widgets::{choice_button, default_effect, draw_learning_outline, effect_editor, empty_state, origin_chip, section_header, stop_effect_button};

/// « Fiche »: name, type, mode and DMX address, changed in place.
mod card;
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
/// « En 3D »: height, hung or standing, for the 3D export.
mod mount_section;
/// What is pinned at the top: rows and sections, this computer's.
pub mod pins;

use pins::{Pins, Section};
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

/// The panel for the selected fixtures, in group order, with `pins` at
/// the top; when nothing is selected, the stage's size (`inspector_stage`)
/// and a hint.
pub fn fixtures_panel(ui: &mut Ui, show: &mut Show, patch: &mut sl_show::Show, pins: &mut Pins) {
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
    let sections = sections_of(&rows, pins, lasers);
    pinned_area(ui, show, patch, pins, (&rows, &selected), &sections);
    let folded: Vec<Section> = sections.iter().copied().filter(|s| !pins.has_section(*s)).collect();
    for section in folded {
        // The card opens by itself in the Patch view, whose fixtures it
        // edits; elsewhere it is folded like the others.
        let (key, open) = match section {
            Section::Card if show.view == View::Patch => ("fiche-patch", true),
            Section::Card => ("fiche", false),
            Section::Laser => ("laser", false),
            Section::Family(_) => (section.title(), false),
        };
        if folding_section(ui, key, section.title(), open, Some(false), |ui| section_body(ui, show, patch, pins, (&rows, &selected), section)) {
            *pins = pins.with_section_toggled(section);
        }
    }
    if !lasers {
        manual_values(ui, show, pins, &rows, selected.len());
    }
    controls::controls_section(ui, show, &selected);
    color::other_channels(ui, show, &selected);
    if let [index] = selected[..] {
        plan_shape::section(ui, show, index);
    }
    folding_section(ui, "en-3d", "En 3D", false, None, |ui| mount_section::section(ui, show, &selected));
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

/// The sections the selection shows, in the inspector's order, pinned or
/// not: Fiche, then a family's when one of its rows is there (Couleur always: the
/// swatches colour the plan whatever the type), Dimmer only for a row not
/// pinned on its own; Focus and Autres have only raw values, under
/// « Valeurs manuelles »; a laser's gobo and beam rows are in « Laser ».
fn sections_of(rows: &[Row], pins: &Pins, lasers: bool) -> Vec<Section> {
    let has = |family: Family| rows.iter().any(|r| r.attribute.family() == family);
    let unpinned = |families: &[Family]| rows.iter().any(|r| families.contains(&r.attribute.family()) && !pins.has_row(r.attribute));
    let families = Family::ALL.into_iter().filter(|family| match family {
        Family::Dimmer => unpinned(&[Family::Dimmer]),
        Family::Color => true,
        Family::Focus | Family::Other => false,
        family => has(*family) && !(lasers && LASER_FAMILIES.contains(family)),
    });
    let mut sections: Vec<Section> = std::iter::once(Section::Card).chain(families.map(Section::Family)).collect();
    if lasers && unpinned(&LASER_FAMILIES) {
        sections.push(Section::Laser);
    }
    sections
}

/// What a section holds: the card, or the palettes line of its family,
/// then its swatches, joystick or rows (none of them pinned on its own).
fn section_body(ui: &mut Ui, show: &mut Show, patch: &mut sl_show::Show, pins: &mut Pins, (rows, selected): (&[Row], &[usize]), section: Section) {
    let total = selected.len();
    let family = match section {
        Section::Card => return card::card(ui, show, patch, selected),
        Section::Family(family) => family,
        // « Laser »: pattern, rotation, size and the other channels of
        // their table, in channel family order.
        Section::Laser => {
            let laser: Vec<&Row> = rows.iter().filter(|r| LASER_FAMILIES.contains(&r.attribute.family()) && !pins.has_row(r.attribute)).collect();
            for row in laser {
                attr_row(ui, show, pins, total, row);
            }
            return;
        }
    };
    if let Some(pool) = crate::fixture_palettes::Pool::of_family(family) {
        palettes::palette_line(ui, show, selected, pool);
    }
    match family {
        Family::Color => color::color_section(ui, show, selected),
        Family::Position => {
            crate::joystick::ui::joystick(ui, show, selected);
            position_presets(ui, show, selected);
            crate::motion::ui::limits_section(ui, show, selected);
        }
        // The intensity and the shutter stay at hand.
        Family::Dimmer => {
            let dimmer: Vec<&Row> = rows.iter().filter(|r| r.attribute.family() == Family::Dimmer && !pins.has_row(r.attribute)).collect();
            for row in dimmer {
                attr_row(ui, show, pins, total, row);
            }
        }
        _ => {}
    }
}

/// « Épinglés »: the pinned rows the selection has, then the pinned
/// sections it shows, open, and a line; when there is none, how to pin.
fn pinned_area(ui: &mut Ui, show: &mut Show, patch: &mut sl_show::Show, pins: &mut Pins, (rows, selected): (&[Row], &[usize]), sections: &[Section]) {
    let pinned_rows: Vec<&Row> = pins.rows().iter().filter_map(|a| rows.iter().find(|r| r.attribute == *a)).collect();
    let pinned_sections: Vec<Section> = pins.sections().iter().copied().filter(|s| sections.contains(s)).collect();
    if pinned_rows.is_empty() && pinned_sections.is_empty() {
        ui.label(RichText::new(format!("{}  Épingle ici ce que tu touches le plus : clic droit sur un réglage ou sur le titre d'une section.", icon::PUSH_PIN)).small().color(theme::TEXT_FAINT));
        return;
    }
    if !pinned_rows.is_empty() {
        ui.add_space(theme::UNIT * 0.5);
        ui.label(RichText::new(format!("{}  ÉPINGLÉS", icon::PUSH_PIN)).small().strong().color(theme::TEXT_MUTED))
            .on_hover_text("Clic droit sur un réglage ou sur le titre d'une section : « Épingler en haut ». Gardé par cet ordinateur.");
        for row in pinned_rows {
            attr_row(ui, show, pins, selected.len(), row);
        }
    }
    for section in pinned_sections {
        if pinned_section(ui, section.title(), |ui| section_body(ui, show, patch, pins, (rows, selected), section)) {
            *pins = pins.with_section_toggled(section);
        }
    }
    ui.separator();
}

/// « Valeurs manuelles », folded by default: every channel but the
/// intensity and the shutter, and those pinned, value by value, family by
/// family, to test a channel. To play, the Palettes panel's tiles (bottom
/// panel).
fn manual_values(ui: &mut Ui, show: &mut Show, pins: &mut Pins, rows: &[Row], total: usize) {
    let manual: Vec<&Row> = rows.iter().filter(|r| r.attribute.family() != Family::Dimmer && !pins.has_row(r.attribute)).collect();
    if manual.is_empty() {
        return;
    }
    folding_section(ui, "valeurs-manuelles", "Valeurs manuelles", false, None, |ui| {
        ui.label(RichText::new("Canal par canal, pour tester. Pour jouer : panneau Palettes, en bas.").small().color(theme::TEXT_FAINT));
        for family in Family::ALL {
            let family_rows: Vec<&&Row> = manual.iter().filter(|r| r.attribute.family() == family).collect();
            if family_rows.is_empty() {
                continue;
            }
            ui.label(RichText::new(family.label()).small().strong().color(theme::TEXT_MUTED));
            for row in family_rows {
                attr_row(ui, show, pins, total, row);
            }
        }
    });
}

/// A section with a quiet title that folds, `open` or folded at first,
/// then as egui remembers it under `key` for the session (the same for
/// every selection, whatever the title counts). A click on the title opens
/// or folds it, as its arrow does; its right-click pins it when `pinned`
/// says whether it is (`None`: it cannot be). Returns whether
/// « Épingler en haut » was chosen.
fn folding_section(ui: &mut Ui, key: &str, title: &str, open: bool, pinned: Option<bool>, add_body: impl FnOnce(&mut Ui)) -> bool {
    ui.add_space(theme::UNIT * 0.5);
    let id = ui.make_persistent_id(("fixture-section", key));
    let mut title_response = None;
    let mut header = CollapsingState::load_with_default_open(ui.ctx(), id, open).show_header(ui, |ui| {
        let tip = if pinned.is_some() { "Clic : ouvrir ou replier · clic droit : épingler en haut" } else { "Clic : ouvrir ou replier" };
        title_response = Some(ui.add(section_title(title)).on_hover_text(tip));
    });
    let mut pin = false;
    if let Some(response) = &title_response {
        if response.clicked() {
            header.toggle();
        }
        if let Some(pinned) = pinned {
            pin = row_menu::section_menu(response, pinned);
        }
    }
    header.body_unindented(add_body);
    pin
}

/// A pinned section: its title after a pin, always open; its right-click
/// unpins it. Returns whether « Ne plus épingler » was chosen.
fn pinned_section(ui: &mut Ui, title: &str, add_body: impl FnOnce(&mut Ui)) -> bool {
    ui.add_space(theme::UNIT * 0.5);
    let response = ui
        .horizontal(|ui| {
            ui.label(RichText::new(icon::PUSH_PIN).small().color(theme::TEXT_MUTED));
            ui.add(section_title(title)).on_hover_text("Épinglé · clic droit : ne plus épingler")
        })
        .inner;
    let unpin = row_menu::section_menu(&response, true);
    add_body(ui);
    unpin
}

/// A section's title: quiet capitals, answering a click and a right-click.
fn section_title(title: &str) -> egui::Label {
    egui::Label::new(RichText::new(title.to_uppercase()).small().strong().color(theme::TEXT_MUTED)).selectable(false).sense(Sense::click())
}

/// One attribute for the fixtures of `row`: name (after the marks of what
/// drives it), slider, value, count when only part of the `total`
/// selected have it, origin, its right-click (MIDI, tempo, pin), then the
/// effect settings when an effect runs.
fn attr_row(ui: &mut Ui, show: &mut Show, pins: &mut Pins, total: usize, row: &Row) {
    let Some(first) = row.first() else { return };
    let attribute = row.attribute;
    // A channel its GDTF file describes: named buttons (`course.rs`).
    if let Some(described) = course_rules::course_of(show, first, attribute).filter(|_| attribute != crate::fixtures::Attribute::Dimmer).cloned() {
        course::course_row(ui, show, pins, total, row, &described);
        return;
    }
    let setting = attr_setting(first, attribute);
    let mut value = show.live.number(setting, show.attr_default(first, attribute));
    let shown = show.output.number(setting, value);
    let label = row_label(show, row);
    let target = rules::midi_target(show, row);
    let offer = offer(show, pins, row);
    let line = ui.horizontal(|ui| {
        let name = row_menu::name(ui, show, &label, &target, offer);
        ui.spacing_mut().slider_width = 110.0;
        let slider = ui.add(egui::Slider::new(&mut value, 0.0..=1.0).show_value(false));
        ui.label(RichText::new(format!("{:>3.0} %", shown * 100.0)).monospace());
        row_tools(ui, show, (row.having.len(), total), row);
        (slider.changed(), name | slider)
    });
    let (changed, names) = line.inner;
    if changed {
        rules::set_value(show, row, value);
    }
    let asked = after_line(ui, show, pins, (row, &target, offer), (&names, line.response.rect));
    tempo_and_effect(ui, show, row, asked);
}

/// What `row`'s right-click offers: its tempo effect, and its pin unless
/// it is an « autre canal ».
fn offer(show: &Show, pins: &Pins, row: &Row) -> Offer {
    let running = row.first().is_some_and(|first| show.live.effect(Setting::AttrFx(first, row.attribute)).is_some());
    Offer { tempo: Some(running), pin: Pins::can_pin(row.attribute).then(|| pins.has_row(row.attribute)) }
}

/// After `row`'s line: its right-click (`names`: its name and controls),
/// and the outline of the whole line (`rect`) while it awaits a MIDI
/// control. Returns whether its tempo effect was asked for, or to stop.
fn after_line(ui: &Ui, show: &mut Show, pins: &mut Pins, (row, target, offer): (&Row, &MidiTarget, Offer), (names, rect): (&Response, Rect)) -> bool {
    let chosen = row_menu::menu(names, show, target, offer);
    if chosen.pin {
        *pins = pins.with_row_toggled(row.attribute);
    }
    if show.midi_learning(&target.key) {
        draw_learning_outline(ui, rect);
    }
    chosen.tempo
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
/// selected follow it, then the origin chip.
fn row_tools(ui: &mut Ui, show: &Show, (reached, total): (usize, usize), row: &Row) {
    let Some(first) = row.first() else { return };
    if reached < total {
        ui.label(RichText::new(format!("{reached}/{total}")).small().color(theme::TEXT_FAINT))
            .on_hover_text(format!("Seuls {reached} des {total} projecteurs sélectionnés suivent ce réglage : il ne touche qu'eux"));
    }
    origin_chip(ui, show, attr_setting(first, row.attribute));
}

/// Starts or stops the row's tempo effect when its right-click `asked`,
/// then shows the effect's settings while one runs, and « Arrêter
/// l'effet » under them.
fn tempo_and_effect(ui: &mut Ui, show: &mut Show, row: &Row, asked: bool) {
    let Some(first) = row.first() else { return };
    let fx = show.live.effect(Setting::AttrFx(first, row.attribute));
    if asked {
        let next = if fx.is_some() { None } else { Some(default_effect()) };
        rules::set_effect(show, row, next, 1.0);
        return;
    }
    if let Some(fx) = fx {
        effect_settings(ui, show, row, fx);
        if stop_effect_button(ui, (row.attribute, first)) {
            rules::set_effect(show, row, None, 1.0);
        }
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
