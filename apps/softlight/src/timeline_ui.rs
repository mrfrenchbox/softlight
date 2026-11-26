//! Timeline editor for the scene or cue chosen on the left of the bottom
//! panel (`show.clip`, set when a scene is launched or a scene or cue is
//! opened): a ruler in bars and beats, one lane per animated setting with
//! its keyframes, and the playhead. Drag a key to move it in time (and
//! up/down for a number); double-click a lane to add a key; right-click a
//! key to delete it, or a lane to remove it. The header sets looping and
//! length, and adds a lane (for fixtures, the attributes each one really
//! has, for the first 8 selected: the menu says so when more are); a lane
//! added lets go of its setting if it was held by hand, so the animation
//! shows at once (`model/by_hand.rs`).
//!
//! `timeline_editor` is drawn by `scenes_ui::bottom_panel` every frame it
//! is shown, on the window's thread; it edits the timeline in place
//! (`Show::clip_timeline_mut`).

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{ANIMATABLE_FIXTURES, Clip, Show};
use crate::state::Value;
use crate::theme;
use crate::timeline::{LENGTHS, MAX_LENGTH, Timeline};
use crate::widgets::choice_button;

/// Width of the lane name column.
const NAME_WIDTH: f32 = 170.0;
/// Height of one lane.
const LANE_HEIGHT: f32 = 30.0;
/// Height of the ruler.
const RULER_HEIGHT: f32 = 18.0;
/// Half-size of a keyframe diamond.
const KEY_SIZE: f32 = 5.0;
/// Beats per bar.
const BEATS_PER_BAR: f32 = 4.0;
/// Most beats the ruler marks, one line each: the longest timeline. A
/// damaged file's length is put right when the show opens; this bound
/// keeps the ruler a few dozen lines whatever happens.
const RULER_MAX_BEATS: f32 = MAX_LENGTH;

/// The editor for `show.clip`, or a hint when no scene or cue is chosen.
pub fn timeline_editor(ui: &mut Ui, show: &mut Show) {
    let Some(clip) = show.clip else {
        ui.label(
            RichText::new("Choisis une scène ou une cue à gauche pour voir sa timeline.")
                .color(theme::TEXT_MUTED),
        );
        return;
    };
    let title = match clip {
        Clip::Scene(i) => show
            .scenes
            .get(i)
            .map(|s| format!("Timeline de la scène « {} »", s.name)),
        Clip::Cue(i) => show
            .cues
            .get(i)
            .map(|c| format!("Timeline de la cue « {} »", c.name)),
    };
    let Some(title) = title else { return };
    header(ui, show, &title);
    let playhead = show.clip_elapsed_beats();
    let labels: Vec<String> = match show.clip_timeline_mut() {
        Some(t) => t.lanes.iter().map(|l| l.setting).collect::<Vec<_>>(),
        None => return,
    }
    .into_iter()
    .map(|s| show.setting_label(s))
    .collect();
    let Some(timeline) = show.clip_timeline_mut() else {
        return;
    };
    let playhead = playhead.map(|b| timeline.position(b).0);
    if timeline.lanes.is_empty() {
        ui.label(RichText::new("Aucun réglage animé. Sélectionne une surface ou des projecteurs, puis « Animer un réglage ». Une scène sans timeline reste fixe.").small().color(theme::TEXT_FAINT));
    }
    lanes(ui, timeline, &labels, playhead);
}

/// Title, looping, length, and the menu that adds a lane for a setting of
/// what is in focus, with a key at the playhead.
fn header(ui: &mut Ui, show: &mut Show, title: &str) {
    let candidates: Vec<(crate::state::Setting, String)> = show
        .animatable_settings()
        .into_iter()
        .map(|s| (s, show.setting_label(s)))
        .collect();
    let playhead = show.clip_elapsed_beats();
    let left_out = fixtures_left_out(show);
    let current: Vec<Value> = candidates
        .iter()
        .map(|(s, _)| show.current_value(*s))
        .collect();
    let mut animated = None;
    let Some(timeline) = show.clip_timeline_mut() else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(title).strong());
        ui.separator();
        if ui
            .add(choice_button(
                timeline.looped,
                &format!("{}  En boucle", icon::REPEAT),
            ))
            .on_hover_text("En boucle, la scène vit seule ; sinon l'animation se joue une fois")
            .clicked()
        {
            timeline.looped = !timeline.looped;
        }
        for length in LENGTHS {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1 to 8 bars
            let bars = (length / BEATS_PER_BAR) as u32;
            let label = format!("{bars} mes.");
            if ui
                .add(choice_button(
                    (timeline.length_beats - length).abs() < 0.01,
                    &label,
                ))
                .on_hover_text("Longueur, en mesures, calée sur le tempo")
                .clicked()
            {
                timeline.length_beats = length;
            }
        }
        ui.separator();
        let beat = playhead.map_or(0.0, |b| timeline.position(b).0);
        egui::ComboBox::from_id_salt("animate")
            .selected_text(format!("{}  Animer un réglage", icon::PLUS))
            .show_ui(ui, |ui| {
                if candidates.is_empty() {
                    ui.label("Sélectionne d'abord une surface, des projecteurs ou un média.");
                }
                if let Some(note) = &left_out {
                    ui.label(RichText::new(note).small().color(theme::TEXT_FAINT));
                }
                for ((setting, label), value) in candidates.iter().zip(&current) {
                    if ui.selectable_label(false, label).clicked() {
                        add_lane(timeline, *setting, value.clone(), beat);
                        animated = Some(*setting);
                    }
                }
            })
            .response
            .on_hover_text("Crée un couloir pour ce réglage, avec une clé à la tête de lecture");
    });
    // Animated now: held by hand, it would hide the animation.
    if let Some(setting) = animated {
        show.set_held(setting, false);
    }
}

