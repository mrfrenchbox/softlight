//! The show's MIDI assignments (`MidiMap`): which control drives which
//! target, and what it does to it (its behaviour); each device's switch
//! and profile; whether the tempo follows the MIDI clock. Saved in the
//! canvas part of the show file (`document.rs`).
//!
//! Rules: a target has one control, and assigning it again moves it; one
//! control may drive several targets. Assignments follow a surface
//! moved, and go with a deleted scene, cue or surface.
//!
//! Read strictly from a saved show but leniently entry by entry
//! (`MidiMap::read`): one assignment this softlight cannot read is
//! skipped with a warning, never the whole show.
//!
//! Changed on the window's thread (panels) and by the tick that applies
//! MIDI input (a learn completed), always under the application's lock.

use std::collections::BTreeSet;

use sl_midi::behaviour::{Behaviour, Encoding};
use sl_midi::control::{ControlKey, ControlKind};
use sl_midi::learn::Shape;
use sl_midi::profile::Role;

use super::targets::{Drives, MidiTarget};
use crate::state::Setting;

/// The most assignments read from a show file (a damaged file could hold
/// millions).
const MAX_ASSIGNMENTS: usize = 4096;
/// The most device settings read from a show file.
const MAX_DEVICES: usize = 256;

/// A control of a controller: the device it is on (`None`: any device,
/// as shows saved before MIDI was real said), its channel (1 to 16), its
/// message kind and number.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ControlRef {
    /// The device's name, if it is one device.
    #[serde(default)]
    pub device: Option<String>,
    /// 1 to 16.
    pub channel: u8,
    /// The message kind.
    pub kind: ControlKind,
    /// The note, controller or NRPN number.
    pub number: u16,
}

impl ControlRef {
    /// The control of `device` called `key`.
    #[must_use]
    pub fn on(device: &str, key: ControlKey) -> Self {
        Self { device: Some(device.to_owned()), channel: key.channel, kind: key.kind, number: key.number }
    }

    /// Its key, if it is a possible control.
    #[must_use]
    pub fn key(&self) -> Option<ControlKey> {
        ControlKey::new(self.channel, self.kind, self.number)
    }

    /// Whether it is the control `key` of `device` (a fader found to be
    /// 14-bit since it was assigned is still the same control).
    #[must_use]
    pub fn matches(&self, device: &str, key: ControlKey) -> bool {
        self.device.as_deref().is_none_or(|own| own == device) && self.key().is_some_and(|own| own.same_control(key))
    }

    /// « X-Touch · CC 7 · canal 1 », as the control list shows it.
    #[must_use]
    pub fn label(&self) -> String {
        let device = self.device.as_deref().unwrap_or("Tout contrôleur");
        let message = self.key().map_or_else(|| "contrôle impossible".to_owned(), ControlKey::label);
        format!("{device} · {message}")
    }
}

/// What one control drives.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Assignment {
    /// The control.
    pub control: ControlRef,
    /// What it drives.
    pub target: MidiTarget,
    /// What it does to it.
    pub behaviour: Behaviour,
}

/// A controller's settings in this show: its switch and its profile.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeviceSetting {
    /// The device's name.
    pub name: String,
    /// Off: its ports are closed, another program may use them.
    #[serde(default = "on")]
    pub on: bool,
    /// The profile chosen by name; `None` follows the proposed one.
    #[serde(default)]
    pub profile: Option<String>,
}

const fn on() -> bool {
    true
}

/// Whether a target was assigned before, and what else its control
/// drives: what `MidiMap::assign` did, for the status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assigned {
    /// The control the target was on before, if it moved.
    pub moved_from: Option<String>,
    /// Labels of the other targets its control drives now.
    pub shared_with: Vec<MidiTargetLabel>,
}

/// A target and its name when it was assigned, to say it in a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiTargetLabel(pub String);

