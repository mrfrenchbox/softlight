//! The geometry tree of a GDTF fixture type, as far as DMX needs it: the
//! `GeometryReference`s that repeat one geometry (an LED bar's pixel, a
//! multi-head's head) and where each repetition's channels go (its
//! `Break`s). A mode's channels on a repeated geometry describe one cell;
//! each reference under the mode's root geometry places them again, and
//! the references, in file order, give the cells their order.
//!
//! Built once per file by `description::parse` (`Geometries::read`), on
//! the caller's thread, then asked per mode and per channel: map lookups
//! and short walks up the tree, nothing more.

use std::collections::{HashMap, HashSet};

use roxmltree::Node;
use sl_show::fixture_type::MAX_CELLS;

/// The channels of a universe, for `dmx_address`.
const UNIVERSE_SLOTS: u32 = 512;

/// Where a reference puts the channels of one DMX break of the geometry
/// it repeats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Break {
    /// The DMX break the channels end up on (1: the fixture's address).
    pub dmx_break: u32,
    /// Where the cell starts, 1-based: a channel at `Offset` o goes to
    /// `offset + o - 1`. `None` when the file's value cannot be read.
    pub offset: Option<u32>,
}

/// One `GeometryReference`: a repetition of a geometry, which is one cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference<'a> {
    /// The geometry it repeats (a top-level geometry, by name).
    pub geometry: &'a str,
    /// Its `Break` children, in file order.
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
            Some(number) => self.breaks.iter().find(|b| b.dmx_break == number).copied(),
        }
    }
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

    /// The references a mode's cells come from, in file order: those under
    /// the mode's root geometry (`root`, its `Geometry` attribute), or all
    /// of the file's when it names none or an unknown one. At most
    /// `MAX_CELLS`; the second value says whether some were left out.
    #[must_use]
    pub fn references(&self, root: Option<&str>) -> (Vec<Reference<'a>>, bool) {
        let under_root = root.and_then(|r| self.by_name.get(r)).map(|root| root.descendants().filter(|n| n.has_tag_name("GeometryReference")).collect::<Vec<_>>());
        let nodes = under_root.unwrap_or_else(|| self.references.clone());
        let limit = usize::from(MAX_CELLS);
        let kept = nodes.iter().take(limit).filter_map(|node| reference(*node)).collect();
        (kept, nodes.len() > limit)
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

/// A `GeometryReference` node read; `None` without the geometry it
/// repeats.
fn reference<'a>(node: Node<'a, '_>) -> Option<Reference<'a>> {
    let geometry = node.attribute("Geometry")?;
    let breaks = node
        .children()
        .filter(|n| n.has_tag_name("Break"))
        .map(|b| Break {
            dmx_break: b.attribute("DMXBreak").and_then(|v| v.trim().parse().ok()).unwrap_or(1),
            offset: b.attribute("DMXOffset").map_or(Some(1), dmx_address),
        })
        .collect();
    Some(Reference { geometry, breaks })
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
