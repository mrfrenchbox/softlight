//! A row of the inspector for a channel its GDTF file describes: the user
//! picks named things instead of pushing a percentage.
//!
//! - The shutter (the Strobe row): « Fermé », « Ouvert », « Strobe » with
//!   its speed in flashes per second, the fixture's other modes in a menu.
//! - A rotation (gobo, prism): « Gauche », « Arrêt », « Droite », and a
//!   speed.
//! - Anything else: a menu of the channel's functions when it has several,
//!   the named ranges of the current function as buttons (colour swatches
//!   of the real filter colours, gobo thumbnails from the file's pictures,
//!   or their names), and a slider within the function in its unit
//!   (degrees, hertz…) when it has a course of its own.
//!
//! The line shows what the channel is on now and its DMX value, so it can
//! be checked against the fixture's manual. A click acts on every
//! selected fixture that has the row, each with its own course
//! (`course_rules.rs`); the count « 16/40 » says when not all have it.
//!
//! Drawn by `fixtures_panel` (through `attr_row`) every frame while
//! fixtures have the focus, on the window's thread.

use egui::{Color32, CornerRadius, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use sl_show::functions::{Function, Unit};

use super::course_rules::{self, ShutterChoice, Within};
use super::rules::{self, Row};
use super::pins::Pins;
use super::{row_tools, tempo_and_effect, thumbnails};
use crate::model::{Show, attr_setting};
use crate::row_menu;
use crate::real_types::courses::{Course, Rotation, Shutter, ShutterState, Way, raw};
use crate::theme;
use crate::widgets::choice_button;

/// Side of a wheel slot's tile (swatch or thumbnail).
const TILE: f32 = 34.0;
/// Width of the sliders of a named row.
const SLIDER_WIDTH: f32 = 140.0;
/// Values are only rounded and brought into range when the slider is moved:
/// egui's default does it each time a slider is drawn, which counted as a
/// change by hand, and the scene lost the fixtures just by opening the panel.
const EDITS: egui::SliderClamping = egui::SliderClamping::Edits;

/// A described channel's row for the fixtures of `row`, read through the
/// first one's `course`; its name and state answer the right-click (MIDI,
/// tempo, pin), as a slider's row.
pub fn course_row(ui: &mut Ui, show: &mut Show, pins: &mut Pins, total: usize, row: &Row, course: &Course) {
    let Some(first) = row.first() else { return };
    let attribute = row.attribute;
    let setting = attr_setting(first, attribute);
    let value = show.output.number(setting, show.live.number(setting, show.attr_default(first, attribute)));
    let shutter = course.shutter.clone();
    let rotation = course.rotation;
    let label = super::row_label(show, row);
    let state = describe(course, value, shutter.as_ref());
    // How many a move reaches: for a plain function, those with a matching one.
    let current = (shutter.is_none() && rotation.is_none()).then(|| course.functions.at(raw(value)).map(|(_, f)| f)).flatten();
    let reached = current.map_or(row.having.len(), |f| course_rules::reach(show, row, f));
    let target = rules::midi_target(show, row);
    let offer = super::offer(show, pins, row);
    let line = ui.horizontal(|ui| {
        let name = row_menu::name(ui, show, &label, &target, offer);
        let state = ui.label(RichText::new(state).color(theme::TEXT)).on_hover_text("Ce que le canal fait en ce moment");
        ui.label(RichText::new(format!("DMX {}", course.dmx(value))).small().monospace().color(theme::TEXT_FAINT)).on_hover_text("La valeur envoyée, à comparer avec la notice du projecteur");
        row_tools(ui, show, (reached, total), row);
        name | state
    });
    let tempo = super::after_line(ui, show, pins, (row, &target, offer), (&line.inner, line.response.rect));
    let values = ui
        .indent(("course", attribute, first), |ui| match (shutter, rotation) {
            (Some(parts), _) => shutter_body(ui, show, row, (course, &parts), value),
            (None, Some(rotation)) => rotation_body(ui, show, row, &rotation, value),
            (None, None) => named_body(ui, show, row, course, value),
        })
        .inner;
    if let Some(values) = values {
        rules::set_values(show, attribute, &values);
    }
    tempo_and_effect(ui, show, row, tempo);
}

/// What the channel does at `value`: its named range, else its function
/// with its physical value.
fn describe(course: &Course, value: f32, shutter: Option<&Shutter>) -> String {
    let at = raw(value);
    if let Some(parts) = shutter {
        return match parts.state(course, value) {
            ShutterState::Closed => "Fermé".to_owned(),
            ShutterState::Open => "Ouvert".to_owned(),
            ShutterState::Strobe(Some(hz)) => format!("Strobe {}", physical_text(hz, Unit::Frequency)),
            ShutterState::Strobe(None) => "Strobe".to_owned(),
            ShutterState::Other(i) => course.functions.all().get(i).map_or_else(String::new, |f| f.name.clone()),
        };
    }
    let Some((_, function)) = course.functions.at(at) else { return "—".to_owned() };
    match (function.set_at(at), function.physical_at(at)) {
        (Some(set), _) => set.name.clone(),
        (None, Some(p)) if function.unit != Unit::None => format!("{} {}", function.name, physical_text(p, function.unit)),
        _ => function.name.clone(),
    }
}

/// A physical value with its unit, the French way (« 12,5 Hz »).
fn physical_text(value: f32, unit: Unit) -> String {
    let decimals = if value.abs() < 10.0 { 1 } else { 0 };
    format!("{value:.decimals$} {}", unit.symbol()).replace('.', ",").trim_end().to_owned()
}

/// Shutter: « Fermé », « Ouvert », « Strobe » and its speed, other modes.
fn shutter_body(ui: &mut Ui, show: &Show, row: &Row, (course, parts): (&Course, &Shutter), value: f32) -> Option<course_rules::Values> {
    let state = parts.state(course, value);
    let mut choice = None;
    ui.horizontal_wrapped(|ui| {
        if parts.closed.is_some() && ui.add(choice_button(state == ShutterState::Closed, "Fermé")).clicked() {
            choice = Some(ShutterChoice::Closed);
        }
        if parts.open.is_some() && ui.add(choice_button(state == ShutterState::Open, "Ouvert")).clicked() {
            choice = Some(ShutterChoice::Open);
        }
        let strobing = matches!(state, ShutterState::Strobe(_));
        if parts.strobe.is_some() && ui.add(choice_button(strobing, "Strobe")).on_hover_text("Clignote ; règle la vitesse en flashs par seconde").clicked() {
            choice = Some(ShutterChoice::Strobe(strobe_hz(course, parts, value)));
        }
        other_modes(ui, course, parts, state, &mut choice);
    });
    if let (ShutterState::Strobe(_), Some((slow, fast))) = (state, parts.strobe_span(course)) {
        let mut hz = strobe_hz(course, parts, value);
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = SLIDER_WIDTH;
            let slider = egui::Slider::new(&mut hz, slow..=fast).clamping(EDITS).suffix(" Hz").max_decimals(1).text("flashs par seconde");
            if ui.add(slider).changed() {
                choice = Some(ShutterChoice::Strobe(hz));
            }
        });
    }
    choice.map(|c| course_rules::shutter(show, row, &c))
}

