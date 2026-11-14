//! The scene grid, Resolume-style: one row per track, one column per
//! scene. Click a cell to launch that look on its track, click it again to
//! stop, click a column header to launch the whole scene. Double-click or
//! right-click a cell to edit its look. Drop a picture on a cell to set
//! its image, drop an effect to add it to its stack.

use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::layers::Layers;
use crate::model::{FADE_SECONDS, Focus, Look, Show};
use crate::sidebar::MediaDrag;
use crate::theme;
use crate::widgets::icon_button;

/// Width of the track header column.
const HEADER_WIDTH: f32 = 168.0;
/// Height of a cell; large enough to hit without looking.
const CELL_HEIGHT: f32 = 54.0;
/// Gap between cells.
const GAP: f32 = 6.0;
/// Width of the colour strip on the left of a colour look.
const STRIP: f32 = 4.0;
/// Thumbnail drawn in a picture look.
const THUMB: Vec2 = Vec2::new(64.0, 36.0);

pub fn grid(ui: &mut Ui, show: &mut Show, layers: &Layers) {
    let now = ui.input(|i| i.time);
    let scenes = show.scenes.len();
    #[allow(clippy::cast_precision_loss)] // a handful of scenes
    let cell_width =
        ((ui.available_width() - HEADER_WIDTH - GAP * scenes as f32) / scenes as f32).max(110.0);
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        scene_headers(ui, show, cell_width, now);
        for track in 0..show.tracks.len() {
            ui.horizontal(|ui| {
                track_header(ui, show, track);
                for scene in 0..scenes {
                    cell(ui, show, (track, scene), cell_width, (now, layers));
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
            if ui
                .add(button)
                .on_hover_text(format!("Lancer toute la scène (touche {})", scene + 1))
                .clicked()
            {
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

fn cell(
    ui: &mut Ui,
    show: &mut Show,
    (track, scene): (usize, usize),
    width: f32,
    (now, layers): (f64, &Layers),
) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, CELL_HEIGHT), Sense::click());
    let active = show.tracks[track].active == Some(scene);
    let editing = show.focus == Focus::Look(track, scene);
    let hovering_drop = response.dnd_hover_payload::<MediaDrag>().is_some();
    match show.look(track, scene) {
        Some(look) => {
            draw_look(
                ui,
                rect,
                look,
                layers,
                (active, response.hovered() || hovering_drop, editing),
            );
            if active {
                #[allow(clippy::cast_possible_truncation)] // a 0..1 fade fraction
                let progress =
                    ((now - show.tracks[track].launched_at) as f32 / FADE_SECONDS).clamp(0.0, 1.0);
                draw_fade(ui, rect, progress);
            }
        }
        None => draw_empty(ui, rect, response.hovered(), hovering_drop),
    }
    if let Some(drop) = response.dnd_release_payload::<MediaDrag>() {
        if show.is_effect(drop.0) {
            show.add_effect(track, scene, drop.0);
        } else {
            show.set_cell_media(track, scene, drop.0);
        }
        show.focus = Focus::Look(track, scene);
    }
    let tip = if active {
        "Clic : arrêter · Double-clic : modifier"
    } else {
        "Clic : lancer · Double-clic : modifier"
    };
    let response = response.on_hover_text(tip);
    if response.double_clicked() {
        show.focus = Focus::Look(track, scene);
    } else if response.clicked() {
        show.launch(track, scene, now);
    }
    response.context_menu(|ui| cell_menu(ui, show, (track, scene), now));
}

fn cell_menu(ui: &mut Ui, show: &mut Show, (track, scene): (usize, usize), now: f64) {
    if ui
        .button(format!("{}  Modifier le look", icon::PENCIL_SIMPLE))
        .clicked()
    {
        show.focus = Focus::Look(track, scene);
        ui.close();
    }
    if ui.button(format!("{}  Lancer", icon::PLAY)).clicked() {
        show.launch(track, scene, now);
        ui.close();
    }
    if ui
        .button(RichText::new(format!("{}  Vider la case", icon::TRASH)).color(theme::DANGER))
        .clicked()
    {
        if let Some(cell) = show
            .tracks
            .get_mut(track)
            .and_then(|t| t.cells.get_mut(scene))
        {
            *cell = None;
        }
        if show.tracks[track].active == Some(scene) {
            show.tracks[track].active = None;
        }
        ui.close();
    }
}

fn draw_look(
    ui: &Ui,
    rect: Rect,
    look: &Look,
    layers: &Layers,
    (active, hovered, editing): (bool, bool, bool),
) {
    let painter = ui.painter();
    let fill = if hovered {
        theme::BG_HOVER
    } else {
        theme::BG_CARD
    };
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
    let text_left = match look.media.and_then(|m| layers.thumbnail(m)) {
        Some(texture) => {
            let thumb = Rect::from_min_size(rect.left_top() + Vec2::splat(9.0), THUMB);
            let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            painter.image(texture, thumb, uv, Color32::WHITE);
            thumb.right() + 8.0
        }
        None => {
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
            rect.left() + STRIP + 8.0
        }
    };
    let text_pos = egui::pos2(text_left, rect.top() + 9.0);
    painter.text(
        text_pos,
        Align2::LEFT_TOP,
        &look.name,
        theme::body_font(),
        theme::TEXT,
    );
    painter.text(
        text_pos + Vec2::new(0.0, 19.0),
        Align2::LEFT_TOP,
        detail(look),
        theme::small_font(),
        theme::TEXT_FAINT,
    );
    let stroke = if active {
        Some(Stroke::new(2.0, theme::ACCENT))
    } else if editing {
        Some(Stroke::new(1.0, theme::TEXT_MUTED))
    } else {
        None
    };
    if let Some(stroke) = stroke {
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme::RADIUS),
            stroke,
            StrokeKind::Inside,
        );
    }
}

fn detail(look: &Look) -> String {
    match (
        look.media.is_some(),
        look.effects.len(),
        look.follows_video,
        look.moving,
    ) {
        (true, 0, ..) => format!("{} image", icon::IMAGE),
        (true, n, ..) => format!("{} image + {n} effet(s)", icon::MAGIC_WAND),
        (false, _, true, _) => format!("{} suit l'écran", icon::FILM_STRIP),
        (false, _, false, true) => format!("{} mouvement", icon::ARROWS_CLOCKWISE),
        (false, _, false, false) => format!("{} couleur", icon::PALETTE),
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

fn draw_empty(ui: &Ui, rect: Rect, hovered: bool, hovering_drop: bool) {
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
    if hovered || hovering_drop {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            icon::PLUS,
            egui::FontId::proportional(16.0),
            theme::TEXT_FAINT,
        );
    }
}
