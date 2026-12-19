//! The gamepads in the application: `Pads`, owned by `DesignApp`, between
//! the background threads that read them (`sl_gamepad::Hub`) and the show.
//!
//! `input` runs at the start of every tick, after the MIDI controllers and
//! before the show is played (`tick.rs`, and `DesignApp::prepare_frame`
//! for the window's own tick), so pads work with the window hidden. It
//! drains what the pads sent (bounded, never waits), follows each pad
//! (`sl_gamepad::Tracker`), then:
//! - a button pressed does what the show's map says (`pads/mapping.rs`):
//!   Go, Flash, blackout, tap, colour and gobo slots (`pads/slots.rs`),
//!   the next group, « Revenir à la scène » (`pads/actions.rs`), or a
//!   setting learnt from the inspector; while a setting waits to be
//!   learnt (`Show::midi_learn`, shared with MIDI), the first button or
//!   trigger pressed takes it instead;
//! - the sticks and triggers act for as long as they are pushed, at a
//!   speed that follows the push (rate control), for the time since the
//!   last tick.
//!
//! Everything is set as a controller does (held by hand over the cues,
//! never a step of the undo history). A pad unplugged lets go of what its
//! buttons held. The Interfaces view reads `rows` and `problems`; the
//! status bar `take_messages`.

pub mod actions;
pub mod mapping;
pub mod slots;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use sl_gamepad::{Button, Edge, Hub, Incoming, PadId, PadState, Source, Stick, Tracker, Trigger};

use crate::midi::{Drives, give_back::{self, Lent}};
use crate::midi::MidiTarget;
use crate::model::{Show, TriggerMode};
use mapping::{PadAction, PadInput};
use slots::Wheel;

/// Changes applied in one tick at most; the rest waits for the next one.
const PER_TICK: usize = 1024;
/// The longest time a stick acts for in one tick, in seconds: after a
/// pause (a stuck window, a sleeping computer) the heads never leap.
const MAX_STEP: f64 = 0.1;
/// A pad's light stays on this long after it sent something.
const ACTIVITY_LIGHT: Duration = Duration::from_millis(120);
/// A trigger counts as pressed past this depth (to learn it, or to fire
/// a moment learnt on it).
const PUSHED: f32 = 0.5;
/// Status bar lines kept while nobody reads them (window hidden).
const MAX_MESSAGES: usize = 32;

/// One pad as the Interfaces view shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: PadId,
    pub name: String,
    pub source: Source,
    /// Switched on in this show.
    pub on: bool,
    /// Where its sticks, triggers and buttons are.
    pub state: PadState,
    /// It sent something a moment ago.
    pub lit: bool,
}

/// The gamepads' state (see the module's header).
#[derive(Debug)]
pub struct Pads {
    /// The background threads; `None` without pads (tests, a review
    /// picture) or when they could not start.
    hub: Option<Hub>,
    /// Why not, in French.
    hub_error: Option<String>,
    /// The pads connected and where each one is.
    tracker: Tracker,
    /// The show's clock at the last input: the time sticks act for.
    last: Option<f64>,
    /// Flashes held: the pad, its input and what it lent.
    flashes: Vec<(PadId, PadInput, Lent)>,
    /// What learnt switches lent at their first press, by target key.
    toggles: HashMap<String, Lent>,
    /// Each pad's triggers as last seen (pressed past half, depth).
    triggers: HashMap<(PadId, PadInput), (bool, f32)>,
    /// Les cues tenues par un bouton de manette, a arreter au relache :
    /// le pad, son bouton et la cue. Une manette debranchee les lacher toutes.
    held_cues: Vec<(PadId, PadInput, usize)>,
    /// When each pad last sent something.
    activity: HashMap<PadId, Instant>,
    /// Each pad's name, to say it when it goes.
    names: HashMap<PadId, String>,
    /// Lines for the status bar (text, whether it is an error).
    messages: Vec<(String, bool)>,
}

impl Pads {
    /// The gamepads of this computer, read in the background.
    #[must_use]
    pub fn start() -> Self {
        match Hub::start() {
            Ok(hub) => Self::with(Some(hub), None),
            Err(e) => Self::with(None, Some(e)),
        }
    }

    /// Without pads: for tests and review pictures.
    #[must_use]
    pub fn without_devices() -> Self {
        Self::with(None, None)
    }

    fn with(hub: Option<Hub>, hub_error: Option<String>) -> Self {
        Self { hub, hub_error, tracker: Tracker::default(), last: None, flashes: Vec::new(), toggles: HashMap::new(), triggers: HashMap::new(), held_cues: Vec::new(), activity: HashMap::new(), names: HashMap::new(), messages: Vec::new() }
    }