/// The flashes per second of the shutter's strobe at `value`, else its
/// middle speed.
fn strobe_hz(course: &Course, parts: &Shutter, value: f32) -> f32 {
    match parts.state(course, value) {
        ShutterState::Strobe(Some(hz)) => hz,
        _ => parts.strobe_span(course).map_or(10.0, |(slow, fast)| (slow + fast) / 2.0),
    }
}

/// The shutter's other modes (pulse, random…) in a small menu.
fn other_modes(ui: &mut Ui, course: &Course, parts: &Shutter, state: ShutterState, choice: &mut Option<ShutterChoice>) {
    if parts.others.is_empty() {
        return;
    }
    let current = match state {
        ShutterState::Other(i) => course.functions.all().get(i).map_or("Autres modes", |f| f.name.as_str()),
        _ => "Autres modes",
    };
    egui::ComboBox::from_id_salt("modes-shutter").selected_text(current).show_ui(ui, |ui| {
        for function in parts.others.iter().filter_map(|i| course.functions.all().get(*i)) {
            if ui.selectable_label(false, &function.name).clicked() {
                *choice = Some(ShutterChoice::Other(function.name.clone()));
            }
        }
    });
}

/// Rotation: « Gauche », « Arrêt », « Droite » and a speed.
fn rotation_body(ui: &mut Ui, show: &Show, row: &Row, rotation: &Rotation, value: f32) -> Option<course_rules::Values> {
    let (way, speed) = rotation.state(value);
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        let ways = [(Way::Left, "⟲ Gauche", rotation.left.is_some()), (Way::Stop, "Arrêt", rotation.stop.is_some()), (Way::Right, "Droite ⟳", rotation.right.is_some())];
        for (w, label, _) in ways.into_iter().filter(|(_, _, offered)| *offered) {
            if ui.add(choice_button(way == w, label)).clicked() {
                asked = Some((w, if way == Way::Stop { 0.5 } else { speed }));
            }
        }
    });
    if way != Way::Stop {
        let mut chosen = speed;
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = SLIDER_WIDTH;
            let slider = egui::Slider::new(&mut chosen, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)).text("vitesse");
            if ui.add(slider).changed() {
                asked = Some((way, chosen));
            }
        });
    }
    asked.map(|(w, s)| course_rules::rotation(show, row, w, s))
}

