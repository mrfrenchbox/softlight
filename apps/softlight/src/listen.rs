//! « Source du tempo » in the application: `Listen`, owned by
//! `DesignApp`, between the listening thread (`sl_beat::Listener`, which
//! opens the sound device) and the show.
//!
//! `input` runs at every tick, after the MIDI controllers and the pads and
//! before the show is played (`tick.rs`, and `DesignApp::prepare_frame`
//! for the window's own tick), so the tempo follows the sound with the
//! window hidden too. It hands the thread the source chosen when it
//! changed, then drains what the thread said (bounded, never waits): a
//! status, the devices of this computer, or a tempo with one of its beats,
//! given to the show (`Show::follow_heard`). From the first tempo heard on,
//! and for as long as a sound source is chosen, the show follows the sound
//! (`Tempo::sound_followed`): the BPM is not typed, a tap only puts the bar
//! line, and the ÷2 and ×2 buttons (`scale_tempo`) tell the thread which
//! of a tempo, its half or its double is the show's. When the sound stops or the device disappears the show simply
//! keeps the last tempo; the thread looks for the device again by itself.
//!
//! The choice is a preference of this computer (`preferences.rs`), saved
//! by the window's frame when it changes (`DesignApp::frame`); the top
//! bar's menu shows and changes it (`tempo_menu.rs`).

use std::time::{Duration, Instant};

use sl_beat::{Choice, Devices, Hearing, Listener, Message, Problem, Source, Status};

use crate::model::Show;

/// The source chosen, the thread and what it last said.
#[derive(Debug)]
pub struct Listen {
    /// `None`: no thread (a review picture, or the system refused one).
    listener: Option<Listener>,
    /// What the user chose.
    pub choice: Choice,
    /// What the thread was last asked to listen to.
    asked: Option<Choice>,
    /// What the thread last said it does.
    pub status: Status,
    /// The devices of this computer, as last listed.
    pub devices: Devices,
    /// A tempo was heard since the source was chosen.
    heard: bool,
    /// The tempos chosen by hand (÷2, ×2) so far: a beat heard before the
    /// last one is forgotten.
    holds: u32,
    /// The last one, until the thread is told: its tempo, and one of its
    /// beats.
    untold: Option<(f64, Instant)>,
}

impl Listen {
    /// Starts the listening thread on `choice` (this computer's
    /// preference).
    #[must_use]
    pub fn start(choice: Choice) -> Self {
        let listener = Listener::start().ok();
        let status = if listener.is_some() { Status::Off } else { Status::Trouble(Problem::Failed("le système a refusé le fil d'écoute".to_owned())) };
        Self { listener, choice, asked: None, status, devices: Devices::default(), heard: false, holds: 0, untold: None }
    }

    /// No thread, nothing listened to: for a review picture, which never
    /// takes the sound devices from other programs.
    #[must_use]
    pub fn without_devices() -> Self {
        Self { listener: None, choice: Choice::default(), asked: None, status: Status::Off, devices: Devices::default(), heard: false, holds: 0, untold: None }
    }

    /// Listens to `choice` from the next tick on.
    pub fn choose(&mut self, choice: Choice) {
        if choice != self.choice {
            self.choice = choice;
            self.heard = false;
            self.untold = None;
        }
    }

    /// The ÷2 and ×2 buttons at `at`: the show's tempo times `times`, which
    /// the sound, if it sets the tempo, keeps from then on.
    pub fn scale_tempo(&mut self, show: &mut Show, times: f32, at: Instant) {
        if !show.scale_tempo(times) || !show.tempo.sound_followed {
            return;
        }
        let bpm = f64::from(show.bpm);
        let since_beat = show.beat_clock.rem_euclid(1.0) * 60.0 / bpm;
        let beat = Duration::try_from_secs_f64(since_beat).ok().and_then(|d| at.checked_sub(d)).unwrap_or(at);
        self.holds = self.holds.wrapping_add(1);
        self.untold = Some((bpm, beat));
    }

    /// Asks the thread for this computer's devices (they come in a moment).
    pub fn ask_devices(&self) {
        if let Some(listener) = &self.listener {
            // Not asked now (its queue is full): the menu asks again when
            // it is opened next.
            let _ = listener.ask_devices();
        }
    }

    /// At every tick: hands the thread a new choice, then gives the show
    /// what it heard. `now`: the show's seconds at `at`.
    pub fn input(&mut self, show: &mut Show, now: f64, at: Instant) {
        let Some(listener) = &self.listener else {
            show.tempo.sound_followed = false;
            return;
        };
        if self.asked.as_ref() != Some(&self.choice) && listener.choose(self.choice.clone()) {
            self.asked = Some(self.choice.clone());
        }
        if let Some((bpm, beat)) = self.untold
            && listener.hold(bpm, beat, self.holds)
        {
            self.untold = None;
        }
        let (messages, running) = listener.drain();
        self.apply(show, messages, now, at);
        if !running {
            self.listener = None;
            self.status = Status::Trouble(Problem::Failed("l'écoute s'est arrêtée : relance softlight pour la retrouver".to_owned()));
        }
    }

    /// What the thread said, given to the show.
    fn apply(&mut self, show: &mut Show, messages: Vec<Message>, now: f64, at: Instant) {
        let listening = self.choice.source != Source::Manual;
        for message in messages {
            match message {
                Message::Status(status) => self.status = status,
                Message::Devices(devices) => self.devices = devices,
                // A beat from before a change to « Manuel », or before ÷2 or
                // ×2, is forgotten.
                Message::Beat(beat) if listening && beat.hold == self.holds => {
                    let ago = at.checked_duration_since(beat.at).map_or_else(|| -beat.at.duration_since(at).as_secs_f64(), |d| d.as_secs_f64());
                    #[allow(clippy::cast_possible_truncation)] // a tempo between 85 and 205
                    show.follow_heard(beat.bpm as f32, now - ago);
                    self.heard = true;
                }
                Message::Beat(_) => {}
            }
        }
        show.tempo.sound_followed = listening && self.heard;
    }
}

