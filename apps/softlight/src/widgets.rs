//! Shared building blocks, so every panel looks and behaves the same:
//! section headers, icon buttons, the lines of a list, option buttons,
//! chips, the "where does this value come from" chip, and the setting row,
//! whose right-click assigns it to MIDI and starts its tempo effect
//! (`row_menu.rs`).
//!
//! Used by the bars, the sidebar, the inspector, the canvas toolbar and
//! the bottom panels, every frame they are drawn, on the window's thread.
//! Nothing here keeps state of its own: values are read from and written
//! to `Show`.

use egui::{Align, Align2, Color32, CornerRadius, Layout, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::fixtures::{AttributeEffect, Wave};
use crate::model::{Origin, Show, effect_setting};
use crate::row_menu::{self, Offer};
use crate::state::{Setting, Value};
use crate::theme;

/// Width of the label column in setting rows, so values line up.
pub const LABEL_WIDTH: f32 = 96.0;
/// Size of square icon buttons.
const ICON_BUTTON: f32 = 26.0;
/// Between the buttons of a list's line: close, to leave room for its name.
const LINE_BUTTONS_GAP: f32 = 2.0;
/// The least room for what a list's line says after its name.
const DETAIL_LEAST: f32 = 32.0;
/// Colour of the "timeline" origin chip.
const TIMELINE_COLOR: Color32 = Color32::from_rgb(0x4C, 0xB4, 0xE6);
/// Colour of the "cue" origin chip.
const CUE_COLOR: Color32 = Color32::from_rgb(0x8B, 0x7C, 0xF6);
/// Colour of the "effect / tempo" origin chip, and of the metronome in
/// front of a row's name (`row_menu::name`).
pub const FX_COLOR: Color32 = Color32::from_rgb(0x3F, 0xB9, 0x50);
/// Cycle lengths offered for tempo effects, in bars.
const BARS: [(f32, &str); 5] = [(0.25, "1/4"), (0.5, "1/2"), (1.0, "1"), (2.0, "2"), (4.0, "4")];

/// A quiet section title with an optional count on the right.
pub fn section_header(ui: &mut Ui, title: &str, count: Option<usize>) {
    ui.add_space(theme::UNIT * 0.5);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title.to_uppercase()).small().strong().color(theme::TEXT_MUTED));
        if let Some(count) = count {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(count.to_string()).small().color(theme::TEXT_FAINT));
            });
        }
    });
    ui.add_space(theme::UNIT * 0.25);
}

/// A frameless square button with an icon and a tooltip naming the action.
pub fn icon_button(ui: &mut Ui, glyph: &str, tooltip: &str, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ICON_BUTTON), Sense::click());
    let fill = if active {
        theme::ACCENT_SOFT
    } else if response.hovered() {
        theme::BG_HOVER
    } else {
        Color32::TRANSPARENT
    };
    let color = if active { theme::ACCENT } else { theme::TEXT_MUTED };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
    painter.text(rect.center(), Align2::CENTER_CENTER, glyph, egui::FontId::proportional(15.0), color);
    response.on_hover_text(tooltip)
}

/// A padlock that fixes an element in place on the plan. Returns whether
/// it was clicked (the lock is already switched).
pub fn lock_button(ui: &mut Ui, locked: &mut bool) -> bool {
    let (glyph, tip) = if *locked {
        (icon::LOCK, "Verrouillé : ne bouge pas sur le plan · clic pour déverrouiller")
    } else {
        (icon::LOCK_OPEN, "Verrouiller : fixer en place sur le plan")
    };
    let clicked = icon_button(ui, glyph, tip, *locked).clicked();
    if clicked {
        *locked = !*locked;
    }
    clicked
}

/// One line of a list: its `buttons` on the right, from the outside in,
/// then in the room they leave its icon and name (the answer returned: a
/// click chooses it) and what it is doing, `detail`, in its colour. A name
/// too long ends with « … »; the pointer on it says all of it, then `tip`.
pub fn list_line(ui: &mut Ui, selected: bool, (glyph, name): (&str, &str), (detail, color): (&str, Color32), tip: &str, buttons: impl FnOnce(&mut Ui)) -> Response {
    let room = Vec2::new(ui.available_width(), theme::ROW_HEIGHT);
    ui.allocate_ui_with_layout(room, Layout::right_to_left(Align::Center), |ui| {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = LINE_BUTTONS_GAP;
            buttons(ui);
        });
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let text = RichText::new(format!("{glyph}  {name}")).color(if selected { theme::ACCENT } else { theme::TEXT });
            let line = ui.add(egui::Button::selectable(selected, text).truncate()).on_hover_text(format!("{name}\n{detail}\n{tip}"));
            if ui.available_width() >= DETAIL_LEAST {
                ui.add(egui::Label::new(RichText::new(detail).small().color(color)).truncate());
            }
            line
        })
        .inner
    })
    .inner
}

