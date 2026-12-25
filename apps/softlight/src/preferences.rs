//! What softlight remembers between launches on this computer (the last
//! show, whether to ask before deleting fixtures, where the tempo comes
//! from and which sound device: devices belong to a computer, not to a
//! show), in a small JSON file in
//! the user's settings folder. A missing or unreadable file simply means
//! "nothing remembered".
//!
//! Read once at launch (`Files::new`) and written each time a show is
//! opened or saved, when the question is turned off or on and when the
//! « Source du tempo » changes (`files.rs`), on the window's thread.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::media_marks::MediaMarks;

/// The file's name, in the settings folder.
const FILE: &str = "preferences.json";
/// The key of the last show's path in that file.
const LAST_SHOW: &str = "dernier_show";
/// The key of « Ne plus demander » for deleting fixtures.
const DELETE_WITHOUT_ASKING: &str = "supprimer_sans_demander";
/// The keys of the « Source du tempo » and of its device (absent or null:
/// the system's default device).
const TEMPO_SOURCE: &str = "source_du_tempo";
const TEMPO_DEVICE: &str = "peripherique_du_tempo";
/// The source's values in that file.
const SOURCES: [(sl_beat::Source, &str); 3] = [(sl_beat::Source::Manual, "manuel"), (sl_beat::Source::Computer, "son_du_pc"), (sl_beat::Source::Input, "entree_son")];
/// The key of « Mode invité » in the preferences file.
const GUEST_MODE: &str = "mode_invite";
/// The key of the guest auto-resume delay, in seconds (default 30).
const GUEST_AUTO_RESUME: &str = "reprise_auto_invite";
/// The keys of the favourite media and of the last ones played
/// (`media_marks`), lists of texts.
const FAVOURITE_MEDIA: &str = "medias_favoris";
const RECENT_MEDIA: &str = "medias_recents";
/// The key of « La carte graphique décode les vidéos lourdes ».
const CARD_VIDEOS: &str = "videos_par_la_carte";
/// The keys of « Son des vidéos », of its output (absent or null: the
/// system's) and of the general volume, 0 to 100.
const SOUND: &str = "son_des_videos";
const SOUND_DEVICE: &str = "sortie_son";
const SOUND_VOLUME: &str = "volume_du_son";
/// The key of the sound input a timecode comes by (absent or null: the
/// system's).
const TIMECODE_INPUT: &str = "entree_du_timecode";
/// The keys of « Télécommande » and of its port.
const REMOTE: &str = "telecommande";
const REMOTE_PORT: &str = "port_telecommande";
/// Ports below need special rights on most systems.
pub const LOWEST_PORT: u16 = 1024;

/// The folders softlight uses on this computer.
#[derive(Debug, Clone)]
pub struct Folders {
    /// Preferences.
    pub settings: PathBuf,
    /// Recovery copies of shows never saved.
    pub data: PathBuf,
}

impl Folders {
    /// The system's folders for softlight (on Windows `%APPDATA%\softlight`,
    /// with `config` for the settings and `data` for the copies; on macOS
    /// both are `~/Library/Application Support/softlight`), or a
    /// `softlight` folder in the current folder if the system gives none.
    #[must_use]
    pub fn of_this_computer() -> Self {
        directories::ProjectDirs::from("", "", "softlight").map_or_else(
            || {
                let here = PathBuf::from("softlight");
                Self { settings: here.clone(), data: here }
            },
            |dirs| Self { settings: dirs.config_dir().to_path_buf(), data: dirs.data_dir().to_path_buf() },
        )
    }
}

/// What is remembered between launches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preferences {
    /// The show opened at the next launch.
    pub last_show: Option<PathBuf>,
    /// « Ne plus demander » was ticked: fixtures are deleted without the
    /// question (`fixture_delete`). Off unless the file says so.
    pub delete_without_asking: bool,
    /// Where the tempo comes from (`crate::listen`). « Manuel » unless the
    /// file says otherwise.
    pub tempo: sl_beat::Choice,
    /// Mode invité : la manette est restreinte quand elle est prêtée à un
    /// invité. Off unless the file says so.
    pub guest_mode: bool,
    /// Delay before the show resumes on its own after the guest lets go,
    /// in seconds (default 30).
    pub guest_auto_resume_seconds: u32,
    /// The favourite media and the last ones played.
    pub media_marks: MediaMarks,
    /// The graphics card may decode videos larger than Full HD. On unless
    /// the file says otherwise: turned off for a driver that misbehaves.
    pub card_videos: bool,
    /// The phone remote. Off unless the file says so.
    pub remote: crate::remote::Choice,
    /// The videos' sound. Off unless the file says so.
    pub sound: crate::sound::Choice,
    /// The sound input a timecode comes by; `None`: the system's.
    pub timecode_input: Option<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            last_show: None,
            delete_without_asking: false,
            tempo: sl_beat::Choice::default(),
            guest_mode: false,
            guest_auto_resume_seconds: 30,
            media_marks: MediaMarks::default(),
            card_videos: true,
            remote: crate::remote::Choice::default(),
            sound: crate::sound::Choice::default(),
            timecode_input: None,
        }
    }
}

