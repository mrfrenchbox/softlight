//! Reading a show's MIDI assignments back (`MidiMap::read`): strictly
//! what this softlight writes, but leniently entry by entry, so that an
//! entry it cannot read (a damaged file, a newer softlight) is left out
//! with a warning, never the rest. Each list is read up to its limit, and
//! what lies beyond is said.
//!
//! The master and the blackout are never taken on « any controller »
//! (what shows saved before MIDI was real said, « CC 7 »): a keyboard's
//! volume, or any controller's CC 7, would move the whole light. Their
//! old assignments are left out, each with a warning.
//!
//! A controller's name saved on Linux with the number the system gave it
//! that day loses that number (`sl_midi::ports::without_number`).
//!
//! Called when a show is opened (`document.rs`) and when another show's
//! assignments are imported (`import.rs`), off the application's lock.

use serde_json::Value;
use sl_midi::behaviour::Behaviour;
use sl_midi::control::{ControlKey, ControlKind};
use sl_midi::ports::without_number;

use super::{Assignment, ControlRef, DeviceSetting, MAX_ASSIGNMENTS, MAX_DEVICES, MidiMap};
use crate::midi::targets::{Drives, MidiTarget};
use crate::state::Setting;

/// The control shows saved before MIDI was real gave the master.
const LEGACY_DEFAULT: (&str, &str) = ("master", "CC 7");

impl MidiMap {
    /// A map read from a saved show: `saved` is the canvas' `midi` part
    /// (absent from shows before MIDI was real), `legacy` the older
    /// `midi_map`, whose controls were simulated (« CC 7 »): each becomes
    /// that control of any device, on channel 1, except for the master.
    /// What cannot be read is left out, each with a warning.
    #[must_use]
    pub fn read(saved: Option<Value>, legacy: Value, warnings: &mut Vec<String>) -> Self {
        let mut map = saved.map_or_else(Self::default, |saved| Self::from_saved(saved, warnings));
        map.add_legacy(legacy, warnings);
        map
    }

    fn from_saved(saved: Value, warnings: &mut Vec<String>) -> Self {
        let Value::Object(mut fields) = saved else {
            warnings.push("assignations MIDI illisibles : elles repartent vides".to_owned());
            return Self::default();
        };
        let follow_clock = match fields.remove("follow_clock") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(on)) => on,
            Some(_) => {
                warnings.push("« Suivre l'horloge MIDI » illisible : décoché".to_owned());
                false
            }
        };
        let mut map = Self { follow_clock, ..Self::default() };
        map.read_assignments(entries(fields.remove("assignments"), MAX_ASSIGNMENTS, "Assignations MIDI", warnings), warnings);
        map.read_devices(entries(fields.remove("devices"), MAX_DEVICES, "Réglages des contrôleurs MIDI", warnings), warnings);
        map.pads = crate::pads::mapping::PadMap::read(fields.remove("pads"), warnings);
        map
    }

    fn read_assignments(&mut self, entries: Vec<Value>, warnings: &mut Vec<String>) {
        let mut unreadable = 0;
        for entry in entries {
            let Ok(mut assignment) = serde_json::from_value::<Assignment>(entry) else {
                unreadable += 1;
                continue;
            };
            assignment.control.device = assignment.control.device.map(|name| without_number(&name).to_owned());
            if assignment.control.key().is_none() || self.for_target(&assignment.target.key).is_some() {
                unreadable += 1;
            } else if assignment.control.device.is_none() && guarded(&assignment.target.drives) {
                warnings.push(format!("assignation « {} » sur « {} » non reprise : le master et le noir ne répondent qu'à un contrôleur nommé, réassigne-la", assignment.target.label, assignment.control.label()));
            } else {
                self.assignments.push(assignment);
            }
        }
        if unreadable > 0 {
            warnings.push(format!("{unreadable} assignation(s) MIDI illisible(s) ou en double : ignorée(s)"));
        }
    }

    fn read_devices(&mut self, entries: Vec<Value>, warnings: &mut Vec<String>) {
        let mut unreadable = 0;
        for entry in entries {
            let read = serde_json::from_value::<DeviceSetting>(entry).map(|device| DeviceSetting { name: without_number(&device.name).to_owned(), ..device });
            match read {
                Ok(device) if !self.devices.iter().any(|d| d.name == device.name) => self.devices.push(device),
                _ => unreadable += 1,
            }
        }
        if unreadable > 0 {
            warnings.push(format!("{unreadable} réglage(s) de contrôleur MIDI illisible(s) ou en double : ignoré(s)"));
        }
    }

    /// The assignments of a show saved before MIDI was real. Each target
    /// then had a made-up control name, « CC 7 » or such.
    fn add_legacy(&mut self, legacy: Value, warnings: &mut Vec<String>) {
        let mut lost = Vec::new();
        for entry in entries(Some(legacy), MAX_ASSIGNMENTS, "Anciennes assignations MIDI", warnings) {
            let Ok((saved, name)) = serde_json::from_value::<(LegacyTarget, String)>(entry) else {
                lost.push("une assignation".to_owned());
                continue;
            };
            let target = MidiTarget::migrated(&saved.key, &saved.label, saved.setting);
            match (target, legacy_control(&name)) {
                (Some(target), Some(_)) if guarded(&target.drives) => warnings.push(refused(&target, &name)),
                (Some(target), Some((kind, number))) if self.for_target(&target.key).is_none() => {
                    let control = ControlRef { device: None, channel: 1, kind, number };
                    self.assignments.push(Assignment { control, target, behaviour: Behaviour::Pickup });
                }
                _ => lost.push(if saved.label.is_empty() { saved.key } else { saved.label }),
            }
        }
        match lost.as_slice() {
            [] => {}
            [one] => warnings.push(format!("assignation MIDI « {one} » d'un ancien show : ignorée")),
            [first, rest @ ..] => warnings.push(format!("assignations MIDI « {first} » et {} autre(s) d'un ancien show : ignorées", rest.len())),
        }
    }
}

