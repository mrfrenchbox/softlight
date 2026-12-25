//! What the AI changes on this computer, and the show's file: the tempo's
//! source and the videos' sound, preferences of this computer that the top
//! bar's menus set (`tempo_menu.rs`, `sound_menu.rs`), and Ctrl+S. None of
//! them is a step of the history, as by hand. The window writes the
//! preferences at its next frame, as after a click in a menu (`main.rs`).
//!
//! - A tempo source is taken from the system's default device, as a click
//!   on the menu's choice; the sound it hears is only analysed for the
//!   tempo, never recorded nor sent.
//! - Saving never opens a dialog: a show never saved is refused (its
//!   first file is the user's choice), and so is a save while a question
//!   waits on screen. The file is written once the frame is drawn, as for
//!   Ctrl+S (`deferred.rs`); `get_show_state` then says whether changes
//!   are left unsaved.
//!
//! The rules are pure functions on what the menus hold, tested here;
//! `DesignApp::carry_out_on_computer` applies them. Called by
//! `ai_bridge.rs` on the window's thread, under the application's lock.

use std::fmt::Write as _;
use std::path::Path;

use sl_beat::Source;
use sl_mcp::protocol::Request;

use super::names::fold;
use super::orders::unit;
use crate::listen::{self, Listen};
use crate::sound;
use crate::tempo_menu::SOURCES;

/// The tempo source the AI names: the menu's name, or the usual English
/// word.
pub fn tempo_choice(source: &str) -> Result<(sl_beat::Choice, &'static str), String> {
    let folded = fold(source);
    let english = |s: Source| match s {
        Source::Manual => "manual",
        Source::Computer => "computer",
        Source::Input => "input",
    };
    let Some((found, label, _)) = SOURCES.iter().find(|(s, label, _)| fold(label) == folded || english(*s) == folded) else {
        let known: Vec<&str> = SOURCES.iter().map(|(_, label, _)| *label).collect();
        return Err(format!("source du tempo « {source} » inconnue : {}. Rien n'a été fait.", known.join(", ")));
    };
    Ok((sl_beat::Choice { source: *found, device: None }, label))
}

/// The sound switched on or off, its output and volume kept.
#[must_use]
pub fn sound_switched(now: &sound::Choice, on: bool) -> sound::Choice {
    sound::Choice { on, ..now.clone() }
}

/// The general volume the AI asks (0 to 1), as the menu's percentage.
pub fn sound_at(now: &sound::Choice, level: f32) -> Result<sound::Choice, String> {
    let level = unit(level, "level")?;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked 0..1, so 0..=100
    let volume = (level * 100.0).round() as u8;
    Ok(sound::Choice { volume, ..now.clone() })
}

/// The name of the file a save writes, or why the AI may not save now.
pub fn may_save(file: Option<&Path>, asking: bool) -> Result<String, String> {
    if asking {
        return Err("une question attend une réponse dans softlight : rien n'a été enregistré.".to_owned());
    }
    let Some(name) = file.and_then(Path::file_name) else {
        return Err("ce show n'a pas encore de fichier : l'utilisateur l'enregistre une première fois lui-même (Ctrl+S dans softlight) ; l'IA n'ouvre jamais de fenêtre de choix de fichier. Rien n'a été enregistré.".to_owned());
    };
    Ok(name.to_string_lossy().into_owned())
}

/// What `get_show_state` adds about this computer and the file.
#[must_use]
pub fn state_lines(listen: &Listen, sound: &sound::Choice, file: Option<&Path>, modified: bool) -> String {
    let mut text = String::new();
    let source = SOURCES.iter().find(|(s, _, _)| *s == listen.choice.source).map_or("?", |(_, label, _)| *label);
    let _ = writeln!(text, "Source du tempo : {source} — {}", listen::describe(&listen.status).0);
    let _ = writeln!(text, "Son des vidéos : {}, volume général {} %", if sound.on { "allumé" } else { "coupé" }, sound.volume);
    let file = match (file.and_then(Path::file_name), modified) {
        (None, _) => "jamais enregistré (save_show le refuse : le premier fichier est le choix de l'utilisateur)".to_owned(),
        (Some(name), true) => format!("« {} », modifications non enregistrées", name.to_string_lossy()),
        (Some(name), false) => format!("« {} », enregistré", name.to_string_lossy()),
    };
    let _ = writeln!(text, "Fichier du show : {file}");
    text
}

