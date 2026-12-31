//! The laser drawings of the library: shapes, the outline of a surface, a
//! text, an ILDA file (`.ild`). They are media like any other: laid on a
//! surface, kept in scenes and cues, their settings moved by timelines.
//! They are lines, not pictures: the graphics card computes nothing for
//! them, a projector shows nothing of them, and only a « Laser » output
//! sends them (`laser_draw.rs`).
//!
//! A drawing has its settings as a shader has its own (`isf::Input`), in an
//! order that never changes: a show keeps them by their place. A new one
//! goes at the end.
//!
//! The simple shapes join the library with the first « Laser » output
//! (`add_built_ins`), so a show without a laser never sees them.
//!
//! Plain computing, called on the window's and the playback threads under
//! the application's lock: `LaserDrawing::paths` once per surface that
//! plays one, at each tick and each time it is drawn.

use std::f32::consts::TAU;
use std::io::Read as _;
use std::path::{Path as FilePath, PathBuf};
use std::sync::{Arc, LazyLock};

use sl_laser::path::part;
use sl_laser::{Color, Path, Vertex, XY, ild, shapes, text};

use crate::isf::{Input, InputKind};
use crate::media::{Category, Media, Params, Source};
use crate::model::Show;

/// The extension of ILDA files.
pub const LASER_FILES: [&str; 1] = ["ild"];
/// Longest stroke of one colour while the colours run along the lines.
const COLOR_STEP: f32 = 0.05;
/// The part of the whole a trail shows.
const TRAIL: f32 = 0.35;
/// A drawing that draws itself is whole for the last fifth of its time.
const DRAWING_TIME: f32 = 0.8;
/// The beats a drawing may take to draw itself.
const DURATIONS: [i32; 6] = [1, 2, 4, 8, 16, 32];

/// What is drawn.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Drawing {
    Circle,
    Polygon,
    Star,
    Line,
    Wave,
    /// The surface's own outline and those of its holes.
    Outline,
    Text(String),
    /// An ILDA file.
    File(PathBuf),
}

/// The shapes that join the library with the first « Laser » output.
const BUILT_IN: [(&str, Drawing); 6] = [
    ("Contour de la surface", Drawing::Outline),
    ("Cercle", Drawing::Circle),
    ("Carré et polygones", Drawing::Polygon),
    ("Étoile", Drawing::Star),
    ("Ligne", Drawing::Line),
    ("Vague", Drawing::Wave),
];

/// A drawing of the library.
#[derive(Debug)]
pub struct LaserDrawing {
    pub drawing: Drawing,
    /// The pictures of a file, or why it cannot be read.
    frames: Result<Vec<Vec<Path>>, String>,
}

/// When a drawing is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Moment {
    /// Beats since the show began.
    pub beat: f64,
    /// Seconds since the show began.
    pub time: f64,
}

impl Moment {
    #[must_use]
    pub fn of(show: &Show) -> Self {
        Self { beat: show.beat_clock, time: show.now }
    }

    /// Where a cycle of `beats` is (0..1).
    fn cycle(self, beats: f32) -> f32 {
        turn_of(self.beat / f64::from(beats.max(1e-3)))
    }

    /// Where something that goes round `speed` times a beat is (0..1).
    /// shortcut: read from the clock, so a speed changed while it turns makes
    /// it jump, as in every material of the library.
    fn round(self, speed: f32) -> f32 {
        turn_of(self.beat * f64::from(speed))
    }
}

/// The part of a turn (0..1) in `turns`.
#[allow(clippy::cast_possible_truncation)] // 0..1
fn turn_of(turns: f64) -> f32 {
    turns.rem_euclid(1.0) as f32
}

/// The surface a drawing is laid on.
#[derive(Debug, Clone, Copy)]
pub struct Support<'a> {
    /// Width per height, really.
    pub aspect: f32,
    /// Its outline and those of its holes, across it (0..1).
    pub outlines: &'a [Vec<XY>],
}

fn float(name: &str, label: &str, (min, max): (f32, f32), default: f32) -> Input {
    Input { name: name.to_owned(), label: label.to_owned(), kind: InputKind::Float { min, max, default } }
}

