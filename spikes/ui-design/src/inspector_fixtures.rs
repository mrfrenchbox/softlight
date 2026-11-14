//! Inspector for the selected fixtures, organised by feature families as on
//! a lighting console (Dimmer, Position, Couleur, Gobo, Faisceau, Focus).
//! Only the attributes every selected fixture has are shown, so a wash never
//! shows gobos. Each attribute has a slider, its origin chip, a MIDI button
//! and a tempo button that runs an effect spread along the selection.

use egui::{Color32, CornerRadius, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::fixtures::{Attribute, AttributeEffect, Family};
use crate::model::{Origin, Show, attr_setting, fixture_of};
use crate::sidebar::kind_icon;
use crate::state::{Setting, Value};
use crate::theme;
use crate::widgets::{LABEL_WIDTH, choice_button, default_effect, effect_editor, empty_state, icon_button, origin_chip, section_header};

/// Colour presets offered as swatches.
pub const SWATCHES: [(&str, Color32); 8] = [
    ("Blanc", Color32::from_rgb(0xF4, 0xF1, 0xEA)),
    ("Ambre", Color32::from_rgb(0xFF, 0x9A, 0x2E)),
    ("Rouge", Color32::from_rgb(0xFF, 0x2E, 0x3A)),
    ("Magenta", Color32::from_rgb(0xE0, 0x2E, 0xD0)),
    ("Violet", Color32::from_rgb(0x7A, 0x3C, 0xFF)),
    ("Bleu", Color32::from_rgb(0x2E, 0x6B, 0xFF)),
    ("Cyan", Color32::from_rgb(0x2E, 0xD8, 0xFF)),
    ("Vert", Color32::from_rgb(0x3C, 0xE0, 0x6A)),
];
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
/// Side of a colour swatch.
const SWATCH: f32 = 24.0;

pub fn fixtures_panel(ui: &mut Ui, show: &mut Show) {
    let selected = show.selection_in_order();
    let Some(&first) = selected.first() else {
        empty_state(ui, icon::CURSOR, "Rien de sélectionné", "Clique un projecteur, une surface ou une sortie sur le plan, ou choisis un onglet à gauche.");
        return;
    };
    header(ui, show, &selected);
    let common: Vec<Attribute> = show.elements[first]
        .profile
        .attributes
        .iter()
        .copied()
        .filter(|a| selected.iter().all(|i| show.elements[*i].profile.has(*a)))
        .collect();
    for family in Family::ALL {
        let attributes: Vec<Attribute> = common.iter().copied().filter(|a| a.family() == family).collect();
        if attributes.is_empty() && family != Family::Color {
            continue;
        }
        section_header(ui, family.label(), None);
        match family {
            Family::Color => color_section(ui, show, &selected, first),
            Family::Position => position_presets(ui, show, &selected),
            _ => {}
        }
        for attribute in attributes {
            attr_row(ui, show, &selected, attribute);
        }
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

fn header(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    let e = &show.elements[selected[0]];
    let title = if selected.len() == 1 { e.name.clone() } else { format!("{} éléments", selected.len()) };
    ui.label(RichText::new(format!("{}  {title}", kind_icon(e.kind))).heading());
    ui.label(RichText::new(e.profile.name).small().color(theme::TEXT_FAINT));
    let mut locked = selected.iter().all(|i| show.elements[*i].locked);
    if ui.checkbox(&mut locked, "Verrouiller la position sur le plan").changed() {
        for i in selected {
            show.elements[*i].locked = locked;
        }
    }
    let modified = show
        .live
        .iter()
        .filter(|(s, _)| fixture_of(**s).is_some_and(|i| selected.contains(&i)))
        .any(|(s, _)| show.origin(*s) == Origin::Modified);
    if modified {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Changé depuis la scène").small().color(theme::ACCENT));
            if ui.small_button("Revenir à la scène").clicked() {
                show.revert_selection();
            }
        });
    }
    ui.separator();
}

/// One attribute for the whole selection: slider, value, origin, MIDI and
/// tempo buttons, then the effect settings when an effect runs.
fn attr_row(ui: &mut Ui, show: &mut Show, selected: &[usize], attribute: Attribute) {
    let first = selected[0];
    let setting = attr_setting(first, attribute);
    let fx_setting = Setting::AttrFx(first, attribute);
    let target = midi_target(show, selected, attribute);
    let key = target.key.clone();
    let learning = show.midi_learning(&key);
    let mut value = show.live.number(setting, attribute.default_value());
    let shown = show.output.number(setting, value);
    let fx = show.live.effect(fx_setting);
    let row = ui.horizontal(|ui| {
        ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new(attribute.label()).color(theme::TEXT_MUTED)).truncate());
        ui.spacing_mut().slider_width = 110.0;
        let changed = ui.add(egui::Slider::new(&mut value, 0.0..=1.0).show_value(false)).changed();
        ui.label(RichText::new(format!("{:>3.0} %", shown * 100.0)).monospace());
        origin_chip(ui, show, setting);
        let midi = show.midi_for(&key).map(str::to_owned);
        let tip = midi.map_or_else(|| "Assigner à un contrôle MIDI (apprendre)".to_owned(), |c| format!("Assigné à {c}"));
        if icon_button(ui, icon::PIANO_KEYS, &tip, show.midi_for(&key).is_some() || learning).clicked() {
            show.midi_learn = Some(target.clone());
        }
        let tempo = icon_button(ui, icon::METRONOME, "Effet au tempo sur cet attribut, réparti sur la sélection", fx.is_some()).clicked();
        (changed, tempo)
    });
    let (changed, tempo) = row.inner;
    if changed {
        for i in selected {
            show.live.set(attr_setting(*i, attribute), Value::Number(value));
        }
    }
    if tempo {
        let next = if fx.is_some() { None } else { Some(default_effect()) };
        show.set_attr_effect(selected, attribute, next, 1.0);
    }
    if let Some(fx) = fx {
        effect_settings(ui, show, selected, attribute, fx);
    }
}

