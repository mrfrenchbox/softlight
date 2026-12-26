//! The MIDI controllers in the application: `Midi`, owned by
//! `DesignApp`, between the background threads that follow the ports
//! (`sl_midi::hub`, reached through `Link`) and the show.
//!
//! - `input` (`midi/input.rs`), before the show is played: what the
//!   devices sent since the last tick is learned, or drives what it is
//!   assigned to (`midi/assignments.rs`, `midi/targets.rs`); the tempo
//!   follows a MIDI clock when asked.
//! - `feedback` (`midi/feedback.rs`), after the DMX: what the assigned
//!   controls should show now (LEDs, rings, motor faders, scribble
//!   strips) goes back, only when it changed and as fast as a device
//!   takes it.
//!
//! Both run at every tick, on the window's thread or on the playback
//! thread (`tick.rs`), always under the application's lock, and never
//! wait: the devices are read and written through bounded queues. The
//! panels read `rows`, `clock_line` and the show's `midi_map`.

pub mod assignments;
pub mod feedback;
pub mod give_back;
pub mod import;
pub mod input;
pub mod link;
pub mod targets;

pub use assignments::{Assignment, MidiMap};
pub use targets::{Drives, MidiTarget};

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sl_midi::behaviour::{Button, EncodingGuess, Pickup};
use sl_midi::builtin::{GENERIC, propose};
use sl_midi::clock::ClockFollower;
use sl_midi::control::ControlKey;
use sl_midi::feedback::Gate;
use sl_midi::hub::{Devices, Incoming};
use sl_midi::learn::Learner;
use sl_midi::profile::Profile;

use crate::model::Show;
use link::Link;

/// A device's light stays on this long after its last message.
const ACTIVITY_LIGHT: Duration = Duration::from_millis(120);

/// What softlight remembers of one target's control between messages:
/// soft takeover, the encoding guessed, the last step's time, and
/// whether a button is held. Kept by target key.
#[derive(Debug, Default)]
struct ControlMemory {
    pickup: Pickup,
    guess: EncodingGuess,
    last_step: Option<Instant>,
    button: Button,
    /// The value its control last sent.
    last_value: Option<u16>,
    /// The device and control holding its button down, while they do.
    held: Option<(Arc<str>, ControlKey)>,
    /// What a Flash held down lent, to give back on release.
    flash: Option<give_back::Lent>,
    /// What a Toggle lent at its first press, to give back at the next.
    toggled: Option<give_back::Lent>,
}

/// What softlight remembers of one device while it runs.
#[derive(Debug)]
struct DeviceState {
    /// The connection whose `on_connect` messages were sent (0: none).
    connection: u64,
    /// Messages its output refused for good, as last seen.
    missed: u64,
    /// Its profile, by place in `Midi::profiles`.
    profile: usize,
    /// The profile its name asks for.
    proposed: usize,
    /// Its input's connection, while open and switched on.
    input: Option<u64>,
    /// When its profile's greeting went, if it has one: it is told
    /// everything only a moment later (`feedback::GREETING_PAUSE`).
    greeted: Option<Instant>,
    /// Everything it shows must be sent again.
    refresh: bool,
    /// What was sent to each of its controls, and when it moved. This and
    /// `seen` know a control whatever its resolution
    /// (`ControlKey::same_at_any_resolution`).
    gates: HashMap<ControlKey, Gate>,
    /// What was sent to each scribble strip.
    strips: HashMap<u8, Gate>,
    /// The resolution each of its controls sends at (its last value's
    /// `Raw::max`): a control it never sent has none.
    seen: HashMap<ControlKey, u16>,
    /// The controls that drove something at the last tick: those that no
    /// longer do are put out.
    answered: HashSet<ControlKey>,
    /// When it last sent something.
    activity: Option<Instant>,
    /// Its clock, if it sends one.
    clock: ClockFollower,
}

impl DeviceState {
    fn new(proposed: usize) -> Self {
        Self { connection: 0, missed: 0, input: None, greeted: None, profile: proposed, proposed, refresh: true, gates: HashMap::new(), strips: HashMap::new(), seen: HashMap::new(), answered: HashSet::new(), activity: None, clock: ClockFollower::new() }
    }
}

