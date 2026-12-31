//! Reads a QLC+ fixture definition (« .qxf », Apache 2.0 licence): the
//! files of the QLC+ program's own library, and those its fixture editor
//! writes. softlight ships none of them.
//!
//! A QLC+ channel says what it is by a preset (« IntensityMasterDimmer »)
//! or by a group (« Shutter ») with named ranges; a fine channel is one of
//! its own, joined here to its coarse one by preset, else by what it is and
//! where it sits. Heads are softlight's pixels.
//!
//! Called by `read_file` (`lib.rs`), on the caller's thread.

use std::collections::{BTreeMap, HashMap, HashSet};

use roxmltree::{Document, Node};
use sl_show::FixtureType;
use sl_show::fixture_type::Mode;
use sl_show::functions::{Slot as WheelSlot, Wheel};

use crate::course::{Course, Part, Slot, UNUSED, Values, short};
use crate::{LibraryError, Sheet};

/// What a channel or a range is, from its preset, its group, its name.
mod meaning;

use meaning::Kind;

/// Slots of a mode read at most: one more than fit, so that a mode that is
/// too long is refused, not cut.
const MAX_SLOTS: usize = sl_dmx::DMX_SLOTS + 1;
/// Slots of a wheel, as many as a show file holds (`sl-store`).
const MAX_WHEEL_SLOTS: usize = 256;

/// One channel of the definition.
#[derive(Debug, Clone)]
struct ChannelSheet {
    name: String,
    /// The fine byte of another channel.
    fine: bool,
    kind: Kind,
    parts: Vec<Part>,
    home: Option<u32>,
}

/// Reads a definition's text.
pub fn parse(xml: &str) -> Result<Sheet, LibraryError> {
    let unreadable = |e: &dyn std::fmt::Display| LibraryError::Unreadable(format!("fiche QLC+ : {e}"));
    // The document type its files begin with is taken, not what one can
    // make of it: a few bytes that unfold into gigabytes.
    if xml.contains("<!ENTITY") {
        return Err(unreadable(&"elle contient des entités, qu'aucune vraie fiche n'utilise"));
    }
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..roxmltree::ParsingOptions::default() };
    let document = Document::parse_with_options(xml.trim_start_matches('\u{feff}'), options).map_err(|e| unreadable(&e))?;
    let fixture = document.root_element();
    if !fixture.has_tag_name_any("FixtureDefinition") {
        return Err(unreadable(&"ce n'est pas une définition de projecteur"));
    }
    let said = |name: &str| child(fixture, name).and_then(|n| n.text()).map(short).filter(|t| !t.is_empty());
    let mut wheels = Vec::new();
    let channels: BTreeMap<String, ChannelSheet> = kinds(fixture).into_iter().filter_map(|(node, kind)| channel(node, kind, &mut wheels)).map(|c| (c.name.clone(), c)).collect();
    let (mut modes, mut warnings) = (Vec::new(), Vec::new());
    for (number, node) in children(fixture, "Mode").enumerate() {
        let name = node.attribute("Name").map_or_else(|| format!("Mode {}", number + 1), short);
        let slots = slots(node, &channels, &name, &mut warnings);
        crate::keep_mode(Mode { name, channels: crate::course::channels(&slots) }, &mut modes, &mut warnings);
    }
    let fixture_type = FixtureType { manufacturer: said("Manufacturer").unwrap_or_else(|| crate::UNKNOWN_MAKER.to_owned()), name: said("Model").unwrap_or_else(|| "Sans nom".to_owned()), modes, wheels };
    let laser = said("Type").is_some_and(|t| t == "Laser");
    crate::finish(fixture_type, laser, warnings)
}

/// Tag names whatever the file's namespace.
trait AnyNamespace {
    fn has_tag_name_any(&self, name: &str) -> bool;
}

impl AnyNamespace for Node<'_, '_> {
    fn has_tag_name_any(&self, name: &str) -> bool {
        self.is_element() && self.tag_name().name() == name
    }
}

fn children<'a, 'input>(node: Node<'a, 'input>, name: &'a str) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children().filter(move |n| n.has_tag_name_any(name))
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|n| n.has_tag_name_any(name))
}

/// Whether a channel is marked as the fine byte of another.
fn marked_fine(node: Node<'_, '_>) -> bool {
    node.attribute("Preset").is_some_and(|p| p.ends_with("Fine")) || child(node, "Group").and_then(|g| g.attribute("Byte")).is_some_and(|b| b.trim() == "1")
}