fn list(name: &str, label: &str, labels: &[&str]) -> Input {
    let values = (0_i32..).take(labels.len()).collect();
    Input { name: name.to_owned(), label: label.to_owned(), kind: InputKind::Long { values, labels: labels.iter().map(|l| (*l).to_owned()).collect(), default: 0 } }
}

/// The settings every drawing has, then those that move it. Speeds are in
/// turns (widths, humps) per beat; the pulse is on the size, or on the light
/// of an outline, which keeps its place.
fn common(moves: bool) -> Vec<Input> {
    let mut inputs = vec![
        Input { name: "couleur".to_owned(), label: "Couleur".to_owned(), kind: InputKind::Color { default: [1.0; 4] } },
        list("couleurs", "Couleurs", &["Unie", "Arc-en-ciel"]),
        float("defile", "Défilé", (-1.0, 1.0), 0.0),
        list("apparition", "Apparition", &["Entier", "Se dessine", "Traînée"]),
        Input {
            name: "duree".to_owned(),
            label: "Durée (temps)".to_owned(),
            kind: InputKind::Long { values: DURATIONS.to_vec(), labels: DURATIONS.iter().map(ToString::to_string).collect(), default: 4 },
        },
        float("pulse", "Pulse", (0.0, 1.0), 0.0),
    ];
    if moves {
        inputs.extend([
            float("taille", "Taille", (0.0, 1.0), 0.8),
            float("angle", "Angle", (-180.0, 180.0), 0.0),
            float("tourne", "Tourne", (-1.0, 1.0), 0.0),
            float("horizontal", "Gauche-droite", (-1.0, 1.0), 0.0),
            float("vertical", "Haut-bas", (-1.0, 1.0), 0.0),
        ]);
    }
    inputs
}

fn with(extra: Vec<Input>) -> Vec<Input> {
    let mut inputs = common(true);
    inputs.extend(extra);
    inputs
}

static PLAIN: LazyLock<Vec<Input>> = LazyLock::new(|| with(Vec::new()));
static OUTLINE: LazyLock<Vec<Input>> = LazyLock::new(|| common(false));
static POLYGON: LazyLock<Vec<Input>> = LazyLock::new(|| with(vec![corners("cotes", "Côtés", 4)]));
static STAR: LazyLock<Vec<Input>> = LazyLock::new(|| with(vec![corners("pointes", "Pointes", 5)]));
static WAVE: LazyLock<Vec<Input>> = LazyLock::new(|| with(vec![float("bosses", "Bosses", (0.5, 8.0), 2.0), float("vitesse", "Vitesse", (-2.0, 2.0), 0.5), float("hauteur", "Hauteur", (0.0, 1.0), 0.5)]));
static TEXT: LazyLock<Vec<Input>> = LazyLock::new(|| with(vec![float("passe", "Passage", (-1.0, 1.0), 0.0)]));
static FILE: LazyLock<Vec<Input>> = LazyLock::new(|| with(vec![float("images", "Images/s", (1.0, 60.0), 20.0)]));

fn corners(name: &str, label: &str, default: i32) -> Input {
    let values: Vec<i32> = (3..=12).collect();
    Input { name: name.to_owned(), label: label.to_owned(), kind: InputKind::Long { labels: values.iter().map(ToString::to_string).collect(), values, default } }
}

/// Settings read by name, in their own units.
struct Values<'a> {
    inputs: &'a [Input],
    params: &'a Params,
}

