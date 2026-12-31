//! The pixels of an Open Fixture Library sheet: their names, by count or
//! one by one, their groups, and the order a mode repeats its channels in.

use std::cmp::Ordering;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Ordered, PIXEL};

/// Pixels read at most: more than a universe holds.
const MAX_PIXELS: usize = 512;

/// The `matrix` of a sheet.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Matrix {
    /// How many along x, y and z.
    pixel_count: Option<[usize; 3]>,
    /// Their names, by z, then y, then x; `null` for a hole.
    pixel_keys: Vec<Vec<Vec<Option<String>>>>,
    pixel_groups: Ordered<Value>,
}

/// One pixel: its name and its place.
struct Pixel {
    key: String,
    at: [usize; 3],
}

impl Matrix {
    fn pixels(&self) -> Vec<Pixel> {
        let named = self.pixel_keys.iter().enumerate().flat_map(|(z, rows)| rows.iter().enumerate().flat_map(move |(y, row)| row.iter().enumerate().filter_map(move |(x, key)| Some(Pixel { key: key.clone()?, at: [x, y, z] }))));
        // No pixel along one side is no pixel at all, however many the
        // others say; and no side is longer than what is read.
        let [across, down, deep] = self.pixel_count.filter(|sides| !sides.contains(&0)).unwrap_or_default().map(|side| side.min(MAX_PIXELS));
        // One line of pixels is numbered, a grid says both numbers.
        let name = move |at: [usize; 3]| {
            let [x, y, z] = at.map(|v| v + 1);
            match [across, down, deep].iter().filter(|n| **n > 1).count() {
                0 | 1 => x.max(y).max(z).to_string(),
                2 if deep <= 1 => format!("({x}, {y})"),
                2 if down <= 1 => format!("({x}, {z})"),
                2 => format!("({y}, {z})"),
                _ => format!("({x}, {y}, {z})"),
            }
        };
        let counted = (0..deep).flat_map(move |z| (0..down).flat_map(move |y| (0..across).map(move |x| [x, y, z]))).map(move |at| Pixel { key: name(at), at });
        named.chain(counted).take(MAX_PIXELS).collect()
    }

    /// Every name a template may be filled in with: pixels, then groups.
    pub fn every_key(&self) -> Vec<String> {
        self.pixels().into_iter().map(|p| p.key).chain(self.pixel_groups.0.iter().map(|(name, _)| name.clone())).take(2 * MAX_PIXELS).collect()
    }

    /// Whether this name is a group of all the pixels.
    pub fn is_everything(&self, key: &str) -> bool {
        match self.pixel_groups.0.iter().find(|(name, _)| name == key) {
            Some((_, Value::String(all))) => all == "all",
            Some((_, Value::Array(keys))) => keys.len() >= self.pixels().len(),
            _ => false,
        }
    }

    /// The channel keys a mode's « matrixChannels » block stands for;
    /// `None` for a slot without a template.
    pub fn repeated(&self, block: &Map<String, Value>) -> Vec<Option<String>> {
        let templates: Vec<Option<&str>> = block.get("templateChannels").and_then(Value::as_array).map(|list| list.iter().map(Value::as_str).collect()).unwrap_or_default();
        let pixels = match block.get("repeatFor") {
            Some(Value::Array(keys)) => keys.iter().filter_map(Value::as_str).map(str::to_owned).take(MAX_PIXELS).collect(),
            Some(Value::String(order)) => self.in_order(order),
            _ => self.in_order("eachPixelXYZ"),
        };
        let filled = |template: &Option<&str>, pixel: &str| template.map(|t| t.replace(PIXEL, pixel));
        if block.get("channelOrder").and_then(Value::as_str) == Some("perChannel") {
            templates.iter().flat_map(|t| pixels.iter().map(move |p| filled(t, p))).take(super::MAX_SLOTS).collect()
        } else {
            pixels.iter().flat_map(|p| templates.iter().map(move |t| filled(t, p))).take(super::MAX_SLOTS).collect()
        }
    }

    /// The pixels in the order a mode asks: `eachPixelXYZ` (x runs
    /// first), any other order of the axes, `eachPixelABC` (by name) or
    /// `eachPixelGroup`.
    fn in_order(&self, order: &str) -> Vec<String> {
        let axes = order.strip_prefix("eachPixel").unwrap_or("XYZ");
        if axes == "Group" {
            return self.pixel_groups.0.iter().map(|(name, _)| name.clone()).collect();
        }
        let mut pixels = self.pixels();
        if axes == "ABC" {
            pixels.sort_by(|a, b| by_name(&a.key, &b.key));
        } else {
            // The last axis named changes slowest.
            let rank = |p: &Pixel| -> Vec<usize> { axes.chars().rev().filter_map(|axis| p.at.get("XYZ".find(axis)?).copied()).collect() };
            pixels.sort_by_key(rank);
        }
        pixels.into_iter().map(|p| p.key).collect()
    }
}

/// By name, numbers in them counted as numbers: « Tête 2 », « Tête 10 ».
fn by_name(a: &str, b: &str) -> Ordering {
    let pieces = |text: &str| -> Vec<(u64, String)> {
        let mut pieces: Vec<(u64, String)> = Vec::new();
        let mut digits = String::new();
        for c in text.chars() {
            if c.is_ascii_digit() {
                digits.push(c);
                continue;
            }
            if !digits.is_empty() {
                pieces.push((digits.parse().unwrap_or(u64::MAX), String::new()));
                digits.clear();
            }
            match pieces.last_mut() {
                Some((u64::MAX, words)) => words.push(c),
                _ => pieces.push((u64::MAX, c.to_string())),
            }
        }
        if !digits.is_empty() {
            pieces.push((digits.parse().unwrap_or(u64::MAX), String::new()));
        }
        pieces
    };
    pieces(a).cmp(&pieces(b))
}