/// The assignments and device settings of a show (see the module's
/// header).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct MidiMap {
    /// In the order they were made.
    pub assignments: Vec<Assignment>,
    /// Devices whose switch or profile was set.
    pub devices: Vec<DeviceSetting>,
    /// Whether the tempo follows a running MIDI clock.
    pub follow_clock: bool,
}

/// An entry of a saved map, read on its own.
#[derive(Debug, serde::Deserialize)]
struct SavedMap {
    #[serde(default)]
    assignments: Vec<serde_json::Value>,
    #[serde(default)]
    devices: Vec<DeviceSetting>,
    #[serde(default)]
    follow_clock: bool,
}

impl MidiMap {
    /// The assignment of the target `key`, if any.
    #[must_use]
    pub fn for_target(&self, key: &str) -> Option<&Assignment> {
        self.assignments.iter().find(|a| a.target.key == key)
    }

    /// What `device` is told about its control `key` right now: the
    /// assignments that use it, in order.
    pub fn for_control<'a>(&'a self, device: &'a str, key: ControlKey) -> impl Iterator<Item = &'a Assignment> {
        self.assignments.iter().filter(move |a| a.control.matches(device, key))
    }

    /// Assigns `target` to `control`, in place of its previous control.
    /// Says what it moved from and what else the control drives.
    pub fn assign(&mut self, target: MidiTarget, control: ControlRef, behaviour: Behaviour, label: impl Fn(&MidiTarget) -> String) -> Assigned {
        let moved_from = self.for_target(&target.key).filter(|a| a.control != control).map(|a| a.control.label());
        self.assignments.retain(|a| a.target.key != target.key);
        let shared_with = self.assignments.iter().filter(|a| a.control == control).map(|a| MidiTargetLabel(label(&a.target))).collect();
        self.assignments.push(Assignment { control, target, behaviour });
        Assigned { moved_from, shared_with }
    }

    /// Removes the assignment of the target `key`.
    pub fn remove(&mut self, key: &str) {
        self.assignments.retain(|a| a.target.key != key);
    }

    /// A surface layer moved (or went): the assignments of its settings
    /// follow; `rebound` gives the new setting, or `None` to drop it.
    pub fn rebind_settings(&mut self, rebound: impl Fn(Setting) -> Option<Setting>) {
        self.assignments = self
            .assignments
            .drain(..)
            .filter_map(|mut a| {
                if let Drives::Setting(setting) = a.target.drives {
                    a.target = a.target.with(Drives::Setting(rebound(setting)?));
                }
                Some(a)
            })
            .collect();
    }

    /// Scene `index` was deleted: its assignments go, the later scenes'
    /// follow.
    pub fn scene_deleted(&mut self, index: usize) {
        self.renumber(index, |drives, shift| match drives {
            Drives::Scene(i) => Some(Drives::Scene(shift(*i)?)),
            Drives::SceneFade(i) => Some(Drives::SceneFade(shift(*i)?)),
            other => Some(other.clone()),
        });
    }

    /// Cue `index` was deleted.
    pub fn cue_deleted(&mut self, index: usize) {
        self.renumber(index, |drives, shift| match drives {
            Drives::Cue(i) => Some(Drives::Cue(shift(*i)?)),
            other => Some(other.clone()),
        });
    }

    /// Drops what points at `deleted` and moves what points after it.
    fn renumber(&mut self, deleted: usize, remap: impl Fn(&Drives, &dyn Fn(usize) -> Option<usize>) -> Option<Drives>) {
        let shift = move |i: usize| match i.cmp(&deleted) {
            std::cmp::Ordering::Less => Some(i),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(i - 1),
        };
        self.assignments = self
            .assignments
            .drain(..)
            .filter_map(|mut a| {
                let drives = remap(&a.target.drives, &shift)?;
                a.target = a.target.with(drives);
                Some(a)
            })
            .collect();
    }

    /// Whether the device is switched on (a device not mentioned is).
    #[must_use]
    pub fn is_on(&self, device: &str) -> bool {
        self.devices.iter().find(|d| d.name == device).is_none_or(|d| d.on)
    }