impl Values<'_> {
    fn slot(&self, name: &str) -> Option<(&Input, [f32; 4])> {
        let index = self.inputs.iter().position(|i| i.name == name)?;
        Some((&self.inputs[index], *self.params.values.get(index)?))
    }

    /// 0 for a setting the drawing does not have.
    fn number(&self, name: &str) -> f32 {
        let Some((input, value)) = self.slot(name) else { return 0.0 };
        match &input.kind {
            InputKind::Float { min, max, .. } => min + value[0].clamp(0.0, 1.0) * (max - min),
            _ => 0.0,
        }
    }

    /// The value chosen in a list.
    fn choice(&self, name: &str) -> i32 {
        let Some((Input { kind: InputKind::Long { values, .. }, .. }, value)) = self.slot(name) else { return 0 };
        let last = values.len().saturating_sub(1);
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // short lists, 0..1
        let index = (value[0].clamp(0.0, 1.0) * last as f32).round() as usize;
        values.get(index).copied().unwrap_or_default()
    }

    fn count(&self, name: &str) -> usize {
        usize::try_from(self.choice(name)).unwrap_or_default()
    }

    fn color(&self) -> Color {
        self.slot("couleur").map_or([1.0; 3], |(_, [r, g, b, _])| [r, g, b])
    }
}

impl LaserDrawing {
    #[must_use]
    pub fn new(drawing: Drawing) -> Self {
        let frames = if let Drawing::File(path) = &drawing { read(path) } else { Ok(Vec::new()) };
        Self { drawing, frames }
    }

    #[must_use]
    pub fn inputs(&self) -> &'static [Input] {
        match &self.drawing {
            Drawing::Circle | Drawing::Line => &PLAIN,
            Drawing::Outline => &OUTLINE,
            Drawing::Polygon => &POLYGON,
            Drawing::Star => &STAR,
            Drawing::Wave => &WAVE,
            Drawing::Text(_) => &TEXT,
            Drawing::File(_) => &FILE,
        }
    }

    /// Why nothing of it can be drawn.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.frames.as_ref().err().map(String::as_str)
    }

    #[must_use]
    pub const fn explanation(&self) -> &'static str {
        match self.drawing {
            Drawing::Outline => "Le laser suit le bord de la surface, et de ses découpes : une fenêtre, une porte, une arche.",
            Drawing::Text(_) => "Un texte en traits simples, le plus grand possible sur la surface. Court, il scintille moins.",
            Drawing::File(_) => "Un dessin ou une animation laser au format ILDA (.ild), le format commun aux logiciels de laser.",
            Drawing::Circle | Drawing::Polygon | Drawing::Star | Drawing::Line | Drawing::Wave => "Un dessin en traits pour le laser : il se pose sur une surface, change de couleur, tourne et se dessine au tempo.",
        }
    }

    /// Whether it follows the surface's own edge: not to be cut by it.
    #[must_use]
    pub const fn is_outline(&self) -> bool {
        matches!(self.drawing, Drawing::Outline)
    }

    /// Its lines at `when` across the surface (0..1, y down).
    #[must_use]
    pub fn paths(&self, params: &Params, when: Moment, support: Support<'_>) -> Vec<Path> {
        let values = Values { inputs: self.inputs(), params };
        let mut paths = self.at_rest(&values, when, support);
        // From one beat to the next: full on the beat, less just before.
        let pulse = 1.0 - values.number("pulse") * when.cycle(1.0);
        let light = if self.is_outline() { pulse } else { 1.0 };
        paint(&mut paths, &values, when, light);
        let paths = appearing(paths, &values, when);
        if self.is_outline() {
            return paths;
        }
        let place = Placing::new(&values, when, pulse, support.aspect);
        paths.iter().map(|p| p.moved(|at| place.apply(at))).collect()
    }

    /// The lines before anything moves them, a square of the drawing kept
    /// square on the surface.
    fn at_rest(&self, values: &Values<'_>, when: Moment, support: Support<'_>) -> Vec<Path> {
        let white = |points: &[XY], closed: bool| Path::plain(points, [1.0; 3], closed);
        let square = |paths: Vec<Path>| fitted(&paths, ([0.0; 2], [1.0; 2]), support.aspect);
        match &self.drawing {
            Drawing::Circle => square(vec![white(&shapes::circle(), true)]),
            Drawing::Polygon => square(vec![white(&shapes::polygon(values.count("cotes")), true)]),
            Drawing::Star => square(vec![white(&shapes::star(values.count("pointes")), true)]),
            Drawing::Line => vec![white(&[[0.0, 0.5], [1.0, 0.5]], false)],
            Drawing::Wave => {
                let high = values.number("hauteur");
                let wave = shapes::wave(values.number("bosses"), when.round(values.number("vitesse")));
                vec![white(&wave, false).moved(|[x, y]| [x, 0.5 + (y - 0.5) * high])]
            }
            Drawing::Outline => support.outlines.iter().map(|o| white(o, true)).collect(),
            Drawing::Text(text) => {
                let lines: Vec<Path> = text::lines(text).iter().map(|l| white(l, false)).collect();
                fitted(&lines, bounds(&lines), support.aspect)
            }
            Drawing::File(_) => square(self.frame(when, values.number("images")).to_vec()),
        }
    }

    /// The picture of a file at `when`, `rate` a second, over and over.
    fn frame(&self, when: Moment, rate: f32) -> &[Path] {
        let Ok(frames) = &self.frames else { return &[] };
        let count = u32::try_from(frames.len()).unwrap_or(u32::MAX).max(1);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // under the number of pictures
        let index = (when.time.max(0.0) * f64::from(rate)).rem_euclid(f64::from(count)) as usize;
        frames.get(index).map_or(&[], Vec::as_slice)
    }
}

