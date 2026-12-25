//! What the phones display, as the JSON text their page understands
//! (`crates/sl-remote/page/remote.js`): the lists (banks, scenes, cues,
//! groups, palettes), numbered so that an order about lists that changed
//! since can be told apart, then what plays right now.
//!
//! Built by `Remote::tell` a few times a second while a phone is there.

use serde_json::{Value as Json, json};

use crate::bank_cells;
use crate::fixtures::Attribute;
use crate::model::{Cell, Clip, Show, TriggerMode, attr_setting};

/// Longest name sent, in characters.
const MAX_NAME: usize = 60;

/// The show's lists as last sent.
#[derive(Debug, Default)]
pub(super) struct Lists {
    /// One more each time they change.
    number: u32,
    /// Their text: members of a JSON object, without its braces.
    text: String,
}

impl Lists {
    /// Their number, given back by orders that name a place in them.
    pub(super) const fn number(&self) -> u32 {
        self.number
    }

    /// Reads the show's lists; a change gives them another number.
    pub(super) fn follow(&mut self, show: &Show) {
        let text = lists(show);
        if text != self.text {
            self.number = self.number.wrapping_add(1);
            self.text = text;
        }
    }
}

/// The whole text for the phones.
pub(super) fn text(show: &Show, lists: &Lists) -> String {
    let playing: Vec<usize> = show.active_cues.iter().map(|(index, _)| *index).collect();
    let levels: Vec<Option<f32>> = std::iter::once(level(show, 0..show.elements.len())).chain((0..show.groups.len()).map(|g| level(show, show.group_members(g)))).collect();
    let live = json!({
        "t": "show",
        "r": lists.number,
        "scene": show.current_scene,
        "next": show.next_scene(),
        "on": playing,
        "master": show.master,
        "blackout": show.blackout,
        // Lit lasers: the phone offers to cut them, never to light them.
        "laser": show.has_laser() && show.laser_on,
        "bpm": show.bpm,
        "auto": show.auto.on,
        "wait": show.auto_waits_for().map(f64::ceil),
        "levels": levels,
    });
    format!("{{{},{}}}", members(&live), lists.text)
}

/// The intensity the first of `fixtures` that has one is set to, before
/// tempo effects.
fn level(show: &Show, fixtures: impl IntoIterator<Item = usize>) -> Option<f32> {
    let first = fixtures.into_iter().find(|i| show.has_attribute(*i, Attribute::Dimmer))?;
    show.base_number(attr_setting(first, Attribute::Dimmer)).filter(|v| v.is_finite())
}

/// The lists: `n` name, `c` colour, `b` bank, `p` place in the bank (line
/// by line), `held`: a cue played while touched.
fn lists(show: &Show) -> String {
    let cell = |clip: Clip, name: &str, cell: Option<Cell>| {
        let cell = cell.unwrap_or_default();
        let place = cell.row.saturating_mul(1000).saturating_add(cell.column);
        (short(name), bank_cells::tint(cell, clip).map(css), cell.bank, place)
    };
    let scenes: Vec<Json> = (0_usize..)
        .zip(&show.scenes)
        .map(|(i, scene)| {
            let (name, color, bank, place) = cell(Clip::Scene(i), &scene.name, scene.cell);
            json!({ "n": name, "c": color, "b": bank, "p": place })
        })
        .collect();
    let cues: Vec<Json> = (0_usize..)
        .zip(&show.cues)
        .map(|(i, cue)| {
            let (name, color, bank, place) = cell(Clip::Cue(i), &cue.name, cue.cell);
            json!({ "n": name, "c": color, "b": bank, "p": place, "held": cue.trigger == TriggerMode::Held })
        })
        .collect();
    // `f`: how many fixtures it has; the page hides a group without any.
    let groups: Vec<Json> = (0_usize..).zip(&show.groups).map(|(g, group)| json!({ "n": short(&group.name), "f": show.group_members(g).count() })).collect();
    let palettes: Vec<Json> = show.palettes.iter().map(|p| json!({ "n": short(&p.name), "c": p.color.map(css) })).collect();
    let banks: Vec<String> = show.banks.iter().map(|name| short(name)).collect();
    members(&json!({ "banks": banks, "scenes": scenes, "cues": cues, "groups": groups, "palettes": palettes }))
}

/// A JSON object's text without its braces.
fn members(object: &Json) -> String {
    let text = object.to_string();
    text.strip_prefix('{').and_then(|t| t.strip_suffix('}')).unwrap_or_default().to_owned()
}

fn short(name: &str) -> String {
    name.chars().take(MAX_NAME).collect()
}

fn css(color: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}
