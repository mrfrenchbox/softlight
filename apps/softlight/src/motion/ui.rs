//! The inspector's controls for movement: the tempo effect editor of pan
//! and tilt (wave, cycle in beats with ÷2 and ×2, amplitude in degrees,
//! « Adapter à la lyre » and the orange note saying what it changed), and
//! the « Vitesse des moteurs » section where each selected type's travel
//! and top speed are read and typed.
//!
//! Drawn by `inspector_fixtures` every frame while fixtures have the focus,
//! on the window's thread. The notes' wording is a pure function
//! (`fit_note`), tested without a window.

use egui::{RichText, Ui, Vec2};

use super::fit::{BEATS_PER_BAR, CYCLE_BEATS, Fit, beats_label, doubled, halved};
use super::limits::{AxisLimits, DEGREES_RANGE, SPEED_RANGE};
use super::table::Source;
use crate::fixtures::{Attribute, AttributeEffect, Wave};
use crate::model::Show;
use crate::theme;
use crate::widgets::choice_button;

/// Whether an attribute turns a motor: its effects get this editor.
#[must_use]
pub const fn moves(attribute: Attribute) -> bool {
    matches!(attribute, Attribute::Pan | Attribute::Tilt)
}

/// Edits a pan or tilt effect of `fixtures` (the row's, the first one's
/// effect in `fx`); returns whether it changed.
pub fn effect_editor(ui: &mut Ui, show: &Show, fixtures: &[usize], attribute: Attribute, fx: &mut AttributeEffect) -> bool {
    let before = *fx;
    ui.indent(("motion-effect", attribute), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(3.0);
            for wave in Wave::ALL {
                if ui.add(choice_button(fx.wave == wave, wave.label())).clicked() {
                    fx.wave = wave;
                }
            }
        });
        cycle_buttons(ui, fx);
        amplitude(ui, show, fixtures, attribute, fx);
        ui.checkbox(&mut fx.adapt, "Adapter à la lyre")
            .on_hover_text("Allonge le cycle (en restant sur le tempo) quand la lyre ne peut pas tourner aussi vite. Ce qui part en DMX est l'effet adapté.");
        let fits: Vec<Fit> = fixtures.iter().filter_map(|i| show.effect_fit(*i, attribute, &show.output)).collect();
        if let Some(note) = fit_note(&fits) {
            ui.label(RichText::new(note).small().color(theme::ACCENT));
        }
    });
    *fx != before
}

/// « Cycle  ÷2  1/4 1/2 1 2 4 8 16 32  ×2  temps ».
fn cycle_buttons(ui: &mut Ui, fx: &mut AttributeEffect) {
    let chosen = fx.bars * BEATS_PER_BAR;
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(3.0);
        ui.label(RichText::new("Cycle").small().color(theme::TEXT_MUTED));
        if ui.small_button("÷2").on_hover_text("Deux fois plus rapide").clicked() {
            picked = Some(halved(chosen));
        }
        for beats in CYCLE_BEATS {
            if ui.add(choice_button((chosen - beats).abs() < 1e-3, &beats_label(beats))).on_hover_text("Durée d'un cycle, en temps").clicked() {
                picked = Some(beats);
            }
        }
        if ui.small_button("×2").on_hover_text("Deux fois plus lent").clicked() {
            picked = Some(doubled(chosen));
        }
        ui.label(RichText::new("temps").small().color(theme::TEXT_MUTED));
    });
    if let Some(beats) = picked {
        fx.bars = beats / BEATS_PER_BAR;
    }
}

/// The amplitude slider, with the swing in degrees of the first fixture.
fn amplitude(ui: &mut Ui, show: &Show, fixtures: &[usize], attribute: Attribute, fx: &mut AttributeEffect) {
    let axis = fixtures.first().and_then(|i| show.motion_limits(*i).axis(attribute));
    ui.horizontal(|ui| {
        ui.label(RichText::new("Amplitude").small().color(theme::TEXT_MUTED));
        ui.add(egui::Slider::new(&mut fx.size, 0.0..=1.0).show_value(false));
        if let Some(axis) = axis {
            ui.label(RichText::new(format!("{:.0}°", fx.size * axis.degrees)).monospace())
                .on_hover_text(format!("D'un bout à l'autre du mouvement, sur une course de {:.0}°", axis.degrees));
        }
    });
}