/// Largest ILDA file read: minutes of a rich animation.
const MOST_BYTES: u64 = 64 << 20;

/// The pictures of the file at `path`, or why there are none, in French.
fn read(path: &FilePath) -> Result<Vec<Vec<Path>>, String> {
    let unreadable = |e: std::io::Error| format!("Fichier laser illisible : {e}");
    let mut bytes = Vec::new();
    std::fs::File::open(path).and_then(|file| file.take(MOST_BYTES + 1).read_to_end(&mut bytes)).map_err(unreadable)?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(format!("Fichier laser trop gros : plus de {} Mo", MOST_BYTES >> 20));
    }
    ild::read(&bytes).map_err(|e| e.to_string())
}

/// The corners of the area lines cover.
fn bounds(paths: &[Path]) -> (XY, XY) {
    paths.iter().flat_map(|p| &p.vertices).fold(([1.0; 2], [0.0; 2]), |(low, high), v| ([low[0].min(v.at[0]), low[1].min(v.at[1])], [high[0].max(v.at[0]), high[1].max(v.at[1])]))
}

/// `paths` with the area `(low, high)` as large as fits on a surface
/// `aspect` times wider than high, in its middle, its shape kept.
fn fitted(paths: &[Path], (low, high): (XY, XY), aspect: f32) -> Vec<Path> {
    let size = [(high[0] - low[0]).max(1e-3), (high[1] - low[1]).max(1e-3)];
    let scale = (aspect / size[0]).min(1.0 / size[1]);
    let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
    paths.iter().map(|p| p.moved(|[x, y]| [0.5 + (x - middle[0]) * scale / aspect, 0.5 + (y - middle[1]) * scale])).collect()
}

/// The part of the lines that shows at `when`.
fn appearing(paths: Vec<Path>, values: &Values<'_>, when: Moment) -> Vec<Path> {
    #[allow(clippy::cast_precision_loss)] // 1 to 32 beats
    let at = when.cycle(values.choice("duree").max(1) as f32);
    match values.choice("apparition") {
        1 => part(&paths, 0.0, (at / DRAWING_TIME).min(1.0)),
        2 => {
            // The trail goes on at the beginning while its tail ends.
            let mut trail = part(&paths, (at - TRAIL).max(0.0), at);
            trail.extend(part(&paths, (1.0 + at - TRAIL).min(1.0), 1.0));
            trail
        }
        _ => paths,
    }
}

/// The colours: the one chosen over the drawing's own, or all of them along
/// the lines.
fn paint(paths: &mut [Path], values: &Values<'_>, when: Moment, light: f32) {
    let tint = values.color().map(|c| c * light);
    if values.choice("couleurs") == 0 {
        for vertex in paths.iter_mut().flat_map(|p| &mut p.vertices) {
            vertex.color = [0, 1, 2].map(|i| vertex.color[i] * tint[i]);
        }
        return;
    }
    let start = when.round(values.number("defile"));
    for path in paths.iter_mut() {
        *path = path.finer(COLOR_STEP);
        let last = if path.closed { path.vertices.len() } else { path.vertices.len().saturating_sub(1) }.max(1);
        for (i, vertex) in path.vertices.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)] // a few thousands
            let along = i as f32 / last as f32;
            vertex.color = hue(along - start).map(|c| c * light);
        }
    }
}