/// Functions menu, named ranges (tiles or buttons), slider within the
/// function.
fn named_body(ui: &mut Ui, show: &Show, row: &Row, course: &Course, value: f32) -> Option<course_rules::Values> {
    let functions = course.functions.all();
    let (index, function) = course.functions.at(raw(value)).or_else(|| functions.first().map(|f| (0, f)))?;
    let mut values = None;
    if functions.len() > 1 {
        egui::ComboBox::from_id_salt(("fonction", row.attribute, row.first())).selected_text(&function.name).width(SLIDER_WIDTH + 40.0).show_ui(ui, |ui| {
            for (i, f) in functions.iter().enumerate() {
                let text = f.depends_on.as_ref().map_or_else(|| f.name.clone(), |other| format!("{} (selon {other})", f.name));
                if ui.selectable_label(i == index, text).clicked() && i != index {
                    values = Some(course_rules::function(show, row, f));
                }
            }
        });
    }
    if let Some(other) = &function.depends_on {
        ui.label(RichText::new(format!("Active selon le canal « {other} » : softlight ne le change pas à ta place.")).small().color(theme::TEXT_FAINT));
    }
    if !function.sets.is_empty()
        && let Some(clicked) = named_ranges(ui, course, function, raw(value))
    {
        values = Some(course_rules::named_range(show, row, &function.name, &clicked));
    }
    let has_course = function.physical.is_some_and(|s| !s.flat());
    if (function.sets.is_empty() || has_course) && let Some(at) = within_slider(ui, function, value) {
        values = Some(course_rules::within(show, row, function, at));
    }
    values
}

/// The named ranges of a function as tiles (a wheel's swatches or
/// pictures) or buttons; returns the name clicked.
fn named_ranges(ui: &mut Ui, course: &Course, function: &Function, at: u16) -> Option<String> {
    let wheel = course.wheel(function);
    let colours = function.attribute.starts_with("Color");
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        for (i, set) in function.sets.iter().enumerate() {
            let chosen = set.range.contains(at);
            let slot = set.slot.and_then(|s| wheel.and_then(|w| w.slots.get(usize::from(s))));
            let picture = slot.and_then(|s| s.image.as_ref()).and_then(|image| thumbnails::texture(ui.ctx(), image));
            let fill = if colours { tile_colours(function, i, wheel) } else { None };
            let hover = format!("{} · DMX {} à {}", set.name, course.dmx(crate::real_types::courses::unit(set.range.from)), course.dmx(crate::real_types::courses::unit(set.range.to)));
            let response = match (picture, fill) {
                (Some(texture), _) => picture_tile(ui, &texture, chosen),
                (None, Some((left, right))) => swatch_tile(ui, left, right, chosen),
                (None, None) => ui.add(choice_button(chosen, &set.name)),
            };
            if response.on_hover_text(hover).clicked() {
                clicked = Some(set.name.clone());
            }
        }
    });
    clicked
}

/// The colours of a colour wheel's named range: its slot's, or, for a
/// half colour between two slots, the slots before and after.
fn tile_colours(function: &Function, index: usize, wheel: Option<&sl_show::functions::Wheel>) -> Option<(Color32, Color32)> {
    let wheel = wheel?;
    let colour_of = |set: &sl_show::functions::NamedRange| set.slot.and_then(|s| wheel.slots.get(usize::from(s))).and_then(|s| s.color).map(|[r, g, b]| Color32::from_rgb(r, g, b));
    let set = function.sets.get(index)?;
    if let Some(own) = colour_of(set) {
        return Some((own, own));
    }
    let before = function.sets.get(..index)?.iter().rev().find_map(colour_of)?;
    let after = function.sets.get(index + 1..)?.iter().find_map(colour_of).unwrap_or(before);
    Some((before, after))
}

