//! Outputs: the physical displays (LED screen processor, video projector).
//! An output does not choose a media: it broadcasts one rectangular zone of
//! the canvas, with every surface inside it. The zone is placed and resized
//! on the plan; the output picks a resolution and a physical display.

use egui::{
    Align2, Color32, CornerRadius, Painter, Pos2, Rect, RichText, Stroke, StrokeKind, Ui, Vec2,
};
use egui_phosphor::regular as icon;

use crate::canvas_draw::Transform;
use crate::model::{Focus, Show};
use crate::theme;
use crate::widgets::{icon_button, section_header};

/// Colour of output frames on the plan, distinct from surfaces and selection.
pub const FRAME: Color32 = Color32::from_rgb(0x4C, 0xB4, 0xE6);
/// Screen distance at which an output corner can be grabbed.
const CORNER_HIT: f32 = 8.0;
/// Physical displays offered (simulated in the mock-up).
pub const DISPLAYS: [&str; 4] = [
    "Aucun (aperçu seulement)",
    "Écran 2 · HDMI",
    "Écran 3 · DisplayPort",
    "Écran 4 · USB-C",
];
/// Resolutions offered.
pub const RESOLUTIONS: [(u32, u32); 4] = [(1920, 1080), (3840, 2160), (1280, 720), (1920, 1200)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    LedScreen,
    Projector,
}

impl OutputKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LedScreen => "Écran LED",
            Self::Projector => "Vidéoprojecteur",
        }
    }

    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Self::LedScreen => icon::MONITOR,
            Self::Projector => icon::PROJECTOR_SCREEN,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Output {
    pub name: String,
    pub kind: OutputKind,
    /// Zone of the canvas it broadcasts, in stage metres.
    pub region: Rect,
    pub resolution: usize,
    pub display: usize,
    pub enabled: bool,
}

impl Output {
    #[must_use]
    pub fn new(name: &str, kind: OutputKind, region: Rect, display: usize) -> Self {
        Self {
            name: name.to_owned(),
            kind,
            region,
            resolution: 0,
            display,
            enabled: true,
        }
    }
}

/// Demo outputs: the LED screen over the central surface, two projectors.
#[must_use]
pub fn demo() -> Vec<Output> {
    vec![
        Output::new(
            "Écran LED scène",
            OutputKind::LedScreen,
            Rect::from_min_max(Pos2::new(5.4, 0.6), Pos2::new(14.6, 3.8)),
            1,
        ),
        Output::new(
            "VP jardin",
            OutputKind::Projector,
            Rect::from_min_max(Pos2::new(0.3, 0.3), Pos2::new(5.2, 4.4)),
            2,
        ),
        Output::new(
            "VP cour",
            OutputKind::Projector,
            Rect::from_min_max(Pos2::new(14.8, 0.2), Pos2::new(19.8, 4.3)),
            3,
        ),
    ]
}

/// Draws output frames over the plan, labelled, the selected one with handles.
pub fn draw_frames(painter: &Painter, show: &Show, t: Transform) {
    for (index, output) in show.outputs.iter().enumerate() {
        let rect = Rect::from_min_max(
            t.to_screen(output.region.min),
            t.to_screen(output.region.max),
        );
        let selected = show.focus == Focus::Output(index);
        let stroke = Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if output.enabled {
                FRAME
            } else {
                theme::TEXT_FAINT
            },
        );
        dashed_rect(painter, rect, stroke);
        let label = format!("{}  {}", output.kind.icon(), output.name);
        painter.text(
            rect.left_top() + Vec2::new(4.0, -3.0),
            Align2::LEFT_BOTTOM,
            label,
            theme::small_font(),
            stroke.color,
        );
        if selected {
            for corner in [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
            ] {
                painter.rect_filled(
                    Rect::from_center_size(corner, Vec2::splat(8.0)),
                    CornerRadius::same(1),
                    FRAME,
                );
            }
        }
    }
}

fn dashed_rect(painter: &Painter, rect: Rect, stroke: Stroke) {
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    for pair in corners.windows(2) {
        painter.extend(egui::Shape::dashed_line(
            &[pair[0], pair[1]],
            stroke,
            6.0,
            4.0,
        ));
    }
}