/// The colour at `turn` round the wheel (a whole turn is back to red).
fn hue(turn: f32) -> Color {
    [0.0, 2.0 / 3.0, 1.0 / 3.0].map(|shift| {
        let away = ((turn + shift).rem_euclid(1.0) - 0.5).abs() * 6.0;
        (away - 1.0).clamp(0.0, 1.0)
    })
}

/// Size, turn and place of a drawing on its surface.
struct Placing {
    sin: f32,
    cos: f32,
    size: f32,
    shift: XY,
    aspect: f32,
}

impl Placing {
    fn new(values: &Values<'_>, when: Moment, pulse: f32, aspect: f32) -> Self {
        let turn = values.number("angle") / 360.0 + when.round(values.number("tourne"));
        let (sin, cos) = (turn * TAU).sin_cos();
        // It passes from one side to the other, out of sight at both ends.
        let speed = values.number("passe");
        let passing = if speed == 0.0 { 0.0 } else { (when.round(speed / 2.0) + 0.5).rem_euclid(1.0) * 2.0 - 1.0 };
        Self { sin, cos, size: values.number("taille") * pulse, shift: [values.number("horizontal") + passing, -values.number("vertical")], aspect }
    }

    /// Turned as it really is, whatever the surface's shape.
    fn apply(&self, [x, y]: XY) -> XY {
        let (dx, dy) = ((x - 0.5) * self.aspect * self.size, (y - 0.5) * self.size);
        let (turned_x, turned_y) = (dx * self.cos - dy * self.sin, dx * self.sin + dy * self.cos);
        [0.5 + turned_x / self.aspect + self.shift[0], 0.5 + turned_y + self.shift[1]]
    }
}

/// A library entry for a drawing.
#[must_use]
pub fn media_of(name: &str, drawing: Drawing) -> Media {
    let laser = LaserDrawing::new(drawing);
    Media { name: name.to_owned(), category: Category::Laser, defaults: Params::defaults(laser.inputs()), source: Source::Laser(Arc::new(laser)) }
}

/// The name a text has in the library: its first words.
#[must_use]
pub fn text_name(text: &str) -> String {
    const LONGEST: usize = 24;
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("vide");
    let short: String = line.chars().take(LONGEST).collect();
    format!("Texte « {short}{} »", if line.chars().count() > LONGEST { "…" } else { "" })
}

/// Puts the simple shapes in a library that has none of them.
pub fn add_built_ins(library: &mut Vec<Media>) {
    for (name, drawing) in BUILT_IN {
        if !library.iter().any(|m| m.laser().is_some_and(|l| l.drawing == drawing)) {
            library.push(media_of(name, drawing));
        }
    }
}

impl Media {
    /// The laser drawing it is, if it is one.
    #[must_use]
    pub fn laser(&self) -> Option<&LaserDrawing> {
        match &self.source {
            Source::Laser(laser) => Some(laser),
            Source::Shader(_) | Source::File(_) | Source::Camera(_) => None,
        }
    }

    /// The image, video or laser file it plays, if it plays one.
    #[must_use]
    pub fn file(&self) -> Option<&FilePath> {
        match &self.source {
            Source::File(path) => Some(path),
            Source::Laser(laser) => if let Drawing::File(path) = &laser.drawing { Some(path) } else { None },
            Source::Shader(_) | Source::Camera(_) => None,
        }
    }
}

/// `paths` with every colour times `level`.
#[must_use]
pub fn dimmed(paths: Vec<Path>, level: f32) -> Vec<Path> {
    let dim = |v: Vertex| Vertex { color: v.color.map(|c| c * level), ..v };
    paths.into_iter().map(|p| Path { vertices: p.vertices.into_iter().map(dim).collect(), closed: p.closed }).collect()
}

#[cfg(test)]
mod tests;