    /// Switches a device on or off.
    pub fn set_on(&mut self, device: &str, on: bool) {
        self.setting_mut(device).on = on;
    }

    /// The profile chosen for a device, by name (`None`: the proposed one).
    #[must_use]
    pub fn profile_of(&self, device: &str) -> Option<&str> {
        self.devices.iter().find(|d| d.name == device)?.profile.as_deref()
    }

    /// Chooses a device's profile by name (`None`: the proposed one).
    pub fn set_profile(&mut self, device: &str, profile: Option<String>) {
        self.setting_mut(device).profile = profile;
    }

    fn setting_mut(&mut self, device: &str) -> &mut DeviceSetting {
        let index = match self.devices.iter().position(|d| d.name == device) {
            Some(index) => index,
            None => {
                self.devices.push(DeviceSetting { name: device.to_owned(), on: true, profile: None });
                self.devices.len() - 1
            }
        };
        &mut self.devices[index]
    }

    /// The devices switched off.
    #[must_use]
    pub fn switched_off(&self) -> BTreeSet<String> {
        self.devices.iter().filter(|d| !d.on).map(|d| d.name.clone()).collect()
    }

    /// Takes the assignments of another show that can be used here: each
    /// replaces the one its target had. Returns how many were taken and
    /// how many were left (for what this show does not have).
    pub fn import(&mut self, other: &Self, exists: impl Fn(&Drives) -> bool) -> (usize, usize) {
        let (mut taken, mut left) = (0, 0);
        for assignment in &other.assignments {
            if !exists(&assignment.target.drives) {
                left += 1;
                continue;
            }
            self.remove(&assignment.target.key);
            self.assignments.push(assignment.clone());
            taken += 1;
        }
        // A device the other show set is set here too, unless this show
        // already says something about it.
        for device in &other.devices {
            if !self.devices.iter().any(|d| d.name == device.name) && self.devices.len() < MAX_DEVICES {
                self.devices.push(device.clone());
            }
        }
        (taken, left)
    }

    /// A map read from a saved show: `saved` is the canvas' `midi` part
    /// (absent from shows before MIDI was real), `legacy` the older
    /// `midi_map`, whose controls were simulated (« CC 7 »): each becomes
    /// that control of any device, on channel 1. What cannot be read is
    /// left out, each with a warning.
    #[must_use]
    pub fn read(saved: Option<serde_json::Value>, legacy: Vec<serde_json::Value>, warnings: &mut Vec<String>) -> Self {
        let mut map = match saved.map(serde_json::from_value::<SavedMap>) {
            Some(Ok(saved)) => Self::from_saved(saved, warnings),
            Some(Err(_)) => {
                warnings.push("assignations MIDI illisibles : elles repartent vides".to_owned());
                Self::default()
            }
            None => Self::default(),
        };
        map.add_legacy(legacy, warnings);
        map
    }

    fn from_saved(saved: SavedMap, warnings: &mut Vec<String>) -> Self {
        let mut map = Self { follow_clock: saved.follow_clock, ..Self::default() };
        let mut unreadable = 0;
        for entry in saved.assignments.into_iter().take(MAX_ASSIGNMENTS) {
            match serde_json::from_value::<Assignment>(entry) {
                Ok(assignment) if assignment.control.key().is_some() && map.for_target(&assignment.target.key).is_none() => map.assignments.push(assignment),
                _ => unreadable += 1,
            }
        }
        if unreadable > 0 {
            warnings.push(format!("{unreadable} assignation(s) MIDI illisible(s) ou en double : ignorée(s)"));
        }
        map.devices = saved.devices.into_iter().take(MAX_DEVICES).collect();
        map
    }