/// A framed option button: clearly clickable at rest, accent when chosen.
pub fn choice_button(selected: bool, label: &str) -> egui::Button<'static> {
    let (fill, color) = if selected { (theme::ACCENT_SOFT, theme::ACCENT) } else { (theme::BG_CARD, theme::TEXT) };
    egui::Button::new(egui::RichText::new(label.to_owned()).color(color)).fill(fill)
}

/// A small rounded label, coloured by meaning.
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::small_font(), color);
    let size = galley.size() + Vec2::new(theme::UNIT * 1.25, theme::UNIT * 0.5);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(9), theme::dim(color, 0.18));
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

/// Chip telling where a setting's value comes from right now.
pub fn origin_chip(ui: &mut Ui, show: &Show, setting: Setting) {
    let (text, color, tip) = match show.origin(setting) {
        Origin::Scene => ("Scène".to_owned(), theme::TEXT_MUTED, "Valeur mémorisée dans la scène en cours".to_owned()),
        Origin::Modified => ("Modifié".to_owned(), theme::ACCENT, "Changé depuis la scène : « Mettre à jour » pour l'enregistrer".to_owned()),
        Origin::Timeline => ("Timeline".to_owned(), TIMELINE_COLOR, "Animé par la timeline de la scène".to_owned()),
        Origin::BigTimeline => ("Grande timeline".to_owned(), TIMELINE_COLOR, "Donné par la grande timeline en cours, par-dessus la scène".to_owned()),
        Origin::Effect => ("Tempo".to_owned(), FX_COLOR, "Un effet calé sur le tempo fait bouger ce réglage".to_owned()),
        Origin::Cue(name) => (format!("Cue {name}"), CUE_COLOR, "Une cue en cours passe par-dessus la scène".to_owned()),
        Origin::ByHand => ("À la main".to_owned(), theme::ACCENT, "Réglé à la main, ici ou au contrôleur MIDI : passe devant les cues et la timeline, jusqu'à la prochaine scène lancée ou « Revenir à la scène »".to_owned()),
    };
    chip(ui, &text, color).on_hover_text(tip);
}

/// One number setting: label (after the marks of what drives it), slider,
/// value, origin chip; its right-click assigns it to MIDI and makes it move
/// with the BPM (`row_menu.rs`). Edits go to the live state, by hand (over
/// the cues until released), so "Mettre à jour" stores them in the scene.
pub fn setting_row(ui: &mut Ui, show: &mut Show, label: &str, setting: Setting, default: f32) {
    setting_row_with(ui, show, label, setting, default, &|v| format!("{:>3.0} %", v * 100.0));
}

/// A setting row whose value is shown by `format` (for example in the
/// setting's own unit) instead of a percentage.
pub fn setting_row_with(ui: &mut Ui, show: &mut Show, label: &str, setting: Setting, default: f32, format: &dyn Fn(f32) -> String) {
    let target = crate::model::MidiTarget::of(setting);
    let learning = show.midi_learning(&target.key);
    let mut value = show.live.number(setting, default);
    // The slider edits the live value; the number shows what is out now,
    // which a cue, the timeline or a tempo effect may change.
    let shown = show.output.number(setting, value);
    let fx_setting = effect_setting(setting);
    let fx = fx_setting.and_then(|s| show.live.effect(s));
    let offer = Offer { tempo: fx_setting.map(|_| fx.is_some()), pin: None };
    let row = ui.horizontal(|ui| {
        let name = row_menu::name(ui, show, label, &target, offer);
        ui.spacing_mut().slider_width = 110.0;
        let slider = ui.add(egui::Slider::new(&mut value, 0.0..=1.0).show_value(false));
        ui.label(egui::RichText::new(format(shown)).monospace().color(theme::TEXT));
        origin_chip(ui, show, setting);
        (slider.changed(), name | slider)
    });
    let (changed, line) = row.inner;
    // By hand: over the cues until released (`model/by_hand.rs`).
    if changed {
        show.set_by_hand(setting, Value::Number(value));
    }
    let mut tempo = row_menu::menu(&line, show, &target, offer).tempo;
    if learning {
        draw_learning_outline(ui, row.response.rect);
    }
    if let (Some(fx_setting), Some(fx)) = (fx_setting, fx) {
        tempo_editor(ui, show, fx_setting, fx);
        tempo |= stop_effect_button(ui, setting);
    }
    if tempo && let Some(fx_setting) = fx_setting {
        match fx {
            Some(_) => show.unset_by_hand(fx_setting),
            None => show.set_by_hand(fx_setting, Value::Effect(default_effect())),
        }
    }
}