/// The menu's note when more fixtures are selected than it offers
/// (`ANIMATABLE_FIXTURES`); `None` otherwise.
fn fixtures_left_out(show: &Show) -> Option<String> {
    let selected = show.selection.len();
    (show.focus == crate::model::Focus::Fixtures && selected > ANIMATABLE_FIXTURES)
        .then(|| format!("Seuls les {ANIMATABLE_FIXTURES} premiers projecteurs de la sélection sont proposés ({selected} sélectionnés)."))
}

/// Adds a lane holding the current value at the playhead and at the end.
fn add_lane(timeline: &mut Timeline, setting: crate::state::Setting, value: Value, beat: f32) {
    if !timeline.animates(setting) {
        timeline.set_key(setting, 0.0, value.clone());
        timeline.set_key(setting, timeline.length_beats, value.clone());
    }
    timeline.set_key(setting, beat, value);
}

/// The ruler, one lane per animated setting (`labels` names them, in
/// order), and the playhead in beats when the clip is playing.
fn lanes(ui: &mut Ui, timeline: &mut Timeline, labels: &[String], playhead: Option<f32>) {
    let width = ui.available_width();
    let area_width = (width - NAME_WIDTH).max(100.0);
    let (ruler_rect, _) = ui.allocate_exact_size(Vec2::new(width, RULER_HEIGHT), Sense::hover());
    let track_left = ruler_rect.left() + NAME_WIDTH;
    let length = timeline.length_beats.max(1.0);
    let x_of = |beat: f32| track_left + beat / length * area_width;
    draw_ruler(ui, ruler_rect, track_left, length, &x_of);
    let mut remove_lane = None;
    for (index, lane) in timeline.lanes.iter_mut().enumerate() {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, LANE_HEIGHT), Sense::click());
        let track = Rect::from_min_max(
            Pos2::new(track_left, rect.top() + 3.0),
            Pos2::new(rect.right(), rect.bottom() - 3.0),
        );
        let painter = ui.painter();
        painter.rect_filled(track, CornerRadius::same(3), theme::BG_CARD);
        painter.text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            labels.get(index).map_or("", String::as_str),
            theme::small_font(),
            theme::TEXT_MUTED,
        );
        draw_curve(ui, track, lane, length);
        edit_keys(ui, (track, length, index), lane);
        if response.double_clicked()
            && let Some(p) = response.interact_pointer_pos()
            && track.contains(p)
        {
            let beat = (p.x - track.left()) / track.width() * length;
            let value = lane.value_at(beat).unwrap_or(Value::Number(0.5));
            let value = match value {
                Value::Number(_) => Value::Number(value_from_y(track, p.y)),
                other => other,
            };
            lane.keys.push(crate::timeline::Key { beat, value });
            lane.sort();
        }
        response.context_menu(|ui| {
            if ui
                .button(format!("{}  Supprimer ce couloir", icon::TRASH))
                .clicked()
            {
                remove_lane = Some(index);
                ui.close();
            }
        });
    }
    if let Some(index) = remove_lane {
        timeline.lanes.remove(index);
    }
    if let Some(beat) = playhead {
        let x = x_of(beat);
        let top = ruler_rect.top();
        let bottom = ui.min_rect().bottom();
        ui.painter().line_segment(
            [Pos2::new(x, top), Pos2::new(x, bottom)],
            Stroke::new(1.5, theme::ACCENT),
        );
    }
    ui.label(RichText::new("Double-clic dans un couloir : ajouter une clé · Glisser une clé : la déplacer · Clic droit : supprimer").small().color(theme::TEXT_FAINT));
}

