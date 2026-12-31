//! The shape a GDTF file gives each mode: a body, the arm and the head of a
//! moving head, a beam or a laser, and one small beam per pixel. The shape
//! is a plausible one, not the real fixture's: it says what each channel
//! acts on, and lets a 3D view draw something of about the right kind.
//!
//! Each mode has its own tree (« Body1 », « Body2 »…), since two modes of a
//! bar do not repeat the same pixels. A pixel is described once, by itself,
//! and repeated from the body by `GeometryReference`s, each with the address
//! of its cell: how `cells.rs` reads it back. Cells that are not alike get a
//! description each.

use std::collections::HashMap;
use std::fmt::Write as _;

use sl_show::Attribute;
use sl_show::fixture_type::{Channel, Mode};

/// How long a bar of pixels is drawn, in metres.
const BAR_LENGTH: f32 = 1.0;

/// The shapes, with their sizes in metres and what they look like.
const MODELS: [(&str, [f32; 3], &str); 5] = [
    ("Body", [0.3, 0.3, 0.12], "Base"),
    ("Yoke", [0.35, 0.15, 0.3], "Yoke"),
    ("Head", [0.22, 0.22, 0.35], "Head"),
    ("Box", [0.25, 0.25, 0.25], "Conventional"),
    ("Pixel", [0.05, 0.05, 0.03], "Cylinder"),
];

/// A channel, on the shape it is written on.
#[derive(Debug)]
pub struct Placed<'a> {
    pub channel: &'a Channel,
    /// Its slots, coarse then fine, from the fixture's address or from
    /// its cell's first channel (0 is the first).
    pub slots: Vec<u16>,
    pub geometry: String,
    pub in_cell: bool,
}

/// Cells alike: the same channels, each cell at its own address.
#[derive(Debug)]
struct Alike {
    /// The cell their description is taken from.
    model: u16,
    /// Where each starts, from the fixture's address.
    starts: Vec<u16>,
}

/// The shape of one mode.
#[derive(Debug)]
pub struct Tree {
    /// The mode's number, which ends every name of its tree.
    number: usize,
    pan: bool,
    tilt: bool,
    laser: bool,
    cells: Vec<Alike>,
    /// Shapes added under another one, so that a second channel doing the
    /// same thing has a name of its own: how many, by shape.
    doubles: Vec<(String, usize)>,
}

/// The first channel of a cell.
fn start(mode: &Mode, cell: u16) -> u16 {
    mode.channels.iter().filter(|c| c.cell == cell).flat_map(Channel::slots).min().unwrap_or(0)
}

/// A cell's channels, their slots counted from its first one.
fn layout(mode: &Mode, cell: u16) -> Vec<(Vec<u16>, &Channel)> {
    let start = start(mode, cell);
    let mut channels: Vec<(Vec<u16>, &Channel)> = mode.channels.iter().filter(|c| c.cell == cell).map(|c| (c.slots().map(|slot| slot - start).collect(), c)).collect();
    channels.sort_by(|(a, _), (b, _)| a.cmp(b));
    channels
}

/// Whether two cells have the same channels at the same places.
fn alike(a: &[(Vec<u16>, &Channel)], b: &[(Vec<u16>, &Channel)]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|((x, a), (y, b))| x == y && a.attribute == b.attribute && a.home == b.home && a.functions == b.functions)
}

impl Tree {
    /// The shape of `mode`, the `number`th of its type.
    pub fn of(number: usize, mode: &Mode, laser: bool) -> Self {
        let has = |a: &Attribute| mode.channels.iter().any(|c| c.cell == 0 && &c.attribute == a);
        let mut cells: Vec<Alike> = Vec::new();
        for cell in 1..=mode.cells() {
            let here = layout(mode, cell);
            if here.is_empty() {
                continue;
            }
            let start = start(mode, cell);
            match cells.iter_mut().find(|k| alike(&layout(mode, k.model), &here)) {
                Some(kind) => kind.starts.push(start),
                None => cells.push(Alike { model: cell, starts: vec![start] }),
            }
        }
        let mut tree = Self { number, pan: has(&Attribute::Pan), tilt: has(&Attribute::Tilt), laser, cells, doubles: Vec::new() };
        tree.channels_with_doubles(mode);
        tree
    }

    /// The name of its first shape, which the mode refers to.
    pub fn root(&self) -> String {
        self.named("Body")
    }

    fn named(&self, shape: &str) -> String {
        format!("{shape}{}", self.number)
    }

    fn cell_name(&self, kind: usize) -> String {
        format!("Pixel{}-{}", self.number, kind + 1)
    }

    /// The shape a channel of the whole fixture acts on.
    fn shape(&self, attribute: &Attribute) -> String {
        match attribute {
            Attribute::Pan => self.named("Yoke"),
            Attribute::Tilt => self.named("Head"),
            _ if self.cells.is_empty() => self.named("Beam"),
            _ => self.root(),
        }
    }