    /// Applies what the pads sent since the last tick. `now` is the
    /// show's clock at this tick, in seconds.
    pub fn input(&mut self, show: &mut Show, now: f64) {
        let mut incoming = Vec::new();
        if let Some(hub) = &self.hub {
            hub.drain(PER_TICK, &mut |change| incoming.push(change));
        }
        self.apply(show, now, incoming);
    }

    /// Applies `incoming` (what `input` drained; tests give it directly).
    pub fn apply(&mut self, show: &mut Show, now: f64, incoming: Vec<Incoming>) {
        let seconds = self.last.map_or(0.0, |last| (now - last).clamp(0.0, MAX_STEP));
        if now.is_finite() {
            self.last = Some(now);
        }
        let at = Instant::now();
        let mut edges = Vec::new();
        for change in incoming {
            self.activity.insert(change.pad, at);
            edges.extend(self.tracker.apply(change));
        }
        for edge in edges {
            self.edge(show, edge, now);
        }
        #[allow(clippy::cast_possible_truncation)] // at most a tenth of a second
        let seconds = seconds as f32;
        self.hold(show, seconds, now);
    }

    /// Another show is in place: what buttons lent belongs to the old one.
    pub fn show_replaced(&mut self) {
        self.flashes.clear();
        self.toggles.clear();
        self.triggers.clear();
        self.held_cues.clear();
    }