/// Whether its name says so too: some definitions mark ordinary channels
/// by mistake.
fn named_fine(name: &str) -> bool {
    let name = name.to_lowercase();
    ["fine", "16", "lsb", "ultra"].iter().any(|w| name.contains(w))
}

/// Every channel with what it is, the wheels numbered: the second gobo
/// wheel of a fixture is « Gobo2 ». softlight turns the gobos of the
/// first one: a wheel said to be of rotating gobos comes first.
fn kinds<'a, 'input>(fixture: Node<'a, 'input>) -> Vec<(Node<'a, 'input>, Kind)> {
    let mut kinds: Vec<(Node<'a, 'input>, Kind)> = children(fixture, "Channel").map(|node| (node, meaning::channel(node))).collect();
    // Without lamps or filters to mix, colours are a wheel's.
    if !kinds.iter().any(|(_, k)| k.attribute.starts_with("ColorAdd_") || k.attribute == "ColorMixer") {
        for (_, kind) in kinds.iter_mut().filter(|(_, k)| k.attribute == "ColorMacro1") {
            *kind = Kind { attribute: "Color1".to_owned(), base: "Color1", family: Some("Color"), ..kind.clone() };
        }
    }
    let mut order: Vec<usize> = (0..kinds.len()).collect();
    let rotating = |i: &usize| kinds.get(*i).is_some_and(|(node, kind)| kind.wheel && node.attribute("Name").is_some_and(|n| n.to_lowercase().contains("rotat")));
    order.sort_by_key(|i| !rotating(i));
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for i in order {
        let Some((node, kind)) = kinds.get_mut(i) else { continue };
        let Some(family) = kind.family.filter(|_| !(marked_fine(*node) && node.attribute("Name").is_some_and(named_fine))) else { continue };
        let count = counts.entry(family).or_insert(0);
        *count += 1;
        kind.attribute = kind.attribute.replacen('1', &count.to_string(), 1);
    }
    kinds
}

fn channel(node: Node<'_, '_>, kind: Kind, wheels: &mut Vec<Wheel>) -> Option<ChannelSheet> {
    let name = node.attribute("Name").map(str::to_owned)?;
    let preset = node.attribute("Preset").unwrap_or_default();
    let ranges: Vec<Node<'_, '_>> = children(node, "Capability").collect();
    let fine = marked_fine(node);
    let wheel = if fine { None } else { wheel_of(&name, &ranges, &kind) };
    let wheel = wheel.and_then(|w| {
        let index = u16::try_from(wheels.len()).ok()?;
        wheels.push(w);
        Some(index)
    });
    let mut parts: Vec<Part> = ranges.iter().filter_map(|r| meaning::range(*r, &kind)).collect();
    if let Some(wheel) = wheel {
        for (part, slot) in parts.iter_mut().zip(0u16..).take(MAX_WHEEL_SLOTS) {
            (part.wheel, part.slot) = (Some(wheel), Some(slot));
        }
    }
    parts.sort_by_key(|p| p.from);
    if parts.is_empty() || meaning::says_nothing(preset, &parts) {
        parts = vec![Part::named(&kind.attribute, "", (0, u32::MAX))];
    }
    let home = node.attribute("Default").and_then(|d| d.trim().parse().ok()).or(kind.home);
    Some(ChannelSheet { name, fine, kind, parts, home })
}

/// The wheel a channel of gobos or colours turns: one slot per range, with
/// its colour when the definition gives it. `None` when nothing is there
/// to show (a colour mixing, a rotation).
fn wheel_of(name: &str, ranges: &[Node<'_, '_>], kind: &Kind) -> Option<Wheel> {
    if !kind.wheel || ranges.iter().filter(|r| meaning::shows_a_slot(**r)).count() < 2 {
        return None;
    }
    let slot = |r: &Node<'_, '_>| {
        let first = r.attribute("Res1").or_else(|| r.attribute("Color")).and_then(crate::hex_color);
        let two = r.attribute("Res2").or_else(|| r.attribute("Color2")).and_then(crate::hex_color).is_some();
        WheelSlot { name: range_name(*r), color: first.filter(|_| !two), image: None }
    };
    Some(Wheel { name: short(name), slots: ranges.iter().take(MAX_WHEEL_SLOTS).map(slot).collect() })
}

