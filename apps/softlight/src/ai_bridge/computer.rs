//! What the AI changes on this computer, and the show's file: the tempo's
//! source and the videos' sound, preferences of this computer that the top
//! bar's menus set (`tempo_menu.rs`, `sound_menu.rs`), the OSC link that
//! its window sets (`osc_window.rs`), and Ctrl+S. None of them is a step
//! of the history, as by hand. The window writes the tempo's and the
//! sound's preferences at its next frame, as after a click in a menu
//! (`main.rs`); the OSC link's are written at once, as by its window.
//!
//! - A tempo source is taken from the system's default device, as a click
//!   on the menu's choice; the sound it hears is only analysed for the
//!   tempo, never recorded nor sent.
//! - The OSC link sends only to an address of the local network when the
//!   AI chooses it (loopback, private, link-local, Tailscale's 100.64/10,
//!   or a broadcast): nothing goes further without the user, who may
//!   choose any address on the screen. The port listened on is set on the
//!   screen only.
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
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::Path;

use sl_beat::Source;
use sl_mcp::protocol::Request;

use super::names::fold;
use super::orders::unit;
use crate::listen::{self, Listen};
use crate::osc::{self, Lead, Share};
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

/// What the AI asks of the OSC link (`null` fields keep what is set), all
/// checked before anything changes.
#[derive(Debug, Clone, Copy)]
pub struct OscAsked<'a> {
    pub on: Option<bool>,
    pub send_to: Option<&'a str>,
    pub lead: Option<&'a str>,
    pub share: Option<&'a [String]>,
}

/// The OSC link as the AI asks it, from what is set now.
pub fn osc_link(now: osc::Choice, asked: OscAsked<'_>) -> Result<osc::Choice, String> {
    let mut next = now;
    if let Some(on) = asked.on {
        next.on = on;
    }
    if let Some(text) = asked.send_to {
        next.to = destination(text, now.to.port())?;
    }
    if let Some(lead) = asked.lead {
        next.lead = match fold(lead).replace(['\'', '’', ' '], "").as_str() {
            "softlight" => Lead::Softlight,
            "lautre" | "autre" | "other" => Lead::Other,
            "lesdeux" | "deux" | "both" => Lead::Both,
            _ => return Err(format!("« {lead} » : qui mène est softlight, l'autre ou les deux. Rien n'a été fait.")),
        };
    }
    if let Some(names) = asked.share {
        let mut share = Share { tempo: false, downbeat: false, scenes: false, color: false };
        for name in names {
            match fold(name).as_str() {
                "tempo" | "bpm" => share.tempo = true,
                "premier temps" | "premiertemps" | "downbeat" => share.downbeat = true,
                "scenes" | "scene" => share.scenes = true,
                "couleur" | "couleurs" | "color" => share.color = true,
                _ => return Err(format!("« {name} » ne se partage pas : tempo, premier temps, scènes ou couleur. Rien n'a été fait.")),
            }
        }
        next.share = share;
    }
    Ok(next)
}

/// Where the AI may send: an address of the local network, with its port
/// or with `port`.
fn destination(text: &str, port: u16) -> Result<SocketAddrV4, String> {
    let text = text.trim();
    let address = text.parse::<SocketAddrV4>().or_else(|_| text.parse::<Ipv4Addr>().map(|ip| SocketAddrV4::new(ip, port)));
    let Ok(address) = address else {
        return Err(format!("« {text} » n'est pas une adresse : par exemple 127.0.0.1:8010 ou 192.168.1.20. Rien n'a été fait."));
    };
    if address.port() == 0 {
        return Err("le port 0 ne mène nulle part. Rien n'a été fait.".to_owned());
    }
    if !local(*address.ip()) {
        return Err(format!("{} n'est pas une adresse du réseau local : l'IA n'envoie qu'à ce réseau (192.168…, 10…, 127.0.0.1) ; une autre adresse se règle à l'écran, fenêtre « Lien OSC ». Rien n'a été fait.", address.ip()));
    }
    Ok(address)
}

/// Whether `ip` stays on the local network: this computer, a private or
/// link-local network, Tailscale's (100.64/10), or a broadcast.
fn local(ip: Ipv4Addr) -> bool {
    let [first, second, ..] = ip.octets();
    let shared = first == 100 && (second & 0xC0) == 64;
    ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_broadcast() || shared
}

