//! What this computer remembers between two launches, read and written
//! through `Files` (`preferences.rs` holds the file): the tempo's source,
//! the guest mode, the favourite and recent media, the videos' decoding
//! and sound, the phone remote and its paired phones, the OSC link, the
//! timecode input,
//! the question before deleting fixtures, the last show. Each change is
//! written at once (a small file), never for a review picture.
//!
//! On the window's thread, under the application's lock, as the rest of
//! `Files`.

use super::Files;
use crate::preferences::Preferences;

impl Files {
    /// Changes what this computer remembers, and writes it at once (a small
    /// file) when something did change. Never for a review picture.
    pub(super) fn remember(&mut self, change: impl FnOnce(&mut Preferences)) {
        if self.review {
            return;
        }
        let mut changed = self.preferences.clone();
        change(&mut changed);
        if changed == self.preferences {
            return;
        }
        self.preferences = changed;
        if let Err(e) = self.preferences.save(&self.folders.settings) {
            self.error(format!("préférences non enregistrées : {e}"));
        }
    }

    /// Whether to ask before deleting fixtures (a preference of this
    /// computer, `fixture_delete`).
    #[must_use]
    pub const fn asks_before_deleting(&self) -> bool {
        !self.preferences.delete_without_asking
    }

    /// Where the tempo comes from, as this computer remembers it.
    #[must_use]
    pub const fn tempo_source(&self) -> &sl_beat::Choice {
        &self.preferences.tempo
    }

    /// Guest mode, as this computer remembers it.
    #[must_use]
    pub const fn guest_mode(&self) -> bool {
        self.preferences.guest_mode
    }

    /// Guest auto-resume delay, as this computer remembers it, in seconds.
    #[must_use]
    pub const fn guest_delay(&self) -> u32 {
        self.preferences.guest_auto_resume_seconds
    }

    /// Keeps a new « Source du tempo » in the preferences (written at once).
    pub fn remember_tempo_source(&mut self, choice: &sl_beat::Choice) {
        if self.preferences.tempo != *choice {
            self.remember(|p| p.tempo = choice.clone());
        }
    }

    /// The favourite media and the last ones played, as this computer
    /// remembers them.
    #[must_use]
    pub const fn media_marks(&self) -> &crate::media_marks::MediaMarks {
        &self.preferences.media_marks
    }

    /// Keeps the favourite media and the last ones played in the
    /// preferences (written at once when they changed).
    pub fn remember_media_marks(&mut self, marks: &crate::media_marks::MediaMarks) {
        if self.preferences.media_marks != *marks {
            self.remember(|p| p.media_marks = marks.clone());
        }
    }

    /// Whether the graphics card may decode heavy videos, as this computer
    /// remembers it.
    #[must_use]
    pub const fn card_videos(&self) -> bool {
        self.preferences.card_videos
    }

    /// Lets the graphics card decode heavy videos or not, and keeps it in
    /// the preferences.
    pub fn set_card_videos(&mut self, on: bool) {
        self.remember(|p| p.card_videos = on);
    }

    /// The phone remote's switch and port, as this computer remembers them.
    #[must_use]
    pub const fn remote(&self) -> crate::remote::Choice {
        self.preferences.remote
    }

    /// Keeps the phone remote's switch and port in the preferences.
    pub fn set_remote(&mut self, choice: crate::remote::Choice) {
        self.remember(|p| p.remote = choice);
    }

    /// The OSC link, as this computer remembers it.
    #[must_use]
    pub const fn osc(&self) -> crate::osc::Choice {
        self.preferences.osc
    }

    /// Keeps the OSC link's choices in the preferences.
    pub fn set_osc(&mut self, choice: crate::osc::Choice) {
        self.remember(|p| p.osc = choice);
    }

    /// What is pinned at the top of the fixtures' inspector, as this
    /// computer remembers it.
    #[must_use]
    pub const fn pins(&self) -> &crate::inspector_fixtures::pins::Pins {
        &self.preferences.pins
    }

    /// Keeps what is pinned in the preferences, when it changed.
    pub fn remember_pins(&mut self, pins: &crate::inspector_fixtures::pins::Pins) {
        if self.preferences.pins != *pins {
            self.remember(|p| p.pins = pins.clone());
        }
    }

    /// The videos' sound, as this computer remembers it.
    #[must_use]
    pub const fn sound(&self) -> &crate::sound::Choice {
        &self.preferences.sound
    }

    /// Keeps the choices made for the sound in the preferences.
    pub fn remember_sound(&mut self, choice: &crate::sound::Choice) {
        if self.preferences.sound != *choice {
            self.remember(|p| p.sound = choice.clone());
        }
    }

    /// The sound input timecodes come by; `None`: the system's.
    #[must_use]
    pub const fn timecode_input(&self) -> &Option<String> {
        &self.preferences.timecode_input
    }

    pub fn remember_timecode_input(&mut self, device: &Option<String>) {
        if self.preferences.timecode_input != *device {
            self.remember(|p| p.timecode_input.clone_from(device));
        }
    }

    /// The phones paired on this computer.
    #[must_use]
    pub fn phones(&self) -> Vec<sl_remote::Phone> {
        crate::remote::phones::load(&self.folders.settings)
    }

    /// Keeps the paired phones (a small file, written at once).
    pub fn keep_phones(&mut self, phones: &[sl_remote::Phone]) {
        if self.review {
            return;
        }
        if let Err(e) = crate::remote::phones::save(&self.folders.settings, phones) {
            self.error(format!("téléphones appairés non enregistrés : {e}"));
        }
    }

    /// Turns guest mode on or off, and keeps it in the preferences
    /// (a small file, written at once).
    pub fn set_guest_mode(&mut self, mode: bool) {
        if self.preferences.guest_mode != mode {
            self.remember(|p| p.guest_mode = mode);
        }
    }

    /// Keeps the guest auto-resume delay, in seconds (bounded to 5..=600),
    /// in the preferences (a small file, written at once).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn set_guest_delay(&mut self, delay: f64) {
        let delay = delay.clamp(5.0, 600.0) as u32;
        if self.preferences.guest_auto_resume_seconds != delay {
            self.remember(|p| p.guest_auto_resume_seconds = delay);
        }
    }

    /// Turns the question before deleting fixtures on or off, and keeps it
    /// in the preferences (a small file, written at once).
    pub fn ask_before_deleting(&mut self, ask: bool) {
        self.remember(|p| p.delete_without_asking = !ask);
    }
}