    /// The mode's channels as they are written: the whole fixture's, then
    /// each kind of cell once.
    pub fn channels<'a>(&self, mode: &'a Mode) -> Vec<Placed<'a>> {
        let mut placed: Vec<Placed<'a>> = layout(mode, 0).into_iter().map(|(_, channel)| Placed { channel, slots: channel.slots().collect(), geometry: self.shape(&channel.attribute), in_cell: false }).collect();
        for (k, kind) in self.cells.iter().enumerate() {
            placed.extend(layout(mode, kind.model).into_iter().map(|(slots, channel)| Placed { channel, slots, geometry: self.cell_name(k), in_cell: true }));
        }
        let mut seen: HashMap<(String, &Attribute), usize> = HashMap::new();
        for place in &mut placed {
            let count = seen.entry((place.geometry.clone(), &place.channel.attribute)).or_insert(0);
            *count += 1;
            if *count > 1 {
                place.geometry = double(&place.geometry, *count);
            }
        }
        placed
    }

    /// Notes the shapes `channels` needs for channels doing the same thing.
    fn channels_with_doubles(&mut self, mode: &Mode) {
        let shapes: Vec<String> = [self.root(), self.named("Yoke"), self.named("Head"), self.named("Beam")].into_iter().chain((0..self.cells.len()).map(|k| self.cell_name(k))).collect();
        let placed = self.channels(mode);
        let most = |shape: &String| (2..=placed.len()).take_while(|n| placed.iter().any(|p| p.geometry == double(shape, *n))).last();
        self.doubles = shapes.iter().filter_map(|s| Some((s.clone(), most(s)?))).collect();
    }

    /// The shapes under `shape` for channels doing the same thing.
    fn doubles_text(&self, shape: &str) -> String {
        let most = self.doubles.iter().find(|(s, _)| s == shape).map_or(1, |(_, most)| *most);
        (2..=most).map(|n| format!("<Geometry Name=\"{}\" Position=\"{}\"/>", double(shape, n), moved(0.0, 0.0))).collect()
    }

    /// The tree as text.
    fn write(&self, xml: &mut String) {
        let (yoke, head) = (self.named("Yoke"), self.named("Head"));
        let light = self.light();
        let head_text = if self.tilt { format!("<Axis Name=\"{head}\" Model=\"Head\" Position=\"{}\">{}{light}</Axis>", moved(0.0, -0.22), self.doubles_text(&head)) } else { light };
        let inside = if self.pan { format!("<Axis Name=\"{yoke}\" Model=\"Yoke\" Position=\"{}\">{}{head_text}</Axis>", moved(0.0, -0.12), self.doubles_text(&yoke)) } else { head_text };
        let model = if self.pan || self.tilt { "Body" } else { "Box" };
        let _ = writeln!(xml, "<Geometry Name=\"{}\" Model=\"{model}\" Position=\"{}\">{}{inside}</Geometry>", self.root(), moved(0.0, 0.0), self.doubles_text(&self.root()));
        for k in 0..self.cells.len() {
            let name = self.cell_name(k);
            let _ = writeln!(xml, "<Beam Name=\"{name}\" Model=\"Pixel\" Position=\"{}\" BeamAngle=\"40\" FieldAngle=\"60\" BeamRadius=\"0.02\" BeamType=\"Wash\">{}</Beam>", moved(0.0, 0.0), self.doubles_text(&name));
        }
    }

    /// What gives the light: a beam, a laser, or every pixel.
    fn light(&self) -> String {
        if self.cells.is_empty() {
            let name = self.named("Beam");
            let (at, inside) = (moved(0.0, -0.1), self.doubles_text(&name));
            return if self.laser {
                format!("<Laser Name=\"{name}\" Position=\"{at}\" ColorType=\"RGB\">{inside}</Laser>")
            } else {
                format!("<Beam Name=\"{name}\" Position=\"{at}\" BeamAngle=\"25\" FieldAngle=\"30\" BeamRadius=\"0.05\" BeamType=\"Wash\">{inside}</Beam>")
            };
        }
        let mut pixels: Vec<(u16, usize)> = self.cells.iter().enumerate().flat_map(|(k, kind)| kind.starts.iter().map(move |s| (*s, k))).collect();
        pixels.sort_unstable();
        let count = u16::try_from(pixels.len()).unwrap_or(u16::MAX);
        let mut text = String::new();
        for ((start, kind), i) in pixels.into_iter().zip(0u16..) {
            let x = BAR_LENGTH * ((f32::from(i) + 0.5) / f32::from(count) - 0.5);
            let _ = write!(
                text,
                "\n<GeometryReference Name=\"Cell{}-{}\" Model=\"Pixel\" Position=\"{}\" Geometry=\"{}\"><Break DMXOffset=\"{}\" DMXBreak=\"1\"/></GeometryReference>",
                self.number,
                i + 1,
                moved(x, -0.13),
                self.cell_name(kind),
                start + 1
            );
        }
        text
    }
}

/// The name of the shape for the `n`th channel doing the same thing.
fn double(shape: &str, n: usize) -> String {
    format!("{shape}x{n}")
}

/// A place in its parent, in metres: along the fixture, and up.
fn moved(x: f32, z: f32) -> String {
    format!("{{1,0,0,{x}}}{{0,1,0,0}}{{0,0,1,{z}}}{{0,0,0,1}}")
}

/// The models, and every mode's shape.
pub fn write(xml: &mut String, trees: &[Tree]) {
    xml.push_str("<Models>\n");
    for (name, [length, width, height], looks) in MODELS {
        let _ = writeln!(xml, "<Model Name=\"{name}\" Length=\"{length}\" Width=\"{width}\" Height=\"{height}\" PrimitiveType=\"{looks}\"/>");
    }
    xml.push_str("</Models>\n<Geometries>\n");
    for tree in trees {
        tree.write(xml);
    }
    xml.push_str("</Geometries>\n");
}
