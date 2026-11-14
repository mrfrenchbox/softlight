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
/// Resolutions offered.
pub const RESOLUTIONS: [(u32, u32); 4] = [(1920, 1080), (3840, 2160), (1280, 720), (1920, 1200)];

/// Where an output is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Destination {
    /// Only shown in the inspector.
    Preview,
    /// A normal window on this screen, to test without a second display.
    Window,
    /// Full screen on a display, by its index in the system's list.
    Monitor(usize),
}

impl Destination {
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Preview => "Aperçu seulement".to_owned(),
            Self::Window => "Fenêtre de test".to_owned(),
            Self::Monitor(i) => format!("Écran {}", i + 1),
        }
    }
}

/// Test pattern shown instead of the content, to align projectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    Off,
    Grid,
    White,
    Bars,
}

impl Pattern {
    pub const ALL: [Self; 4] = [Self::Off, Self::Grid, Self::White, Self::Bars];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Contenu",
            Self::Grid => "Grille",
            Self::White => "Blanc",
            Self::Bars => "Couleurs",
        }
    }
}

/// Calibration of one output, shared by every scene like the geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputSettings {
    /// Overall level (0..1), to match projectors of different power.
    pub brightness: f32,
    /// Quarter turns clockwise (0..=3), for a projector hung on its side.
    pub quarter_turns: u8,
    pub flip_h: bool,
    pub flip_v: bool,
    pub pattern: Pattern,
    /// Width of the soft edge on each side, as a part of the width (0..0.5),
    /// where two projectors overlap.
    pub blend_left: f32,
    pub blend_right: f32,
    /// Gamma of the soft edge curve, to match the projector.
    pub blend_gamma: f32,
    /// Delay added to this output to line it up with others, in ms.
    pub latency_ms: u32,
}

impl Default for OutputSettings {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            quarter_turns: 0,
            flip_h: false,
            flip_v: false,
            pattern: Pattern::Off,
            blend_left: 0.0,
            blend_right: 0.0,
            blend_gamma: 2.2,
            latency_ms: 0,
        }
    }
}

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
    pub destination: Destination,
    pub enabled: bool,
    pub settings: OutputSettings,
}

impl Output {
    #[must_use]
    pub fn new(name: &str, kind: OutputKind, region: Rect) -> Self {
        Self {
            name: name.to_owned(),
            kind,
            region,
            resolution: 0,
            destination: Destination::Preview,
            enabled: true,
            settings: OutputSettings::default(),
        }
    }

    /// Width / height of the chosen resolution.
    #[must_use]
    pub fn aspect(&self) -> f32 {
        let (w, h) = RESOLUTIONS.get(self.resolution).copied().unwrap_or((16, 9));
        #[allow(clippy::cast_precision_loss)] // screen sizes
        let aspect = w as f32 / h.max(1) as f32;
        if self.settings.quarter_turns % 2 == 1 { 1.0 / aspect } else { aspect }
    }

    /// Makes the zone the same shape as the output, keeping its width.
    pub fn fit_region_to_aspect(&mut self) {
        let height = self.region.width() / self.aspect();
        self.region = Rect::from_min_size(self.region.min, Vec2::new(self.region.width(), height));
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
        ),
        Output::new(
            "VP jardin",
            OutputKind::Projector,
            Rect::from_min_max(Pos2::new(0.3, 0.3), Pos2::new(5.2, 4.4)),
        ),
        Output::new(
            "VP cour",
            OutputKind::Projector,
            Rect::from_min_max(Pos2::new(14.8, 0.2), Pos2::new(19.8, 4.3)),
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
            let sending = o.enabled && o.destination != Destination::Preview;
            ui.label(
                RichText::new(o.destination.label())
                    .small()
                    .color(if sending { FRAME } else { theme::TEXT_FAINT }),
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
        );
        drag_corner(&mut o, 2, Pos2::new(0.1, 0.1));
        assert_eq!(o.region.width(), 4.0);
    }

    #[test]
    fn fitting_the_zone_follows_resolution_and_rotation() {
        let mut o = Output::new("A", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 4.0)));
        o.fit_region_to_aspect();
        assert!((o.region.height() - 9.0).abs() < 1e-4);
        o.settings.quarter_turns = 1;
        o.fit_region_to_aspect();
        assert!((o.region.height() - 16.0 * 16.0 / 9.0).abs() < 1e-3);
    }
}