/// A square tile with a gobo's picture.
fn picture_tile(ui: &mut Ui, texture: &egui::TextureHandle, chosen: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(TILE), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), Color32::from_gray(235));
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.image(texture.id(), rect.shrink(2.0), uv, Color32::WHITE);
    outline(ui, rect, chosen, response.hovered());
    response
}

/// A square swatch of a filter's colour, split in two for a half colour.
fn swatch_tile(ui: &mut Ui, left: Color32, right: Color32, chosen: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(TILE * 0.8), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), left);
    if left != right {
        let half = egui::Rect::from_min_max(rect.center_top(), rect.right_bottom());
        painter.rect_filled(half, CornerRadius::ZERO, right);
    }
    outline(ui, rect, chosen, response.hovered());
    response
}

/// The frame of a tile: accent when chosen, light when hovered.
fn outline(ui: &Ui, rect: egui::Rect, chosen: bool, hovered: bool) {
    let stroke = match (chosen, hovered) {
        (true, _) => Stroke::new(2.0, theme::ACCENT),
        (false, true) => Stroke::new(1.5, theme::TEXT),
        (false, false) => Stroke::new(1.0, theme::BORDER),
    };
    ui.painter().rect_stroke(rect, CornerRadius::same(theme::RADIUS), stroke, StrokeKind::Outside);
}

/// A slider within a function: in its unit when it has a physical course,
/// else in percent of its range. Returns where it was moved to.
fn within_slider(ui: &mut Ui, function: &Function, value: f32) -> Option<Within> {
    let at = raw(value);
    let mut moved = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = SLIDER_WIDTH;
        match function.physical.filter(|s| !s.flat()) {
            Some(span) => {
                let mut physical = function.physical_at(at).unwrap_or(span.from);
                let (low, high) = (span.from.min(span.to), span.from.max(span.to));
                let unit = function.unit.symbol();
                let slider = egui::Slider::new(&mut physical, low..=high).clamping(EDITS).max_decimals(1).suffix(if unit.is_empty() { String::new() } else { format!(" {unit}") });
                if ui.add(slider).changed() {
                    moved = Some(Within::Physical(physical));
                }
            }
            None => {
                let mut fraction = if function.range.contains(at) { function.range.fraction(at) } else { 0.0 };
                let slider = egui::Slider::new(&mut fraction, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0));
                if ui.add(slider).changed() {
                    moved = Some(Within::Fraction(fraction));
                }
            }
        }
    });
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::real_types::courses::tests::hero_spot;

    fn course(attribute: crate::fixtures::Attribute) -> Course {
        let hero = hero_spot();
        let mode = &hero.modes[0];
        crate::real_types::courses::Courses::of(mode, &hero.wheels, crate::patch_bridge::offered(mode)).get(attribute).unwrap().clone()
    }

    #[test]
    fn the_line_says_what_the_channel_does_now() {
        let gobo = course(crate::fixtures::Attribute::Gobo1);
        assert_eq!(describe(&gobo, 60.0 / 255.0, None), "Gobo 3");
        let shutter = course(crate::fixtures::Attribute::Strobe);
        let parts = shutter.shutter.clone().unwrap();
        let ten = parts.strobe_value(&shutter, 10.0).unwrap();
        assert_eq!(describe(&shutter, ten, Some(&parts)), "Strobe 10 Hz");
        assert_eq!(describe(&shutter, 1.0, Some(&parts)), "Ouvert");
        let prism = course(crate::fixtures::Attribute::Prism);
        assert!(describe(&prism, 1.0, None).starts_with("Prisme tournant 360"), "{}", describe(&prism, 1.0, None));
        assert_eq!(physical_text(2.5, Unit::Frequency), "2,5 Hz");
    }

    #[test]
    fn half_colours_show_both_neighbours() {
        let colours = course(crate::fixtures::Attribute::ColorWheel);
        let hero = hero_spot();
        let function = &colours.functions.all()[0];
        let wheel = hero.wheels.first();
        let (red, red_again) = tile_colours(function, 2, wheel).unwrap();
        assert_eq!(red, red_again, "Rouge: its own colour");
        let (white, red_after) = tile_colours(function, 1, wheel).unwrap();
        assert_ne!(white, red_after, "Blanc + rouge: both");
        assert_eq!(red_after, red);
    }
}