/// Wave, cycle, amplitude and spread of an effect on the selection.
fn effect_settings(ui: &mut Ui, show: &mut Show, selected: &[usize], attribute: Attribute, mut fx: AttributeEffect) {
    let spread = current_spread(show, selected, attribute);
    let mut chosen = spread;
    let changed = effect_editor(ui, ("attr", attribute), &mut fx);
    if selected.len() > 1 {
        ui.indent(("spread", attribute), |ui| {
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
        show.set_attr_effect(selected, attribute, Some(fx), chosen);
    }
}

/// Spread of an effect, read back from the phase of the second fixture.
fn current_spread(show: &Show, selected: &[usize], attribute: Attribute) -> f32 {
    let Some(&second) = selected.get(1) else { return 0.0 };
    #[allow(clippy::cast_precision_loss)] // small counts
    let count = selected.len() as f32;
    show.live.effect(Setting::AttrFx(second, attribute)).map_or(0.0, |fx| fx.phase * count)
}

/// What a MIDI control drives for this attribute: one setting, or the same
/// attribute on a set of fixtures (keyed by their numbers, not their names).
fn midi_target(show: &Show, selected: &[usize], attribute: Attribute) -> crate::model::MidiTarget {
    if selected.len() == 1 {
        return crate::model::MidiTarget::of(attr_setting(selected[0], attribute));
    }
    let mut ids = selected.to_vec();
    ids.sort_unstable();
    let names: Vec<&str> = selected.iter().take(2).map(|i| show.elements[*i].name.as_str()).collect();
    let label = format!("{}… ({}) · {}", names.join(", "), selected.len(), attribute.label().to_lowercase());
    crate::model::MidiTarget::named(&format!("{attribute:?}:{ids:?}"), &label)
}

fn color_section(ui: &mut Ui, show: &mut Show, selected: &[usize], first: usize) {
    ui.label(RichText::new(show.elements[first].profile.color).small().color(theme::TEXT_FAINT));
    ui.horizontal_wrapped(|ui| {
        for (name, color) in SWATCHES {
            if swatch(ui, color, name) {
                for i in selected {
                    show.live.set(Setting::FixtureColor(*i), Value::Color(color));
                    show.live.set(Setting::FixturePixelMap(*i), Value::Flag(false));
                }
            }
        }
        origin_chip(ui, show, Setting::FixtureColor(first));
    });
    let mut mapped = show.live.flag(Setting::FixturePixelMap(first));
    if ui.checkbox(&mut mapped, "Pixel mapping : prendre l'image des surfaces sous le projecteur").changed() {
        for i in selected {
            show.live.set(Setting::FixturePixelMap(*i), Value::Flag(mapped));
        }
    }
}

fn position_presets(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    ui.horizontal_wrapped(|ui| {
        for (name, pan, tilt) in POSITIONS {
            if ui
                .add(choice_button(false, name).min_size(Vec2::new(70.0, theme::ROW_HEIGHT)))
                .on_hover_text("Rappeler cette position (preset) et arrêter les mouvements")
                .clicked()
            {
                for i in selected {
                    show.live.set(Setting::Attr(*i, Attribute::Pan), Value::Number(pan));
                    show.live.set(Setting::Attr(*i, Attribute::Tilt), Value::Number(tilt));
                }
                show.set_attr_effect(selected, Attribute::Pan, None, 0.0);
                show.set_attr_effect(selected, Attribute::Tilt, None, 0.0);
            }
        }
    });
}

fn swatch(ui: &mut Ui, color: Color32, name: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), color);
    if response.hovered() {
        painter.rect_stroke(rect, CornerRadius::same(theme::RADIUS), egui::Stroke::new(1.5, theme::TEXT), egui::StrokeKind::Outside);
    }
    response.on_hover_text(format!("Preset {name}")).clicked()
}
