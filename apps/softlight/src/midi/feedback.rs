//! What the controllers show, sent back from the values as they are out:
//! - a fader, knob or ring gets its target's value before tempo effects
//!   (`Drives::base`: a motor never chases a sine), a pad or button its
//!   light (`Drives::led`); a motor fader sent a position is on its way
//!   there for a moment, which is not taken as a hand (`Gate::is_travel`);
//! - when a control drives several targets, the first one decides;
//! - an assignment on any device (an older show's) is answered on the
//!   devices that sent that control at least once;
//! - scribble strips get the name of what their fader drives;
//! - a device just plugged in is greeted (its profile's messages), and
//!   then, like at a show opened or at a switch between Édition and
//!   Live, told everything again, what drives nothing being put out.
//!
//! When a message may go is decided control by control (`Gate`): only a
//! change, thirty times a second at most, never against the hand.
//!
//! `Midi::feedback` runs at the end of every tick (`tick.rs`), under the
//! application's lock; messages are queued for the output thread, which
//! never makes it wait.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sl_midi::control::{ControlKey, ControlKind, scaled};
use sl_midi::encode;
use sl_midi::feedback::Led;
use sl_midi::hub::Device;
use sl_midi::profile::{Profile, Role};

use super::link::Link;
use super::{Assignment, DeviceState, Midi};
use crate::model::Show;

/// How long softlight's own blinking is on, then off, in seconds (a
/// fading scene on a pad that does not blink by itself).
const BLINK_HALF: f64 = 0.25;
/// How long a device greeted (its profile's mode switch) is left alone
/// before it is told everything: what it is sent while it switches could
/// be lost.
pub const GREETING_PAUSE: Duration = Duration::from_millis(200);

/// What a message is known by: two messages with the same code are the
/// same, and are not sent twice in a row (`Gate`).
#[must_use]
pub fn code_of(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    hasher.finish()
}

/// How many messages `bytes` holds (an update of a 14-bit control is two).
fn count(bytes: &[u8]) -> u32 {
    u32::try_from(sl_midi::message::split(bytes).count()).unwrap_or(u32::MAX)
}

/// What feedback reads, the same for every device of a tick.
#[derive(Debug, Clone, Copy)]
struct Now<'a> {
    show: &'a Show,
    at: Instant,
    /// The phase of softlight's own blinking.
    blink: bool,
}

impl Midi {
    /// Sends back what the devices should show of `show`.
    pub fn feedback(&mut self, show: &Show) {
        let at = Instant::now();
        if self.mode.replace(show.mode) != Some(show.mode) {
            for state in self.states.values_mut() {
                state.refresh = true;
            }
        }
        let blink = (at.saturating_duration_since(self.started).as_secs_f64() / BLINK_HALF).rem_euclid(2.0) < 1.0;
        let now = Now { show, at, blink };
        let Self { link, devices, states, profiles, .. } = self;
        let Some(link) = link.as_deref() else { return };
        for device in devices.list.iter().filter(|d| d.output_open) {
            let Some(state) = states.get_mut(&device.name) else { continue };
            let Some(profile) = profiles.get(state.profile) else { continue };
            if state.connection != device.connection && !greet(link, device, state, profile, at) {
                continue;
            }
            if state.greeted.is_some_and(|greeted| at.saturating_duration_since(greeted) < GREETING_PAUSE) {
                // It may still be switching modes: what it is told now
                // could be lost.
                continue;
            }
            if state.missed != device.missed {
                // A message was refused by the driver: what the device
                // shows may be wrong.
                state.missed = device.missed;
                state.refresh = true;
            }
            Answer { name: &device.name, state, profile, link }.send(now);
        }
    }
}

