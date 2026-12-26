//! One curve on a line of time: drawing it, moving its keys, adding and
//! taking them out. Shared by the timeline of a scene or a cue
//! (`timeline_ui.rs`) and the big timelines (`timelines_ui/curves.rs`),
//! which say where each instant is on the screen (`Scale`).
//!
//! Drawn every frame a curve is shown, on the window's thread.

use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::moved::Place;
use crate::state::{Setting, Value};
use crate::theme;
use crate::timeline::{Key, Lane};

/// Half-size of a keyframe diamond.
const KEY_SIZE: f32 = 5.0;
/// Room kept above and below a curve.
const MARGIN: f32 = 4.0;
/// Points between two samples of a curve.
const SAMPLE: f32 = 4.0;
/// More keys than this on screen: only the curve is drawn.
const MOST_KEYS: usize = 300;

/// Where the instants of a timeline are on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
    /// The left of the track, and the instant there.
    pub left: f32,
    pub from: f64,
    /// Points for one beat or second.
    pub per_unit: f32,
}

impl Scale {
    #[allow(clippy::cast_possible_truncation)] // a place on the screen
    #[must_use]
    pub fn x(&self, at: f64) -> f32 {
        self.left + ((at - self.from) * f64::from(self.per_unit)) as f32
    }

    #[must_use]
    pub fn at(&self, x: f32) -> f64 {
        self.from + f64::from(x - self.left) / f64::from(self.per_unit)
    }
}

/// What a curve may become: its instants, how they are caught by the grid,
/// and how one is written.
pub struct Rules<'a> {
    pub length: f64,
    pub snap: &'a dyn Fn(f64) -> f64,
    pub moment: &'a dyn Fn(f64) -> String,
    /// Its keys can be moved, added and taken out.
    pub editable: bool,
    /// The stage's size, in metres: how far a curve moves something.
    pub stage: Vec2,
}

impl Rules<'_> {
    fn place(&self, scale: Scale, x: f32) -> f32 {
        crate::show_timeline::place((self.snap)(scale.at(x)).clamp(0.0, self.length))
    }
}

/// A curve on `track`: its line, its keys, and a new key where `response`
/// (the whole row) is double-clicked.
pub fn curve(ui: &mut Ui, track: Rect, scale: Scale, lane: &mut Lane, response: &egui::Response, rules: &Rules<'_>) {
    let height = Height { track, span: span(lane, rules.stage) };
    draw(ui, height, scale, lane);
    keys(ui, height, scale, lane, response.id, rules);
    if rules.editable
        && response.double_clicked()
        && let Some(p) = response.interact_pointer_pos().filter(|p| track.contains(*p))
    {
        let beat = rules.place(scale, p.x);
        let value = match lane.value_at(beat).or_else(|| lane.keys.first().map(|k| k.value.clone())) {
            Some(Value::Number(_)) | None => Value::Number(height.value(p.y)),
            Some(other) => other,
        };
        lane.keys.push(Key { beat, value });
        lane.sort();
    }
}

/// A number's line, or a colour's band.
fn draw(ui: &Ui, height: Height, scale: Scale, lane: &Lane) {
    let track = height.track;
    let painter = ui.painter_at(track);
    // Where it is when nothing moves it.
    if let Some(place) = lane.setting.place() {
        painter.hline(track.x_range(), height.y(place.rest()), Stroke::new(1.0, theme::BORDER));
    }
    let mut line: Vec<Pos2> = Vec::new();
    let stroke = Stroke::new(1.5, theme::dim(theme::ACCENT, 0.8));
    let mut x = track.left();
    while x <= track.right() + SAMPLE {
        match lane.value_at(crate::show_timeline::place(scale.at(x))) {
            Some(Value::Number(v)) => line.push(Pos2::new(x, height.y(v))),
            Some(Value::Color(c)) => {
                let band = Rect::from_min_size(Pos2::new(x, track.top() + 6.0), Vec2::new(SAMPLE + 1.0, track.height() - 12.0));
                painter.rect_filled(band, CornerRadius::ZERO, c);
            }
            _ => {}
        }
        x += SAMPLE;
    }
    if line.len() > 1 {
        painter.add(egui::Shape::line(line, stroke));
    }
}

/// The keys on screen: dragged, or taken out from their menu.
fn keys(ui: &mut Ui, height: Height, scale: Scale, lane: &mut Lane, id: egui::Id, rules: &Rules<'_>) {
    let track = height.track;
    let setting = lane.setting;
    let seen = track.expand2(Vec2::new(KEY_SIZE, 0.0)).x_range();
    let shown: Vec<usize> = lane.keys.iter().enumerate().filter(|(_, k)| seen.contains(scale.x(f64::from(k.beat)))).map(|(i, _)| i).take(MOST_KEYS + 1).collect();
    if shown.len() > MOST_KEYS {
        return;
    }
    let mut delete = None;
    for index in shown {
        let Some(key) = lane.keys.get_mut(index) else { continue };
        let y = if let Value::Number(v) = key.value { height.y(v) } else { track.center().y };
        let center = Pos2::new(scale.x(f64::from(key.beat)), y);
        let sense = if rules.editable { Sense::click_and_drag() } else { Sense::hover() };
        let response = ui.interact(Rect::from_center_size(center, Vec2::splat(KEY_SIZE * 3.0)), id.with(("key", index)), sense);
        if response.dragged()
            && let Some(p) = response.interact_pointer_pos()
        {
            key.beat = rules.place(scale, p.x);
            if let Value::Number(_) = key.value {
                key.value = Value::Number(height.value(p.y));
            }
        }
        let fill = match key.value {
            Value::Color(c) => c,
            _ if response.hovered() || response.dragged() => theme::ACCENT,
            _ => Color32::WHITE,
        };
        ui.painter_at(track.expand(KEY_SIZE)).add(egui::Shape::convex_polygon(diamond(center), fill, Stroke::new(1.0, theme::BG_CANVAS)));
        let moment = (rules.moment)(f64::from(key.beat));
        let tip = match key.value {
            Value::Number(v) => format!("{moment} · {}", said(setting, v)),
            _ => moment,
        };
        let response = response.on_hover_text(tip);
        if rules.editable {
            // Open while its value is typed.
            egui::Popup::context_menu(&response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                if let Value::Number(v) = &mut key.value {
                    value_field(ui, setting, v);
                }
                if ui.button(format!("{}  Supprimer la clé", icon::TRASH)).clicked() {
                    delete = Some(index);
                    ui.close();
                }
            });
        }
    }
    if let Some(index) = delete {
        lane.keys.remove(index);
    }
    lane.sort();
}