/// What the OSC link is, in a line, and what came and went.
#[must_use]
pub fn osc_line(choice: osc::Choice, status: &osc::Status<'_>) -> String {
    if !choice.on {
        return "Lien OSC : éteint".to_owned();
    }
    let lead = match choice.lead {
        Lead::Softlight => "softlight mène",
        Lead::Other => "softlight suit l'autre",
        Lead::Both => "les deux mènent",
    };
    let share = choice.share;
    let shared: Vec<&str> = [(share.tempo, "tempo"), (share.downbeat, "premier temps"), (share.scenes, "scènes"), (share.color, "couleur")].into_iter().filter(|(on, _)| *on).map(|(_, name)| name).collect();
    let shared = if shared.is_empty() { "rien".to_owned() } else { shared.join(", ") };
    let listening = status.listening.map_or_else(|| format!("le port {} n'écoute pas", choice.listen), |port| format!("écoute sur le port {port}"));
    let counts = status.counts;
    let mut line = format!("Lien OSC : allumé, {listening}, envoie à {}, {lead}, partagés : {shared} ; {} reçu(s), {} suivi(s), {} envoyé(s)", choice.to, counts.received, counts.applied, counts.sent);
    if let Some(error) = status.error {
        let _ = write!(line, " ; {error}");
    }
    line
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
            Request::SetOscLink { on, send_to, lead, share } => {
                let asked = OscAsked { on, send_to: send_to.as_deref(), lead: lead.as_deref(), share: share.as_deref() };
                let choice = osc_link(self.files.osc(), asked)?;
                self.files.set_osc(choice);
                self.osc.set(choice, &self.show);
                Ok(osc_line(choice, &self.osc.status()))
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
        let osc = osc_line(self.files.osc(), &self.osc.status());
        state_lines(&self.listen, self.sound.choice(), self.files.show_file(), self.files.modified()) + &osc + "\n"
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
    fn the_osc_link_takes_a_local_address_a_lead_and_what_is_shared() {
        let now = osc::Choice::default();
        let keep = OscAsked { on: None, send_to: None, lead: None, share: None };
        assert_eq!(osc_link(now, keep).unwrap(), now, "null keeps it all");
        let share = ["Tempo".to_owned(), "Scènes".to_owned()];
        let asked = OscAsked { on: Some(true), send_to: Some("192.168.1.20"), lead: Some("L’autre"), share: Some(&share) };
        let next = osc_link(now, asked).unwrap();
        assert_eq!(next.to, "192.168.1.20:8010".parse().unwrap(), "the port kept");
        assert_eq!((next.on, next.lead), (true, Lead::Other));
        assert_eq!(next.share, Share { tempo: true, downbeat: false, scenes: true, color: false });
        for address in ["127.0.0.1:8011", "10.0.0.255:9000", "100.101.102.103", "169.254.3.4", "255.255.255.255"] {
            assert!(osc_link(now, OscAsked { send_to: Some(address), ..keep }).is_ok(), "{address}");
        }
        for address in ["8.8.8.8:53", "100.200.1.1", "mon-pc:8010", "192.168.1.20:0"] {
            assert!(osc_link(now, OscAsked { send_to: Some(address), ..keep }).unwrap_err().contains("Rien n'a été fait"), "{address}");
        }
        assert!(osc_link(now, OscAsked { lead: Some("personne"), ..keep }).is_err());
        let wrong = ["tempo".to_owned(), "lasers".to_owned()];
        assert!(osc_link(now, OscAsked { on: Some(true), share: Some(&wrong), ..keep }).unwrap_err().contains("lasers"));
        let nothing: [String; 0] = [];
        assert_eq!(osc_link(now, OscAsked { share: Some(&nothing), ..keep }).unwrap().share, Share { tempo: false, downbeat: false, scenes: false, color: false });
    }

    #[test]
    fn the_osc_line_says_what_the_link_does() {
        let status = osc::Status { listening: Some(8011), error: None, counts: osc::Counts { received: 2, applied: 1, left: 1, sent: 7 }, garbled: 0, dropped: 0, last: None, note: None };
        assert_eq!(osc_line(osc::Choice::default(), &status), "Lien OSC : éteint");
        let on = osc::Choice { on: true, ..osc::Choice::default() };
        assert_eq!(osc_line(on, &status), "Lien OSC : allumé, écoute sur le port 8011, envoie à 127.0.0.1:8010, softlight mène, partagés : tempo, premier temps, scènes, couleur ; 2 reçu(s), 1 suivi(s), 7 envoyé(s)");
        let taken = osc::Status { listening: None, error: Some("Le port 8011 est déjà pris"), ..status };
        assert!(osc_line(on, &taken).contains("le port 8011 n'écoute pas, ") && osc_line(on, &taken).ends_with("déjà pris"));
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
