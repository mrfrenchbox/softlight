//! Outputs: the physical displays (LED screen processor, video projector).
//! An output does not choose a media: it broadcasts one rectangular zone of
//! the canvas, with every surface inside it. The zone is placed and resized
//! on the plan; the output picks a resolution and a physical display.
//!
//! The Outputs tab (`output_list`, from `sidebar`) and the plan (`canvas`:
//! frames, corners, drags) use this module every frame, on the window's
//! thread. What an output sends is drawn by `output_view`; its window is
//! opened by `output_window`.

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
/// Smallest zone side, in metres.
const MIN_ZONE: f32 = 0.3;
/// Screen distance, in points, at which an output corner can be grabbed.
const CORNER_HIT: f32 = 8.0;
/// Resolutions offered in the inspector, in pixels (width, height).
pub const RESOLUTIONS: [(u32, u32); 6] = [(1920, 1080), (3840, 2160), (1280, 720), (1920, 1200), (1400, 1050), (1024, 768)];

/// Where an output is sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Destination {
    /// Only shown in the inspector.
    #[default]
    Preview,
    /// A normal window on this screen, to test without a second display.
    Window,
    /// Full screen on a display, by its index in the system's list.
    Monitor(usize),
}

impl Destination {
    /// Name shown to the user (the inspector names displays itself).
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Pattern {
    /// No pattern: the surfaces in the zone.
    Off,
    /// Grid, circle, diagonals and coloured corners.
    Grid,
    /// Full white.
    White,
    /// Eight colour bars.
    Bars,
}

impl Pattern {
    /// Every pattern, in the order offered.
    pub const ALL: [Self; 4] = [Self::Off, Self::Grid, Self::White, Self::Bars];

    /// Name shown to the user.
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
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OutputSettings {
    /// Overall level (0..1), to match projectors of different power.
    pub brightness: f32,
    /// Quarter turns clockwise (0..=3), for a projector hung on its side.
    pub quarter_turns: u8,
    /// Mirrored left to right.
    pub flip_h: bool,
    /// Mirrored top to bottom.
    pub flip_v: bool,
    /// Test pattern shown instead of the content.
    pub pattern: Pattern,
    /// Width of the soft edge on each side, as a part of the width (0..0.5),
    /// where two projectors overlap.
    pub blend_left: f32,
    /// The same, on the right side.
    pub blend_right: f32,
    /// Gamma of the soft edge curve, to match the projector.
    pub blend_gamma: f32,
    /// Delay meant to line this output up with slower ones, in ms. Not
    /// applied yet: only kept and shown in the inspector.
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

/// What an output feeds; only its name and icon change with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OutputKind {
    /// An LED wall, through its processor.
    LedScreen,
    /// A video projector.
    Projector,
}

impl OutputKind {
    /// Name shown to the user.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LedScreen => "Écran LED",
            Self::Projector => "Vidéoprojecteur",
        }
    }

    /// Icon shown in lists and on the plan.
    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Self::LedScreen => icon::MONITOR,
            Self::Projector => icon::PROJECTOR_SCREEN,
        }
    }
}

/// One output: a zone of the plan sent to a display, with its calibration.
/// Shared by every scene, like the geometry.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Output {
    /// Name shown to the user and in the window's title.
    pub name: String,
    /// LED screen or projector.
    pub kind: OutputKind,
    /// Zone of the canvas it broadcasts, in stage metres. Always the same
    /// shape as the output's picture (see `aspect`), so nothing is
    /// squeezed and no black bars are needed.
    pub region: Rect,
    /// Picture size in pixels: the screen's own size when sent to a
    /// display, or the pixel size of an LED wall.
    pub resolution: (u32, u32),
    /// Saved apart, by the screen's name (see `document.rs`): the system's
    /// numbering of screens changes from one computer to another.
    #[serde(skip)]
    pub destination: Destination,
    /// The screen this output was sent to while that screen is unplugged:
    /// the output waits in preview and goes back to it when it returns.
    /// Cleared when the user chooses another destination.
    #[serde(skip)]
    pub awaited_screen: Option<crate::output_window::ScreenId>,
    /// Switched on ("Sortie active"): only then is it sent to its screen.
    pub enabled: bool,
    /// Fixed in place on the plan.
    pub locked: bool,
    /// Calibration: turns, flips, soft edges, level, test pattern.
    pub settings: OutputSettings,
}

impl Output {
    /// A new output whose zone keeps `region`'s centre and width, and takes
    /// the height that matches `resolution`.
    #[must_use]
    pub fn new(name: &str, kind: OutputKind, region: Rect, resolution: (u32, u32)) -> Self {
        let mut output = Self {
            name: name.to_owned(),
            kind,
            region,
            resolution,
            destination: Destination::Preview,
            awaited_screen: None,
            enabled: true,
            locked: false,
            settings: OutputSettings::default(),
        };
        output.fit_region_to_aspect();
        output
    }