/// How a status reads in the top bar's menu, and whether it is a problem.
#[must_use]
pub fn describe(status: &Status) -> (String, bool) {
    match status {
        Status::Off => ("Le tempo est tapé ou saisi à la main.".to_owned(), false),
        Status::Listening { device, hearing } => {
            let heard = match hearing {
                Hearing::Silence => "pas de son".to_owned(),
                Hearing::NoRhythm => "pas de rythme clair".to_owned(),
                Hearing::Searching(bpm) => format!("cherche… ({bpm:.1} BPM ?)"),
                Hearing::Steady(bpm) => format!("calé à {bpm:.1} BPM"),
            };
            (format!("Écoute « {device} » : {heard}"), false)
        }
        Status::Trouble(Problem::NoComputerSound(detail)) => (
            format!("Le son du PC ne peut pas être capté ici ({detail}). Utilise « Entrée son ». Sur Mac : macOS 14.6 ou plus récent, et l'autorisation « Enregistrement audio du système »."),
            true,
        ),
        Status::Trouble(Problem::Missing(device)) => (format!("« {device} » n'est pas branché : softlight le cherche toutes les 3 s et garde le dernier tempo."), true),
        Status::Trouble(Problem::Failed(detail)) => (format!("Écoute impossible ({detail}) : nouvel essai toutes les 3 s, le dernier tempo est gardé."), true),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sl_beat::Beat;

    use super::*;

    fn listening(source: Source) -> Listen {
        Listen { choice: Choice { source, device: None }, ..Listen::without_devices() }
    }

    #[test]
    fn a_tempo_heard_is_given_to_the_show_which_then_follows_the_sound() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.update(10.0);
        let mut listen = listening(Source::Computer);
        let at = Instant::now();
        listen.apply(&mut show, vec![Message::Status(Status::Off)], 10.0, at);
        assert!(!show.tempo.sound_followed, "nothing heard yet: the tempo is still typed");
        let beat = Beat { bpm: 174.0, at: at.checked_sub(Duration::from_millis(100)).unwrap_or(at), hold: 0 };
        listen.apply(&mut show, vec![Message::Beat(beat)], 10.0, at);
        assert!((show.bpm - 174.0).abs() < 1e-3);
        assert!(show.tempo.sound_followed);
        // The sound stops: the tempo stays.
        listen.apply(&mut show, vec![Message::Status(Status::Trouble(Problem::Missing("Carte".to_owned())))], 11.0, at);
        assert!((show.bpm - 174.0).abs() < 1e-3);
        // Back to « Manuel »: typed again, late beats forgotten.
        listen.choose(Choice::default());
        listen.apply(&mut show, vec![Message::Beat(Beat { bpm: 90.0, at, hold: 0 })], 12.0, at);
        assert!((show.bpm - 174.0).abs() < 1e-3);
        assert!(!show.tempo.sound_followed);
    }

    #[test]
    fn half_the_tempo_heard_is_kept_and_a_beat_heard_before_is_forgotten() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.update(10.0);
        let mut listen = listening(Source::Computer);
        let at = Instant::now();
        let beat = |bpm, hold| vec![Message::Beat(Beat { bpm, at, hold })];
        listen.apply(&mut show, beat(174.0, 0), 10.0, at);
        listen.scale_tempo(&mut show, 0.5, at);
        assert!((show.bpm - 87.0).abs() < 1e-3);
        assert!(listen.untold.is_some_and(|(bpm, _)| (bpm - 87.0).abs() < 1e-3), "the thread is to be told");
        listen.apply(&mut show, beat(174.0, 0), 10.1, at);
        assert!((show.bpm - 87.0).abs() < 1e-3, "heard before the button");
        listen.apply(&mut show, beat(87.5, 1), 10.2, at);
        assert!((show.bpm - 87.5).abs() < 1e-3, "heard after it");
    }

    #[test]
    fn a_tempo_typed_is_halved_without_the_thread() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.set_bpm(120.0);
        let mut listen = listening(Source::Manual);
        listen.scale_tempo(&mut show, 0.5, Instant::now());
        assert!((show.bpm - 60.0).abs() < 1e-3);
        assert!(listen.untold.is_none());
    }

    #[test]
    fn devices_and_statuses_are_kept_for_the_menu() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut listen = listening(Source::Input);
        let devices = Devices { computer: vec!["Haut-parleurs".to_owned()], inputs: vec!["RODE".to_owned()] };
        let status = Status::Listening { device: "RODE".to_owned(), hearing: Hearing::Steady(128.0) };
        listen.apply(&mut show, vec![Message::Devices(devices.clone()), Message::Status(status.clone())], 0.0, Instant::now());
        assert_eq!(listen.devices, devices);
        assert_eq!(describe(&listen.status), ("Écoute « RODE » : calé à 128.0 BPM".to_owned(), false));
    }

    #[test]
    fn a_mac_that_cannot_capture_its_sound_says_to_use_the_input() {
        let (text, problem) = describe(&Status::Trouble(Problem::NoComputerSound("tap refusé".to_owned())));
        assert!(problem);
        assert!(text.contains("Utilise « Entrée son »"), "{text}");
    }

    #[test]
    fn without_a_thread_the_show_never_follows_the_sound() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.tempo.sound_followed = true;
        let mut listen = listening(Source::Computer);
        listen.input(&mut show, 0.0, Instant::now());
        assert!(!show.tempo.sound_followed);
    }
}