/// One line of the MIDI section (`interfaces_midi.rs`).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The device's name.
    pub name: String,
    /// It is plugged in.
    pub plugged: bool,
    /// Its input is open, its output too.
    pub input: bool,
    pub output: bool,
    /// What went wrong with one of its ports (French).
    pub error: Option<String>,
    /// It sent something a moment ago.
    pub lit: bool,
    /// It is switched on.
    pub on: bool,
    /// The profile it has (by name), the one proposed and the one chosen.
    pub profile: String,
    pub proposed: String,
    pub chosen: Option<String>,
}

/// The MIDI controllers' state (see the module's header).
#[derive(Debug)]
pub struct Midi {
    /// The ports, in the background; `None` when they cannot be followed.
    link: Option<Box<dyn Link + Send>>,
    /// Why not, in French.
    link_error: Option<String>,
    /// The device profiles, the generic one first.
    profiles: Vec<Profile>,
    /// Why a profile could not be read (a data file of softlight's is
    /// damaged).
    profile_errors: Vec<String>,
    /// The devices plugged in, as last listed.
    devices: Arc<Devices>,
    /// The devices switched off, as last told to the background threads.
    off: BTreeSet<String>,
    /// By device name.
    states: BTreeMap<Arc<str>, DeviceState>,
    /// What waits to be read, kept between ticks for its room.
    waiting: Vec<Incoming>,
    /// Timecodes received at this tick, until taken.
    timecodes: Vec<(std::sync::Arc<str>, sl_timecode::Reading, std::time::Instant)>,
    /// Remembered by target key.
    memory: HashMap<String, ControlMemory>,
    /// The control being learned, and its target's key.
    learner: Learner,
    learn_key: Option<String>,
    /// A target waited for a control at the last tick.
    learning: bool,
    /// Lines for the status bar (text, whether it is an error).
    messages: Vec<(String, bool)>,
    /// The show's mode at the last tick (a change sends everything again).
    mode: Option<crate::model::Mode>,
    /// When this started: the blinking's phase.
    started: Instant,
    /// The clock's tempo, for the Interfaces view (device and tempo).
    clock: Option<(String, f32)>,
}

impl Midi {
    /// The MIDI controllers of this computer. Where its ports cannot be
    /// followed (the system refuses), softlight works without MIDI and
    /// says why in the Interfaces view.
    #[must_use]
    pub fn start() -> Self {
        let (profiles, errors) = sl_midi::builtin::builtin();
        let profiles = Arc::new(profiles);
        let fits_profiles = Arc::clone(&profiles);
        let fits = move |port: &str| fits_profiles.iter().position(|p| p.fit(port) > 0);
        let hub = sl_midi::hub::Hub::start(Box::new(sl_midi::midir_backend::MidirBackend::new()), fits);
        let (link, link_error) = match hub {
            Ok(hub) => (Some(Box::new(hub) as Box<dyn Link + Send>), None),
            Err(e) => (None, Some(e)),
        };
        Self::with_link(link, link_error, Arc::unwrap_or_clone(profiles), errors)
    }

    /// Without MIDI: for tests, and where the system has no ports.
    #[must_use]
    pub fn without_devices() -> Self {
        let (profiles, errors) = sl_midi::builtin::builtin();
        Self::with_link(None, None, profiles, errors)
    }

    fn with_link(link: Option<Box<dyn Link + Send>>, link_error: Option<String>, profiles: Vec<Profile>, profile_errors: Vec<String>) -> Self {
        Self {
            link,
            link_error,
            profiles,
            profile_errors,
            devices: Arc::new(Devices::default()),
            off: BTreeSet::new(),
            states: BTreeMap::new(),
            waiting: Vec::new(),
            timecodes: Vec::new(),
            memory: HashMap::new(),
            learner: Learner::new(),
            learn_key: None,
            learning: false,
            messages: Vec::new(),
            mode: None,
            started: Instant::now(),
            clock: None,
        }
    }

    /// Another show is in place: its assignments are read afresh, and
    /// the devices show it at once.
    pub fn show_replaced(&mut self) {
        self.memory.clear();
        self.learner = Learner::new();
        self.learn_key = None;
        for state in self.states.values_mut() {
            state.refresh = true;
        }
    }