    /// Width / height of the picture as it lies on the canvas (a projector
    /// hung on its side turns it).
    #[must_use]
    pub fn aspect(&self) -> f32 {
        let aspect = self.screen_aspect();
        if self.settings.quarter_turns % 2 == 1 { 1.0 / aspect } else { aspect }
    }

    /// Width / height of the screen itself, before any turning.
    #[must_use]
    pub fn screen_aspect(&self) -> f32 {
        let (w, h) = self.resolution;
        #[allow(clippy::cast_precision_loss)] // screen sizes
        let aspect = w.max(1) as f32 / h.max(1) as f32;
        aspect
    }

    /// Gives the zone the output's shape, keeping its width and centre.
    pub fn fit_region_to_aspect(&mut self) {
        let size = Vec2::new(self.region.width(), self.region.width() / self.aspect());
        self.region = Rect::from_center_size(self.region.center(), size);
    }

    /// Changes the picture size and reshapes the zone to match.
    pub fn set_resolution(&mut self, resolution: (u32, u32)) {
        self.resolution = (resolution.0.max(1), resolution.1.max(1));
        self.fit_region_to_aspect();
    }
}

/// How many outputs would be on a screen (or a test window) when the
/// video is on: enabled, and given a destination other than preview.
#[must_use]
pub fn outputs_on_screens(show: &Show) -> usize {
    show.outputs.iter().filter(|o| o.enabled && o.destination != Destination::Preview).count()
}

/// Demo outputs: the LED wall over the central surface (its own pixel
/// size), two 4:3 projectors on the side walls.
#[must_use]
pub fn demo() -> Vec<Output> {
    vec![
        Output::new("Écran LED scène", OutputKind::LedScreen, Rect::from_min_size(Pos2::new(5.4, 0.6), Vec2::new(9.2, 3.2)), (2304, 800)),
        Output::new("VP jardin", OutputKind::Projector, Rect::from_min_size(Pos2::new(0.25, 0.35), Vec2::new(5.0, 3.75)), (1400, 1050)),
        Output::new("VP cour", OutputKind::Projector, Rect::from_min_size(Pos2::new(14.9, 0.4), Vec2::new(4.8, 3.6)), (1400, 1050)),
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
        painter.extend(egui::Shape::dashed_line(pair, stroke, 6.0, 4.0));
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

/// Moves one corner of an output zone, keeping the opposite corner fixed
/// and the zone's shape (it always matches the output's picture).
pub fn drag_corner(output: &mut Output, corner: usize, to: Pos2) {
    let r = output.region;
    let opposite = [r.right_bottom(), r.left_bottom(), r.left_top(), r.right_top()][corner % 4];
    let aspect = output.aspect();
    let pull = to - opposite;
    let width = pull.x.abs().max(pull.y.abs() * aspect);
    let size = Vec2::new(width, width / aspect);
    if size.x < MIN_ZONE || size.y < MIN_ZONE {
        return;
    }
    let corner_at = opposite + Vec2::new(size.x.copysign(pull.x), size.y.copysign(pull.y));
    output.region = Rect::from_two_pos(opposite, corner_at);
}
/// Sorties tab.
pub fn output_list(ui: &mut Ui, show: &mut Show) {
    section_header(ui, "Sorties", Some(show.outputs.len()));
    ui.label(RichText::new("Une sortie diffuse une zone du plan. Elle montre les surfaces qui s'y trouvent ; le média se choisit sur les surfaces.").small().color(theme::TEXT_FAINT));
    if !show.video_on && outputs_on_screens(show) > 0 {
        ui.label(RichText::new(format!("{}  Vidéo arrêtée : les sorties attendent le bouton « Vidéo » en haut pour s'afficher sur leurs écrans.", icon::PAUSE)).small().color(theme::WARN));
    }
    let video_on = show.video_on;
    let focus = show.focus;
    let mut chosen = None;
    for (index, output) in show.outputs.iter_mut().enumerate() {
        if output_row(ui, output, focus == Focus::Output(index), video_on) {
            chosen = Some(index);
        }
    }
    if let Some(index) = chosen {
        show.focus = Focus::Output(index);
    }
    let editable = show.layout_editable();
    ui.add_enabled_ui(editable, |ui| ui.horizontal(|ui| {
        if ui.button(format!("{}  Écran LED", icon::PLUS)).clicked() {
            add_output(show, OutputKind::LedScreen);
        }
        if ui
            .button(format!("{}  Vidéoprojecteur", icon::PLUS))
            .clicked()
        {
            add_output(show, OutputKind::Projector);
        }
    }));
}

/// One output of the list: its name (a click chooses it, returned), its
/// screen (highlighted while shown there), its switch and padlock.
fn output_row(ui: &mut Ui, o: &mut Output, selected: bool, video_on: bool) -> bool {
    ui.horizontal(|ui| {
        let text = RichText::new(format!("{}  {}", o.kind.icon(), o.name)).color(if selected { theme::ACCENT } else { theme::TEXT });
        let clicked = ui.add(egui::Button::selectable(selected, text)).clicked();
        let sending = video_on && o.enabled && o.destination != Destination::Preview;
        ui.label(RichText::new(o.destination.label()).small().color(if sending { FRAME } else { theme::TEXT_FAINT }));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let glyph = if o.enabled { icon::TOGGLE_RIGHT } else { icon::TOGGLE_LEFT };
            if icon_button(ui, glyph, "Activer / couper la sortie", o.enabled).clicked() {
                o.enabled = !o.enabled;
            }
            crate::widgets::lock_button(ui, &mut o.locked);
        });
        clicked
    })
    .inner
}

