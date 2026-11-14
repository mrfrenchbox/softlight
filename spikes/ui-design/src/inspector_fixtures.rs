//! Inspector for the selected fixtures: intensity, colour, pixel mapping
//! and movement. Changes go to the live state; each setting shows where its
//! value comes from (scene, modified, timeline or a cue).

use egui::{Color32, CornerRadius, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{Kind, Origin, Show};
use crate::sidebar::kind_icon;
use crate::state::{Setting, Value};
use crate::theme;
use crate::widgets::{choice_button, empty_state, origin_chip, section_header};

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
const POSITIONS: [&str; 6] = ["Public", "Centre", "Ciel", "Croisés", "Batterie", "Chant"];
/// Side of a colour swatch.
const SWATCH: f32 = 24.0;

pub fn fixtures_panel(ui: &mut Ui, show: &mut Show) {
    let selected: Vec<usize> = show.selection.iter().copied().collect();
    let Some(&first) = selected.first() else {
        empty_state(
            ui,
            icon::CURSOR,
            "Rien de sélectionné",
            "Clique un projecteur, une surface ou une sortie sur le plan, ou choisis un onglet à gauche.",
        );
        return;
    };
    header(ui, show, &selected);
    section_header(ui, "Intensité", None);
    for_all(
        ui,
        show,
        &selected,
        "Intensité",
        Setting::FixtureIntensity,
        first,
    );
    color_section(ui, show, &selected, first);
    if selected
        .iter()
        .any(|i| show.elements[*i].kind == Kind::Spot)
    {
        movement_section(ui, show, &selected, first);
    }
    section_header(ui, "Mémoriser", None);
    if ui
        .button(format!(
            "{}  Nouvelle cue avec ces réglages",
            icon::LIGHTNING
        ))
        .on_hover_text("Une cue qui ne contient que les réglages de ces projecteurs")
        .clicked()
    {
        show.new_cue_from_selection();
    }
}

fn header(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    let e = &show.elements[selected[0]];
    let title = if selected.len() == 1 {
        e.name.clone()
    } else {
        format!(
            "{} · {} éléments",
            show.groups[e.group].name,
            selected.len()
        )
    };
    ui.label(RichText::new(format!("{}  {title}", kind_icon(e.kind))).heading());
    let modified = selected.iter().any(|i| {
        [
            Setting::FixtureIntensity(*i),
            Setting::FixtureColor(*i),
            Setting::FixtureMoving(*i),
            Setting::FixturePixelMap(*i),
        ]
        .into_iter()
        .any(|s| show.origin(s) == Origin::Modified)
    });
    if modified {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Changé depuis la scène")
                    .small()
                    .color(theme::ACCENT),
            );
            if ui.small_button("Revenir à la scène").clicked() {
                show.revert_selection();
            }
        });
    }
    ui.separator();
}

/// A number slider that sets the value on every selected fixture.
fn for_all(
    ui: &mut Ui,
    show: &mut Show,
    selected: &[usize],
    label: &str,
    setting: fn(usize) -> Setting,
    first: usize,
) {
    let mut value = show.live.number(setting(first), 0.0);
    let shown = show.output.number(setting(first), value);
    let changed = ui
        .horizontal(|ui| {
            ui.add_sized(
                [crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT],
                egui::Label::new(RichText::new(label).color(theme::TEXT_MUTED)),
            );
            let changed = ui
                .add(egui::Slider::new(&mut value, 0.0..=1.0).show_value(false))
                .changed();
            ui.label(RichText::new(format!("{:>3.0} %", shown * 100.0)).monospace());
            origin_chip(ui, show, setting(first));
            changed
        })
        .inner;
    if changed {
        for i in selected {
            show.live.set(setting(*i), Value::Number(value));
        }
    }
}

fn color_section(ui: &mut Ui, show: &mut Show, selected: &[usize], first: usize) {
    section_header(ui, "Couleur", None);
    ui.horizontal_wrapped(|ui| {
        for (name, color) in SWATCHES {
            if swatch(ui, color, name) {
                for i in selected {
                    show.live
                        .set(Setting::FixtureColor(*i), Value::Color(color));
                    show.live
                        .set(Setting::FixturePixelMap(*i), Value::Flag(false));
                }
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Couleur").color(theme::TEXT_MUTED));
        origin_chip(ui, show, Setting::FixtureColor(first));
    });
    let mut mapped = show.live.flag(Setting::FixturePixelMap(first));
    let response = ui.checkbox(
        &mut mapped,
        "Pixel mapping : prendre l'image des surfaces sous le projecteur",
    );
    if response.changed() {
        for i in selected {
            show.live
                .set(Setting::FixturePixelMap(*i), Value::Flag(mapped));
        }
    }
}

fn movement_section(ui: &mut Ui, show: &mut Show, selected: &[usize], first: usize) {
    section_header(ui, "Position et mouvement", None);
    ui.horizontal_wrapped(|ui| {
        for name in POSITIONS {
            if ui
                .add(choice_button(false, name).min_size(Vec2::new(74.0, theme::ROW_HEIGHT)))
                .on_hover_text("Rappeler cette position (preset lié)")
                .clicked()
            {
                for i in selected {
                    show.live
                        .set(Setting::FixtureMoving(*i), Value::Flag(false));
                }
            }
        }
    });
    let moving = show.live.flag(Setting::FixtureMoving(first));
    ui.horizontal(|ui| {
        for (label, on) in [("Fixe", false), ("Cercle au tempo", true)] {
            if ui.add(choice_button(moving == on, label)).clicked() {
                for i in selected {
                    show.live.set(Setting::FixtureMoving(*i), Value::Flag(on));
                }
            }
        }
        origin_chip(ui, show, Setting::FixtureMoving(first));
    });
}

fn swatch(ui: &mut Ui, color: Color32, name: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), color);
    if response.hovered() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme::RADIUS),
            egui::Stroke::new(1.5, theme::TEXT),
            egui::StrokeKind::Outside,
        );
    }
    response.on_hover_text(format!("Preset {name}")).clicked()
}
