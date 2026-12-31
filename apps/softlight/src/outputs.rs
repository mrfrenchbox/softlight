//! Outputs: the physical displays (LED screen processor, video projector).
//! An output does not choose a media: it broadcasts one rectangular zone of
//! the canvas, with every surface inside it. The zone is placed and resized
//! on the plan; the output picks a resolution and a physical display.
//!
//! The Outputs tab (`output_list`, from `sidebar`) and the plan (`canvas`:
//! frames, corners, drags) use this module every frame, on the window's
//! thread. What an output sends is drawn by `output_view`; its window is
//! opened by `output_window`. Its calibration is in `calibration`, an LED
//! wall's cabinets and placement in `led_wall`, deleting, duplicating and
//! changing the type in `ops`.

mod calibration;
mod laser_box;
mod led_wall;
pub mod ops;

use std::collections::BTreeSet;

use egui::{
    Align2, Color32, CornerRadius, Painter, Pos2, Rect, RichText, Stroke, StrokeKind, Ui, Vec2,
};
use egui_phosphor::regular as icon;

pub use calibration::{CURVES, Edges, GAMMAS, Keystone, MAX_BLACK_LEVEL, MAX_EDGE, OutputSettings, Side, ramp_stops, sent_side};
#[cfg(test)]
pub use calibration::{Edge, multiplier};
pub use laser_box::{BoxId, LaserBox, MAX_ZONES, SPEEDS, Zone};
pub use led_wall::{CABINET_PIXELS, LedWall, MAX_CABINETS, MAX_SIDE, PITCHES, input_frame};

use crate::canvas_draw::Transform;
use crate::model::{Focus, Show};
use crate::theme;
use crate::widgets::{icon_button, list_line, section_header};

/// Colour of output frames on the plan, distinct from surfaces and selection.
pub const FRAME: Color32 = Color32::from_rgb(0x4C, 0xB4, 0xE6);
/// Two zone sizes closer than this, in metres, are the same.
const SAME_SIZE: f32 = 1e-3;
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
    /// An LED wall's cabinets, each numbered, to check the cabling.
    Cabinets,
}

impl Pattern {
    /// The patterns offered for an output of `kind`, in order.
    #[must_use]
    pub const fn offered(kind: OutputKind) -> &'static [Self] {
        match kind {
            OutputKind::Projector => &[Self::Off, Self::Grid, Self::White, Self::Bars],
            // A frame to align it; a laser draws no full picture.
            OutputKind::Laser => &[Self::Off, Self::Grid],
            OutputKind::LedScreen => &[Self::Off, Self::Grid, Self::White, Self::Bars, Self::Cabinets],
        }
    }

    /// Name shown to the user.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Contenu",
            Self::Grid => "Grille",
            Self::White => "Blanc",
            Self::Bars => "Couleurs",
            Self::Cabinets => "Dalles",
        }
    }
}

/// What an output feeds: a projector has keystone, soft edges and black
/// level; an LED wall has cabinets, a pitch and a place in its processor's
/// picture; a laser has a box, a speed and forbidden zones, and no screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OutputKind {
    /// An LED wall, through its processor.
    LedScreen,
    /// A video projector.
    Projector,
    /// A laser, through its box (`laser_output`): it draws the lines of the
    /// laser media in the zone, and opens no window.
    Laser,
}

impl OutputKind {
    /// Every kind, in the order offered.
    pub const ALL: [Self; 3] = [Self::Projector, Self::LedScreen, Self::Laser];

    /// Name shown to the user.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LedScreen => "Écran LED",
            Self::Projector => "Vidéoprojecteur",
            Self::Laser => "Laser",
        }
    }

    /// Icon shown in lists and on the plan.
    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Self::LedScreen => icon::MONITOR,
            Self::Projector => icon::PROJECTOR_SCREEN,
            Self::Laser => icon::LINE_SEGMENTS,
        }
    }
}

