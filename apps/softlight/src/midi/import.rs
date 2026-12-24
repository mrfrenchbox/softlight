//! « Importer les assignations d'un autre show »: the MIDI assignments of
//! a show file, read off the application's lock (`read`), then taken into
//! the show in place, under it (`apply`).
//!
//! A scene or a cue is found here by its name, never by its number (the
//! other show's third scene is not this one's): one this show has no
//! scene or cue of that name for (or several) is left out, and named in
//! the status bar. What else the show does not have (a surface of the
//! other one) is left out and counted.
//!
//! `read` is called by `Deferred::ImportMidi::run` on the window's
//! thread without the lock; `apply` by `DesignApp::apply_outcome`.

use std::path::Path;

use super::{Drives, MidiMap};
use crate::document;
use crate::model::Show;

/// Names of scenes or cues read from another show at most (a damaged
/// file could hold millions).
const MAX_NAMES: usize = 4096;
/// Names said in the status bar at most.
const NAMES_SAID: usize = 3;

/// What another show file gives: its assignments, and the names of its
/// scenes and cues (by number), to find them here by name.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub map: MidiMap,
    scenes: Vec<String>,
    cues: Vec<String>,
}

/// The MIDI assignments of the show file at `path`, or why they cannot be
/// read (French).
pub fn read(path: &Path) -> Result<Imported, String> {
    let file = sl_store::load(path).map_err(|e| e.to_string())?;
    let canvas = file.parts.get(document::PART).ok_or("ce show n'a pas de partie « canevas »")?;
    from_canvas(canvas)
}

/// The assignments a saved canvas holds.
fn from_canvas(canvas: &str) -> Result<Imported, String> {
    let mut canvas: serde_json::Value = serde_json::from_str(canvas).map_err(|e| format!("canevas illisible : {e}"))?;
    let format = canvas.get("format").and_then(serde_json::Value::as_u64).ok_or("canevas sans numéro de format")?;
    if format > u64::from(document::FORMAT) {
        return Err("show enregistré par une version plus récente de softlight : mets softlight à jour".to_owned());
    }
    let (scenes, cues) = (names(&canvas, "scenes"), names(&canvas, "cues"));
    let midi = canvas.get_mut("midi").map(serde_json::Value::take).filter(|m| !m.is_null());
    let legacy = canvas.get_mut("midi_map").map(serde_json::Value::take).unwrap_or_default();
    // What cannot be read is left out, like when the show itself opens;
    // the count of what was taken says it.
    Ok(Imported { map: MidiMap::read(midi, legacy, &mut Vec::new()), scenes, cues })
}

/// The names of a saved list's entries (scenes, cues), in order.
fn names(canvas: &serde_json::Value, list: &str) -> Vec<String> {
    let entries = canvas.get(list).and_then(serde_json::Value::as_array).map_or(&[][..], Vec::as_slice);
    entries.iter().take(MAX_NAMES).map(|entry| entry.get("name").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned()).collect()
}

/// Takes the assignments read from `path` into `show`. Returns the line
/// for the status bar, and whether it is an error.
pub fn apply(show: &mut Show, path: &Path, read: Result<Imported, String>) -> (String, bool) {
    let name = path.file_stem().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    let mut other = match read {
        Ok(other) => other,
        Err(e) => return (format!("assignations de « {name} » non importées : {e}"), true),
    };
    if other.map.assignments.is_empty() {
        return (format!("« {name} » n'a aucune assignation MIDI"), true);
    }
    let unnamed = other.by_name(show);
    let mut map = std::mem::take(&mut show.midi_map);
    let (taken, left) = map.import(&other.map, |drives| drives.exists(show));
    show.midi_map = map;
    let mut line = format!("{taken} assignation(s) MIDI importée(s) de « {name} »");
    if !unnamed.is_empty() {
        let mut said: Vec<String> = unnamed.iter().take(NAMES_SAID).map(|n| format!("« {n} »")).collect();
        if unnamed.len() > NAMES_SAID {
            said.push("…".to_owned());
        }
        line.push_str(&format!(" · {} non reprise(s), pas de scène ou de cue de ce nom ici : {}", unnamed.len(), said.join(", ")));
    }
    if left > 0 {
        line.push_str(&format!(" · {left} ignorée(s) : ce show n'a pas ce qu'elles pilotent"));
    }
    (line, false)
}

impl Imported {
    /// Points each scene and cue assignment at the scene or cue of `show`
    /// with the same name. Those `show` has none of that name for, or
    /// several, are taken out: returns their names.
    fn by_name(&mut self, show: &Show) -> Vec<String> {
        let Self { map, scenes, cues } = self;
        let scenes_here: Vec<&str> = show.scenes.iter().map(|s| s.name.as_str()).collect();
        let cues_here: Vec<&str> = show.cues.iter().map(|c| c.name.as_str()).collect();
        let mut unnamed = Vec::new();
        map.assignments.retain_mut(|assignment| {
            let (index, theirs, here) = match assignment.target.drives {
                Drives::Scene(i) | Drives::SceneFade(i) => (i, &*scenes, &scenes_here),
                Drives::Cue(i) => (i, &*cues, &cues_here),
                _ => return true,
            };
            let name = theirs.get(index).filter(|n| !n.is_empty());
            let Some(found) = name.and_then(|n| only(here, n)) else {
                unnamed.push(name.cloned().unwrap_or_else(|| format!("n° {}", index + 1)));
                return false;
            };
            let drives = match assignment.target.drives {
                Drives::Scene(_) => Drives::Scene(found),
                Drives::SceneFade(_) => Drives::SceneFade(found),
                _ => Drives::Cue(found),
            };
            assignment.target = assignment.target.clone().with(drives);
            true
        });
        unnamed
    }
}