/// Corner of the selected output under the pointer (0..4, clockwise from top-left).
#[must_use]
pub fn corner_at(output: &Output, t: Transform, pointer: Pos2) -> Option<usize> {
    let r = output.region;
    [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ]
    .iter()
    .position(|c| t.to_screen(*c).distance(pointer) <= CORNER_HIT)
}

/// Output whose frame edge is under the pointer.
#[must_use]
pub fn frame_at(show: &Show, t: Transform, pointer: Pos2) -> Option<usize> {
    show.outputs.iter().position(|o| {
        let rect = Rect::from_min_max(t.to_screen(o.region.min), t.to_screen(o.region.max));

        rect.expand(5.0).contains(pointer) && !rect.shrink(5.0).contains(pointer)
    })
}

/// Moves one corner of an output zone, keeping the opposite corner fixed.
pub fn drag_corner(output: &mut Output, corner: usize, to: Pos2) {
    let r = output.region;
    let opposite = [
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
        r.right_top(),
    ][corner % 4];
    let zone = Rect::from_two_pos(opposite, to);
    if zone.width() > 0.3 && zone.height() > 0.3 {
        output.region = zone;
    }
}

/// Sorties tab.
pub fn output_list(ui: &mut Ui, show: &mut Show) {
    section_header(ui, "Sorties", Some(show.outputs.len()));
    ui.label(RichText::new("Une sortie diffuse une zone du plan. Elle montre les surfaces qui s'y trouvent ; le média se choisit sur les surfaces.").small().color(theme::TEXT_FAINT));
    for index in 0..show.outputs.len() {
        let selected = show.focus == Focus::Output(index);
        let o = &mut show.outputs[index];
        ui.horizontal(|ui| {
            let text = RichText::new(format!("{}  {}", o.kind.icon(), o.name)).color(if selected {
                theme::ACCENT
            } else {
                theme::TEXT
            });
            let clicked = ui.add(egui::Button::selectable(selected, text)).clicked();
            ui.label(
                RichText::new(DISPLAYS.get(o.display).copied().unwrap_or(""))
                    .small()
                    .color(theme::TEXT_FAINT),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let glyph = if o.enabled {
                    icon::TOGGLE_RIGHT
                } else {
                    icon::TOGGLE_LEFT
                };
                if icon_button(ui, glyph, "Activer / couper la sortie", o.enabled).clicked() {
                    o.enabled = !o.enabled;
                }
            });
            if clicked {
                show.focus = Focus::Output(index);
            }
        });
    }
    ui.horizontal(|ui| {
        if ui.button(format!("{}  Écran LED", icon::PLUS)).clicked() {
            add_output(show, OutputKind::LedScreen);
        }
        if ui
            .button(format!("{}  Vidéoprojecteur", icon::PLUS))
            .clicked()
        {
            add_output(show, OutputKind::Projector);
        }
    });
}

fn add_output(show: &mut Show, kind: OutputKind) {
    let number = show.outputs.len() + 1;
    let region = Rect::from_center_size(Pos2::new(10.0, 6.0), Vec2::new(5.3, 3.0));
    show.outputs.push(Output::new(
        &format!("{} {number}", kind.label()),
        kind,
        region,
        0,
    ));
    show.focus = Focus::Output(show.outputs.len() - 1);
}

/// Outline of a zone, for the inspector preview.
pub fn preview_frame(painter: &Painter, rect: Rect) {
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, theme::BORDER),
        StrokeKind::Outside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_a_corner_keeps_the_opposite_one() {
        let mut o = Output::new(
            "A",
            OutputKind::Projector,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(4.0, 2.0)),
            0,
        );
        drag_corner(&mut o, 2, Pos2::new(6.0, 3.0));
        assert_eq!(
            o.region,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(6.0, 3.0))
        );
    }

    #[test]
    fn a_zone_cannot_collapse() {
        let mut o = Output::new(
            "A",
            OutputKind::Projector,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(4.0, 2.0)),
            0,
        );
        drag_corner(&mut o, 2, Pos2::new(0.1, 0.1));
        assert_eq!(o.region.width(), 4.0);
    }
}
