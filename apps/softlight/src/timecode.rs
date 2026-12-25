//! Timecodes in the application: `Timecodes`, owned by `DesignApp`,
//! between what brings them (the MIDI ports, the Art-Net port, a sound
//! input) and the big timelines that follow one (`model/timelines.rs`).
//!
//! `input` runs at every tick, before the show is played (`tick.rs`,
//! `DesignApp::prepare_frame`): it takes what came (bounded, never waits),
//! each source has a clock that follows it (`sl_timecode::Follower`), and
//! the show is told where each one is (`Show::timecode`).
//!
//! MIDI and Art-Net are always listened to: their ports are open anyway.
//! The sound input is opened only while the show has a timeline that
//! follows it (« Entrée son »). Which input is a preference of this
//! computer.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sl_beat::timecode::{Ear, State};
use sl_timecode::{Follower, Heard, Reading};

use crate::model::Show;
use crate::show_timeline::{Clock, TimecodeSource};
use crate::threads::lock;

/// Where the network search leaves the timecodes it receives.
pub type Mail = Arc<Mutex<Vec<(Reading, Instant)>>>;
/// Readings waiting there at most.
pub const MAIL: usize = 64;
/// Of two controllers that send a timecode, the first one is followed
/// until it is silent this long.
const ANOTHER_AFTER: Duration = Duration::from_secs(1);

/// Where each timecode is, for the show (never saved).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Current {
    midi: Option<Heard>,
    art_net: Option<Heard>,
    sound: Option<Heard>,
}

impl Current {
    #[must_use]
    pub const fn of(&self, source: TimecodeSource) -> Option<Heard> {
        match source {
            TimecodeSource::Midi => self.midi,
            TimecodeSource::ArtNet => self.art_net,
            TimecodeSource::Sound => self.sound,
        }
    }

    #[cfg(test)]
    pub const fn midi_at(position: f64, running: bool) -> Self {
        Self { midi: Some(Heard { position, running }), art_net: None, sound: None }
    }
}

/// See the module's header.
#[derive(Debug, Default)]
pub struct Timecodes {
    midi: Follower,
    art_net: Follower,
    sound: Follower,
    /// The controller followed, and when it last spoke.
    from: Option<(Arc<str>, Instant)>,
    network: Option<Mail>,
    /// The sound input, while a timeline follows it.
    ear: Option<Ear>,
    /// The input chosen; `None`: the system's.
    device: Option<String>,
    /// Why there is no ear, in French.
    failed: Option<String>,
}

impl Timecodes {
    /// With this computer's choice of a sound input, and what the network
    /// search receives.
    #[must_use]
    pub fn new(device: Option<String>, network: Mail) -> Self {
        Self { device, network: Some(network), ..Self::default() }
    }

    #[must_use]
    pub const fn device(&self) -> &Option<String> {
        &self.device
    }

    /// Listens to another sound input.
    pub fn choose(&mut self, device: Option<String>) {
        if device != self.device {
            self.device = device;
            self.close();
        }
    }

    fn close(&mut self) {
        self.ear = None;
        self.failed = None;
        self.sound = Follower::default();
    }

    /// Takes what came since the last tick (`midi`: from the controllers)
    /// and tells `show` where each timecode is at `at`.
    pub fn input(&mut self, show: &mut Show, midi: Vec<(Arc<str>, Reading, Instant)>, at: Instant) {
        for (device, reading, received) in midi {
            if self.follows(&device, received) {
                self.midi.receive(reading, received);
            }
        }
        if let Some(mail) = &self.network {
            let mail = std::mem::take(&mut *lock(mail));
            mail.into_iter().for_each(|(reading, received)| self.art_net.receive(reading, received));
        }
        self.hear(show);
        show.timecode = Current { midi: self.midi.heard(at), art_net: self.art_net.heard(at), sound: self.sound.heard(at) };
    }

    /// Whether `device` is the controller followed, or becomes it.
    fn follows(&mut self, device: &Arc<str>, at: Instant) -> bool {
        let other = self.from.as_ref().is_some_and(|(known, last)| known != device && at.saturating_duration_since(*last) < ANOTHER_AFTER);
        if !other {
            self.from = Some((Arc::clone(device), at));
        }
        !other
    }