/// The corners of a key's diamond around `c`.
fn diamond(c: Pos2) -> Vec<Pos2> {
    vec![c + Vec2::new(0.0, -KEY_SIZE), c + Vec2::new(KEY_SIZE, 0.0), c + Vec2::new(0.0, KEY_SIZE), c + Vec2::new(-KEY_SIZE, 0.0)]
}

/// The values a track shows from its bottom to its top: 0 to 1, or what a
/// place needs, its furthest keys in it.
fn span(lane: &Lane, stage: Vec2) -> (f32, f32) {
    let Some(place) = lane.setting.place() else { return (0.0, 1.0) };
    lane.keys.iter().fold(place.usual(stage), |(low, high), key| match key.value {
        Value::Number(v) => (low.min(v), high.max(v)),
        _ => (low, high),
    })
}

/// A key's value for the user.
fn said(setting: Setting, v: f32) -> String {
    setting.place().map_or_else(|| format!("{:.0} %", v * 100.0), |place| place.text(v))
}

/// A key's value, typed.
fn value_field(ui: &mut Ui, setting: Setting, v: &mut f32) {
    let (low, high) = setting.place().map_or((0.0, 1.0), Place::limits);
    let (factor, suffix, speed) = match setting.place() {
        Some(Place::Right | Place::Up) => (1.0, " m", 0.01),
        Some(Place::Turn) => (1.0, "°", 1.0),
        Some(Place::Size) | None => (100.0, " %", 0.5),
    };
    let mut shown = *v * factor;
    ui.horizontal(|ui| {
        ui.label(setting.place().map_or("Valeur", Place::label));
        if ui.add(egui::DragValue::new(&mut shown).range(low * factor..=high * factor).speed(speed).max_decimals(2).suffix(suffix)).changed() {
            *v = shown / factor;
        }
    });
    if let Some(help) = setting.place().and_then(Place::help) {
        ui.label(egui::RichText::new(help).small().color(theme::TEXT_FAINT));
    }
}

/// Heights in a track, and the values there.
#[derive(Debug, Clone, Copy)]
struct Height {
    track: Rect,
    /// The values at its bottom and at its top.
    span: (f32, f32),
}

impl Height {
    fn y(self, v: f32) -> f32 {
        let part = (v - self.span.0) / (self.span.1 - self.span.0).max(1e-6);
        self.track.bottom() - MARGIN - part.clamp(0.0, 1.0) * (self.track.height() - 2.0 * MARGIN)
    }

    /// `y` the other way.
    fn value(self, y: f32) -> f32 {
        let part = ((self.track.bottom() - MARGIN - y) / (self.track.height() - 2.0 * MARGIN)).clamp(0.0, 1.0);
        self.span.0 + part * (self.span.1 - self.span.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instant_and_its_place_on_the_screen_are_each_other_s_way_back() {
        let scale = Scale { left: 170.0, from: 32.0, per_unit: 12.5 };
        assert_eq!(scale.x(32.0), 170.0);
        assert_eq!(scale.x(40.0), 270.0);
        assert!((scale.at(scale.x(57.25)) - 57.25).abs() < 1e-4);
    }

    #[test]
    fn a_value_and_its_height_are_each_other_s_way_back() {
        let track = Rect::from_min_size(Pos2::new(0.0, 100.0), Vec2::new(300.0, 24.0));
        let height = Height { track, span: (0.0, 1.0) };
        for v in [0.0, 0.25, 1.0] {
            assert!((height.value(height.y(v)) - v).abs() < 1e-5);
        }
        assert!(height.value(0.0) >= 1.0 && height.value(500.0) <= 0.0);
        let metres = Height { track, span: (-12.0, 12.0) };
        assert!((metres.y(0.0) - track.center().y).abs() < 1e-3, "at its place: the middle");
        assert!((metres.value(metres.y(-3.5)) + 3.5).abs() < 1e-4);
    }

    #[test]
    fn a_place_is_shown_as_far_as_its_keys_go() {
        let key = |v: f32| Key { beat: 0.0, value: Value::Number(v) };
        let mut lane = Lane { setting: Setting::SurfacePlace(0, Place::Turn), keys: vec![key(90.0)], only_between: false };
        let stage = Vec2::new(12.0, 8.0);
        assert_eq!(span(&lane, stage), (-360.0, 360.0));
        lane.keys.push(key(1080.0));
        assert_eq!(span(&lane, stage), (-360.0, 1080.0), "three turns");
        lane.setting = Setting::SurfaceOpacity(0);
        assert_eq!(span(&lane, stage), (0.0, 1.0));
        assert_eq!(said(Setting::SurfacePlace(0, Place::Right), -1.5), "1.50 m à gauche");
        assert_eq!(said(Setting::SurfaceOpacity(0), 0.5), "50 %");
    }
}
