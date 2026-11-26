//! « Importer les assignations d'un autre show »: the MIDI assignments of
//! a show file, read off the application's lock (`read`), then taken into
//! the show in place, under it (`apply`). What the show does not have (a
//! scene, a surface of the other one) is left out and counted.
//!
//! `read` is called by `Deferred::ImportMidi::run` on the window's
//! thread without the lock; `apply` by `DesignApp::apply_outcome`.

use std::path::Path;

use super::MidiMap;
use crate::document;
use crate::model::Show;

/// The MIDI assignments of the show file at `path`, or why they cannot be
/// read (French).
pub fn read(path: &Path) -> Result<MidiMap, String> {
    let file = sl_store::load(path).map_err(|e| e.to_string())?;
    let canvas = file.parts.get(document::PART).ok_or("ce show n'a pas de partie « canevas »")?;
    from_canvas(canvas)
}

/// The assignments a saved canvas holds.
fn from_canvas(canvas: &str) -> Result<MidiMap, String> {
    let mut canvas: serde_json::Value = serde_json::from_str(canvas).map_err(|e| format!("canevas illisible : {e}"))?;
    let format = canvas.get("format").and_then(serde_json::Value::as_u64).ok_or("canevas sans numéro de format")?;
    if format > u64::from(document::FORMAT) {
        return Err("show enregistré par une version plus récente de softlight : mets softlight à jour".to_owned());
    }
    let midi = canvas.get_mut("midi").map(serde_json::Value::take).filter(|m| !m.is_null());
    let legacy = canvas.get_mut("midi_map").map(serde_json::Value::take).unwrap_or_default();
    // What cannot be read is left out, like when the show itself opens;
    // the count of what was taken says it.
    Ok(MidiMap::read(midi, legacy, &mut Vec::new()))
}

/// Takes the assignments read from `path` into `show`. Returns the line
/// for the status bar, and whether it is an error.
pub fn apply(show: &mut Show, path: &Path, read: Result<MidiMap, String>) -> (String, bool) {
    let name = path.file_stem().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    let other = match read {
        Ok(other) => other,
        Err(e) => return (format!("assignations de « {name} » non importées : {e}"), true),
    };
    if other.assignments.is_empty() {
        return (format!("« {name} » n'a aucune assignation MIDI"), true);
    }
    let mut map = std::mem::take(&mut show.midi_map);
    let (taken, left) = map.import(&other, |drives| drives.exists(show));
    show.midi_map = map;
    let mut line = format!("{taken} assignation(s) MIDI importée(s) de « {name} »");
    if left > 0 {
        line.push_str(&format!(" · {left} ignorée(s) : ce show n'a pas ce qu'elles pilotent"));
    }
    (line, false)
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
        assert!(!error && line.contains("1 assignation(s)") && line.contains("1 ignorée(s)") && line.contains("Concert"), "{line}");
        assert_eq!(show.midi_map.for_target("master").map(|a| a.control.number), Some(7));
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
        let map = from_canvas(canvas).unwrap();
        assert!(map.for_target("master").is_none());
        assert_eq!(map.for_target("FixtureIntensity(0)").map(|a| a.control.device.clone()), Some(None));
    }
}