/// What a range is called: its text, its aliases aside.
fn range_name(range: Node<'_, '_>) -> String {
    short(range.children().find(Node::is_text).and_then(|t| t.text()).unwrap_or_default())
}

/// A mode's slots, in order, each head's channels in its cell.
fn slots(mode: Node<'_, '_>, channels: &BTreeMap<String, ChannelSheet>, name: &str, warnings: &mut Vec<String>) -> Vec<Slot> {
    let places: BTreeMap<usize, &str> = children(mode, "Channel").filter_map(|c| Some((c.attribute("Number")?.trim().parse().ok()?, c.text()?))).filter(|(number, _)| *number < MAX_SLOTS).collect();
    let count = places.keys().next_back().map_or(0, |last| last + 1);
    let cells = heads(mode);
    let sheets: Vec<Option<&ChannelSheet>> = (0..count).map(|i| channels.get(*places.get(&i)?).or_else(|| channels.get(places.get(&i)?.trim()))).collect();
    let coarse = coarse_of(&sheets);
    let alone = |s: &ChannelSheet| s.fine && named_fine(&s.name);
    let lost = sheets.iter().zip(&coarse).filter(|(s, c)| c.is_none() && s.is_none_or(alone)).count();
    if lost > 0 {
        warnings.push(format!("mode « {name} » : {lost} canal(aux) sans description utilisable, laissés à 0"));
    }
    if channels.values().any(|c| c.kind.aliased) {
        warnings.push(format!("mode « {name} » : des canaux peuvent changer de rôle selon un autre canal ; softlight garde leur rôle de départ"));
    }
    let slot = |(i, sheet): (usize, &Option<&ChannelSheet>)| match (sheet, coarse.get(i).copied().flatten()) {
        (Some(sheet), None) if !alone(sheet) => {
            let values = Values(1);
            Slot::Main { key: i.to_string(), cell: cells.get(&i).copied().unwrap_or(0), course: Course { label: short(&sheet.name), parts: sheet.parts.clone(), values, home: sheet.home.map(|h| values.home(h)) } }
        }
        (Some(_), Some(main)) => Slot::Finer { key: main.to_string(), byte: 1 },
        _ => Slot::Unused,
    };
    sheets.iter().enumerate().map(slot).collect()
}

/// The coarse channel of each fine one, among those without a fine byte
/// yet: the one whose name it repeats (« Gobo 2 » for « Gobo 2 fine »),
/// else one that is the same thing; the nearest before it first. A channel
/// marked fine by mistake has none.
fn coarse_of(sheets: &[Option<&ChannelSheet>]) -> Vec<Option<usize>> {
    let mut paired: HashSet<usize> = HashSet::new();
    let mut found = vec![None; sheets.len()];
    for (at, sheet) in sheets.iter().enumerate() {
        let Some(fine) = sheet.filter(|s| s.fine) else { continue };
        let words = |name: &str| -> HashSet<String> { name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect() };
        let fine_words = words(&fine.name);
        let free = |i: &usize| sheets.get(*i).copied().flatten().filter(|s| !paired.contains(i) && !s.fine && s.kind.base != UNUSED);
        let alike = |i: &usize| free(i).is_some_and(|s| words(&s.name).is_subset(&fine_words));
        let same = |i: &usize| named_fine(&fine.name) && free(i).is_some_and(|s| s.kind.base == fine.kind.base);
        let near = || (0..at).rev().chain(at + 1..sheets.len());
        let main = near().find(alike).or_else(|| near().find(same));
        if let (Some(main), Some(place)) = (main, found.get_mut(at)) {
            paired.insert(main);
            *place = Some(main);
        }
    }
    found
}

/// The cell of each channel (its number in the mode) that belongs to one
/// head only, when there are several heads.
fn heads(mode: Node<'_, '_>) -> HashMap<usize, u16> {
    let heads: Vec<Vec<usize>> = children(mode, "Head").map(|h| children(h, "Channel").filter_map(|c| c.text()?.trim().parse().ok()).collect()).collect();
    let mut cells = HashMap::new();
    if heads.len() < 2 {
        return cells;
    }
    let mut shared = HashSet::new();
    for (cell, channels) in (1u16..).zip(&heads) {
        for channel in channels {
            if cells.insert(*channel, cell).is_some_and(|other| other != cell) {
                shared.insert(*channel);
            }
        }
    }
    cells.retain(|channel, _| !shared.contains(channel));
    cells
}

#[cfg(test)]
mod tests;
