//! The wheels of an Open Fixture Library sheet: their slots with names and
//! colours (its gobo pictures are other files, not in the sheet), and
//! which number each has among those of its kind.

use std::collections::HashMap;

use serde_json::{Map, Value};
use sl_show::functions::{Slot, Wheel};

use super::{ChannelSheet, Ordered};
use crate::course::short;

/// As many as a show file holds (`sl-store`).
const MAX_WHEELS: usize = 32;
const MAX_SLOTS: usize = 256;

/// What a wheel carries, by its GDTF name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Color,
    Gobo,
    Prism,
    Animation,
}

/// One wheel, as the capabilities refer to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Known {
    /// Its place in the type's wheels.
    pub index: u16,
    pub kind: Kind,
    /// From 1, among those of its kind.
    pub number: usize,
}

/// Every wheel of the sheet.
#[derive(Debug, Default)]
pub struct Wheels {
    pub all: Vec<Wheel>,
    known: HashMap<String, Known>,
}

impl Wheels {
    pub fn read<'a>(sheet: &Ordered<Value>, channels: impl Iterator<Item = (&'a String, &'a ChannelSheet)>) -> Self {
        let turning = with_turning_slots(channels);
        // softlight turns the gobos of the first wheel: the one whose
        // gobos turn comes first.
        let mut entries: Vec<&(String, Value)> = sheet.0.iter().take(MAX_WHEELS).collect();
        entries.sort_by_key(|(name, _)| !turning.contains(name));
        let mut counts: HashMap<Kind, usize> = HashMap::new();
        let mut wheels = Self::default();
        for ((name, wheel), index) in entries.into_iter().zip(0u16..) {
            let slots: Vec<&Map<String, Value>> = wheel.get("slots").and_then(Value::as_array).map(|s| s.iter().filter_map(Value::as_object).take(MAX_SLOTS).collect()).unwrap_or_default();
            let kind = kind(&slots);
            let number = counts.entry(kind).or_insert(0);
            *number += 1;
            wheels.known.insert(name.clone(), Known { index, kind, number: *number });
            wheels.all.push(Wheel { name: short(name), slots: slots.iter().enumerate().map(|(i, s)| slot(i, s)).collect() });
        }
        wheels
    }

    /// The wheel of a capability: the one it names (the first, if
    /// several), else the one named like its channel.
    pub fn of(&self, capability: &Map<String, Value>, channel: &str) -> Option<Known> {
        let named = match capability.get("wheel") {
            Some(Value::String(name)) => name.as_str(),
            Some(Value::Array(names)) => names.first().and_then(Value::as_str).unwrap_or(channel),
            _ => channel,
        };
        self.known.get(named).copied()
    }

    /// The name of a wheel's slot (from 0).
    pub fn slot_name(&self, wheel: Known, slot: u16) -> Option<&str> {
        Some(self.all.get(usize::from(wheel.index))?.slots.get(usize::from(slot))?.name.as_str())
    }
}

/// The wheels whose slots turn, by name.
fn with_turning_slots<'a>(channels: impl Iterator<Item = (&'a String, &'a ChannelSheet)>) -> Vec<String> {
    let mut turning = Vec::new();
    for (key, sheet) in channels {
        for capability in sheet.capabilities().filter(|c| c.get("type").and_then(Value::as_str) == Some("WheelSlotRotation")) {
            match capability.get("wheel") {
                Some(Value::String(name)) => turning.push(name.clone()),
                Some(Value::Array(names)) => turning.extend(names.iter().filter_map(Value::as_str).map(str::to_owned)),
                _ => turning.push(key.clone()),
            }
        }
    }
    turning
}

/// What a wheel carries: what most of its slots are.
fn kind(slots: &[&Map<String, Value>]) -> Kind {
    let count = |types: &[&str]| slots.iter().filter(|s| s.get("type").and_then(Value::as_str).is_some_and(|t| types.contains(&t))).count();
    let kinds = [(Kind::Gobo, count(&["Gobo"])), (Kind::Color, count(&["Color"])), (Kind::Prism, count(&["Prism"])), (Kind::Animation, count(&["AnimationGoboStart"]))];
    kinds.into_iter().rev().max_by_key(|(_, n)| *n).map_or(Kind::Gobo, |(kind, _)| kind)
}

fn slot(index: usize, sheet: &Map<String, Value>) -> Slot {
    let text = |name: &str| sheet.get(name).and_then(Value::as_str).filter(|t| !t.trim().is_empty());
    let kind = text("type").unwrap_or_default();
    let name = text("name").map(str::to_owned).unwrap_or_else(|| match kind {
        "Open" => "Ouvert".to_owned(),
        "Closed" => "Fermé".to_owned(),
        "Color" => format!("Couleur {index}"),
        "Gobo" => format!("Gobo {index}"),
        "Prism" => format!("Prisme {index}"),
        "Iris" => format!("Iris {index}"),
        "Frost" => format!("Frost {index}"),
        "AnimationGoboEnd" => "Animation (fin)".to_owned(),
        _ => format!("Position {}", index + 1),
    });
    let colors: Vec<&str> = sheet.get("colors").and_then(Value::as_array).map(|c| c.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    // A filter of several colours has none to show.
    let color = match colors.as_slice() {
        [one] => crate::hex_color(one),
        _ => (kind == "Open").then_some([255; 3]),
    };
    Slot { name: short(&name), color, image: None }
}