/// Greets a device newly plugged in, or given another profile: its
/// profile's messages (a mode switch). Returns whether they all went;
/// when the queue refused one, all are tried again at the next tick.
fn greet(link: &(dyn Link + Send), device: &Device, state: &mut DeviceState, profile: &Profile, at: Instant) -> bool {
    if !profile.on_connect.iter().all(|message| link.send(&device.name, message.clone())) {
        return false;
    }
    state.connection = device.connection;
    state.greeted = (!profile.on_connect.is_empty()).then_some(at);
    state.refresh = true;
    // Nothing it was sent, and no touch, outlives the plug.
    state.gates.clear();
    state.strips.clear();
    true
}

/// One device being answered.
struct Answer<'a> {
    name: &'a Arc<str>,
    state: &'a mut DeviceState,
    profile: &'a Profile,
    link: &'a (dyn Link + Send),
}

impl Answer<'_> {
    /// Everything the device should show that it does not show yet.
    fn send(mut self, now: Now<'_>) {
        let refresh = std::mem::take(&mut self.state.refresh);
        if refresh {
            self.state.gates.values_mut().chain(self.state.strips.values_mut()).for_each(sl_midi::feedback::Gate::forget);
        }
        let mut answered = HashSet::new();
        for assignment in &now.show.midi_map.assignments {
            let Some(key) = self.control_of(assignment) else { continue };
            if answered.insert(key.same_at_any_resolution()) {
                self.show(assignment, key, now);
            }
        }
        // What drove something at the last tick and no longer does; at a
        // refresh, everything the profile lights (a pad left lit by
        // another program, a motor fader left up).
        let before = std::mem::take(&mut self.state.answered);
        let mut out: Vec<ControlKey> = before.difference(&answered).copied().collect();
        if refresh {
            out.extend(self.profile.controls().map(|c| c.key).filter(|key| !answered.contains(&key.same_at_any_resolution())));
        }
        for key in out {
            let bytes = self.dark(key);
            self.queue(key, bytes, now.at);
        }
        self.state.answered = answered;
        self.write_strips(now);
    }

    /// The control of this device an assignment is on, if it is.
    fn control_of(&self, assignment: &Assignment) -> Option<ControlKey> {
        let key = assignment.control.key()?;
        let ours = match &assignment.control.device {
            Some(device) => **device == **self.name,
            None => self.state.seen.contains_key(&key.same_at_any_resolution()),
        };
        ours.then_some(key)
    }

    /// Shows an assignment's target on its control, unless the control
    /// already shows it: then nothing is even encoded.
    fn show(&mut self, assignment: &Assignment, key: ControlKey, now: Now<'_>) {
        let Some(shown) = self.shown(assignment, key, now) else { return };
        let slot = key.same_at_any_resolution();
        if self.state.gates.get(&slot).is_some_and(|gate| gate.shows(shown.source())) {
            return;
        }
        let bytes = match shown {
            Shown::Light(led, blink) => encode::led_bytes(Some(self.profile), key, led, blink),
            Shown::Value { unit, max } => encode::value_bytes(Some(self.profile), key, unit, max),
        };
        let queued = self.queue(key, bytes, now.at);
        let gate = self.state.gates.entry(slot).or_default();
        match (queued, shown) {
            (Queued::Later, _) => {}
            (Queued::Sent, Shown::Value { unit, max }) => {
                gate.sent_from(shown.source());
                // A motor goes there now: its way is not a hand.
                gate.sent_position(scaled(unit, max), now.at);
            }
            (Queued::Sent | Queued::Showing, _) => gate.sent_from(shown.source()),
        }
    }

    /// What an assignment's target should show on its control (`None`:
    /// nothing to show there). A fader gets the value before tempo
    /// effects: a motor never chases a sine.
    fn shown(&self, assignment: &Assignment, key: ControlKey, now: Now<'_>) -> Option<Shown> {
        let role = self.profile.control(key).map(|c| c.group.role);
        let drives = &assignment.target.drives;
        let button = matches!(key.kind, ControlKind::Note | ControlKind::Program) || matches!(role, Some(Role::Button | Role::Pad)) || assignment.behaviour.is_button();
        if button {
            let led = drives.led(now.show);
            // Only a fading scene blinks by softlight's hand.
            return Some(Shown::Light(led, led == Led::Fading && now.blink));
        }
        // A CC's resolution is its message's; only an NRPN may be either.
        let max = match key.kind {
            ControlKind::Nrpn => self.state.seen.get(&key).copied().unwrap_or_else(|| key.kind.max_value()),
            kind => kind.max_value(),
        };
        drives.base(now.show).map(|unit| Shown::Value { unit, max })
    }

    /// Queues a message for a control, if its gate lets it go now.
    fn queue(&mut self, key: ControlKey, bytes: Vec<u8>, at: Instant) -> Queued {
        if bytes.is_empty() {
            return Queued::Later;
        }
        let gate = self.state.gates.entry(key.same_at_any_resolution()).or_default();
        let code = code_of(&bytes);
        if gate.has_sent(code) {
            return Queued::Showing;
        }
        if !gate.allows(code, count(&bytes), at) {
            return Queued::Later;
        }
        if !self.link.send(self.name, bytes) {
            // The queue is full: tried again at the next tick.
            gate.forget();
            return Queued::Later;
        }
        Queued::Sent
    }

    /// The message that puts out a control that drives nothing (empty for
    /// one that shows nothing).
    fn dark(&self, key: ControlKey) -> Vec<u8> {
        let off = || encode::led_bytes(Some(self.profile), key, Led::Off, false);
        let zero = || encode::value_bytes(Some(self.profile), key, 0.0, key.kind.max_value());
        match self.profile.control(key).map(|c| c.group) {
            None => off(),
            Some(group) => match group.role {
                Role::Button | Role::Pad => off(),
                Role::MotorFader | Role::KnobRing => zero(),
                Role::Encoder if group.feedback.is_some() => zero(),
                Role::Encoder | Role::Fader | Role::Knob | Role::Touch => Vec::new(),
            },
        }
    }

    /// The name of what each fader with a scribble strip drives, blank
    /// when it drives nothing; written only when its text changed.
    fn write_strips(&mut self, now: Now<'_>) {
        let Some(lcd) = &self.profile.lcd else { return };
        for control in self.profile.controls() {
            let Some(strip) = control.group.strip.and_then(|first| u8::try_from(u16::from(first) + control.index).ok()) else { continue };
            let text = now.show.midi_map.for_control(self.name, control.key).next().map_or_else(String::new, |a| now.show.midi_label(&a.target));
            let source = code_of(text.as_bytes());
            let gate = self.state.strips.entry(strip).or_default();
            if gate.shows(source) {
                continue;
            }
            let bytes = encode::lcd_bytes(lcd, strip, &text).concat();
            if !gate.allows(code_of(&bytes), count(&bytes), now.at) {
                continue;
            }
            if self.link.send(self.name, bytes) {
                gate.sent_from(source);
            } else {
                gate.forget();
            }
        }
    }
}

/// What became of a message for a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Queued {
    /// Queued for the device.
    Sent,
    /// The same message was the last sent: the control shows it already.
    Showing,
    /// Not now (the rate, the hand, a full queue), or nothing to send.
    Later,
}

/// What a control should show: a light (and softlight's blinking phase),
/// or a value from 0 to 1 at the control's resolution.
#[derive(Debug, Clone, Copy)]
enum Shown {
    Light(Led, bool),
    Value { unit: f32, max: u16 },
}

impl Shown {
    /// The number it is known by (`Gate::shows`): the light and its
    /// phase, or the position the value puts the control at.
    fn source(self) -> u64 {
        match self {
            Self::Light(led, blink) => (1 << 32) | (u64::from(led as u8) << 1) | u64::from(blink),
            Self::Value { unit, max } => u64::from(scaled(unit, max)),
        }
    }
}
