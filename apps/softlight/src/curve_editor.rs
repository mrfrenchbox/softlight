//! One curve on a line of time: drawing it, moving its keys, adding and
//! taking them out. Shared by the timeline of a scene or a cue
//! (`timeline_ui.rs`) and the big timelines (`timelines_ui/curves.rs`),
//! which say where each instant is on the screen (`Scale`).
//!
//! Drawn every frame a curve is shown, on the window's thread.

use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::state::Value;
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
}

impl Rules<'_> {
    fn place(&self, scale: Scale, x: f32) -> f32 {
        crate::show_timeline::place((self.snap)(scale.at(x)).clamp(0.0, self.length))
    }
}

/// A curve on `track`: its line, its keys, and a new key where `response`
/// (the whole row) is double-clicked.
pub fn curve(ui: &mut Ui, track: Rect, scale: Scale, lane: &mut Lane, response: &egui::Response, rules: &Rules<'_>) {
    draw(ui, track, scale, lane);
    keys(ui, track, scale, lane, response.id, rules);
    if rules.editable
        && response.double_clicked()
        && let Some(p) = response.interact_pointer_pos().filter(|p| track.contains(*p))
    {
        let beat = rules.place(scale, p.x);
        let value = match lane.value_at(beat).or_else(|| lane.keys.first().map(|k| k.value.clone())) {
            Some(Value::Number(_)) | None => Value::Number(value_from_y(track, p.y)),
            Some(other) => other,
        };
        lane.keys.push(Key { beat, value });
        lane.sort();
    }
}

/// A number's line, or a colour's band.
fn draw(ui: &Ui, track: Rect, scale: Scale, lane: &Lane) {
    let painter = ui.painter_at(track);
    let mut line: Vec<Pos2> = Vec::new();
    let stroke = Stroke::new(1.5, theme::dim(theme::ACCENT, 0.8));
    let mut x = track.left();
    while x <= track.right() + SAMPLE {
        match lane.value_at(crate::show_timeline::place(scale.at(x))) {
            Some(Value::Number(v)) => line.push(Pos2::new(x, y_from_value(track, v))),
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
fn keys(ui: &mut Ui, track: Rect, scale: Scale, lane: &mut Lane, id: egui::Id, rules: &Rules<'_>) {
    let seen = track.expand2(Vec2::new(KEY_SIZE, 0.0)).x_range();
    let shown: Vec<usize> = lane.keys.iter().enumerate().filter(|(_, k)| seen.contains(scale.x(f64::from(k.beat)))).map(|(i, _)| i).take(MOST_KEYS + 1).collect();
    if shown.len() > MOST_KEYS {
        return;
    }
    let mut delete = None;
    for index in shown {
        let Some(key) = lane.keys.get_mut(index) else { continue };
        let y = if let Value::Number(v) = key.value { y_from_value(track, v) } else { track.center().y };
        let center = Pos2::new(scale.x(f64::from(key.beat)), y);
        let sense = if rules.editable { Sense::click_and_drag() } else { Sense::hover() };
        let response = ui.interact(Rect::from_center_size(center, Vec2::splat(KEY_SIZE * 3.0)), id.with(("key", index)), sense);
        if response.dragged()
            && let Some(p) = response.interact_pointer_pos()
        {
            key.beat = rules.place(scale, p.x);
            if let Value::Number(_) = key.value {
                key.value = Value::Number(value_from_y(track, p.y));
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
            Value::Number(v) => format!("{moment} · {:.0} %", v * 100.0),
            _ => moment,
        };
        let response = response.on_hover_text(tip);
        if rules.editable {
            response.context_menu(|ui| {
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

/// Height in a track of a 0..1 value.
fn y_from_value(track: Rect, v: f32) -> f32 {
    track.bottom() - MARGIN - v.clamp(0.0, 1.0) * (track.height() - 2.0 * MARGIN)
}

/// The 0..1 value at a height in a track: `y_from_value` the other way.
fn value_from_y(track: Rect, y: f32) -> f32 {
    ((track.bottom() - MARGIN - y) / (track.height() - 2.0 * MARGIN)).clamp(0.0, 1.0)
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
        for v in [0.0, 0.25, 1.0] {
            assert!((value_from_y(track, y_from_value(track, v)) - v).abs() < 1e-5);
        }
        assert!(value_from_y(track, 0.0) >= 1.0 && value_from_y(track, 500.0) <= 0.0);
    }
}