/// One output: a zone of the plan sent to a display, with its calibration.
/// Shared by every scene, like the geometry.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Output {
    /// What its window is known by, unlike any other output's of the show and
    /// kept for its whole life (0: none yet, see `with_own_ids`). Never its
    /// place in the list: deleting another output moves that.
    #[serde(default)]
    pub id: u64,
    /// Name shown to the user and in the window's title.
    pub name: String,
    /// LED screen, projector or laser.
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
    /// Size in pixels of the screen it was last sent to, for an LED wall's
    /// processor. Not saved: told again each time it is given a screen.
    #[serde(skip)]
    pub screen_pixels: Option<(u32, u32)>,
    /// Switched on ("Sortie active"): only then is it sent to its screen.
    pub enabled: bool,
    /// Fixed in place on the plan.
    pub locked: bool,
    /// Calibration: turns, flips, soft edges, level, test pattern.
    pub settings: OutputSettings,
    /// An LED wall's cabinets, pitch and place in its processor's picture.
    /// `None` for a projector, and for an LED screen saved before
    /// 24 November 2026 until one of these is set (`wall` then gives one
    /// cabinet the size of the picture, scaled as before).
    #[serde(default)]
    pub led: Option<LedWall>,
    /// A laser's box, speed and forbidden zones, kept while the output is
    /// something else. `None` until it has been a laser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub laser: Option<LaserBox>,
    /// Also sent over the network with NDI (`shared_output`), whatever its
    /// destination.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ndi: bool,
    /// Also sent to the programs of this computer: Spout on Windows, Syphon
    /// on a Mac, nothing elsewhere. Which one is not kept: a show made on a
    /// Mac works on a PC.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local: bool,
}

impl Output {
    /// A new output whose zone keeps `region`'s centre and width, and takes
    /// the height that matches `resolution`.
    #[must_use]
    pub fn new(name: &str, kind: OutputKind, region: Rect, resolution: (u32, u32)) -> Self {
        let mut output = Self {
            id: 0,
            name: name.to_owned(),
            kind,
            region,
            resolution,
            destination: Destination::Preview,
            awaited_screen: None,
            screen_pixels: None,
            enabled: true,
            locked: false,
            settings: OutputSettings::default(),
            led: None,
            laser: None,
            ndi: false,
            local: false,
        };
        output.fit_region_to_aspect();
        output
    }

    /// A new LED wall of the usual size (`LedWall::new_default`), its zone
    /// centred on `center` at its real size.
    #[must_use]
    pub fn new_led_wall(name: &str, center: Pos2) -> Self {
        let mut output = Self::new(name, OutputKind::LedScreen, Rect::from_center_size(center, Vec2::splat(1.0)), (1920, 1080));
        output.set_wall(LedWall::new_default());
        output
    }

    /// A new laser, its zone centred on `center`, at a fifth of its light:
    /// enough to align it, and nobody is dazzled by the first drawing.
    #[must_use]
    pub fn new_laser(name: &str, center: Pos2) -> Self {
        let mut output = Self::new(name, OutputKind::Projector, Rect::from_center_size(center, Vec2::splat(laser_box::ZONE)), laser_box::FIELD);
        output.set_kind(OutputKind::Laser);
        output
    }

    /// The laser's settings, within bounds; the usual ones for an output
    /// that never had any.
    #[must_use]
    pub fn laser_box(&self) -> LaserBox {
        self.laser.clone().unwrap_or_default().repaired()
    }

    /// The LED wall this output feeds, its values within bounds: its own,
    /// or one cabinet the size of its picture.
    #[must_use]
    pub fn wall(&self) -> LedWall {
        self.led.map_or_else(|| LedWall::from_picture(self.resolution), LedWall::repaired)
    }

    /// Gives the output an LED wall: its picture takes the wall's size, its
    /// zone the wall's real size when the pitch is given.
    pub fn set_wall(&mut self, wall: LedWall) {
        let wall = wall.repaired();
        self.led = Some(wall);
        self.set_resolution(wall.size());
    }

    /// Whether the LED wall is sent pixel for pixel into its processor's
    /// picture (only an LED screen whose wall says so).
    #[must_use]
    pub fn pixel_exact(&self) -> bool {
        self.kind == OutputKind::LedScreen && self.led.is_some_and(|w| w.pixel_exact)
    }