    /// Lines for the status bar since the last call.
    #[must_use]
    pub fn take_messages(&mut self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.messages)
    }

    /// Reads the devices' list; a device newly seen, or whose profile
    /// changed, is told everything again (`feedback`).
    /// Returns the devices whose input went since the last tick: unplugged,
    /// switched off, failed, opened again (a new connection), or given
    /// another profile. What their buttons held is let go (`input.rs`).
    fn follow_devices(&mut self, show: &Show) -> Vec<Arc<str>> {
        let Self { link, devices, off, states, profiles, .. } = self;
        let Some(link) = link.as_ref() else { return Vec::new() };
        let switched_off = show.midi_map.switched_off();
        if switched_off != *off {
            link.set_off(&switched_off);
            *off = switched_off;
        }
        *devices = link.devices();
        let mut gone = Vec::new();
        for device in &devices.list {
            let state = states.entry(Arc::clone(&device.name)).or_insert_with(|| DeviceState::new(proposed_index(profiles, &device.name)));
            let chosen = show.midi_map.profile_of(&device.name).and_then(|name| profiles.iter().position(|p| p.name == name)).unwrap_or(state.proposed);
            if chosen != state.profile {
                state.profile = chosen;
                state.connection = 0;
                state.refresh = true;
                gone.push(Arc::clone(&device.name));
            }
        }
        for (name, state) in states.iter_mut() {
            let input = devices.get(name).filter(|d| d.input_open && !off.contains(&**name)).map(|d| d.connection);
            if state.input.is_some() && state.input != input && !gone.contains(name) {
                gone.push(Arc::clone(name));
            }
            state.input = input;
        }
        gone
    }

    /// What the Interfaces view shows: the devices plugged in, then the
    /// ones the show sets or uses that are not.
    #[must_use]
    pub fn rows(&self, show: &Show) -> Vec<Row> {
        let plugged: BTreeSet<&str> = self.devices.list.iter().map(|d| &*d.name).collect();
        let mut rows: Vec<Row> = self.devices.list.iter().map(|device| self.row(show, &device.name, Some(device))).collect();
        let absent: BTreeSet<&str> = show.midi_map.devices.iter().map(|d| d.name.as_str()).chain(show.midi_map.assignments.iter().filter_map(|a| a.control.device.as_deref())).filter(|name| !plugged.contains(*name)).collect();
        rows.extend(absent.into_iter().map(|name| self.row(show, name, None)));
        rows
    }

    /// One device of the Interfaces view, `device` when it is plugged in.
    fn row(&self, show: &Show, name: &str, device: Option<&sl_midi::hub::Device>) -> Row {
        let state = self.states.get(name);
        let now = Instant::now();
        let lit = state.and_then(|s| s.activity).is_some_and(|at| now.saturating_duration_since(at) < ACTIVITY_LIGHT);
        let proposed = state.map_or_else(|| proposed_index(&self.profiles, name), |s| s.proposed);
        let profile_name = |index: usize| self.profiles.get(index).map_or_else(|| GENERIC.to_owned(), |p| p.name.clone());
        let used = state.map_or(proposed, |s| s.profile);
        Row {
            name: name.to_owned(),
            plugged: device.is_some(),
            input: device.is_some_and(|d| d.input_open),
            output: device.is_some_and(|d| d.output_open),
            error: device.and_then(|d| d.error.clone()),
            lit,
            on: show.midi_map.is_on(name),
            profile: profile_name(used),
            proposed: profile_name(proposed),
            chosen: show.midi_map.profile_of(name).map(str::to_owned),
        }
    }

    /// Every profile's name, the generic one first (for the choices).
    pub fn profile_names(&self) -> impl Iterator<Item = &str> {
        self.profiles.iter().map(|p| p.name.as_str())
    }

    /// What went wrong, if anything: the MIDI system, or a profile.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        self.link_error.iter().cloned().chain(self.devices.error.clone()).chain(self.profile_errors.iter().cloned()).collect()
    }

    /// The tempo of the MIDI clock heard, and the device that sends it.
    #[must_use]
    pub fn clock(&self) -> Option<&(String, f32)> {
        self.clock.as_ref()
    }
}

/// The place in `profiles` of the profile a port name asks for (the
/// generic one, first, when none fits).
fn proposed_index(profiles: &[Profile], port: &str) -> usize {
    propose(profiles, port).and_then(|proposed| profiles.iter().position(|p| p.name == proposed.name)).unwrap_or(0)
}

#[cfg(test)]
mod tests;