/// What the inspector says of the cycles played by a row's fixtures:
/// lengthened (« Trop rapide pour cette lyre : cycle passé à 8 temps »),
/// or too fast with adaptation off; `None` when all follow.
#[must_use]
pub fn fit_note(fits: &[Fit]) -> Option<String> {
    let changed: Vec<f32> = fits.iter().filter(|f| f.changed()).map(|f| f.beats).collect();
    let too_fast = fits.iter().filter(|f| f.too_fast()).count();
    let who = |count: usize| match (count, fits.len()) {
        (1, 1) => "cette lyre".to_owned(),
        (c, t) if c == t => "ces lyres".to_owned(),
        (c, t) => format!("{c} des {t} lyres"),
    };
    if let (Some(low), Some(high)) = (changed.iter().copied().reduce(f32::min), changed.iter().copied().reduce(f32::max)) {
        let cycle = if (high - low).abs() < 1e-4 { format!("{} temps", beats_label(low)) } else { format!("{} à {} temps selon la lyre", beats_label(low), beats_label(high)) };
        let still = if too_fast > 0 { " ; encore trop rapide, réduis l'amplitude" } else { "" };
        return Some(format!("Trop rapide pour {} : cycle passé à {cycle}{still}", who(changed.len())));
    }
    if too_fast == 0 {
        return None;
    }
    let follows = if too_fast == 1 { "elle ne suivra pas" } else { "elles ne suivront pas" };
    Some(format!("Trop rapide pour {} : {follows} (adaptation coupée)", who(too_fast)))
}

/// The « Vitesse des moteurs » section: for each type of the selection
/// that turns, its travel and top speed on pan and tilt, editable, and
/// where they come from. Folded at first.
pub fn limits_section(ui: &mut Ui, show: &mut Show, selected: &[usize]) {
    let types = moving_types(show, selected);
    if types.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(RichText::new("Vitesse des moteurs").small().color(theme::TEXT_MUTED)).id_salt("motion-limits").default_open(false).show(ui, |ui| {
        for (maker, model, title, fixture) in types {
            type_limits(ui, show, (&maker, &model, fixture), &title);
        }
    });
}

/// Each type of the selection that has pan or tilt, once: maker, model
/// (as kept in the table), the name shown and one fixture of it.
fn moving_types(show: &Show, selected: &[usize]) -> Vec<(String, String, String, usize)> {
    let mut types: Vec<(String, String, String, usize)> = Vec::new();
    for &i in selected {
        if !(show.has_attribute(i, Attribute::Pan) || show.has_attribute(i, Attribute::Tilt)) {
            continue;
        }
        let Some((maker, model)) = show.motion_key(i) else { continue };
        if types.iter().any(|(m, n, _, _)| m == maker && n == model) {
            continue;
        }
        let title = match (show.real_types.of(i), show.elements.get(i)) {
            (Some(real), _) => format!("{} {}", real.maker, real.model),
            (None, Some(e)) => format!("{} (hors patch)", e.profile.label),
            (None, None) => model.to_owned(),
        };
        types.push((maker.to_owned(), model.to_owned(), title, i));
    }
    types
}

/// One type's travel and speed, pan then tilt; `fixture` is one of its
/// fixtures in the selection.
fn type_limits(ui: &mut Ui, show: &mut Show, (maker, model, fixture): (&str, &str, usize), title: &str) {
    let mut limits = show.motion_limits(fixture);
    let source = show.motion.source(maker, model);
    let patch_known = show.patch_travel(fixture, Attribute::Pan).is_some() || show.patch_travel(fixture, Attribute::Tilt).is_some();
    let origin = match source {
        Source::Prudent if patch_known => "course d'après le fichier, vitesse prudente par défaut",
        Source::Prudent => "valeurs prudentes par défaut",
        Source::File => "d'après le fichier GDTF",
        Source::Hand => "réglé à la main",
    };
    ui.label(RichText::new(title).strong());
    ui.label(RichText::new(origin).small().color(theme::TEXT_FAINT));
    let mut changed = axis_row(ui, "Pan", &mut limits.pan);
    changed |= axis_row(ui, "Tilt", &mut limits.tilt);
    if show.has_attribute(fixture, Attribute::PanTiltSpeed) {
        changed |= fast_end_row(ui, &mut limits.speed_fast_end);
    }
    if changed {
        show.motion.set(maker, model, limits);
    }
    if source == Source::Hand && ui.small_button("Revenir aux valeurs d'origine").on_hover_text("Celles du fichier GDTF, sinon la course du patch et les vitesses prudentes").clicked() {
        show.motion.reset(maker, model);
    }
    ui.add_space(theme::UNIT * 0.5);
}