    /// Opens or closes the sound input as the show needs it, and takes
    /// what it heard.
    fn hear(&mut self, show: &Show) {
        let needed = show.timelines.iter().any(|t| matches!(t.clock, Clock::Timecode { source: TimecodeSource::Sound, .. }));
        if !needed {
            if self.ear.is_some() || self.failed.is_some() {
                self.close();
            }
            return;
        }
        if self.ear.is_none() && self.failed.is_none() {
            match Ear::open(self.device.clone()) {
                Ok(ear) => self.ear = Some(ear),
                Err(e) => self.failed = Some(format!("écoute impossible à démarrer ({e})")),
            }
        }
        if let Some(ear) = &self.ear {
            for (reading, at) in ear.take() {
                self.sound.receive(reading, at);
            }
        }
    }

    /// What comes from `source` at `now`, for the user, and whether all is
    /// well.
    #[must_use]
    pub fn describe(&self, source: TimecodeSource, now: Instant) -> (String, bool) {
        let follower = match source {
            TimecodeSource::Midi => &self.midi,
            TimecodeSource::ArtNet => &self.art_net,
            TimecodeSource::Sound => &self.sound,
        };
        let trouble = if source == TimecodeSource::Sound { self.trouble() } else { None };
        match (follower.last(), follower.heard(now), trouble) {
            (Some(reading), Some(heard), _) if heard.running => (format!("Reçu : {} ({} images/s)", reading.timecode, images(reading)), true),
            (_, _, Some(why)) => (why, false),
            (Some(reading), ..) => (format!("À l'arrêt sur {}", reading.timecode), false),
            (None, ..) => (nothing_yet(source).to_owned(), false),
        }
    }

    /// Why no timecode is heard on the sound input.
    fn trouble(&self) -> Option<String> {
        if let Some(why) = &self.failed {
            return Some(why.clone());
        }
        match self.ear.as_ref()?.state() {
            State::Opening => Some("Ouverture de l'entrée son…".to_owned()),
            State::Listening { device, sound: false } => Some(format!("« {device} » : pas de son")),
            State::Listening { device, sound: true } => Some(format!("« {device} » : du son, mais pas de timecode")),
            State::Trouble(sl_beat::Problem::Missing(device)) => Some(format!("« {device} » n'est pas branché : softlight le cherche toutes les 3 s")),
            State::Trouble(sl_beat::Problem::Failed(why) | sl_beat::Problem::NoComputerSound(why)) => Some(format!("Écoute impossible ({why}) : nouvel essai toutes les 3 s")),
        }
    }
}

const fn nothing_yet(source: TimecodeSource) -> &'static str {
    match source {
        TimecodeSource::Midi => "Rien reçu. Le contrôleur doit être allumé dans la vue Interfaces, section MIDI.",
        TimecodeSource::ArtNet => "Rien reçu sur le réseau.",
        TimecodeSource::Sound => "Rien entendu.",
    }
}

fn images(reading: &Reading) -> String {
    match reading.timecode.rate() {
        sl_timecode::Rate::F30Drop => "29,97".to_owned(),
        other => other.numbers().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_timecode::{Rate, Timecode};
    use std::path::Path;

    fn reading(second: u8, frame: u8) -> Reading {
        Reading::begun(Timecode::new((1, 0, second, frame), Rate::F25).unwrap(), 0.0)
    }

    #[test]
    fn each_source_is_followed_on_its_own() {
        let mail = Mail::default();
        let mut timecodes = Timecodes::new(None, Arc::clone(&mail));
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let start = Instant::now();
        let (desk, other): (Arc<str>, Arc<str>) = ("Table".into(), "Autre".into());
        for frame in 0..10_u8 {
            let at = start + Duration::from_millis(u64::from(frame) * 40);
            lock(&mail).push((reading(30, frame), at));
            // A second controller must not pull the first one about.
            let midi = vec![(Arc::clone(&desk), reading(5, frame), at), (Arc::clone(&other), reading(50, frame), at)];
            timecodes.input(&mut show, midi, at);
        }
        let now = start + Duration::from_millis(360);
        assert!(show.timecode.of(TimecodeSource::Midi).is_some_and(|h| h.running && (h.position - 3605.36).abs() < 1e-6));
        assert!(show.timecode.of(TimecodeSource::ArtNet).is_some_and(|h| h.running && (h.position - 3630.36).abs() < 1e-6));
        assert_eq!(show.timecode.of(TimecodeSource::Sound), None);
        assert_eq!(timecodes.describe(TimecodeSource::Midi, now), ("Reçu : 01:00:05:09 (25 images/s)".to_owned(), true));
        assert!(!timecodes.describe(TimecodeSource::Midi, now + Duration::from_secs(9)).1);
        assert!(timecodes.describe(TimecodeSource::Sound, now).0.contains("Rien"));
        assert!(timecodes.ear.is_none(), "no input opened for nothing");
    }
}
