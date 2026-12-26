//! What the controllers send, applied to the show: a control being
//! learned takes its target (`Show::midi_learn`); any other drives what
//! it is assigned to, by its behaviour; a fader's touch only holds its
//! feedback back; a clock moves the tempo when the show follows it.
//!
//! `Midi::input` runs at the start of every tick, before the show is
//! played (`tick.rs`, and `DesignApp::prepare_frame` for the window's
//! own tick), under the application's lock. It never waits, and reads at
//! most `PER_TICK` inputs at a time.

use std::sync::Arc;
use std::time::Instant;

use sl_midi::assemble::{Clock, Input};
use sl_midi::behaviour::{Behaviour, Edge, Encoding, relative_change, steps};
use sl_midi::control::{ControlKey, ControlKind, Raw};
use sl_midi::encode;
use sl_midi::hub::Incoming;
use sl_midi::learn::Learner;
use sl_midi::profile::Role;

use super::assignments::{ControlRef, default_behaviour};
use super::feedback::code_of;
use super::give_back;
use super::targets::Drives;
use super::{ControlMemory, Midi, MidiTarget};
use crate::model::{Show, TriggerMode};

/// Inputs applied in one tick at most; the rest waits for the next one
/// (20 ms later), so a flood never holds the light back.
const PER_TICK: usize = 1024;

/// When a message arrived: in real time, and on the show's clock.
#[derive(Debug, Clone, Copy)]
struct Moment {
    real: Instant,
    show: f64,
}

impl Midi {
    /// Applies what the devices sent since the last tick. `now` is the
    /// show's clock at this tick, in seconds.
    pub fn input(&mut self, show: &mut Show, now: f64) {
        let gone = self.follow_devices(show);
        self.release_buttons(show, |device| gone.iter().any(|g| **g == *device));
        let learning = show.midi_learn.is_some();
        if learning && !self.learning {
            // While a control is learned nothing is driven: what a button
            // held is let go now, not left on until after the learn.
            self.release_buttons(show, |_| true);
        }
        self.learning = learning;
        self.release_orphan_flashes(show);
        if show.midi_learn.is_none() && self.learn_key.is_some() {
            // Learned, or given up (Escape): the next learn starts clean.
            self.learner = Learner::new();
            self.learn_key = None;
        }
        let mut waiting = std::mem::take(&mut self.waiting);
        if let Some(link) = &self.link {
            link.drain(PER_TICK, &mut |incoming| waiting.push(incoming));
        }
        let tick = Instant::now();
        for incoming in waiting.drain(..) {
            let late = tick.saturating_duration_since(incoming.at).as_secs_f64();
            let moment = Moment { real: incoming.at, show: (now - late).max(0.0) };
            self.receive(show, incoming, moment);
        }
        self.waiting = waiting;
        self.follow_clock(show, tick);
    }

    /// The timecodes received at the last `input`, each with its device
    /// and when it came.
    pub fn take_timecodes(&mut self) -> Vec<(Arc<str>, sl_timecode::Reading, Instant)> {
        std::mem::take(&mut self.timecodes)
    }

    /// Lets go of the buttons held on the devices `which` picks, as if
    /// released: a Flash gives back what it lent, soft takeover starts
    /// again.
    fn release_buttons(&mut self, show: &mut Show, which: impl Fn(&str) -> bool) {
        for (target, memory) in &mut self.memory {
            if memory.held.as_ref().is_none_or(|(device, _)| !which(device)) {
                continue;
            }
            // Une cue tenue dont le contrôleur part s'arrête, comme au
            // relâché du bouton (et comme avec une manette débranchée).
            if let Some(index) = held_cue_of(show, target) {
                show.stop_cue(index);
            }
            let flash = memory.flash.take();
            *memory = ControlMemory { toggled: memory.toggled.take(), ..ControlMemory::default() };
            if let Some(lent) = flash {
                lent.give_back(show);
            }
        }
    }