impl Preferences {
    /// What `folder` remembers; nothing if its file is missing or unreadable.
    #[must_use]
    pub fn load(folder: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(folder.join(FILE)) else { return Self::default() };
        let Ok(value) = serde_json::from_str::<Value>(&text) else { return Self::default() };
        Self {
            last_show: value.get(LAST_SHOW).and_then(Value::as_str).map(PathBuf::from),
            delete_without_asking: value.get(DELETE_WITHOUT_ASKING).and_then(Value::as_bool).unwrap_or(false),
            tempo: tempo_of(&value),
            guest_mode: value.get(GUEST_MODE).and_then(Value::as_bool).unwrap_or(false),
            guest_auto_resume_seconds: value
                .get(GUEST_AUTO_RESUME)
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(30)
                .clamp(5, 600),
            media_marks: MediaMarks::read(texts_of(&value, FAVOURITE_MEDIA), texts_of(&value, RECENT_MEDIA)),
            card_videos: value.get(CARD_VIDEOS).and_then(Value::as_bool).unwrap_or(true),
            remote: remote_of(&value),
            sound: sound_of(&value),
            timecode_input: value.get(TIMECODE_INPUT).and_then(Value::as_str).map(str::to_owned),
        }
    }

    /// Writes the file in `folder`, creating the folder if needed.
    pub fn save(&self, folder: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(folder)?;
        let value = json!({
            LAST_SHOW: self.last_show.as_ref().map(|p| p.to_string_lossy().into_owned()),
            DELETE_WITHOUT_ASKING: self.delete_without_asking,
            TEMPO_SOURCE: SOURCES.iter().find(|(source, _)| *source == self.tempo.source).map(|(_, key)| *key),
            TEMPO_DEVICE: self.tempo.device,
            GUEST_MODE: self.guest_mode,
            GUEST_AUTO_RESUME: self.guest_auto_resume_seconds,
            FAVOURITE_MEDIA: self.media_marks.favourites,
            RECENT_MEDIA: self.media_marks.recent,
            CARD_VIDEOS: self.card_videos,
            REMOTE: self.remote.on,
            REMOTE_PORT: self.remote.port,
            SOUND: self.sound.on,
            SOUND_DEVICE: self.sound.device,
            SOUND_VOLUME: self.sound.volume,
            TIMECODE_INPUT: self.timecode_input,
        });
        std::fs::write(folder.join(FILE), value.to_string())
    }
}

/// The list of texts a preferences file holds under `key`; what is not a
/// text is left out.
fn texts_of(value: &Value, key: &str) -> Vec<String> {
    let list = value.get(key).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// The phone remote a preferences file holds; a port that cannot be is the
/// usual one.
fn remote_of(value: &Value) -> crate::remote::Choice {
    let usual = crate::remote::Choice::default();
    let port = value.get(REMOTE_PORT).and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok()).filter(|p| *p >= LOWEST_PORT);
    crate::remote::Choice { on: value.get(REMOTE).and_then(Value::as_bool).unwrap_or(usual.on), port: port.unwrap_or(usual.port) }
}

/// The videos' sound a preferences file holds.
fn sound_of(value: &Value) -> crate::sound::Choice {
    let usual = crate::sound::Choice::default();
    let volume = value.get(SOUND_VOLUME).and_then(Value::as_u64).and_then(|v| u8::try_from(v.min(100)).ok());
    crate::sound::Choice {
        on: value.get(SOUND).and_then(Value::as_bool).unwrap_or(usual.on),
        device: value.get(SOUND_DEVICE).and_then(Value::as_str).map(str::to_owned),
        volume: volume.unwrap_or(usual.volume),
    }
}