/// A new output of `kind`, its zone in the middle of the plan's view
/// (`Show::new_item_center`), 5.3 m wide whatever the stage; selected.
fn add_output(show: &mut Show, kind: OutputKind) {
    let number = show.outputs.len() + 1;
    let region = Rect::from_center_size(show.new_item_center(), Vec2::new(5.3, 3.0));
    show.outputs.push(Output::new(&format!("{} {number}", kind.label()), kind, region, (1920, 1080)));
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

    fn wide() -> Output {
        Output::new("A", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 4.0)), (1600, 900))
    }

    #[test]
    fn only_enabled_outputs_given_a_screen_count_as_shown() {
        let mut show = crate::model::Show::demo(std::path::Path::new("x"), std::path::Path::new("x"));
        assert_eq!(outputs_on_screens(&show), 0, "the demo starts in preview");
        show.outputs[0].destination = Destination::Monitor(1);
        show.outputs[1].destination = Destination::Window;
        show.outputs[1].enabled = false;
        assert_eq!(outputs_on_screens(&show), 1);
        assert!(!show.video_on, "nothing goes to a screen before the Vidéo button");
    }

    #[test]
    fn a_new_output_lands_in_the_middle_of_the_view() {
        let mut show = crate::model::Show::empty(std::path::Path::new("x"));
        show.stage = crate::model::Stage::new(40.0, 20.0);
        add_output(&mut show, OutputKind::Projector);
        assert!(show.outputs[0].region.center().distance(Pos2::new(20.0, 10.0)) < 1e-4, "no view yet: the stage's middle");
        show.aids.view_center = Some(Pos2::new(-12.0, 33.0));
        add_output(&mut show, OutputKind::LedScreen);
        assert!(show.outputs[1].region.center().distance(Pos2::new(-12.0, 33.0)) < 1e-4);
        assert!((show.outputs[1].region.width() - 5.3).abs() < 1e-4);
        assert_eq!(show.focus, Focus::Output(1));
    }

    #[test]
    fn a_new_zone_takes_the_shape_of_the_picture() {
        let o = wide();
        assert!((o.region.height() - 9.0).abs() < 1e-4);
        assert_eq!(o.region.center(), Pos2::new(8.0, 2.0));
    }

    #[test]
    fn dragging_a_corner_keeps_the_opposite_one_and_the_shape() {
        let mut o = wide();
        let fixed = o.region.left_top();
        drag_corner(&mut o, 2, fixed + Vec2::new(32.0, 3.0));
        assert_eq!(o.region.left_top(), fixed);
        assert!((o.region.width() - 32.0).abs() < 1e-4);
        assert!((o.aspect() - o.region.width() / o.region.height()).abs() < 1e-4);
    }

    #[test]
    fn a_zone_cannot_collapse() {
        let mut o = wide();
        let fixed = o.region.left_top();
        drag_corner(&mut o, 2, fixed + Vec2::new(0.1, 0.1));
        assert!((o.region.width() - 16.0).abs() < 1e-4);
    }

    #[test]
    fn turning_the_projector_reshapes_the_zone() {
        let mut o = wide();
        o.settings.quarter_turns = 1;
        o.fit_region_to_aspect();
        assert!((o.region.height() - 16.0 * 16.0 / 9.0).abs() < 1e-3);
        o.set_resolution((1000, 1000));
        assert!((o.region.height() - 16.0).abs() < 1e-3);
    }
}