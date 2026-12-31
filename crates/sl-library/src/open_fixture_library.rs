//! Reads a fixture sheet of the Open Fixture Library
//! (open-fixture-library.org, MIT licence): the « .json » file its site
//! offers for each fixture. softlight ships none of them: the user
//! downloads the one they need.
//!
//! The library warns that this format is its own and may change: anything
//! not understood becomes a warning or an unused slot, never a refusal of
//! the whole sheet. Its site also exports QLC+ files, which softlight
//! reads too (`qlc.rs`), should the format move on.
//!
//! Called by `read_file` (`lib.rs`), on the caller's thread.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Map, Value};
use sl_show::FixtureType;
use sl_show::fixture_type::Mode;

use crate::course::{Course, Slot, Values, short};
use crate::{LibraryError, Sheet};

/// What a capability does, as a part of a channel's course.
mod capability;
/// The pixels: their keys, their order, their groups.
mod matrix;
/// The wheels and their slots.
mod wheels;

use matrix::Matrix;
use wheels::Wheels;

/// Slots of a mode read at most: one more than fit, so that a mode that is
/// too long is refused, not cut.
const MAX_SLOTS: usize = sl_dmx::DMX_SLOTS + 1;
/// Names of pixels' channels kept at most: far more than a real sheet has.
const MOST_NAMES: usize = 100_000;

/// An object whose order matters (`serde_json` sorts its maps).
#[derive(Debug)]
struct Ordered<T>(Vec<(String, T)>);

impl<T> Default for Ordered<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Ordered<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Entries<T> {
            type Value = Ordered<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "un objet")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Ordered(entries))
            }
        }
        deserializer.deserialize_map(Entries(std::marker::PhantomData))
    }
}

/// The sheet, as far as softlight reads it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    name: String,
    /// Only in some downloads: the maker is otherwise the folder's name.
    manufacturer_key: Option<Value>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    available_channels: HashMap<String, ChannelSheet>,
    #[serde(default)]
    template_channels: HashMap<String, ChannelSheet>,
    #[serde(default)]
    matrix: Matrix,
    #[serde(default)]
    wheels: Ordered<Value>,
    #[serde(default)]
    modes: Vec<ModeSheet>,
    /// The sheet only names another one.
    redirect_to: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChannelSheet {
    name: Option<String>,
    #[serde(default)]
    fine_channel_aliases: Vec<String>,
    dmx_value_resolution: Option<String>,
    default_value: Option<Value>,
    capability: Option<Map<String, Value>>,
    #[serde(default)]
    capabilities: Vec<Map<String, Value>>,
}

#[derive(Debug, Deserialize)]
struct ModeSheet {
    name: Option<String>,
    #[serde(rename = "shortName")]
    short_name: Option<String>,
    #[serde(default)]
    channels: Vec<Value>,
}

impl ChannelSheet {
    /// How its DMX values are written: as said, else as finely as the
    /// channel can be.
    fn values(&self) -> Values {
        let said = self.dmx_value_resolution.as_deref().and_then(|r| r.strip_suffix("bit")).and_then(|bits| bits.trim().parse::<u32>().ok()).map(|bits| bits / 8);
        let finest = u32::try_from(self.fine_channel_aliases.len()).unwrap_or(3).saturating_add(1);
        Values(said.unwrap_or(finest).clamp(1, 4))
    }

    fn capabilities(&self) -> impl Iterator<Item = &Map<String, Value>> {
        self.capability.iter().chain(&self.capabilities)
    }

    /// The value it rests at: a number, or a percentage of its course.
    fn default(&self) -> Option<sl_show::fixture_type::Home> {
        let values = self.values();
        match self.default_value.as_ref()? {
            Value::Number(n) => n.as_u64().map(|v| values.home(u32::try_from(v).unwrap_or(u32::MAX))),
            Value::String(text) => {
                let percent = text.trim().strip_suffix('%')?.trim().parse::<f64>().ok()?.clamp(0.0, 100.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=65535
                let raw = (percent / 100.0 * f64::from(u16::MAX)).round() as u16;
                Some(sl_show::fixture_type::Home::exact(raw))
            }
            _ => None,
        }
    }
}

/// A channel of the sheet under one of its keys: which one, and of which
/// pixel (its key).
struct Found<'a> {
    sheet: &'a ChannelSheet,
    /// The key of its coarse channel, the pixel's name filled in.
    key: String,
    /// 0: the channel itself; 1 and up: a finer byte.
    byte: usize,
    pixel: Option<String>,
}