    /// A Flash held down whose assignment went, moved to another control
    /// or is no longer a Flash gives back what it lent: its release would
    /// find nothing to do.
    fn release_orphan_flashes(&mut self, show: &mut Show) {
        for (target, memory) in &mut self.memory {
            let Some((device, key)) = &memory.held else { continue };
            let still = show.midi_map.for_target(target).is_some_and(|a| a.behaviour == Behaviour::Flash && a.control.matches(device, *key));
            if !still && let Some(lent) = memory.flash.take() {
                lent.give_back(show);
                memory.held = None;
            }
        }
    }

    /// One input of a device (switched off meanwhile: dropped).
    fn receive(&mut self, show: &mut Show, incoming: Incoming, moment: Moment) {
        let Incoming { device, input, .. } = incoming;
        if !show.midi_map.is_on(&device) {
            return;
        }
        let Some(state) = self.states.get_mut(&device) else { return };
        match input {
            // The clock alone does not light the device's activity: it
            // would never go out.
            Input::Clock(Clock::Pulse) => state.clock.pulse(moment.real),
            Input::Clock(_) => {}
            // Taken by `crate::timecode` at the same tick; like the clock,
            // it does not light the activity.
            Input::Timecode(reading) => self.timecodes.push((device, reading, moment.real)),
            Input::SysEx(_) => state.activity = Some(moment.real),
            Input::Control { key, raw } => {
                state.activity = Some(moment.real);
                self.control(show, &device, (key, raw), moment);
            }
        }
    }

    /// A control of `device` sent `raw`.
    fn control(&mut self, show: &mut Show, device: &Arc<str>, (key, raw): (ControlKey, Raw), moment: Moment) {
        let Some(state) = self.states.get_mut(device) else { return };
        let profile = self.profiles.get(state.profile);
        let known = profile.and_then(|p| p.control(key)).map(|c| (c.group.role, c.group.encoding));
        if let Some((Role::Touch, _)) = known {
            if let Some(fader) = profile.and_then(|p| p.touched_by(key)) {
                state.gates.entry(fader.same_at_any_resolution()).or_default().touch(raw.pressed());
            }
            return;
        }
        let slot = key.same_at_any_resolution();
        state.seen.insert(slot, raw.max);
        let gate = state.gates.entry(slot).or_default();
        let role = known.map(|(role, _)| role);
        if is_position(show, device, key, role) {
            // What the device would be sent to show this very value: just
            // sent, it is only repeating it.
            let code = code_of(&encode::value_bytes(profile, key, raw.unit(), raw.max));
            let echo = gate.is_echo(code, moment.real);
            // A motor fader without touch on its way to a value recalled
            // says where it passes: not a hand either.
            let travel = !echo && is_motor(show, device, key, role) && !gate.touched() && gate.is_travel(raw.value, moment.real);
            gate.heard(raw.value);
            if echo || travel {
                return;
            }
            // No feedback against the hand for a moment.
            gate.moved(moment.real);
        } else {
            // A light or a ring that is softlight's to show: nothing to
            // fight, and many pads put their own light out on release,
            // so it is said again.
            gate.forget();
        }
        if show.midi_learn.is_some() {
            self.learn(show, device, (key, raw), known, moment.real);
        } else {
            self.drive(show, device, (key, raw), moment);
        }
    }

    /// The control is offered to the target waiting for one.
    fn learn(&mut self, show: &mut Show, device: &Arc<str>, (key, raw): (ControlKey, Raw), known: Option<(Role, Option<Encoding>)>, at: Instant) {
        let Some(target) = show.midi_learn.clone() else { return };
        if self.learn_key.as_deref() != Some(target.key.as_str()) {
            self.learner = Learner::new();
            self.learn_key = Some(target.key.clone());
        }
        let Some(learned) = self.learner.offer(device, key, raw, at) else { return };
        let behaviour = default_behaviour(&target.drives, known.map(|(role, _)| role), learned.shape, known.and_then(|(_, encoding)| encoding));
        let control = ControlRef::on(&learned.device, learned.key);
        let line = assign(show, target.clone(), control, behaviour);
        // Made in the tick, maybe with the window hidden: not a step of
        // the undo history (`noted.rs`).
        show.note_learned();
        self.messages.push((line, false));
        self.memory.remove(&target.key);
        show.midi_learn = None;
        self.learner = Learner::new();
        self.learn_key = None;
        // The button's release, or the encoder's next step, comes next:
        // the button is already held, so it does not fire what it was
        // just given.
        self.memory.entry(target.key).or_default().edge(key, raw);
        if let Some(gate) = self.states.get_mut(device).and_then(|s| s.gates.get_mut(&key.same_at_any_resolution())) {
            gate.forget();
        }
    }