/// « Vitesse P/T  Rapide à 0 · Rapide à 100 % »: which end of the speed
/// channel turns fastest, where effects hold it.
fn fast_end_row(ui: &mut Ui, fast_end: &mut f32) -> bool {
    let before = *fast_end;
    ui.horizontal(|ui| {
        ui.add_sized([theme::UNIT * 5.0, theme::ROW_HEIGHT], egui::Label::new(RichText::new("Vitesse P/T").color(theme::TEXT_MUTED)).truncate());
        let tip = "Pendant un effet de pan ou de tilt, le canal Vitesse P/T est tenu à ce bout, sauf si tu le règles. Regarde la notice : « 0 = rapide » sur presque toutes les lyres.";
        for (value, label) in [(0.0, "Rapide à 0"), (1.0, "Rapide à 100 %")] {
            if ui.add(choice_button((*fast_end - value).abs() < 0.5, label)).on_hover_text(tip).clicked() {
                *fast_end = value;
            }
        }
    });
    (*fast_end - before).abs() > f32::EPSILON
}

/// « Pan  540°  216 °/s  (2,5 s) »: travel and speed typed; the time a whole
/// travel takes, to compare with the fixture's manual.
fn axis_row(ui: &mut Ui, label: &str, axis: &mut AxisLimits) -> bool {
    let before = *axis;
    ui.horizontal(|ui| {
        ui.add_sized([theme::UNIT * 5.0, theme::ROW_HEIGHT], egui::Label::new(RichText::new(label).color(theme::TEXT_MUTED)));
        ui.add(egui::DragValue::new(&mut axis.degrees).range(DEGREES_RANGE).speed(1.0).max_decimals(0).suffix("°")).on_hover_text("Course totale du mouvement");
        ui.add(egui::DragValue::new(&mut axis.speed).range(SPEED_RANGE).speed(1.0).max_decimals(0).suffix(" °/s")).on_hover_text("Vitesse la plus rapide du moteur");
        let seconds = format!("{:.1}", axis.full_travel_seconds()).replace('.', ",");
        ui.label(RichText::new(format!("course en {seconds} s")).small().color(theme::TEXT_FAINT));
    });
    *axis != before
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapted(chosen: f32, beats: f32) -> Fit {
        Fit { chosen, beats, needed: beats }
    }

    #[test]
    fn nothing_is_said_when_every_fixture_follows() {
        assert_eq!(fit_note(&[]), None);
        assert_eq!(fit_note(&[Fit { chosen: 4.0, beats: 4.0, needed: 2.0 }]), None);
    }

    #[test]
    fn one_fixture_slowed_down_is_told_its_new_cycle() {
        assert_eq!(fit_note(&[adapted(1.0, 8.0)]).as_deref(), Some("Trop rapide pour cette lyre : cycle passé à 8 temps"));
        assert_eq!(fit_note(&[adapted(0.25, 0.5), adapted(0.25, 0.5)]).as_deref(), Some("Trop rapide pour ces lyres : cycle passé à 1/2 temps"));
    }

    #[test]
    fn a_mixed_selection_says_how_many_and_the_range() {
        let fits = [adapted(1.0, 8.0), Fit { chosen: 1.0, beats: 1.0, needed: 0.5 }, adapted(1.0, 16.0)];
        assert_eq!(fit_note(&fits).as_deref(), Some("Trop rapide pour 2 des 3 lyres : cycle passé à 8 à 16 temps selon la lyre"));
    }

    #[test]
    fn adaptation_off_warns_that_the_fixture_will_not_follow() {
        let off = Fit { chosen: 1.0, beats: 1.0, needed: 6.0 };
        assert_eq!(fit_note(&[off]).as_deref(), Some("Trop rapide pour cette lyre : elle ne suivra pas (adaptation coupée)"));
        assert_eq!(fit_note(&[off, off]).as_deref(), Some("Trop rapide pour ces lyres : elles ne suivront pas (adaptation coupée)"));
    }

    #[test]
    fn a_cycle_still_too_fast_after_adapting_says_so() {
        let capped = Fit { chosen: 1.0, beats: 256.0, needed: 400.0 };
        assert_eq!(fit_note(&[capped]).as_deref(), Some("Trop rapide pour cette lyre : cycle passé à 256 temps ; encore trop rapide, réduis l'amplitude"));
    }

    #[test]
    fn only_pan_and_tilt_get_the_motor_editor() {
        assert!(moves(Attribute::Pan) && moves(Attribute::Tilt));
        assert!(!moves(Attribute::PanTiltSpeed) && !moves(Attribute::Zoom));
    }
}
