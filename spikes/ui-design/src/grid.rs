//! The scene grid, Resolume-style: one row per track, one column per
//! scene. Click a cell to launch that look on its track, click it again to
//! stop, click a column header to launch the whole scene. Cells are large
//! targets for live use; a thin bar shows the fade in progress.

use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{FADE_SECONDS, Look, Show, hue_color};
use crate::sidebar::MediaDrag;
use crate::theme;
use crate::widgets::icon_button;

/// Width of the track header column.
const HEADER_WIDTH: f32 = 168.0;
/// Height of a cell; large enough to hit without looking.
const CELL_HEIGHT: f32 = 50.0;
/// Gap between cells.
const GAP: f32 = 6.0;
/// Width of the colour strip on the left of a cell.
const STRIP: f32 = 4.0;

pub fn grid(ui: &mut Ui, show: &mut Show) {
    let now = ui.input(|i| i.time);
    let scenes = show.scenes.len();
    #[allow(clippy::cast_precision_loss)] // a handful of scenes
    let cell_width =
        ((ui.available_width() - HEADER_WIDTH - GAP * scenes as f32) / scenes as f32).max(90.0);
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        scene_headers(ui, show, cell_width, now);
        for track in 0..show.tracks.len() {
            ui.horizontal(|ui| {
                track_header(ui, show, track);
                for scene in 0..scenes {
                    cell(ui, show, (track, scene), cell_width, now);
                }
            });
        }
    });
}

fn scene_headers(ui: &mut Ui, show: &mut Show, cell_width: f32, now: f64) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [HEADER_WIDTH, 24.0],
            egui::Label::new(RichText::new("Pistes").small().color(theme::TEXT_FAINT)),
        );
        for scene in 0..show.scenes.len() {
            let label = RichText::new(format!("{}  {}", scene + 1, show.scenes[scene]))
                .color(theme::TEXT_MUTED);
            let button = egui::Button::new(label)
                .min_size(Vec2::new(cell_width, 24.0))
                .fill(Color32::TRANSPARENT);
            let tip = format!("Lancer toute la scène (touche {})", scene + 1);
            if ui.add(button).on_hover_text(tip).clicked() {
                show.launch_scene(scene, now);
            }
        }
    });
}

fn track_header(ui: &mut Ui, show: &mut Show, track: usize) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(HEADER_WIDTH, CELL_HEIGHT), Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(4.0))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let t = &mut show.tracks[track];
    child.horizontal(|ui| {
        ui.label(RichText::new(&t.name).color(theme::TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, icon::STOP, "Arrêter la piste", t.active.is_some()).clicked() {
                t.active = None;
            }
        });
    });
    child.horizontal(|ui| {
        level_bar(ui, &mut t.level, HEADER_WIDTH - 56.0)
            .on_hover_text("Niveau de la piste : glisser");
        ui.label(
            RichText::new(format!("{:.0} %", t.level * 100.0))
                .small()
                .color(theme::TEXT_FAINT),
        );
    });
}

/// A thin draggable level bar: lighter than a slider in a dense header.
fn level_bar(ui: &mut Ui, value: &mut f32, width: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 14.0), Sense::click_and_drag());
    if let Some(pointer) = response.interact_pointer_pos() {
        *value = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    }
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 4.0));
    let filled = Rect::from_min_size(track.min, Vec2::new(track.width() * *value, track.height()));
    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(2), theme::BORDER);
    let fill = if response.hovered() || response.dragged() {
        theme::ACCENT
    } else {
        theme::dim(theme::ACCENT, 0.7)
    };
    painter.rect_filled(filled, CornerRadius::same(2), fill);
    response
}

fn cell(ui: &mut Ui, show: &mut Show, (track, scene): (usize, usize), width: f32, now: f64) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, CELL_HEIGHT), Sense::click());
    let t = &show.tracks[track];
    let active = t.active == Some(scene);
    match t.cells.get(scene).and_then(Option::as_ref) {
        Some(look) => {
            draw_look(ui, rect, look, active, response.hovered());
            if active {
                #[allow(clippy::cast_possible_truncation)] // a 0..1 fade fraction
                let progress = ((now - t.launched_at) as f32 / FADE_SECONDS).clamp(0.0, 1.0);
                draw_fade(ui, rect, progress);
            }
            let tip = if active {
                "Clic : arrêter ce look"
            } else {
                "Clic : lancer ce look sur la piste"
            };
            if response.on_hover_text(tip).clicked() {
                show.launch(track, scene, now);
            }
        }
        None => empty_cell(ui, show, (track, scene), rect, &response),
    }
}

fn draw_look(ui: &Ui, rect: Rect, look: &Look, active: bool, hovered: bool) {
    let painter = ui.painter();
    let fill = if hovered {
        theme::BG_HOVER
    } else {
        theme::BG_CARD
    };
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
    let strip = Rect::from_min_size(rect.min, Vec2::new(STRIP, rect.height()));
    painter.rect_filled(
        strip,
        CornerRadius {
            nw: theme::RADIUS,
            sw: theme::RADIUS,
            ne: 0,
            se: 0,
        },
        look.color,
    );
    let text_pos = rect.left_top() + Vec2::new(STRIP + 8.0, 8.0);
    painter.text(
        text_pos,
        Align2::LEFT_TOP,
        &look.name,
        theme::body_font(),
        theme::TEXT,
    );
    let detail = match (look.follows_video, look.moving) {
        (true, _) => format!("{} vidéo", icon::FILM_STRIP),
        (false, true) => format!("{} mouvement", icon::ARROWS_CLOCKWISE),
        (false, false) => format!("{} couleur", icon::PALETTE),
    };
    painter.text(
        text_pos + Vec2::new(0.0, 18.0),
        Align2::LEFT_TOP,
        detail,
        theme::small_font(),
        theme::TEXT_FAINT,
    );
    if active {
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme::RADIUS),
            Stroke::new(2.0, theme::ACCENT),
            StrokeKind::Inside,
        );
    }
}

fn draw_fade(ui: &Ui, rect: Rect, progress: f32) {
    let bar = Rect::from_min_size(
        rect.left_bottom() - Vec2::new(-STRIP, 4.0),
        Vec2::new((rect.width() - STRIP) * progress, 3.0),
    );
    ui.painter()
        .rect_filled(bar, CornerRadius::same(1), theme::ACCENT);
}

fn empty_cell(
    ui: &Ui,
    show: &mut Show,
    (track, scene): (usize, usize),
    rect: Rect,
    response: &egui::Response,
) {
    let hovering_drop = response.dnd_hover_payload::<MediaDrag>().is_some();
    let stroke = if hovering_drop {
        Stroke::new(1.5, theme::ACCENT)
    } else {
        Stroke::new(1.0, theme::BORDER)
    };
    ui.painter().rect_stroke(
        rect.shrink(1.0),
        CornerRadius::same(theme::RADIUS),
        stroke,
        StrokeKind::Inside,
    );
    if response.hovered() || hovering_drop {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            icon::PLUS,
            egui::FontId::proportional(16.0),
            theme::TEXT_FAINT,
        );
    }
    if let Some(drop) = response.dnd_release_payload::<MediaDrag>()
        && let Some(media) = show.media.get(drop.0)
    {
        let look = Look {
            name: media.name.trim_end_matches(".mov").to_owned(),
            color: hue_color(media.hue, 1.0),
            intensity: 1.0,
            follows_video: true,
            moving: false,
        };
        if let Some(slot) = show.tracks[track].cells.get_mut(scene) {
            *slot = Some(look);
        }
    }
}