impl crate::DesignApp {
    /// A request of `Kind::Computer`, carried out.
    pub(super) fn carry_out_on_computer(&mut self, request: Request) -> Result<String, String> {
        match request {
            Request::SetTempoSource { source } => {
                let (choice, label) = tempo_choice(&source)?;
                self.listen.choose(choice);
                Ok(format!("source du tempo : {label}, avec l'appareil par défaut du système (le menu du tempo en choisit un autre)"))
            }
            Request::SetVideoSound { on } => {
                self.sound.choose(sound_switched(self.sound.choice(), on));
                if !on {
                    return Ok("son des vidéos coupé".to_owned());
                }
                // The speaker starts now: it may say at once why nothing
                // will be heard.
                Ok(match self.sound.said().trouble {
                    Some(why) => format!("son des vidéos allumé, mais il ne sortira pas : {why}"),
                    None => "son des vidéos allumé : il s'entend quand la vidéo est envoyée aux écrans".to_owned(),
                })
            }
            Request::SetSoundVolume { level } => {
                let choice = sound_at(self.sound.choice(), level)?;
                let volume = choice.volume;
                self.sound.choose(choice);
                Ok(format!("volume général du son à {volume} %"))
            }
            Request::SaveShow => {
                let name = may_save(self.files.show_file(), self.files.asking())?;
                self.save_to_own_file();
                Ok(format!("enregistrement de « {name} » lancé : softlight l'écrit juste après ; get_show_state dira s'il reste des modifications non enregistrées"))
            }
            other => Err(format!("pas un réglage de l'ordinateur : {other:?}")),
        }
    }

    /// The lines of `get_show_state` about this computer and the file.
    pub(super) fn computer_state(&self) -> String {
        state_lines(&self.listen, self.sound.choice(), self.files.show_file(), self.files.modified())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tempo_source_is_taken_by_the_menu_s_name_from_the_default_device() {
        for (said, source) in [("Manuel", Source::Manual), ("son du pc", Source::Computer), ("Entrée son", Source::Input), ("input", Source::Input)] {
            let (choice, _) = tempo_choice(said).unwrap();
            assert_eq!(choice, sl_beat::Choice { source, device: None }, "{said}");
        }
        let why = tempo_choice("micro du voisin").unwrap_err();
        assert!(why.contains("Manuel, Son du PC, Entrée son") && why.contains("Rien n'a été fait"), "{why}");
    }

    #[test]
    fn the_sound_keeps_its_output_and_volume_when_switched() {
        let now = sound::Choice { on: false, device: Some("Casque".to_owned()), volume: 40 };
        assert_eq!(sound_switched(&now, true), sound::Choice { on: true, ..now.clone() });
        assert_eq!(sound_at(&now, 0.8).unwrap().volume, 80);
        assert_eq!(sound_at(&now, 0.8).unwrap().device.as_deref(), Some("Casque"));
        assert!(sound_at(&now, 1.2).is_err());
        assert!(sound_at(&now, f32::NAN).is_err());
    }

    #[test]
    fn a_show_is_saved_only_to_its_own_file_and_never_over_a_question() {
        assert_eq!(may_save(Some(Path::new("/shows/concert.softlight")), false).unwrap(), "concert.softlight");
        assert!(may_save(None, false).unwrap_err().contains("jamais de fenêtre"));
        assert!(may_save(Some(Path::new("/shows/concert.softlight")), true).unwrap_err().contains("question"));
    }

    #[test]
    fn the_state_tells_the_source_the_sound_and_the_file() {
        let listen = Listen::without_devices();
        let lines = state_lines(&listen, &sound::Choice::default(), None, false);
        assert!(lines.contains("Source du tempo : Manuel"), "{lines}");
        assert!(lines.contains("Son des vidéos : coupé, volume général 100 %"), "{lines}");
        assert!(lines.contains("jamais enregistré"), "{lines}");
        let saved = state_lines(&listen, &sound::Choice::default(), Some(Path::new("/shows/concert.softlight")), true);
        assert!(saved.contains("« concert.softlight », modifications non enregistrées"), "{saved}");
    }
}
