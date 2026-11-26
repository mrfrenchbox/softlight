//! The geometry tree of a GDTF fixture type, as far as DMX needs it: the
//! `GeometryReference`s that repeat one geometry (an LED bar's pixel, a
//! multi-head's head) and where each repetition's channels go (its
//! `Break`s). A mode's channels on a repeated geometry describe one cell;
//! each reference under the mode's root geometry places them again.
//!
//! A repeated geometry may itself hold references (a bar made of segments,
//! each of pixels): the cells are the innermost repetitions, placed at the
//! sum of the addresses on the way. The levels in between must have no
//! channels of their own (`Expanded::groups`): softlight has one level of
//! cells, and says so rather than losing some.
//!
//! Built once per file by `description::parse` (`Geometries::read`), on
//! the caller's thread, then asked per mode and per channel: map lookups
//! and short walks up the tree, nothing more.

use std::collections::{HashMap, HashSet};

use roxmltree::Node;
use sl_show::fixture_type::MAX_CELLS;

/// The channels of a universe, for `dmx_address`.
const UNIVERSE_SLOTS: u32 = 512;
/// Levels of references followed: more make no sense in a fixture, and a
/// file that refers to itself has no end.
const MAX_DEPTH: usize = 4;
/// Nested references walked at most, all levels below the first together: a
/// file that refers to itself many times grows without bound.
const MAX_WALKED: usize = 8 * MAX_CELLS as usize;

/// Where a reference puts the channels of one DMX break of the geometry
/// it repeats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Break {
    /// The channels' own `DMXBreak` this is for.
    pub of_channel: u32,
    /// The DMX break the channels end up on (1: the fixture's address).
    pub dmx_break: u32,
    /// Where the cell starts, 1-based: a channel at `Offset` o goes to
    /// `offset + o - 1`. `None` when the file's value cannot be read.
    pub offset: Option<u32>,
}

/// One repetition of a geometry, placed: one cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference<'a> {
    /// The geometry it repeats (a top-level geometry, by name).
    pub geometry: &'a str,
    /// Its `Break`s, in file order, summed with those of the levels above.
    pub breaks: Vec<Break>,
}

impl Reference<'_> {
    /// The break that places a channel whose `DMXBreak` is `channel_break`
    /// (`None`: "Overwrite", placed by the reference's last break). `None`
    /// when the reference has no such break.
    #[must_use]
    pub fn placement(&self, channel_break: Option<u32>) -> Option<Break> {
        match channel_break {
            None => self.breaks.last().copied(),
            Some(number) => self.breaks.iter().find(|b| b.of_channel == number).copied(),
        }
    }

    /// The breaks of a reference inside this repetition, as the fixture sees
    /// them: the same breaks placed at the addresses of this one.
    fn places(&self, inner: &[Break]) -> Vec<Break> {
        let outside = |b: &Break| self.placement(Some(b.dmx_break)).or_else(|| self.placement(None));
        inner
            .iter()
            .filter_map(|b| {
                let outside = outside(b)?;
                let offset = outside.offset.zip(b.offset).and_then(|(base, inner)| base.checked_add(inner)?.checked_sub(1));
                Some(Break { of_channel: b.of_channel, dmx_break: outside.dmx_break, offset })
            })
            .collect()
    }
}

/// Why a mode's cells cannot be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// References within references, more levels than softlight follows.
    TooDeep,
    /// More references than any fixture has (a file that refers to itself).
    TooMany,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooDeep => write!(f, "cellules imbriquées sur plus de {MAX_DEPTH} niveaux (GeometryReference)"),
            Self::TooMany => write!(f, "trop de cellules imbriquées (GeometryReference) : le fichier se répète lui-même ?"),
        }
    }
}

/// The cells of a mode, and what is around them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Expanded<'a> {
    /// One per cell: the innermost repetitions, in file order.
    pub cells: Vec<Reference<'a>>,
    /// The geometries repeated in between, which hold references: the mode's
    /// channels on them are not read.
    pub groups: HashSet<&'a str>,
    /// More cells than `MAX_CELLS` were left out.
    pub left_out: bool,
}

/// Every named geometry of a fixture type, to find which repeated
/// geometry a channel's geometry belongs to.
#[derive(Debug)]
pub struct Geometries<'a, 'input> {
    /// Each geometry by its name (names are unique in a GDTF file; the
    /// first one wins otherwise).
    by_name: HashMap<&'a str, Node<'a, 'input>>,
    /// The `GeometryReference`s of the whole file, in file order.
    references: Vec<Node<'a, 'input>>,
}