/// The placeholder of the pixel's name in a template.
const PIXEL: &str = "$pixelKey";

/// Reads a sheet's text; `folder` is the maker, as the library files it.
pub fn parse(text: &str, folder: Option<&str>) -> Result<Sheet, LibraryError> {
    let fixture: Fixture = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| LibraryError::Unreadable(format!("fiche Open Fixture Library : {e}")))?;
    if let Some(other) = &fixture.redirect_to {
        return Err(LibraryError::Unreadable(format!("cette fiche renvoie à une autre : « {other} »")));
    }
    let mut warnings = Vec::new();
    let wheels = Wheels::read(&fixture.wheels, fixture.available_channels.iter().chain(&fixture.template_channels));
    let index = Index::of(&fixture);
    let mut modes = Vec::new();
    for (number, sheet) in fixture.modes.iter().enumerate() {
        let name = sheet.name.as_deref().or(sheet.short_name.as_deref()).map_or_else(|| format!("Mode {}", number + 1), short);
        let channels = crate::course::channels(&slots((&fixture, &index), sheet, &wheels, &name, &mut warnings));
        crate::keep_mode(Mode { name, channels }, &mut modes, &mut warnings);
    }
    let maker = match &fixture.manufacturer_key {
        Some(Value::String(key)) => Some(key.as_str()),
        _ => folder,
    };
    let fixture_type = FixtureType { manufacturer: maker.map_or_else(|| crate::UNKNOWN_MAKER.to_owned(), maker_name), name: short(&fixture.name), modes, wheels: wheels.all };
    let laser = fixture.categories.iter().any(|c| c == "Laser");
    crate::finish(fixture_type, laser, warnings)
}

/// « american-dj »: « American Dj ».
fn maker_name(key: &str) -> String {
    let word = |w: &str| {
        let mut letters = w.chars();
        letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default()
    };
    short(&key.split(['-', '_', ' ']).filter(|w| !w.is_empty()).map(word).collect::<Vec<_>>().join(" "))
}

/// A mode's slots, in order, the pixels' channels repeated.
fn slots((fixture, index): (&Fixture, &Index<'_>), mode: &ModeSheet, wheels: &Wheels, name: &str, warnings: &mut Vec<String>) -> Vec<Slot> {
    let mut keys: Vec<Option<String>> = Vec::new();
    for item in &mode.channels {
        match item {
            Value::String(key) => keys.push(Some(key.clone())),
            Value::Object(block) => keys.extend(fixture.matrix.repeated(block)),
            _ => keys.push(None),
        }
        if keys.len() > MAX_SLOTS {
            break;
        }
    }
    keys.truncate(MAX_SLOTS);
    let mut cells = Cells::default();
    let mut unknown = Vec::new();
    let slots = keys
        .iter()
        .map(|key| {
            let Some(key) = key else { return Slot::Unused };
            let Some(found) = index.find(key) else {
                unknown.push(key.clone());
                return Slot::Unused;
            };
            if found.byte > 0 {
                return Slot::Finer { key: found.key, byte: found.byte };
            }
            let cell = found.pixel.as_deref().map_or(0, |pixel| cells.number(pixel, &fixture.matrix));
            let label = short(&found.sheet.name.as_deref().unwrap_or(&found.key).replace(PIXEL, found.pixel.as_deref().unwrap_or("")));
            let parts = capability::parts(found.sheet, &found.key, wheels);
            Slot::Main { key: found.key, cell, course: Course { label, parts, values: found.sheet.values(), home: found.sheet.default() } }
        })
        .collect();
    if !unknown.is_empty() {
        warnings.push(format!("mode « {name} » : {} canal(aux) que la fiche ne décrit pas, laissés à 0 ({})", unknown.len(), unknown.iter().take(3).cloned().collect::<Vec<_>>().join(", ")));
    }
    if index.switched(&keys) {
        warnings.push(format!("mode « {name} » : des canaux changent de rôle selon un autre canal ; softlight garde leur rôle de départ"));
    }
    slots
}

/// The number of each pixel met in a mode, from 1, in the order of its
/// channels; the group of every pixel is the whole fixture (0).
#[derive(Debug, Default)]
struct Cells(HashMap<String, u16>);

impl Cells {
    fn number(&mut self, pixel: &str, matrix: &Matrix) -> u16 {
        if matrix.is_everything(pixel) {
            return 0;
        }
        let next = u16::try_from(self.0.len() + 1).unwrap_or(u16::MAX);
        *self.0.entry(pixel.to_owned()).or_insert(next)
    }
}

/// Every channel key a mode may use, worked out once per sheet.
struct Index<'a> {
    channels: &'a HashMap<String, ChannelSheet>,
    /// Finer bytes: alias, channel key, byte.
    finer: HashMap<&'a str, (&'a str, usize)>,
    /// Channels that change role: alias, key in their first role.
    switching: HashMap<String, String>,
    /// Templates with a pixel's name in them, filled in: key, template,
    /// byte, pixel.
    pixels: HashMap<String, (&'a str, &'a ChannelSheet, usize, String)>,
}