/// Whether a target moves the whole light: never on any controller.
const fn guarded(drives: &Drives) -> bool {
    matches!(drives, Drives::Master | Drives::Blackout)
}

/// Why an older show's master (or blackout) assignment is not taken.
fn refused(target: &MidiTarget, control: &str) -> String {
    let default = if (target.key.as_str(), control) == LEGACY_DEFAULT { " par défaut" } else { "" };
    format!("l'ancienne assignation{default} « {} · {control} » n'est pas reprise : elle répondrait au {control} de tous les contrôleurs. Réassigne-la : clic droit, « Assigner au MIDI »", target.label)
}

/// The list a saved field holds, `limit` entries at most. What lies
/// beyond, or a field that is not a list, is said (`what`: the list's
/// name, in French).
fn entries(value: Option<Value>, limit: usize, what: &str, warnings: &mut Vec<String>) -> Vec<Value> {
    match value {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(mut list)) => {
            if list.len() > limit {
                warnings.push(format!("{what} : {} entrée(s) au-delà de {limit}, ignorée(s)", list.len() - limit));
                list.truncate(limit);
            }
            list
        }
        Some(_) => {
            warnings.push(format!("{what} : pas une liste, rien n'est repris"));
            Vec::new()
        }
    }
}

/// A saved target of a show before MIDI was real.
#[derive(Debug, serde::Deserialize)]
struct LegacyTarget {
    key: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    setting: Option<Setting>,
}

