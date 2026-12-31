//! « Essayer les canaux »: while it is on, each line of the table has a
//! fader that goes straight to the real fixture, whatever the show plays
//! (`channel_test.rs`, which also keeps it from lighting anything the
//! blackout, the master, Live or the laser switch cut). It is always asked
//! for by hand, starts with every channel at rest, and stops when the type
//! is closed or another panel chosen.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_library::draft::{DraftMode, Place};
use sl_show::{Address, FixtureId, Patch};

use super::{Around, Open};
use crate::channel_test::{ChannelTest, held};
use crate::model::Show;
use crate::patch_bridge::address_text;
use crate::theme;

/// The trial's state.
#[derive(Debug)]
pub struct Trying {
    on: bool,
    /// The fixture of the patch it is for; `None`: whatever is at `address`.
    fixture: Option<FixtureId>,
    address: Address,
    /// One level per channel of the mode.
    levels: Vec<u8>,
    /// It was put in the show (`Show::channel_test`) at the last frame.
    sent: bool,
}

impl Default for Trying {
    fn default() -> Self {
        Self { on: false, fixture: None, address: Address { universe: 1, channel: 1 }, levels: Vec::new(), sent: false }
    }
}

impl Trying {
    /// A trial on, at rest, for `fixture`.
    pub fn started(fixture: Option<FixtureId>) -> Self {
        Self { on: true, fixture, ..Self::default() }
    }

    /// Whether the faders are shown.
    pub const fn is_on(&self) -> bool {
        self.on
    }

    /// Ends the trial when the show no longer has the test it was given:
    /// another panel was chosen, Live, another show. Asked before the
    /// frame gives it again: it never starts by itself.
    pub fn end_if_taken_away(&mut self, show: &Show) {
        if self.sent && show.channel_test.is_none() {
            *self = Self::default();
        }
    }

    /// The level of a line of `mode`; the first pixel's for a pixel's.
    pub fn level(&self, mode: &DraftMode, place: Place) -> u8 {
        self.levels.get(mode.first(place)).copied().unwrap_or(0)
    }

    /// Sets the level of a line, on every pixel for a pixel's.
    pub fn set(&mut self, mode: &DraftMode, place: Place, level: u8) {
        let size = mode.pixels.as_ref().filter(|_| place.pixel).map_or((1, 1), |p| (p.rows.len(), usize::from(p.count)));
        for pixel in 0..size.1 {
            if let Some(slot) = self.levels.get_mut(mode.first(place) + pixel * size.0) {
                *slot = level;
            }
        }
    }

    /// The test to send now. A mode that got longer or shorter starts from
    /// rest again: its faders are not the same channels any more. A
    /// fixture that left the patch or its address ends the trial.
    pub fn test(&mut self, mode: Option<&DraftMode>, laser: bool, patch: &Patch) -> Option<ChannelTest> {
        let Some(mode) = mode.filter(|_| self.on) else {
            // Its mode is gone: over.
            self.on = false;
            return None;
        };
        if let Some(id) = self.fixture {
            let Some(address) = patch.fixture(id).and_then(|f| f.address) else {
                self.on = false;
                return None;
            };
            self.address = address;
        }
        if self.levels.len() != mode.count() {
            self.levels = mode.resting();
        }
        self.sent = true;
        Some(ChannelTest { address: self.address, fixture: self.fixture, levels: self.levels.clone(), laser })
    }
}

/// The button and, while it is on, the fixture it is for and why nothing
/// comes out.
pub fn bar(ui: &mut Ui, show: &Show, open: &mut Open, around: &Around<'_>) {
    let patch = around.patch.patch();
    let allowed = show.patch_editable();
    let button = crate::widgets::choice_button(open.trying.on, &format!("{} Essayer les canaux", icon::SLIDERS));
    let button = ui.add_enabled(allowed, button).on_hover_text("Un curseur par canal, envoyé directement au vrai projecteur : pour voir ce que fait chaque canal");
    if button.on_disabled_hover_text(crate::edit_rules::PATCH_LOCKED).clicked() {
        open.trying = if open.trying.on { Trying::default() } else { Trying::started(likely(open, show, patch)) };
    }
    if !open.trying.on {
        return;
    }
    target(ui, &mut open.trying, patch);
    if ui.button("Tout au repos").on_hover_text("Remet chaque canal à sa valeur de repos").clicked() {
        open.trying.levels.clear();
    }
    let test = open.draft.modes.get(open.mode).and_then(|m| open.trying.test(Some(m), open.draft.laser, patch));
    let universe = open.trying.address.universe;
    let sent = around.patch.outputs();
    let why = if !around.dmx_on {
        Some("le DMX est coupé : allume-le en haut".to_owned())
    } else if sent.routes_of(universe).next().is_none() && sent.usb_of(universe).next().is_none() {
        Some(format!("l'univers {universe} ne sort nulle part (vue Interfaces)"))
    } else {
        test.and_then(|t| held(show, &t)).map(str::to_owned)
    };
    match why {
        Some(why) => ui.label(RichText::new(format!("{} {why}", icon::WARNING)).small().color(theme::WARN)),
        None => ui.label(RichText::new("en direct").small().color(theme::OK)),
    };
}

/// The fixture a trial is most likely for: the one selected on the plan,
/// else the first of the type that was opened.
fn likely(open: &Open, show: &Show, patch: &Patch) -> Option<FixtureId> {
    let patched = |id: &FixtureId| patch.fixture(*id).is_some_and(|f| f.address.is_some());
    let selected = show.selection.iter().filter_map(|i| show.elements.get(*i)?.fixture).map(FixtureId).find(patched);
    let of_type = || {
        let (index, ..) = open.origin.in_show.as_ref()?;
        patch.fixtures.iter().filter(|f| f.fixture_type == *index).map(|f| f.id).find(patched)
    };
    selected.or_else(of_type)
}

/// The choice of the fixture, or of an address.
fn target(ui: &mut Ui, trying: &mut Trying, patch: &Patch) {
    let name = |f: &sl_show::Fixture| format!("{} · {}", f.name, address_text(f.address));
    let shown = trying.fixture.and_then(|id| patch.fixture(id)).map_or_else(|| "À une adresse".to_owned(), name);
    let before = (trying.fixture, trying.address);
    egui::ComboBox::from_id_salt("projecteur à essayer").selected_text(shown).width(190.0).show_ui(ui, |ui| {
        ui.selectable_value(&mut trying.fixture, None, "À une adresse…");
        for fixture in patch.fixtures.iter().filter(|f| f.address.is_some()) {
            ui.selectable_value(&mut trying.fixture, Some(fixture.id), name(fixture));
        }
    });
    if trying.fixture.is_none() {
        let universe = ui.add(egui::DragValue::new(&mut trying.address.universe).range(1..=u16::MAX).prefix("U"));
        let channel = ui.add(egui::DragValue::new(&mut trying.address.channel).range(1..=512u16));
        universe.on_hover_text("Univers");
        channel.on_hover_text("Adresse de départ du projecteur, de 1 à 512");
    }
    if (trying.fixture, trying.address) != before {
        // Another fixture never gets what the last one was left at, nor
        // those at the addresses passed through on the way.
        trying.levels.clear();
    }
}