    /// Lines for the status bar since the last call.
    #[must_use]
    pub fn take_messages(&mut self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.messages)
    }

    /// What went wrong, if anything.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let dropped = self.hub.as_ref().map_or(0, Hub::dropped);
        let lost = (dropped > 0).then(|| format!("{dropped} changement(s) de manette perdu(s) : softlight était trop occupé"));
        self.hub_error.iter().cloned().chain(self.hub.iter().flat_map(Hub::problems)).chain(lost).collect()
    }

    /// The pads connected, as the Interfaces view shows them.
    #[must_use]
    pub fn rows(&self, show: &Show) -> Vec<Row> {
        let now = Instant::now();
        self.tracker
            .pads()
            .iter()
            .map(|pad| Row {
                id: pad.id,
                name: pad.info.name.clone(),
                source: pad.info.source,
                on: show.midi_map.pads.is_on(&pad.info.name),
                state: pad.state,
                lit: self.activity.get(&pad.id).is_some_and(|at| now.saturating_duration_since(*at) < ACTIVITY_LIGHT),
            })
            .collect()
    }

    fn say(&mut self, text: String, error: bool) {
        if self.messages.len() >= MAX_MESSAGES {
            self.messages.remove(0);
        }
        self.messages.push((text, error));
    }

    /// Whether a pad is switched on in this show.
    fn is_on(&self, show: &Show, pad: PadId) -> bool {
        self.tracker.get(pad).is_some_and(|p| show.midi_map.pads.is_on(&p.info.name))
    }

    /// Whether a button given the modifier is held on `pad`.
    fn modifier(&self, show: &Show, pad: PadId) -> bool {
        let Some(state) = self.tracker.get(pad).map(|p| p.state) else { return false };
        show.midi_map.pads.bindings.iter().any(|b| b.action == PadAction::Modifier && matches!(b.input, PadInput::Button(button) if state.pressed(button)))
    }

    /// A pad came, went, or a button moved.
    fn edge(&mut self, show: &mut Show, edge: Edge, now: f64) {
        match edge {
            Edge::Connected(pad) => {
                let name = self.tracker.get(pad).map_or_else(|| "manette".to_owned(), |p| p.info.name.clone());
                self.say(format!("Manette branchée : {name}"), false);
                self.names.insert(pad, name);
            }
            Edge::Disconnected(pad) => {
                self.let_go(show, |p, _| p == pad);
                self.release_held_cues_for_pad(show, pad);
                self.triggers.retain(|(p, _), _| *p != pad);
                let name = self.names.remove(&pad).unwrap_or_else(|| "manette".to_owned());
                self.say(format!("Manette débranchée : {name}"), true);
            }
            // The triggers' depth is read as they are held (`hold`).
            Edge::Pressed(_, Button::L2 | Button::R2) | Edge::Released(_, Button::L2 | Button::R2) => {}
            Edge::Pressed(pad, button) if self.is_on(show, pad) => self.press(show, pad, PadInput::Button(button), now),
            Edge::Pressed(..) => {}
            Edge::Released(pad, button) => {
                self.let_go(show, |p, input| p == pad && input == PadInput::Button(button));
                self.release_held_cue(show, pad, PadInput::Button(button));
            }
        }
    }

    /// Gives back what the Flashes picked by `which` lent.
    fn let_go(&mut self, show: &mut Show, which: impl Fn(PadId, PadInput) -> bool) {
        let (going, staying): (Vec<_>, Vec<_>) = std::mem::take(&mut self.flashes).into_iter().partition(|(p, input, _)| which(*p, *input));
        self.flashes = staying;
        for (_, _, lent) in going {
            lent.give_back(show);
        }
    }

    /// Arrete les cues que `pad` tenait (debranchement : rien ne doit
    /// rester allume quand la manette part).
    fn release_held_cues_for_pad(&mut self, show: &mut Show, pad: PadId) {
        let (going, staying): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held_cues)
            .into_iter()
            .partition(|(p, _, _)| *p == pad);
        self.held_cues = staying;
        for (_, _, index) in going {
            show.stop_cue(index);
        }
    }

    /// Arrete la cue tenue par ce bouton de ce pad (relache du bouton).
    fn release_held_cue(&mut self, show: &mut Show, pad: PadId, input: PadInput) {
        let (going, staying): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held_cues)
            .into_iter()
            .partition(|(p, i, _)| *p == pad && *i == input);
        self.held_cues = staying;
        for (_, _, index) in going {
            show.stop_cue(index);
        }
    }

    /// A button pressed (or a trigger pushed past half way, for learnt
    /// settings): what the map says, or the setting being learnt.
    fn press(&mut self, show: &mut Show, pad: PadId, input: PadInput, now: f64) {
        if show.midi_learn.is_some() {
            self.learn(show, input);
            return;
        }
        let action = show.midi_map.pads.action(input).clone();
        let line = match action {
            PadAction::Go if !show.scenes.is_empty() => {
                show.go();
                None
            }
            PadAction::ScenePrevious if !show.scenes.is_empty() => {
                show.previous_scene();
                None
            }
            PadAction::Flash => {
                let lent = actions::flash_target(show).and_then(|drives| Lent::take(show, &drives, 1.0));
                self.flashes.extend(lent.map(|lent| (pad, input, lent)));
                None
            }
            PadAction::Blackout => {
                if show.guest_mode {
                    Some("Noir interdit en mode invité".to_owned())
                } else {
                    show.blackout = !show.blackout;
                    Some(if show.blackout { "Noir (manette)" } else { "Noir retiré (manette)" }.to_owned())
                }
            }
            PadAction::Tap => {
                show.tap(now);
                None
            }
            PadAction::ColorPrevious => step(show, Wheel::Color, false),
            PadAction::ColorNext => step(show, Wheel::Color, true),
            PadAction::GoboPrevious => step(show, Wheel::Gobo, false),
            PadAction::GoboNext => step(show, Wheel::Gobo, true),
            PadAction::SelectPrevious => actions::cycle(show, false, self.modifier(show, pad)),
            PadAction::SelectNext => actions::cycle(show, true, self.modifier(show, pad)),
            PadAction::Revert => {
                actions::revert(show);
                Some("Revenir à la scène (manette)".to_owned())
            }
            // A guest never lifts the blackout, not even through a learnt
            // button.
            PadAction::Target(target) if show.guest_mode && target.drives == crate::midi::Drives::Blackout => Some("Noir interdit en mode invité".to_owned()),
            PadAction::Target(target) => {
                self.press_target(show, pad, input, &target, now);
                None
            }
            _ => None,
        };
        // En mode invité, chaque prise en main met l'enchaînement auto en
        // attente pour le délai invité ; il reprend seul ensuite. Après
        // l'action : lancer une scène pose la pause normale de l'auto, que
        // le délai invité doit remplacer.
        if show.guest_mode {
            show.guest_taken_over(show.guest_auto_resume_seconds);
        }
        if let Some(line) = line {
            self.say(line, false);
        }
    }

    /// A learnt setting's button: a moment fires, anything else switches
    /// (as a MIDI button does: the next press gives back what was there).
    fn press_target(&mut self, show: &mut Show, pad: PadId, input: PadInput, target: &MidiTarget, now: f64) {
        if !target.drives.exists(show) {
            return;
        }
        if target.drives.fires() {
            target.drives.fire(show, now);
            if let Drives::Cue(index) = target.drives {
                // Une cue tenue se lance a l'appui ; son bouton doit la relacher.
                if matches!(input, PadInput::Button(_))
                    && show.cues.get(index).is_some_and(|cue| cue.trigger == TriggerMode::Held)
                {
                    self.held_cues.push((pad, input, index));
                }
            }
            return;
        }
        let lent = self.toggles.remove(&target.key);
        if let Some(lent) = give_back::toggle(show, &target.drives, lent) {
            self.toggles.insert(target.key.clone(), lent);
        }
    }

    /// The setting waiting to be learnt goes on `input` (a stick never
    /// takes one: it turns the heads).
    fn learn(&mut self, show: &mut Show, input: PadInput) {
        let Some(target) = show.midi_learn.take().filter(|_| !input.is_stick()) else { return };
        let name = show.midi_label(&target);
        let before = show.midi_map.pads.action(input).clone();
        let replaced = match &before {
            PadAction::Nothing => String::new(),
            other => format!(" (remplace {})", other.label(|t| show.midi_label(t)).to_lowercase()),
        };
        let pads = &mut show.midi_map.pads;
        if let Some(previous) = pads.input_of(&target.key) {
            pads.set(previous, PadAction::Nothing);
        }
        pads.set(input, PadAction::Target(target));
        // Made in the tick, maybe with the window hidden: not a step.
        show.note_learned();
        self.say(format!("« {name} » assigné à la manette : {}{replaced}", input.label()), false);
    }

    /// What sticks and triggers do while held, for `seconds`.
    fn hold(&mut self, show: &mut Show, seconds: f32, now: f64) {
        let mut sticks = Vec::new();
        let mut nudges = Vec::new();
        let mut pushed = Vec::new();
        for pad in self.tracker.pads().iter().filter(|p| show.midi_map.pads.is_on(&p.info.name)) {
            for (input, stick) in [(PadInput::LeftStick, Stick::Left), (PadInput::RightStick, Stick::Right)] {
                match show.midi_map.pads.action(input) {
                    PadAction::PanTilt => sticks.push((pad.state.stick(stick), false)),
                    PadAction::PanTiltFine => sticks.push((pad.state.stick(stick), true)),
                    _ => {}
                }
            }
            let zoom = self.modifier(show, pad.id);
            for (input, trigger) in [(PadInput::L2, Trigger::L2), (PadInput::R2, Trigger::R2)] {
                let depth = pad.state.trigger(trigger);
                match show.midi_map.pads.action(input) {
                    PadAction::IntensityDown => nudges.push((-depth, zoom)),
                    PadAction::IntensityUp => nudges.push((depth, zoom)),
                    _ => {}
                }
                pushed.push((pad.id, input, depth));
            }
        }
        // While a setting waits to be learnt, nothing is driven (as MIDI).
        if seconds > 0.0 && show.midi_learn.is_none() {
            actions::turn(show, &sticks, seconds);
            for (amount, zoom) in nudges.into_iter().filter(|(amount, _)| *amount != 0.0) {
                actions::nudge(show, amount, zoom, seconds);
            }
        }
        for (pad, input, depth) in pushed {
            self.trigger(show, (pad, input), depth, now);
        }
    }

    /// A trigger's depth this tick: past half way it may be learnt, or
    /// fire or switch what was learnt on it; a number learnt on it follows
    /// its depth once it moves.
    fn trigger(&mut self, show: &mut Show, key: (PadId, PadInput), depth: f32, now: f64) {
        let pressed = depth > PUSHED;
        let before = self.triggers.insert(key, (pressed, depth));
        let crossed = pressed && before.is_some_and(|(was, _)| !was);
        if show.midi_learn.is_some() {
            if crossed {
                self.learn(show, key.1);
            }
            return;
        }
        let PadAction::Target(target) = show.midi_map.pads.action(key.1).clone() else { return };
        if target.drives.fires() || target.drives.is_switch() {
            if crossed {
                self.press_target(show, key.0, key.1, &target, now);
            }
        } else if before.is_some_and(|(_, was)| (was - depth).abs() > f32::EPSILON) && target.drives.exists(show) {
            target.drives.set_unit(show, depth);
        }
    }
}

/// One step of a wheel on the selection, set as a controller does; the
/// slot reached, for the status bar.
fn step(show: &mut Show, wheel: Wheel, forward: bool) -> Option<String> {
    let stepped = slots::step(show, &show.selection_in_order(), wheel, forward);
    for (setting, value) in stepped.values {
        show.set_from_controller(setting, value);
    }
    stepped.first
}

#[cfg(test)]
mod tests;