/// The control a made-up name spelled: « CC 7 ».
fn legacy_control(name: &str) -> Option<(ControlKind, u16)> {
    let number = name.strip_prefix("CC ")?.trim().parse().ok()?;
    ControlKey::new(1, ControlKind::Cc, number).map(|key| (key.kind, key.number))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Attribute;

    fn cc(device: &str, number: u16) -> ControlRef {
        ControlRef { device: Some(device.to_owned()), channel: 1, kind: ControlKind::Cc, number }
    }

    fn any(number: u16) -> ControlRef {
        ControlRef { device: None, channel: 1, kind: ControlKind::Cc, number }
    }

    fn intensity(index: usize) -> MidiTarget {
        MidiTarget::of(Setting::FixtureIntensity(index))
    }

    fn name(target: &MidiTarget) -> String {
        target.key.clone()
    }

    #[test]
    fn an_older_show_keeps_its_assignments_on_any_device() {
        let legacy = serde_json::json!([
            [{ "key": "FixtureIntensity(0)", "label": "", "setting": { "FixtureIntensity": 0 } }, "CC 20"],
            [{ "key": "Pan:[0, 1]", "label": "Spots · pan", "setting": null }, "CC 21"],
            [{ "key": "FixtureIntensity(3)", "label": "", "setting": { "FixtureIntensity": 3 } }, "Note 5"],
            ["pas une assignation", 3]
        ]);
        let mut warnings = Vec::new();
        let map = MidiMap::read(None, legacy, &mut warnings);
        assert_eq!(map.assignments.len(), 2);
        let light = map.for_target("FixtureIntensity(0)").unwrap();
        assert_eq!(light.control, any(20));
        assert_eq!(light.behaviour, Behaviour::Pickup);
        let pan = map.for_target("Pan:[0, 1]").unwrap();
        assert_eq!(pan.target.drives, Drives::Attribute { attribute: Attribute::Pan, fixtures: vec![0, 1] });
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("1 autre(s)"), "{warnings:?}");
    }

    #[test]
    fn the_master_and_the_blackout_are_never_taken_on_every_controller() {
        // The default every older show had: dropped, and said.
        let legacy = serde_json::json!([[{ "key": "master", "label": "Master", "setting": null }, "CC 7"]]);
        let mut warnings = Vec::new();
        assert!(MidiMap::read(None, legacy, &mut warnings).assignments.is_empty());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("Master") && warnings[0].contains("CC 7") && warnings[0].contains("par défaut"), "{warnings:?}");
        // Another control: refused too (a keyboard's volume would move it).
        let legacy = serde_json::json!([[{ "key": "master", "label": "Master", "setting": null }, "CC 12"]]);
        assert!(MidiMap::read(None, legacy, &mut warnings).assignments.is_empty());
        assert!(warnings[1].contains("CC 12"), "{warnings:?}");
        // A show saved since: on any controller, refused; on one, kept.
        let mut map = MidiMap::default();
        map.assignments.push(Assignment { control: any(7), target: MidiTarget::master(), behaviour: Behaviour::Pickup });
        map.assignments.push(Assignment { control: any(8), target: MidiTarget::blackout(), behaviour: Behaviour::Toggle });
        map.assignments.push(Assignment { control: any(9), target: intensity(0), behaviour: Behaviour::Pickup });
        map.assignments.push(Assignment { control: cc("APC", 10), target: MidiTarget::video(), behaviour: Behaviour::Toggle });
        let back = MidiMap::read(Some(serde_json::to_value(&map).unwrap()), serde_json::Value::Null, &mut warnings);
        let kept: Vec<&str> = back.assignments.iter().map(|a| a.target.key.as_str()).collect();
        assert_eq!(kept, ["FixtureIntensity(0)", "video"]);
        let said = &warnings[2..];
        assert!(said.iter().any(|w| w.contains("Master")) && said.iter().any(|w| w.contains("Noir")), "{warnings:?}");
    }

    #[test]
    fn one_bad_entry_or_too_many_never_lose_the_rest() {
        let mut map = MidiMap::default();
        map.assign(MidiTarget::master(), cc("X-Touch", 7), Behaviour::Direct, name);
        map.set_on("APC", false);
        map.set_profile("X-Touch", Some("Mackie Control".to_owned()));
        let mut saved = serde_json::to_value(&map).unwrap();
        saved["devices"].as_array_mut().unwrap().push(serde_json::json!({ "on": "oui" }));
        let mut warnings = Vec::new();
        let back = MidiMap::read(Some(saved.clone()), serde_json::Value::Null, &mut warnings);
        assert_eq!((&back.assignments, &back.devices), (&map.assignments, &map.devices), "a bad device takes nothing else");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        saved["devices"] = serde_json::json!("rien");
        saved["follow_clock"] = serde_json::json!(3);
        let back = MidiMap::read(Some(saved), serde_json::Value::Null, &mut warnings);
        assert_eq!(back.assignments, map.assignments);
        assert!(back.devices.is_empty() && !back.follow_clock);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        // Too many: the first ones are read, the rest is said.
        let many: Vec<serde_json::Value> = (0..MAX_ASSIGNMENTS + 3)
            .map(|i| {
                let number = u16::try_from(i % 128).unwrap();
                serde_json::to_value(Assignment { control: cc("X", number), target: intensity(i), behaviour: Behaviour::Pickup }).unwrap()
            })
            .collect();
        let back = MidiMap::read(Some(serde_json::json!({ "assignments": many })), serde_json::Value::Null, &mut warnings);
        assert_eq!(back.assignments.len(), MAX_ASSIGNMENTS);
        assert!(warnings[3].contains("3 entrée(s) au-delà de 4096"), "{warnings:?}");
        // Not a list at all: nothing taken, and said.
        assert!(MidiMap::read(Some(serde_json::json!(5)), serde_json::json!({ "a": 1 }), &mut warnings).assignments.is_empty());
        assert_eq!(warnings.len(), 6, "{warnings:?}");
    }

    #[test]
    fn a_controller_saved_with_linux_s_number_is_the_same_controller() {
        let mut map = MidiMap::default();
        map.assign(MidiTarget::master(), cc("nano:nano MIDI 1 28:0", 7), Behaviour::Direct, name);
        map.set_on("nano:nano MIDI 1 28:0", false);
        let mut warnings = Vec::new();
        let back = MidiMap::read(Some(serde_json::to_value(&map).unwrap()), serde_json::Value::Null, &mut warnings);
        assert_eq!(back.assignments[0].control, cc("nano:nano MIDI 1", 7));
        assert!(!back.is_on("nano:nano MIDI 1"));
        assert!(warnings.is_empty());
    }

    #[test]
    fn a_saved_map_is_read_back_and_a_bad_entry_is_skipped() {
        let mut map = MidiMap::default();
        map.assign(MidiTarget::master(), cc("X-Touch", 7), Behaviour::Direct, name);
        map.assign(MidiTarget::scene(2), ControlRef { device: None, channel: 10, kind: ControlKind::Note, number: 36 }, Behaviour::Trigger, name);
        map.set_on("APC", false);
        map.set_profile("APC", Some("Akai APC40 mkII".to_owned()));
        map.follow_clock = true;
        let saved = serde_json::to_value(&map).unwrap();
        let mut warnings = Vec::new();
        assert_eq!(MidiMap::read(Some(saved.clone()), serde_json::Value::Null, &mut warnings), map);
        assert!(warnings.is_empty());
        let mut broken = saved;
        broken["assignments"][0]["control"]["channel"] = 99.into();
        broken["assignments"].as_array_mut().unwrap().push(serde_json::json!({ "control": "rien" }));
        let back = MidiMap::read(Some(broken), serde_json::Value::Null, &mut warnings);
        assert_eq!(back.assignments.len(), 1, "the good one stays");
        assert_eq!(back.devices, map.devices);
        assert_eq!(warnings.len(), 1);
    }
}