/// The « Source du tempo » a preferences file holds; an unknown source is
/// « Manuel ».
fn tempo_of(value: &Value) -> sl_beat::Choice {
    let key = value.get(TEMPO_SOURCE).and_then(Value::as_str);
    let source = SOURCES.iter().find(|(_, k)| Some(*k) == key).map_or(sl_beat::Source::Manual, |(source, _)| *source);
    let device = value.get(TEMPO_DEVICE).and_then(Value::as_str).map(str::to_owned);
    sl_beat::Choice { source, device }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_read_back_and_bad_files_mean_nothing_remembered() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Preferences::load(dir.path()), Preferences::default());
        let prefs = Preferences { last_show: Some(PathBuf::from("C:/shows/concert.softlight")), delete_without_asking: false, tempo: sl_beat::Choice::default(), guest_mode: false, guest_auto_resume_seconds: 30, media_marks: MediaMarks::default(), card_videos: false, remote: crate::remote::Choice { on: true, port: 9000 }, sound: crate::sound::Choice { on: true, device: Some("Table de mixage".to_owned()), volume: 70 }, timecode_input: Some("Entrée ligne".to_owned()) };
        prefs.save(dir.path()).unwrap();
        assert_eq!(Preferences::load(dir.path()), prefs);
        let quiet = Preferences { delete_without_asking: true, ..prefs };
        quiet.save(dir.path()).unwrap();
        assert_eq!(Preferences::load(dir.path()), quiet, "« Ne plus demander » is remembered");
        std::fs::write(dir.path().join(FILE), r#"{"dernier_show": null}"#).unwrap();
        assert!(!Preferences::load(dir.path()).delete_without_asking, "a file from before asks");
        assert!(Preferences::load(dir.path()).card_videos, "a file from before lets the card decode");
        std::fs::write(dir.path().join(FILE), "{ pas du json").unwrap();
        assert_eq!(Preferences::load(dir.path()), Preferences::default());
    }

    #[test]
    fn the_tempo_source_and_its_device_are_remembered() {
        let dir = tempfile::tempdir().unwrap();
        for source in [sl_beat::Source::Computer, sl_beat::Source::Input, sl_beat::Source::Manual] {
            let prefs = Preferences { tempo: sl_beat::Choice { source, device: Some("Haut-parleurs (Realtek)".to_owned()) }, ..Preferences::default() };
            prefs.save(dir.path()).unwrap();
            assert_eq!(Preferences::load(dir.path()), prefs);
        }
        let default = Preferences { tempo: sl_beat::Choice { source: sl_beat::Source::Input, device: None }, ..Preferences::default() };
        default.save(dir.path()).unwrap();
        assert_eq!(Preferences::load(dir.path()).tempo.device, None, "the system's default device");
        std::fs::write(dir.path().join(FILE), r#"{"source_du_tempo": "laser"}"#).unwrap();
        assert_eq!(Preferences::load(dir.path()).tempo, sl_beat::Choice::default(), "unknown: Manuel");
    }

    #[test]
    fn favourite_and_recent_media_are_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let media_marks = MediaMarks { favourites: vec!["fichier:/v/Totem.mp4".into()], recent: vec!["fichier:/v/Lave.mov".into()] };
        let prefs = Preferences { media_marks, ..Preferences::default() };
        prefs.save(dir.path()).unwrap();
        assert_eq!(Preferences::load(dir.path()), prefs);
        std::fs::write(dir.path().join(FILE), r#"{"medias_favoris": "abîmé", "medias_recents": [3, "a"]}"#).unwrap();
        assert_eq!(Preferences::load(dir.path()).media_marks, MediaMarks { favourites: vec![], recent: vec!["a".into()] });
    }

    #[test]
    fn guest_mode_and_resume_delay_are_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = Preferences {
            guest_mode: true,
            guest_auto_resume_seconds: 45,
            ..Preferences::default()
        };
        prefs.save(dir.path()).unwrap();
        let loaded = Preferences::load(dir.path());
        assert!(loaded.guest_mode, "mode invité mémorisé");
        assert_eq!(loaded.guest_auto_resume_seconds, 45, "délai de reprise mémorisé");
        // Valeurs par défaut quand le fichier les manque
        let empty = Preferences::default();
        assert!(!empty.guest_mode, "mode invité off par défaut");
        assert_eq!(empty.guest_auto_resume_seconds, 30, "30 s par défaut");
        // Fichier ancien sans les clés : valeurs par défaut
        std::fs::write(dir.path().join(FILE), r#"{"dernier_show": null}"#).unwrap();
        let old_file = Preferences::load(dir.path());
        assert!(!old_file.guest_mode, "ancien fichier: mode invité off");
        assert_eq!(old_file.guest_auto_resume_seconds, 30, "ancien fichier: 30 s par défaut");
    }

    #[test]
    fn guest_delay_is_clamped_to_five_to_six_hundred() {
        let dir = tempfile::tempdir().unwrap();
        // Trop petit : 0 devient 5.
        std::fs::write(dir.path().join(FILE), r#"{"reprise_auto_invite": 0}"#).unwrap();
        assert_eq!(Preferences::load(dir.path()).guest_auto_resume_seconds, 5, "0 s : le minimum est 5");
        // Trop grand : 1000 devient 600.
        std::fs::write(dir.path().join(FILE), r#"{"reprise_auto_invite": 1000}"#).unwrap();
        assert_eq!(Preferences::load(dir.path()).guest_auto_resume_seconds, 600, "1000 s : le maximum est 600");
        // Dans les bornes : 45 reste 45.
        std::fs::write(dir.path().join(FILE), r#"{"reprise_auto_invite": 45}"#).unwrap();
        assert_eq!(Preferences::load(dir.path()).guest_auto_resume_seconds, 45, "45 s : entre les bornes");
        // Valeur non nombre : 30 par défaut.
        std::fs::write(dir.path().join(FILE), r#"{"reprise_auto_invite": "beaucoup"}"#).unwrap();
        assert_eq!(Preferences::load(dir.path()).guest_auto_resume_seconds, 30, "valeur non nombre : 30 par défaut");
    }
}