    /// The control moves everything it is assigned to. A button pressed
    /// is remembered as held by its device, to be let go if the device
    /// goes before its release (`release_buttons`).
    fn drive(&mut self, show: &mut Show, device: &Arc<str>, (key, raw): (ControlKey, Raw), moment: Moment) {
        let hits: Vec<(MidiTarget, Behaviour)> = show.midi_map.for_control(device, key).map(|a| (a.target.clone(), a.behaviour)).collect();
        for (target, behaviour) in hits {
            if !target.drives.exists(show) {
                continue;
            }
            let memory = self.memory.entry(target.key).or_default();
            let edge = memory.edge(key, raw);
            if behaviour.is_button() || target.drives.fires() {
                match edge {
                    Some(Edge::Press) => memory.held = Some((Arc::clone(device), key)),
                    Some(Edge::Release) => memory.held = None,
                    None => {}
                }
            }
            act(show, memory, &target.drives, behaviour, (raw, edge), moment);
        }
    }

    /// The tempo follows the first device whose clock runs, when the show
    /// asks for it; what is heard is kept for the Interfaces view.
    fn follow_clock(&mut self, show: &mut Show, now: Instant) {
        let heard = self.devices.list.iter().find_map(|device| {
            let bpm = self.states.get(&device.name)?.clock.bpm(now)?;
            Some((device.name.to_string(), bpm))
        });
        show.tempo.clock_followed = show.midi_map.follow_clock && heard.is_some();
        if let Some((_, bpm)) = &heard
            && show.tempo.clock_followed
        {
            show.set_bpm(*bpm);
        }
        self.clock = heard;
    }
}

/// Assigns a target and says it in one line, for the status bar.
fn assign(show: &mut Show, target: MidiTarget, control: ControlRef, behaviour: Behaviour) -> String {
    let name = show.midi_label(&target);
    let described = control.label();
    // Labels are read from the show while its map changes.
    let mut map = std::mem::take(&mut show.midi_map);
    let assigned = map.assign(target, control, behaviour, |other| show.midi_label(other));
    show.midi_map = map;
    let mut line = match assigned.moved_from {
        Some(before) => format!("« {name} » passe de « {before} » à « {described} »"),
        None => format!("« {name} » assigné à « {described} »"),
    };
    line.push_str(&format!(" · {}", behaviour.label().to_lowercase()));
    if !assigned.shared_with.is_empty() {
        let others: Vec<String> = assigned.shared_with.into_iter().map(|label| format!("« {} »", label.0)).collect();
        line.push_str(&format!(" · ce contrôle pilote aussi {}", others.join(", ")));
    }
    line
}

/// Whether a control may be a motor fader softlight puts in place: one
/// its profile says is, or a control of an unknown device that follows
/// softlight (`Direct`). A knob's ring is shown, not travelled.
fn is_motor(show: &Show, device: &str, key: ControlKey, role: Option<Role>) -> bool {
    match role {
        Some(role) => role == Role::MotorFader,
        None => show.midi_map.for_control(device, key).all(|a| a.behaviour == Behaviour::Direct),
    }
}

/// Whether a control is pressed and released rather than moved.
const fn is_momentary(key: ControlKey) -> bool {
    matches!(key.kind, ControlKind::Note | ControlKind::Program)
}