/// Where the only entry called `name` is, if exactly one is.
fn only(names: &[&str], name: &str) -> Option<usize> {
    let mut found = names.iter().enumerate().filter(|(_, n)| **n == name).map(|(i, _)| i);
    found.next().filter(|_| found.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::{MidiTarget, assignments::ControlRef};
    use sl_midi::behaviour::Behaviour;
    use sl_midi::control::ControlKind;

    /// A show file that holds `show`, as softlight saves it.
    fn saved(show: &Show, dir: &Path) -> std::path::PathBuf {
        let path = dir.join("Concert.softlight");
        let canvas = document::to_text(show, &[]).unwrap();
        let patch = sl_show::Show::new();
        let current = crate::session::Current { canvas: "vide", patch: &patch };
        let session = crate::session::Session::new(dir, current);
        session.prepare(crate::session::Current { canvas: &canvas, patch: &patch }).write_to(&path).unwrap();
        path
    }

    fn fader(number: u16) -> ControlRef {
        ControlRef { device: Some("X-Touch".to_owned()), channel: 1, kind: ControlKind::Cc, number }
    }

    #[test]
    fn another_show_s_assignments_are_taken_for_what_this_show_has() {
        let dir = tempfile::tempdir().unwrap();
        let mut other = Show::empty(Path::new("pas-de-materiaux"));
        other.store_scene();
        other.midi_map.assign(MidiTarget::master(), fader(7), Behaviour::Direct, |_| String::new());
        other.midi_map.assign(MidiTarget::scene(0), fader(8), Behaviour::Trigger, |_| String::new());
        let path = saved(&other, dir.path());
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let (line, error) = apply(&mut show, &path, read(&path));
        assert!(!error && line.contains("1 assignation(s)") && line.contains("1 non reprise(s)") && line.contains("Concert"), "{line}");
        assert_eq!(show.midi_map.for_target("master").map(|a| a.control.number), Some(7));
    }

    #[test]
    fn scenes_and_cues_are_found_by_name_or_left_out_and_named() {
        let dir = tempfile::tempdir().unwrap();
        let mut other = Show::empty(Path::new("pas-de-materiaux"));
        other.store_scene();
        other.store_scene();
        other.scenes[0].name = "Intro".to_owned();
        other.scenes[1].name = "Final".to_owned();
        other.cues.push(crate::model::Cue { name: "Strobe".to_owned(), state: crate::state::State::default(), timeline: crate::timeline::Timeline::default(), trigger: Default::default(), cell: None });
        other.midi_map.assign(MidiTarget::scene(0), fader(8), Behaviour::Trigger, |_| String::new());
        other.midi_map.assign(MidiTarget::scene(1), fader(10), Behaviour::Trigger, |_| String::new());
        other.midi_map.assign(MidiTarget::scene_fade(1), fader(9), Behaviour::Pickup, |_| String::new());
        other.midi_map.assign(MidiTarget::cue(0), fader(11), Behaviour::Trigger, |_| String::new());
        let path = saved(&other, dir.path());
        // Here « Final » is the first scene, « Intro » is not there, nor
        // any cue.
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.store_scene();
        show.store_scene();
        show.scenes[0].name = "Final".to_owned();
        show.scenes[1].name = "Autre".to_owned();
        let (line, error) = apply(&mut show, &path, read(&path));
        assert!(!error, "{line}");
        assert_eq!(show.midi_map.for_target("scene:0").map(|a| a.control.number), Some(10), "« Final » by its name");
        assert_eq!(show.midi_map.for_target("fade:0").map(|a| a.control.number), Some(9));
        assert!(show.midi_map.for_target("scene:1").is_none(), "never « Autre » by its number");
        assert!(line.contains("2 assignation(s)") && line.contains("2 non reprise(s)") && line.contains("« Intro »") && line.contains("« Strobe »"), "{line}");
    }

    #[test]
    fn a_show_without_assignments_or_unreadable_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let path = saved(&Show::empty(Path::new("pas-de-materiaux")), dir.path());
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let (line, error) = apply(&mut show, &path, read(&path));
        assert!(error && line.contains("aucune assignation"), "{line}");
        let missing = dir.path().join("absent.softlight");
        let (line, error) = apply(&mut show, &missing, read(&missing));
        assert!(error && line.contains("non importées"), "{line}");
        assert!(from_canvas(r#"{"format":99}"#).unwrap_err().contains("plus récente"));
        assert!(from_canvas("pas du json").is_err());
    }

    #[test]
    fn an_older_show_s_assignments_come_on_any_device_but_its_master() {
        let canvas = r#"{"format":3,"midi_map":[[{"key":"master","label":"Master","setting":null},"CC 7"],[{"key":"FixtureIntensity(0)","setting":{"FixtureIntensity":0}},"CC 20"]]}"#;
        let map = from_canvas(canvas).unwrap().map;
        assert!(map.for_target("master").is_none());
        assert_eq!(map.for_target("FixtureIntensity(0)").map(|a| a.control.device.clone()), Some(None));
    }
}