/// A line per beat, full height with its number at each bar.
fn draw_ruler(ui: &Ui, rect: Rect, left: f32, length: f32, x_of: &impl Fn(f32) -> f32) {
    let painter = ui.painter();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1 to RULER_MAX_BEATS
    let beats = length.min(RULER_MAX_BEATS) as u32;
    for beat in 0..=beats {
        #[allow(clippy::cast_precision_loss)] // small integer
        let b = beat as f32;
        let x = x_of(b);
        let bar_start = beat % 4 == 0;
        let top = if bar_start {
            rect.top()
        } else {
            rect.center().y
        };
        painter.line_segment(
            [Pos2::new(x, top), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0, theme::BORDER),
        );
        if bar_start && beat < beats {
            painter.text(
                Pos2::new(x + 3.0, rect.top()),
                Align2::LEFT_TOP,
                (beat / 4 + 1).to_string(),
                theme::small_font(),
                theme::TEXT_FAINT,
            );
        }
    }
    painter.text(
        Pos2::new(left - 6.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "mesures",
        theme::small_font(),
        theme::TEXT_FAINT,
    );
}

/// A number lane's curve, or a colour lane's band, sampled 64 times.
fn draw_curve(ui: &Ui, track: Rect, lane: &crate::timeline::Lane, length: f32) {
    let painter = ui.painter_at(track);
    let steps = 64;
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        #[allow(clippy::cast_precision_loss)] // 64 steps
        let beat = i as f32 / steps as f32 * length;
        let x = track.left() + beat / length * track.width();
        match lane.value_at(beat) {
            Some(Value::Number(v)) => points.push(Pos2::new(x, y_from_value(track, v))),
            Some(Value::Color(c)) => {
                #[allow(clippy::cast_precision_loss)] // 64 steps
                let w = track.width() / steps as f32 + 1.0;
                painter.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(x, track.top() + 6.0),
                        Vec2::new(w, track.height() - 12.0),
                    ),
                    CornerRadius::ZERO,
                    c,
                );
            }
            _ => {}
        }
    }
    if points.len() > 1 {
        painter.add(egui::Shape::line(
            points,
            Stroke::new(1.5, theme::dim(theme::ACCENT, 0.8)),
        ));
    }
}

/// Keyframe dragging and deleting for one lane.
fn edit_keys(
    ui: &mut Ui,
    (track, length, lane_index): (Rect, f32, usize),
    lane: &mut crate::timeline::Lane,
) {
    let mut delete = None;
    for (index, key) in lane.keys.iter_mut().enumerate() {
        let x = track.left() + key.beat / length * track.width();
        let y = match key.value {
            Value::Number(v) => y_from_value(track, v),
            _ => track.center().y,
        };
        let center = Pos2::new(x, y);
        let hit = Rect::from_center_size(center, Vec2::splat(KEY_SIZE * 3.0));
        let response = ui.interact(
            hit,
            ui.id().with(("key", lane_index, index)),
            Sense::click_and_drag(),
        );
        if response.dragged()
            && let Some(p) = response.interact_pointer_pos()
        {
            key.beat = ((p.x - track.left()) / track.width() * length).clamp(0.0, length);
            if let Value::Number(_) = key.value {
                key.value = Value::Number(value_from_y(track, p.y));
            }
        }
        let fill = match key.value {
            Value::Color(c) => c,
            _ if response.hovered() || response.dragged() => theme::ACCENT,
            _ => Color32::WHITE,
        };
        ui.painter().add(egui::Shape::convex_polygon(
            diamond(center),
            fill,
            Stroke::new(1.0, theme::BG_CANVAS),
        ));
        let tip = match key.value {
            Value::Number(v) => format!(
                "Mesure {:.2} · {:.0} %",
                key.beat / BEATS_PER_BAR + 1.0,
                v * 100.0
            ),
            _ => format!("Mesure {:.2}", key.beat / BEATS_PER_BAR + 1.0),
        };
        response.on_hover_text(tip).context_menu(|ui| {
            if ui
                .button(format!("{}  Supprimer la clé", icon::TRASH))
                .clicked()
            {
                delete = Some(index);
                ui.close();
            }
        });
    }
    if let Some(index) = delete {
        lane.keys.remove(index);
    }
    lane.sort();
}

/// The corners of a key's diamond around `c`.
fn diamond(c: Pos2) -> Vec<Pos2> {
    vec![
        c + Vec2::new(0.0, -KEY_SIZE),
        c + Vec2::new(KEY_SIZE, 0.0),
        c + Vec2::new(0.0, KEY_SIZE),
        c + Vec2::new(-KEY_SIZE, 0.0),
    ]
}

/// Height in a lane of a 0..1 value, 4 points in from top and bottom.
fn y_from_value(track: Rect, v: f32) -> f32 {
    track.bottom() - 4.0 - v.clamp(0.0, 1.0) * (track.height() - 8.0)
}

/// The 0..1 value at a height in a lane: `y_from_value` the other way.
fn value_from_y(track: Rect, y: f32) -> f32 {
    ((track.bottom() - 4.0 - y) / (track.height() - 8.0)).clamp(0.0, 1.0)
}