/// « Arrêter l'effet », under a running effect's settings: a click, where
/// the effect shows. Returns whether it was clicked.
pub fn stop_effect_button(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug) -> bool {
    let stop = ui.indent(("stop-effect", id), |ui| ui.small_button(format!("{}  Arrêter l'effet", icon::STOP_CIRCLE)).on_hover_text("Le réglage reprend ce que la scène, une cue ou la timeline lui donnent").clicked()).inner;
    ui.add_space(theme::UNIT * 0.5);
    stop
}

/// A setting that is one of a few choices (`names`), stored as a number
/// from 0 to 1 like every other (the first 0, the last 1): label (after
/// the piano when a control drives it), a button per choice, origin chip,
/// and the right-click to assign it, as in `setting_row` (a fader picks a
/// choice by its position, a pad switches between the first and the
/// last). Edits go to the live state.
pub fn choice_row(ui: &mut Ui, show: &mut Show, label: &str, setting: Setting, default: f32, names: &[&str]) {
    let target = crate::model::MidiTarget::of(setting);
    let learning = show.midi_learning(&target.key);
    let current = crate::video_settings::choice_of(show.output.number(setting, show.live.number(setting, default)), names.len());
    let offer = Offer::default();
    let row = ui.horizontal_wrapped(|ui| {
        let mut line = row_menu::name(ui, show, label, &target, offer);
        let mut picked = None;
        for (index, name) in names.iter().enumerate() {
            let button = ui.add(choice_button(index == current, name));
            if button.clicked() {
                picked = Some(index);
            }
            line |= button;
        }
        origin_chip(ui, show, setting);
        (picked, line)
    });
    let (picked, line) = row.inner;
    if let Some(index) = picked {
        show.set_by_hand(setting, Value::Number(crate::video_settings::unit_of_choice(index, names.len())));
    }
    row_menu::menu(&line, show, &target, offer);
    if learning {
        draw_learning_outline(ui, row.response.rect);
    }
}

/// Wave, cycle length and amount of a tempo effect, under its setting.
fn tempo_editor(ui: &mut Ui, show: &mut Show, setting: Setting, mut fx: AttributeEffect) {
    if effect_editor(ui, format!("{setting:?}"), &mut fx) {
        show.set_by_hand(setting, Value::Effect(fx));
    }
}

/// « Changé depuis la scène · Revenir à la scène » for what the inspector
/// shows (`concerned` picks its settings), when some changed since the
/// scene or are held by hand: back to the scene, and let go.
pub fn revert_row(ui: &mut Ui, show: &mut Show, concerned: impl Fn(Setting) -> bool) {
    let changed = show.held().iter().any(|s| concerned(*s)) || show.live.iter().any(|(s, _)| concerned(*s) && show.origin(*s) == Origin::Modified);
    if !changed {
        return;
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Changé depuis la scène").small().color(theme::ACCENT));
        if ui.small_button("Revenir à la scène").on_hover_text("Les réglages tels que la scène les a, et ce qui était tenu à la main est relâché (les cues reprennent la main)").clicked() {
            show.revert_selection();
        }
    });
}

/// The default tempo effect: a gentle sine over one bar.
#[must_use]
pub const fn default_effect() -> AttributeEffect {
    AttributeEffect { wave: Wave::Sine, bars: 1.0, size: 0.5, phase: 0.0, adapt: true }
}

/// Edits wave, cycle length and amplitude; returns whether it changed.
pub fn effect_editor(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, fx: &mut AttributeEffect) -> bool {
    let before = *fx;
    ui.indent(("tempo", id), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(3.0);
            for wave in Wave::ALL {
                if ui.add(choice_button(fx.wave == wave, wave.label())).clicked() {
                    fx.wave = wave;
                }
            }
            ui.label(egui::RichText::new("·").color(theme::TEXT_FAINT));
            for (bars, label) in BARS {
                if ui.add(choice_button((fx.bars - bars).abs() < 1e-3, label)).on_hover_text("Durée d'un cycle, en mesures").clicked() {
                    fx.bars = bars;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Amplitude").small().color(theme::TEXT_MUTED));
            ui.add(egui::Slider::new(&mut fx.size, 0.0..=1.0).show_value(false));
        });
    });
    *fx != before
}