impl<'a> Index<'a> {
    fn of(fixture: &'a Fixture) -> Self {
        let mut index = Self { channels: &fixture.available_channels, finer: HashMap::new(), switching: HashMap::new(), pixels: HashMap::new() };
        for (key, sheet) in &fixture.available_channels {
            index.finer.extend(sheet.fine_channel_aliases.iter().zip(1..).map(|(alias, byte)| (alias.as_str(), (key.as_str(), byte))));
            index.switching.extend(switched_by(sheet).into_iter().map(|(alias, key)| (alias.to_owned(), key.to_owned())));
        }
        for pixel in fixture.matrix.every_key() {
            if index.pixels.len() + index.switching.len() > MOST_NAMES {
                break;
            }
            for (key, sheet) in fixture.template_channels.iter().take(MAX_SLOTS) {
                index.switching.extend(switched_by(sheet).into_iter().map(|(alias, key)| (alias.replace(PIXEL, &pixel), key.replace(PIXEL, &pixel))));
                for (byte, name) in std::iter::once(key).chain(&sheet.fine_channel_aliases).enumerate() {
                    index.pixels.insert(name.replace(PIXEL, &pixel), (key, sheet, byte, pixel.clone()));
                }
            }
        }
        index
    }

    fn find(&self, key: &str) -> Option<Found<'a>> {
        // A role may itself be a fine channel; roles do not chain further.
        let key = self.switching.get(key).map_or(key, String::as_str);
        let pixel = self.pixels.get(key);
        // A channel described on its own replaces the pixel's template.
        if let Some((name, sheet)) = self.channels.get_key_value(key) {
            return Some(Found { sheet, key: name.clone(), byte: 0, pixel: pixel.map(|p| p.3.clone()) });
        }
        if let Some((name, byte)) = self.finer.get(key) {
            return Some(Found { sheet: self.channels.get(*name)?, key: (*name).to_owned(), byte: *byte, pixel: None });
        }
        let (template, sheet, byte, pixel) = pixel?;
        Some(Found { sheet, key: template.replace(PIXEL, pixel), byte: *byte, pixel: Some(pixel.clone()) })
    }

    /// Whether a mode uses a channel that changes role.
    fn switched(&self, keys: &[Option<String>]) -> bool {
        keys.iter().flatten().any(|key| self.switching.contains_key(key))
    }
}

/// The channels whose role this one decides, in the role they have while
/// it rests, else in the first role they are given.
fn switched_by(sheet: &ChannelSheet) -> Vec<(&str, &str)> {
    let home = sheet.default().unwrap_or(sl_show::fixture_type::Home::ZERO).raw();
    let holds_home = |c: &&Map<String, Value>| capability::range(c).is_none_or(|(from, to)| (sheet.values().home(from).raw()..=sheet.values().home(to).raw()).contains(&home));
    let mut roles: Vec<(&str, &str)> = Vec::new();
    let resting = sheet.capabilities().filter(holds_home).take(1);
    for given in resting.chain(sheet.capabilities()).filter_map(|c| c.get("switchChannels")?.as_object()) {
        for (alias, key) in given.iter().filter_map(|(alias, key)| Some((alias.as_str(), key.as_str()?))) {
            if !roles.iter().any(|(known, _)| *known == alias) {
                roles.push((alias, key));
            }
        }
    }
    roles
}

#[cfg(test)]
mod tests;