    /// The assignments of a show saved before MIDI was real. Each target
    /// then had a made-up control name, « CC 7 » or such.
    fn add_legacy(&mut self, legacy: Vec<serde_json::Value>, warnings: &mut Vec<String>) {
        let mut lost = Vec::new();
        for entry in legacy.into_iter().take(MAX_ASSIGNMENTS) {
            let (key, label, setting, control) = match serde_json::from_value::<(LegacyTarget, String)>(entry) {
                Ok((target, control)) => (target.key, target.label, target.setting, control),
                Err(_) => {
                    lost.push("une assignation".to_owned());
                    continue;
                }
            };
            let target = MidiTarget::migrated(&key, &label, setting);
            let control = legacy_control(&control);
            match (target, control) {
                (Some(target), Some((kind, number))) if self.for_target(&target.key).is_none() => {
                    let control = ControlRef { device: None, channel: 1, kind, number };
                    self.assignments.push(Assignment { control, target, behaviour: Behaviour::Pickup });
                }
                _ => lost.push(if label.is_empty() { key } else { label }),
            }
        }
        match lost.as_slice() {
            [] => {}
            [one] => warnings.push(format!("assignation MIDI « {one} » d'un ancien show : ignorée")),
            [first, rest @ ..] => warnings.push(format!("assignations MIDI « {first} » et {} autre(s) d'un ancien show : ignorées", rest.len())),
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

/// The behaviour a learned control takes for a target, as the spec asks:
/// a pad or button fires a scene, a cue, Go or Tap, and switches anything
/// else; a motor fader or an LED-ring knob acts directly; a fader or
/// knob is picked up; an encoder moves by steps. `role` is what the
/// device's profile says the control is, when it knows it; `shape` is
/// what the learner saw.
#[must_use]
pub fn default_behaviour(drives: &Drives, role: Option<Role>, shape: Shape, encoding: Option<Encoding>) -> Behaviour {
    let shape = match role {
        Some(Role::Button | Role::Pad) => Shape::Button,
        Some(Role::Encoder) => Shape::Relative(encoding.unwrap_or(Encoding::Auto)),
        Some(Role::Fader | Role::MotorFader | Role::Knob | Role::KnobRing) => Shape::Absolute,
        Some(Role::Touch) | None => shape,
    };
    if drives.fires() {
        return Behaviour::Trigger;
    }
    match shape {
        Shape::Button => Behaviour::Toggle,
        Shape::Relative(encoding) => Behaviour::Relative(encoding),
        Shape::Absolute if role.is_some_and(Role::follows_feedback) || drives.is_switch() => Behaviour::Direct,
        Shape::Absolute => Behaviour::Pickup,
    }
}

/// The behaviours the control list offers for a target, the sensible
/// ones first.
#[must_use]
pub fn behaviours_for(drives: &Drives) -> &'static [Behaviour] {
    const VALUES: &[Behaviour] = &[
        Behaviour::Pickup,
        Behaviour::Direct,
        Behaviour::Relative(Encoding::Auto),
        Behaviour::Relative(Encoding::TwosComplement),
        Behaviour::Relative(Encoding::SignBit),
        Behaviour::Relative(Encoding::Offset64),
        Behaviour::Toggle,
        Behaviour::Flash,
    ];
    const SWITCHES: &[Behaviour] = &[Behaviour::Toggle, Behaviour::Flash, Behaviour::Direct];
    const MOMENTS: &[Behaviour] = &[Behaviour::Trigger];
    if drives.fires() {
        MOMENTS
    } else if drives.is_switch() {
        SWITCHES
    } else {
        VALUES
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Attribute;
    use crate::state::ParamKey;

    fn cc(device: &str, number: u16) -> ControlRef {
        ControlRef { device: Some(device.to_owned()), channel: 1, kind: ControlKind::Cc, number }
    }

    fn intensity(index: usize) -> MidiTarget {
        MidiTarget::of(Setting::FixtureIntensity(index))
    }

    fn name(target: &MidiTarget) -> String {
        target.key.clone()
    }

    #[test]
    fn a_target_has_one_control_and_a_control_may_drive_several() {
        let mut map = MidiMap::default();
        let first = map.assign(intensity(0), cc("X-Touch", 7), Behaviour::Pickup, name);
        assert_eq!((first.moved_from, first.shared_with.is_empty()), (None, true));
        let shared = map.assign(intensity(1), cc("X-Touch", 7), Behaviour::Pickup, name);
        assert_eq!(shared.shared_with, [MidiTargetLabel("FixtureIntensity(0)".to_owned())]);
        let moved = map.assign(intensity(0), cc("X-Touch", 8), Behaviour::Pickup, name);
        assert_eq!(moved.moved_from.as_deref(), Some("X-Touch · CC 7 · canal 1"));
        assert_eq!(map.assignments.len(), 2, "the target moved, the control kept the other one");
        let again = map.assign(intensity(0), cc("X-Touch", 8), Behaviour::Direct, name);
        assert_eq!(again.moved_from, None, "the same control again: not a move");
        assert_eq!(map.for_target("FixtureIntensity(0)").map(|a| a.behaviour), Some(Behaviour::Direct));
        assert_eq!(map.for_control("X-Touch", ControlKey::new(1, ControlKind::Cc, 7).unwrap()).count(), 1);
    }

    #[test]
    fn any_device_matches_every_device_and_one_device_only_itself() {
        let any = ControlRef { device: None, channel: 1, kind: ControlKind::Cc, number: 7 };
        let key = ControlKey::new(1, ControlKind::Cc, 7).unwrap();
        assert!(any.matches("APC", key) && any.matches("X-Touch", key));
        assert!(!cc("APC", 7).matches("X-Touch", key));
        assert_eq!(any.label(), "Tout contrôleur · CC 7 · canal 1");
    }

    #[test]
    fn deleting_a_scene_or_a_surface_takes_its_assignments() {
        let mut map = MidiMap::default();
        for index in 0..3 {
            map.assign(MidiTarget::scene(index), cc("Pad", u16::try_from(index).unwrap()), Behaviour::Trigger, name);
        }
        map.assign(MidiTarget::scene_fade(2), cc("Pad", 20), Behaviour::Pickup, name);
        map.assign(MidiTarget::of(Setting::SurfaceOpacity(1)), cc("Pad", 30), Behaviour::Pickup, name);
        map.assign(MidiTarget::of(Setting::SurfaceParam(0, ParamKey(0))), cc("Pad", 31), Behaviour::Pickup, name);
        map.scene_deleted(1);
        let keys: Vec<&str> = map.assignments.iter().map(|a| a.target.key.as_str()).collect();
        assert_eq!(keys, ["scene:0", "scene:1", "fade:1", "SurfaceOpacity(1)", "SurfaceParam(0, ParamKey(0))"]);
        map.cue_deleted(0);
        map.rebind_settings(|s| (!matches!(s, Setting::SurfaceOpacity(_))).then_some(s));
        assert!(map.for_target("SurfaceOpacity(1)").is_none());
        assert!(map.for_target("SurfaceParam(0, ParamKey(0))").is_some());
    }

    #[test]
    fn devices_are_on_unless_switched_off() {
        let mut map = MidiMap::default();
        assert!(map.is_on("APC") && map.switched_off().is_empty());
        map.set_on("APC", false);
        map.set_profile("X-Touch", Some("Mackie Control".to_owned()));
        assert_eq!(map.switched_off(), BTreeSet::from(["APC".to_owned()]));
        assert!(map.is_on("X-Touch"));
        assert_eq!((map.profile_of("X-Touch"), map.profile_of("Autre")), (Some("Mackie Control"), None));
    }

    #[test]
    fn an_older_show_keeps_its_assignments_on_any_device() {
        let legacy: Vec<serde_json::Value> = serde_json::from_str(
            r#"[
                [{ "key": "master", "label": "Master", "setting": null }, "CC 7"],
                [{ "key": "FixtureIntensity(0)", "label": "", "setting": { "FixtureIntensity": 0 } }, "CC 20"],
                [{ "key": "Pan:[0, 1]", "label": "Spots · pan", "setting": null }, "CC 21"],
                [{ "key": "FixtureIntensity(3)", "label": "", "setting": { "FixtureIntensity": 3 } }, "Note 5"],
                ["pas une assignation", 3]
            ]"#,
        )
        .unwrap();
        let mut warnings = Vec::new();
        let map = MidiMap::read(None, legacy, &mut warnings);
        assert_eq!(map.assignments.len(), 3);
        let master = map.for_target("master").unwrap();
        assert_eq!(master.control, ControlRef { device: None, channel: 1, kind: ControlKind::Cc, number: 7 });
        assert_eq!(master.behaviour, Behaviour::Pickup);
        let pan = map.for_target("Pan:[0, 1]").unwrap();
        assert_eq!(pan.target.drives, Drives::Attribute { attribute: Attribute::Pan, fixtures: vec![0, 1] });
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("1 autre(s)"), "{warnings:?}");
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
        assert_eq!(MidiMap::read(Some(saved.clone()), Vec::new(), &mut warnings), map);
        assert!(warnings.is_empty());
        let mut broken = saved;
        broken["assignments"][0]["control"]["channel"] = 99.into();
        broken["assignments"].as_array_mut().unwrap().push(serde_json::json!({ "control": "rien" }));
        let back = MidiMap::read(Some(broken), Vec::new(), &mut warnings);
        assert_eq!(back.assignments.len(), 1, "the good one stays");
        assert_eq!(back.devices, map.devices);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn importing_takes_what_exists_and_replaces_the_same_targets() {
        let mut ours = MidiMap::default();
        ours.assign(MidiTarget::master(), cc("X-Touch", 7), Behaviour::Direct, name);
        let mut theirs = MidiMap::default();
        theirs.assign(MidiTarget::master(), cc("X-Touch", 9), Behaviour::Direct, name);
        theirs.assign(intensity(0), cc("X-Touch", 1), Behaviour::Pickup, name);
        theirs.assign(MidiTarget::scene(5), cc("APC", 3), Behaviour::Trigger, name);
        theirs.set_on("APC", false);
        let (taken, left) = ours.import(&theirs, |d| !matches!(d, Drives::Scene(_)));
        assert_eq!((taken, left), (2, 1));
        assert_eq!(ours.for_target("master").map(|a| a.control.number), Some(9));
        assert!(ours.for_target("scene:5").is_none());
        assert!(!ours.is_on("APC"));
    }

    #[test]
    fn behaviours_follow_what_the_control_and_the_target_are() {
        let setting = Drives::Setting(Setting::FixtureIntensity(0));
        assert_eq!(default_behaviour(&setting, None, Shape::Absolute, None), Behaviour::Pickup);
        assert_eq!(default_behaviour(&setting, Some(Role::MotorFader), Shape::Absolute, None), Behaviour::Direct);
        assert_eq!(default_behaviour(&setting, Some(Role::Encoder), Shape::Absolute, Some(Encoding::SignBit)), Behaviour::Relative(Encoding::SignBit));
        assert_eq!(default_behaviour(&setting, None, Shape::Relative(Encoding::Offset64), None), Behaviour::Relative(Encoding::Offset64));
        assert_eq!(default_behaviour(&setting, None, Shape::Button, None), Behaviour::Toggle);
        assert_eq!(default_behaviour(&Drives::Scene(0), None, Shape::Button, None), Behaviour::Trigger);
        assert_eq!(default_behaviour(&Drives::Go, Some(Role::Fader), Shape::Absolute, None), Behaviour::Trigger);
        assert_eq!(default_behaviour(&Drives::Blackout, Some(Role::Pad), Shape::Button, None), Behaviour::Toggle);
        assert_eq!(default_behaviour(&Drives::Master, Some(Role::KnobRing), Shape::Absolute, None), Behaviour::Direct);
        assert_eq!(behaviours_for(&Drives::Scene(1)), [Behaviour::Trigger]);
        assert_eq!(behaviours_for(&Drives::Master)[0], Behaviour::Pickup);
        assert!(behaviours_for(&Drives::Blackout).contains(&Behaviour::Flash));
    }
}