/// The pulsing outline and hint around a row waiting for a MIDI control.
/// The hint sits on the outline's top edge, on a background so it reads
/// over what is above, and inside the panel (the whole sentence is in the
/// row name's hover).
pub fn draw_learning_outline(ui: &Ui, rect: Rect) {
    let pulse = (ui.input(|i| i.time) * 4.0).sin().abs();
    #[allow(clippy::cast_possible_truncation)] // a 0..1 animation factor
    let color = theme::dim(theme::ACCENT, 0.4 + 0.6 * pulse as f32);
    let painter = ui.painter();
    painter.rect_stroke(rect.expand(3.0), CornerRadius::same(theme::RADIUS), Stroke::new(1.5, color), StrokeKind::Outside);
    let galley = painter.layout_no_wrap("Bouge un contrôle… (Échap : annuler)".to_owned(), theme::small_font(), theme::ACCENT);
    let right = rect.right().min(ui.clip_rect().right() - 4.0);
    let left = (right - galley.size().x).max(ui.clip_rect().left() + 4.0);
    let at = egui::pos2(left, rect.top() - 3.0 - galley.size().y / 2.0);
    painter.rect_filled(Rect::from_min_size(at, galley.size()).expand(2.0), CornerRadius::same(theme::RADIUS), theme::BG_PANEL);
    painter.galley(at, galley, theme::ACCENT);
}

/// A large, centred message for views or panels that are empty.
pub fn empty_state(ui: &mut Ui, glyph: &str, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.25);
        ui.label(egui::RichText::new(glyph).size(40.0).color(theme::TEXT_FAINT));
        ui.add_space(theme::UNIT);
        ui.label(egui::RichText::new(title).heading().color(theme::TEXT));
        ui.label(egui::RichText::new(hint).color(theme::TEXT_MUTED));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MidiTarget;

    /// A row of the first surface's opacity, frame after frame.
    struct Row {
        ctx: egui::Context,
        show: Show,
        time: f64,
    }

    impl Row {
        fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            self.time += 0.03;
            let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(340.0, 300.0));
            let input = egui::RawInput { time: Some(self.time), events, screen_rect: Some(screen), ..Default::default() };
            let show = &mut self.show;
            let mut output = self.ctx.run_ui(input, |ui| setting_row(ui, show, "Opacité", Setting::SurfaceOpacity(0), 1.0));
            output.textures_delta.clear();
            output
        }

        fn drawn(&mut self, text: &str) -> usize {
            let output = self.frame(Vec::new());
            crate::off_screen::places_in(&output, text).len()
        }

        fn click(&mut self, text: &str, button: egui::PointerButton) {
            let output = self.frame(Vec::new());
            let at = crate::off_screen::places_in(&output, text)[0];
            let press = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE };
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![press(true)]);
            self.frame(vec![press(false)]);
        }
    }

    #[test]
    fn a_setting_row_keeps_midi_and_tempo_in_its_right_click_and_shows_what_drives_it() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
        let mut row = Row { ctx, show, time: 0.0 };
        assert_eq!((row.drawn(icon::PIANO_KEYS), row.drawn(icon::METRONOME)), (0, 0), "nothing drives it: no mark");
        row.click("Opacité", egui::PointerButton::Secondary);
        assert_eq!(row.drawn("Épingler"), 0, "only the fixtures' rows are pinned");
        row.click("Effet au tempo", egui::PointerButton::Primary);
        assert!(row.show.live.effect(Setting::SurfaceOpacityFx(0)).is_some(), "the effect runs");
        assert_eq!(row.drawn(&format!("{} Opacité", icon::METRONOME)), 1, "the metronome in front of the name");
        row.click("Arrêter l'effet", egui::PointerButton::Primary);
        assert!(row.show.live.effect(Setting::SurfaceOpacityFx(0)).is_none(), "stopped from under its settings");
        row.click("Opacité", egui::PointerButton::Secondary);
        row.click("Effet au tempo", egui::PointerButton::Primary);
        row.click("Opacité", egui::PointerButton::Secondary);
        row.click("Arrêter l'effet au tempo", egui::PointerButton::Primary);
        assert!(row.show.live.effect(Setting::SurfaceOpacityFx(0)).is_none(), "or from its right-click");
        row.click("Opacité", egui::PointerButton::Secondary);
        row.click("Assigner au MIDI", egui::PointerButton::Primary);
        assert_eq!(row.show.midi_learn.as_ref().map(|t| t.key.clone()), Some(MidiTarget::of(Setting::SurfaceOpacity(0)).key));
        assert_eq!(row.drawn(&format!("{} Opacité", icon::PIANO_KEYS)), 1, "awaiting a control, the piano in front of the name");
    }
}