/// Whether a control sends where it is, so that it may repeat what it
/// was just sent (a motor fader, a ring). A button or an encoder never
/// does: its press (127) or its step (1) only looks like the light or the
/// ring it was sent.
fn is_position(show: &Show, device: &str, key: ControlKey, role: Option<Role>) -> bool {
    if is_momentary(key) || matches!(role, Some(Role::Button | Role::Pad | Role::Encoder)) {
        return false;
    }
    show.midi_map.for_control(device, key).all(|a| matches!(a.behaviour, Behaviour::Direct | Behaviour::Pickup))
}

/// Whether a control counts as pressed: a note at any velocity; anything
/// else from the middle of its range (a button on a control change sends
/// 127, a fader used as a button acts half-way).
fn pressed(key: ControlKey, raw: Raw) -> bool {
    if is_momentary(key) { raw.pressed() } else { raw.unit() >= 0.5 }
}

impl ControlMemory {
    /// The edge of a control used as a button. A note or a program change
    /// sent again, or the same value sent again, is a new press: some
    /// buttons never say they are released.
    fn edge(&mut self, key: ControlKey, raw: Raw) -> Option<Edge> {
        let again = is_momentary(key) || self.last_value == Some(raw.value);
        self.last_value = Some(raw.value);
        self.button.edge(pressed(key, raw), again)
    }
}

/// What the control does to its target, by its behaviour (`edge`: as a
/// button). A Flash and a Toggle give back what they lent
/// (`give_back.rs`).
fn act(show: &mut Show, memory: &mut ControlMemory, drives: &Drives, behaviour: Behaviour, (raw, edge): (Raw, Option<Edge>), moment: Moment) {
    if drives.fires() {
        if edge == Some(Edge::Press) {
            drives.fire(show, moment.show);
        } else if edge == Some(Edge::Release) {
            // Une cue tenue s'arrete au relache du bouton MIDI.
            if let Drives::Cue(index) = drives
                && show.cues.get(*index).is_some_and(|cue| cue.trigger == TriggerMode::Held)
            {
                show.stop_cue(*index);
            }
        }
        return;
    }
    match behaviour {
        Behaviour::Direct => drives.set_unit(show, raw.unit()),
        Behaviour::Pickup => {
            let current = drives.base(show).unwrap_or(0.0);
            if let Some(unit) = memory.pickup.take(raw.unit(), current) {
                drives.set_unit(show, unit);
            }
        }
        Behaviour::Relative(encoding) => step(show, memory, drives, encoding, raw, moment.real),
        Behaviour::Toggle | Behaviour::Trigger => {
            if edge == Some(Edge::Press) {
                memory.toggled = give_back::toggle(show, drives, memory.toggled.take());
            }
        }
        Behaviour::Flash => match edge {
            Some(Edge::Press) => {
                // Pressed again without a release (a button that never
                // says it): what the first press lent is kept.
                if memory.flash.is_none() {
                    memory.flash = give_back::Lent::take(show, drives, 1.0);
                } else {
                    drives.set_unit(show, 1.0);
                }
            }
            Some(Edge::Release) => {
                if let Some(lent) = memory.flash.take() {
                    lent.give_back(show);
                }
            }
            None => {}
        },
    }
}

/// An encoder's step, faster when turned fast.
fn step(show: &mut Show, memory: &mut ControlMemory, drives: &Drives, encoding: Encoding, raw: Raw, at: Instant) {
    let encoding = if encoding == Encoding::Auto {
        memory.guess.observe(raw.value);
        memory.guess.encoding()
    } else {
        encoding
    };
    let since = memory.last_step.map(|before| at.saturating_duration_since(before).as_secs_f64());
    memory.last_step = Some(at);
    if let Some(current) = drives.base(show) {
        drives.set_unit(show, current + relative_change(steps(encoding, raw.value), since));
    }
}

/// The cue a learnt target key names (`cue:<n>`, `MidiTarget::cue`), when
/// that cue exists and is held (`TriggerMode::Held`).
fn held_cue_of(show: &Show, target: &str) -> Option<usize> {
    let index = target.strip_prefix("cue:")?.parse::<usize>().ok()?;
    show.cues.get(index).filter(|cue| cue.trigger == TriggerMode::Held).map(|_| index)
}