impl<'a, 'input> Geometries<'a, 'input> {
    /// Reads the `Geometries` of a `FixtureType` node.
    #[must_use]
    pub fn read(fixture: Node<'a, 'input>) -> Self {
        let mut by_name = HashMap::new();
        let mut references = Vec::new();
        for geometries in fixture.children().filter(|n| n.has_tag_name("Geometries")) {
            for node in geometries.descendants().filter(Node::is_element) {
                if node.has_tag_name("GeometryReference") {
                    references.push(node);
                }
                if let Some(name) = node.attribute("Name") {
                    by_name.entry(name).or_insert(node);
                }
            }
        }
        Self { by_name, references }
    }

    /// A mode's cells: the repetitions under its root geometry (`root`, its
    /// `Geometry` attribute), or all of the file's when it names none or an
    /// unknown one, the nested ones expanded. At most `MAX_CELLS`.
    pub fn expand(&self, root: Option<&str>) -> Result<Expanded<'a>, Refusal> {
        let under_root = root.and_then(|r| self.by_name.get(r)).map(references_in);
        let mut walk = Walk { geometries: self, found: Expanded::default(), walked: 0 };
        walk.all(under_root.as_deref().unwrap_or(&self.references), None, 1)?;
        Ok(walk.found)
    }

    /// The repeated geometry (one of `repeated`) that a channel on
    /// `geometry` belongs to: that geometry itself or the one it is
    /// part of. `None` for a channel of the fixture as a whole.
    #[must_use]
    pub fn repeated_of(&self, geometry: &str, repeated: &HashSet<&'a str>) -> Option<&'a str> {
        let node = self.by_name.get(geometry)?;
        node.ancestors().take_while(|n| !n.has_tag_name("Geometries")).filter_map(|n| n.attribute("Name")).find_map(|name| repeated.get(name).copied())
    }
}

/// The references under a geometry node, in file order (a geometry repeated
/// elsewhere is not looked into: it is not in the tree).
fn references_in<'a, 'input>(node: &Node<'a, 'input>) -> Vec<Node<'a, 'input>> {
    node.descendants().filter(|n| n.has_tag_name("GeometryReference")).collect()
}

/// The expansion of a mode's references, being made.
struct Walk<'g, 'a, 'input> {
    geometries: &'g Geometries<'a, 'input>,
    found: Expanded<'a>,
    walked: usize,
}

impl<'a, 'input> Walk<'_, 'a, 'input> {
    /// Expands `references`, which are `depth` levels down; `outside` is the
    /// repetition they are in (none at the first level).
    fn all(&mut self, references: &[Node<'a, 'input>], outside: Option<&Reference<'a>>, depth: usize) -> Result<(), Refusal> {
        if depth > MAX_DEPTH {
            return Err(Refusal::TooDeep);
        }
        for node in references {
            // The first level is as long as the file; the others multiply.
            self.walked += usize::from(depth > 1);
            if self.walked > MAX_WALKED {
                return Err(Refusal::TooMany);
            }
            let Some(geometry) = node.attribute("Geometry") else { continue };
            let own = breaks_of(*node);
            let breaks = outside.map_or_else(|| own.clone(), |o| o.places(&own));
            self.one(Reference { geometry, breaks }, depth)?;
        }
        Ok(())
    }

    /// One repetition: a cell, or the group of those inside it.
    fn one(&mut self, reference: Reference<'a>, depth: usize) -> Result<(), Refusal> {
        let inside = self.geometries.by_name.get(reference.geometry).map(references_in).unwrap_or_default();
        if !inside.is_empty() {
            self.found.groups.insert(reference.geometry);
            return self.all(&inside, Some(&reference), depth + 1);
        }
        if self.found.cells.len() < usize::from(MAX_CELLS) {
            self.found.cells.push(reference);
        } else {
            self.found.left_out = true;
        }
        Ok(())
    }
}

/// The `Break` children of a `GeometryReference`, in file order.
fn breaks_of(node: Node<'_, '_>) -> Vec<Break> {
    node.children()
        .filter(|n| n.has_tag_name("Break"))
        .map(|b| {
            let number = b.attribute("DMXBreak").and_then(|v| v.trim().parse().ok()).unwrap_or(1);
            Break { of_channel: number, dmx_break: number, offset: b.attribute("DMXOffset").map_or(Some(1), dmx_address) }
        })
        .collect()
}

/// A GDTF DMX address: "5", or "2.5" (universe 2, channel 5, so 517).
/// `None` when it cannot be read or is 0.
#[must_use]
pub fn dmx_address(text: &str) -> Option<u32> {
    let text = text.trim();
    let address = match text.split_once('.') {
        Some((universe, channel)) => {
            let universe: u32 = universe.trim().parse().ok()?;
            let channel: u32 = channel.trim().parse().ok()?;
            universe.checked_sub(1)?.checked_mul(UNIVERSE_SLOTS)?.checked_add(channel)?
        }
        None => text.parse().ok()?,
    };
    (address > 0).then_some(address)
}