    /// The zone's size on the plan set by an LED wall's pitch (turned as
    /// the picture), if any: the zone can then be moved, not resized.
    #[must_use]
    pub fn real_size(&self) -> Option<Vec2> {
        if self.kind != OutputKind::LedScreen {
            return None;
        }
        let size = self.led?.repaired().real_size()?;
        Some(if self.settings.quarter_turns % 2 == 1 { Vec2::new(size.y, size.x) } else { size })
    }

    /// Whether the frame on the plan is not the wall's real size: it was
    /// locked when the output became this wall. `fit_region_to_aspect` puts
    /// it right.
    #[must_use]
    pub fn off_real_size(&self) -> bool {
        self.real_size().is_some_and(|real| (real - self.region.size()).length() > SAME_SIZE)
    }

    /// Width / height of the inspector's preview: the processor's whole
    /// picture for a wall sent pixel for pixel, the screen otherwise.
    #[must_use]
    pub fn preview_aspect(&self) -> f32 {
        if self.pixel_exact() {
            let (w, h) = self.wall().input;
            #[allow(clippy::cast_precision_loss)] // picture sizes
            let aspect = w.max(1) as f32 / h.max(1) as f32;
            return aspect;
        }
        self.screen_aspect()
    }

    /// Where the picture lands in `target` when its place is fixed (an LED
    /// wall sent pixel for pixel); `None`: fitted whole and centred. Like a
    /// projector's, the picture sent is the resolution (the wall's pixels
    /// as its processor sees them); a quarter turn turns the zone on the
    /// plan, not the picture.
    #[must_use]
    pub fn placed_picture(&self, target: Rect) -> Option<Rect> {
        self.pixel_exact().then(|| {
            let wall = self.wall();
            led_wall::placed(target, wall.input, wall.position, self.resolution)
        })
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

    /// Gives the zone the output's shape, keeping its width and centre; an
    /// LED wall with a pitch takes its real size.
    pub fn fit_region_to_aspect(&mut self) {
        let size = self.real_size().unwrap_or_else(|| Vec2::new(self.region.width(), self.region.width() / self.aspect()));
        self.region = Rect::from_center_size(self.region.center(), size);
    }

    /// The output is sent to a screen of `size` pixels: an LED wall's
    /// processor receives a picture of that size, its wall unchanged.
    pub fn screen_is(&mut self, size: (u32, u32)) {
        self.screen_pixels = Some(size);
        if self.kind == OutputKind::LedScreen
            && let Some(wall) = &mut self.led
        {
            wall.input = (size.0.clamp(1, MAX_SIDE), size.1.clamp(1, MAX_SIDE));
        }
    }

    /// Changes what the output feeds. The zone, the picture size and every
    /// setting stay. An LED screen gets a wall (one cabinet the size of the
    /// picture, sent pixel for pixel), or the one it had before, with its
    /// pixels and its real size, in the picture of the screen it is sent to
    /// now; a pattern the new kind does not offer goes back to the content.
    /// A locked frame stays where and as it is.
    pub fn set_kind(&mut self, kind: OutputKind) {
        if kind == self.kind {
            return;
        }
        let zone = self.region;
        if self.kind == OutputKind::Laser {
            // A laser's square field is no screen's size.
            self.set_resolution(RESOLUTIONS[0]);
        }
        self.kind = kind;
        if kind == OutputKind::LedScreen {
            self.set_wall(self.led.unwrap_or(LedWall { pixel_exact: true, ..LedWall::from_picture(self.resolution) }));
            if let (Destination::Monitor(_), Some(screen)) = (self.destination, self.screen_pixels) {
                self.screen_is(screen);
            }
        }
        if kind == OutputKind::Laser {
            // Its field is a square, and no screen ever shows it.
            if self.laser.is_none() {
                self.settings.brightness = laser_box::FIRST_LIGHT;
            }
            self.laser = Some(self.laser_box());
            self.set_resolution(laser_box::FIELD);
            (self.destination, self.awaited_screen) = (Destination::Preview, None);
        }
        if !Pattern::offered(kind).contains(&self.settings.pattern) {
            self.settings.pattern = Pattern::Off;
        }
        self.fit_region_to_aspect();
        if self.locked {
            self.region = zone;
        }
    }

    /// Brings what a show file holds within what can be drawn: the picture
    /// size, an LED wall and its agreement with the picture, a keystone
    /// with no perspective (put flat: it could be neither drawn nor
    /// dragged). Returns what the user should know, if something changed.
    pub fn repair(&mut self) -> Option<String> {
        let before = (self.resolution, self.led, self.settings.keystone, self.laser.clone());
        self.led = self.led.map(LedWall::repaired);
        self.laser = self.laser.take().map(LaserBox::repaired);
        if self.kind == OutputKind::Laser {
            self.laser = Some(self.laser_box());
            (self.destination, self.awaited_screen) = (Destination::Preview, None);
        }
        self.resolution = match self.led {
            Some(wall) if self.kind == OutputKind::LedScreen => wall.size(),
            _ if self.kind == OutputKind::Laser => laser_box::FIELD,
            _ => (self.resolution.0.clamp(1, MAX_SIDE), self.resolution.1.clamp(1, MAX_SIDE)),
        };
        if !self.settings.keystone.fits(self.pixels()) {
            self.settings.keystone = Keystone::default();
        }
        let changed = before != (self.resolution, self.led, self.settings.keystone, self.laser.clone());
        changed.then(|| format!("sortie « {} » : taille, mur LED, trapèze ou réglage laser impossible, ramené à une valeur correcte", self.name))
    }

    /// The picture's size in pixels, as a vector.
    #[must_use]
    pub fn pixels(&self) -> Vec2 {
        let (w, h) = self.resolution;
        #[allow(clippy::cast_precision_loss)] // picture sizes
        let pixels = Vec2::new(w.max(1) as f32, h.max(1) as f32);
        pixels
    }

    /// Changes the picture size and reshapes the zone to match. The
    /// keystone keeps its shape: its corners move in proportion.
    pub fn set_resolution(&mut self, resolution: (u32, u32)) {
        let before = self.pixels();
        self.resolution = (resolution.0.max(1), resolution.1.max(1));
        let ratio = self.pixels() / before;
        for corner in &mut self.settings.keystone.corners {
            *corner = *corner * ratio;
        }
        self.fit_region_to_aspect();
    }
}

/// An id no output of `outputs` has: one more than the largest.
#[must_use]
pub fn fresh_id(outputs: &[Output]) -> u64 {
    let used: BTreeSet<u64> = outputs.iter().map(|o| o.id).chain([0]).collect();
    let after = used.last().and_then(|largest| largest.checked_add(1));
    // Only a file edited by hand can hold the largest number there is.
    after.or_else(|| (1..).find(|id| !used.contains(id))).unwrap_or_default()
}

/// `outputs` with an id of its own each: the one it has, or a new one when
/// it has none (shows saved before ids) or another output already has it.
#[must_use]
pub fn with_own_ids(mut outputs: Vec<Output>) -> Vec<Output> {
    let mut taken = BTreeSet::from([0]);
    for index in 0..outputs.len() {
        if !taken.insert(outputs[index].id) {
            outputs[index].id = fresh_id(&outputs);
            taken.insert(outputs[index].id);
        }
    }
    outputs
}

/// How many outputs would be on a screen (or a test window) or in other
/// programs when the video is on: enabled, and given a destination other
/// than preview, or shared (`shared_output`).
#[must_use]
pub fn outputs_sent(show: &Show) -> usize {
    show.outputs.iter().filter(|o| o.enabled && (o.destination != Destination::Preview || crate::shared_output::is_sent(o))).count()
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
        // An LED wall with a pitch has its real size: no corner handles.
        if selected && output.real_size().is_none() {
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

/// Corner of the selected output under the pointer (0..4, clockwise from
/// top-left); never on an LED wall sized by its pitch.
#[must_use]
pub fn corner_at(output: &Output, t: Transform, pointer: Pos2) -> Option<usize> {
    if output.real_size().is_some() {
        return None;
    }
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
/// and the zone's shape (it always matches the output's picture). An LED
/// wall sized by its pitch keeps its real size.
pub fn drag_corner(output: &mut Output, corner: usize, to: Pos2) {
    if output.real_size().is_some() {
        return;
    }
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
    if !show.video_on && outputs_sent(show) > 0 {
        ui.label(RichText::new(format!("{}  Vidéo arrêtée : les sorties attendent le bouton « Vidéo » en haut pour s'afficher sur leurs écrans.", icon::PAUSE)).small().color(theme::WARN));
    }
    let (video_on, laser_on) = (show.video_on, show.laser_on);
    let focus = show.focus;
    let mut chosen = None;
    let mut asked = None;
    for (index, output) in show.outputs.iter_mut().enumerate() {
        let on = if output.kind == OutputKind::Laser { laser_on } else { video_on };
        let row = output_row(ui, output, focus == Focus::Output(index), on);
        if row.clicked() {
            chosen = Some(index);
        }
        // Right-click: the same actions as at the bottom of its inspector.
        row.context_menu(|ui| asked = ops::output_menu(ui, index));
    }
    if let Some(index) = chosen {
        show.focus = Focus::Output(index);
    }
    if let Some(action) = asked {
        ops::run(ui.ctx(), show, action);
    }
    let editable = show.layout_editable();
    ui.add_enabled_ui(editable, |ui| ui.horizontal_wrapped(|ui| {
        if ui.button(format!("{}  Écran LED", icon::PLUS)).clicked() {
            add_output(show, OutputKind::LedScreen);
        }
        if ui
            .button(format!("{}  Vidéoprojecteur", icon::PLUS))
            .clicked()
        {
            add_output(show, OutputKind::Projector);
        }
        if ui.button(format!("{}  Laser", icon::PLUS)).on_hover_text("Un laser branché par un boîtier (ILDA) : il trace les dessins laser posés sur les surfaces de sa zone").clicked() {
            add_output(show, OutputKind::Laser);
        }
    }));
}

/// One output of the list: its name (a click chooses it; the button's
/// answer is returned), its screen or its laser's box (highlighted while
/// shown there), its switch and padlock. `on`: the « Vidéo » switch, or the
/// « Laser » one.
fn output_row(ui: &mut Ui, o: &mut Output, selected: bool, on: bool) -> egui::Response {
    let device = o.laser.as_ref().filter(|_| o.kind == OutputKind::Laser).and_then(|l| l.device.as_ref());
    let shared = crate::shared_output::ways(o).map(sl_share::Way::name).collect::<Vec<_>>().join(" + ");
    let sending = on && o.enabled && (o.destination != Destination::Preview || device.is_some() || !shared.is_empty());
    let screen = match (device, o.destination) {
        (Some(laser), _) => laser.name.clone(),
        (None, screen) if shared.is_empty() => screen.label(),
        (None, Destination::Preview) => shared,
        (None, screen) => format!("{} + {shared}", screen.label()),
    };
    let color = if sending { FRAME } else { theme::TEXT_FAINT };
    list_line(ui, selected, (o.kind.icon(), &o.name), (&screen, color), "Clic droit : dupliquer, supprimer, changer de type", |ui| {
        let glyph = if o.enabled { icon::TOGGLE_RIGHT } else { icon::TOGGLE_LEFT };
        if icon_button(ui, glyph, "Activer / couper la sortie", o.enabled).clicked() {
            o.enabled = !o.enabled;
        }
        crate::widgets::lock_button(ui, &mut o.locked);
    })
}

/// A new output of `kind`, its zone in the middle of the plan's view
/// (`Show::new_item_center`); selected. A projector's zone is 5.3 m wide
/// whatever the stage; an LED wall has its real size (`new_led_wall`).
fn add_output(show: &mut Show, kind: OutputKind) {
    let number = show.outputs.len() + 1;
    let name = format!("{} {number}", kind.label());
    let center = show.new_item_center();
    let mut output = match kind {
        OutputKind::LedScreen => Output::new_led_wall(&name, center),
        OutputKind::Projector => Output::new(&name, kind, Rect::from_center_size(center, Vec2::new(5.3, 3.0)), (1920, 1080)),
        OutputKind::Laser => {
            crate::laser_media::add_built_ins(&mut show.library);
            Output::new_laser(&name, center)
        }
    };
    output.id = fresh_id(&show.outputs);
    show.outputs.push(output);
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
mod tests;
