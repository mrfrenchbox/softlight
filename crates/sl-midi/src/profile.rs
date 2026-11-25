//! Device profiles: what softlight knows of a controller model, as data
//! (JSON files in `profiles/`, embedded by `builtin.rs`). A profile says
//! which port names it is proposed for, the messages to send when the
//! device is plugged in (a Launchpad's programmer mode), and its groups
//! of controls: their messages, what they are (fader, motor fader, knob
//! with an LED ring, encoder and its encoding, button, pad, fader touch),
//! how their LEDs say off / on / available / running / fading, where a
//! value goes back when not on the control's own message (a Mackie
//! V-Pot's ring), and the Mackie scribble strips. A control a profile
//! does not list behaves as on a generic device.
//!
//! Profiles are read and checked once at start (`Profile::parse`): any
//! number, channel, byte or reference out of range is refused with the
//! reason, so a profile added later as a data file cannot make softlight
//! send nonsense. The bytes themselves are built in `encode.rs`.
//!
//! Read-only once parsed; shared by the app's MIDI state (tick and
//! panels).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::behaviour::Encoding;
use crate::control::{ControlKey, ControlKind};

/// The most groups of controls in a profile.
const MAX_GROUPS: usize = 64;
/// The most controls in a group.
const MAX_GROUP_SIZE: u16 = 128;
/// The most messages sent when a device is plugged in.
const MAX_CONNECT_MESSAGES: usize = 32;
/// The longest message a profile may hold, in bytes.
const MAX_MESSAGE: usize = 512;
/// The most port names a profile is proposed for (and avoids).
const MAX_PORT_NAMES: usize = 32;

/// What a control is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// A fader that stays where the hand leaves it: picked up.
    Fader,
    /// A motor fader: softlight puts it in place.
    MotorFader,
    /// A knob with an end stop: picked up.
    Knob,
    /// An endless knob that keeps its own value, shown on an LED ring
    /// softlight sets: it follows softlight, like a motor fader.
    KnobRing,
    /// An endless encoder that sends steps.
    Encoder,
    /// A button.
    Button,
    /// A pad (a button with a coloured light).
    Pad,
    /// A fader's touch sensor: says when the hand holds it.
    Touch,
}

impl Role {
    /// Whether the control shows the value softlight sends it (motor
    /// faders, LED rings): no soft takeover needed.
    #[must_use]
    pub const fn follows_feedback(self) -> bool {
        matches!(self, Self::MotorFader | Self::KnobRing)
    }
}

/// How a value is sent back to a control's feedback address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RingStyle {
    /// The value itself, at the message's resolution.
    #[default]
    Value,
    /// A Mackie V-Pot ring: mode in bits 4 and 5, position 0 to 11.
    MackieRing,
}

/// One state of an LED: a velocity or controller value, on the control's
/// channel or another one (Akai and Novation say brightness or blinking
/// by the channel), or a colour sent as system exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LedCode {
    /// The velocity (note) or value (control change), 0 to 127.
    #[serde(default)]
    pub value: u8,
    /// The channel to send on, when not the control's own.
    #[serde(default)]
    pub channel: Option<u8>,
    /// A colour, each part 0 to 127, sent with the profile's RGB message.
    #[serde(default)]
    pub rgb: Option<[u8; 3]>,
}

/// How a group's LEDs show each state.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leds {
    /// Dark.
    pub off: LedCode,
    /// A setting switched on.
    pub on: LedCode,
    /// A scene or cue that can be played.
    pub available: LedCode,
    /// The scene or cue playing.
    pub running: LedCode,
    /// Blinking while a scene fades in; without it, softlight blinks the
    /// LED itself between `running` and `off`.
    #[serde(default)]
    pub fading: Option<LedCode>,
}

/// Where a group's values or LEDs go back, when not on its own messages
/// (a Mackie V-Pot's ring, the X-Touch Mini's button lights).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feedback {
    /// The message kind (a control change or a note).
    pub kind: ControlKind,
    /// Its channel (the group's own when the file gives none).
    pub channel: u8,
    /// The number for the group's first control; the next ones follow.
    pub first: u16,
    /// How the value is written.
    pub style: RingStyle,
}

/// The scribble strips of a Mackie Control surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lcd {
    /// The message start, up to the position byte (`F0 00 00 66 14 12`).
    pub header: Vec<u8>,
    /// How many strips.
    pub strips: u8,
    /// Characters per strip and row.
    pub width: u8,
    /// Rows of text.
    pub rows: u8,
    /// Characters from the start of one row to the next.
    pub row_length: u8,
}

/// A group of controls of the same kind and role, numbered in a row.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// What the group is, for the panels (« Faders des tranches »).
    pub label: String,
    /// The message kind.
    pub kind: ControlKind,
    /// The first control's channel.
    pub channel: u8,
    /// The first control's number.
    pub first: u16,
    /// How many controls.
    pub count: u16,
    /// One control per channel, same number (APC40 track faders, Mackie
    /// faders on pitch bend), instead of one per number on one channel.
    pub per_channel: bool,
    /// What the controls are.
    pub role: Role,
    /// An encoder's encoding, when the profile knows it.
    pub encoding: Option<Encoding>,
    /// How its LEDs show states (index into the profile's LED sets).
    pub(crate) led: Option<usize>,
    /// Where its values go back, when not on its own messages.
    pub feedback: Option<Feedback>,
    /// For fader touch: the group of faders touched (same order).
    pub(crate) touches: Option<usize>,
    /// The scribble strip of its first control (Mackie).
    pub strip: Option<u8>,
}

impl Group {
    /// Control `index` of the group.
    #[must_use]
    pub fn key_at(&self, index: u16) -> Option<ControlKey> {
        if index >= self.count {
            return None;
        }
        if self.per_channel {
            let channel = u8::try_from(u16::from(self.channel) + index).ok()?;
            ControlKey::new(channel, self.kind, self.first)
        } else {
            ControlKey::new(self.channel, self.kind, self.first + index)
        }
    }

    /// Where `key` is in the group, if it is one of its controls.
    #[must_use]
    pub fn index_of(&self, key: ControlKey) -> Option<u16> {
        if key.kind != self.kind {
            return None;
        }
        let index = if self.per_channel {
            (key.number == self.first).then(|| u16::from(key.channel).checked_sub(u16::from(self.channel)))??
        } else {
            (key.channel == self.channel).then(|| key.number.checked_sub(self.first))??
        };
        (index < self.count).then_some(index)
    }
}

/// One control a profile knows.
#[derive(Debug, Clone, Copy)]
pub struct Control<'a> {
    /// Its message.
    pub key: ControlKey,
    /// Its group.
    pub group: &'a Group,
    /// Its place in the group.
    pub index: u16,
}

/// A device profile (see the module's header).
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// Its name, as the Interfaces view offers it.
    pub name: String,
    /// Port names it is proposed for (lower case, any part of the name).
    ports: Vec<String>,
    /// Port names it is not proposed for even when one of `ports` is in
    /// them (the X-Touch Mini is not a Mackie X-Touch).
    avoid: Vec<String>,
    /// Sent once, in order, when the device is plugged in.
    pub on_connect: Vec<Vec<u8>>,
    /// Its groups of controls.
    pub(crate) groups: Vec<Group>,
    /// Its LED sets, by name.
    pub(crate) leds: Vec<(String, Leds)>,
    /// Its scribble strips.
    pub lcd: Option<Lcd>,
    /// The RGB message: what comes before the LED number and colour, and
    /// after.
    pub(crate) rgb: Option<(Vec<u8>, Vec<u8>)>,
    /// What was written from published documents without a device to
    /// check it on.
    pub uncertain: Vec<String>,
}

/// A profile as written in its file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    name: String,
    #[serde(default)]
    ports: Vec<String>,
    #[serde(default)]
    avoid: Vec<String>,
    #[serde(default)]
    on_connect: Vec<String>,
    #[serde(default)]
    controls: Vec<GroupFile>,
    #[serde(default)]
    leds: BTreeMap<String, Leds>,
    #[serde(default)]
    lcd: Option<LcdFile>,
    #[serde(default)]
    rgb: Option<RgbFile>,
    #[serde(default)]
    uncertain: Vec<String>,
}

/// A group as written.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupFile {
    #[serde(default)]
    label: String,
    kind: ControlKind,
    channel: u8,
    #[serde(default)]
    first: u16,
    #[serde(default = "one")]
    count: u16,
    #[serde(default)]
    per_channel: bool,
    role: Role,
    #[serde(default)]
    encoding: Option<Encoding>,
    #[serde(default)]
    led: Option<String>,
    #[serde(default)]
    feedback: Option<FeedbackFile>,
    #[serde(default)]
    touches: Option<usize>,
    #[serde(default)]
    strip: Option<u8>,
}

const fn one() -> u16 {
    1
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FeedbackFile {
    kind: ControlKind,
    #[serde(default)]
    channel: Option<u8>,
    first: u16,
    #[serde(default)]
    style: RingStyle,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LcdFile {
    header: String,
    strips: u8,
    width: u8,
    rows: u8,
    row_length: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RgbFile {
    prefix: String,
    suffix: String,
}

impl Profile {
    /// A profile from its JSON text, checked (see the module's header).
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: ProfileFile = serde_json::from_str(text).map_err(|e| format!("profil illisible : {e}"))?;
        let name = file.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > 64 {
            return Err("profil sans nom, ou nom trop long".to_owned());
        }
        checked(file, name.clone()).map_err(|e| format!("profil « {name} » : {e}"))
    }

    /// How well a port name fits this profile: the length of the longest
    /// of its names found in it; 0 when none is, or when a name it avoids
    /// is.
    #[must_use]
    pub fn fit(&self, port: &str) -> usize {
        let port = port.to_lowercase();
        if self.avoid.iter().any(|a| port.contains(a.as_str())) {
            return 0;
        }
        self.ports.iter().filter(|p| port.contains(p.as_str())).map(String::len).max().unwrap_or(0)
    }

    /// The control `key` is, if the profile knows it.
    #[must_use]
    pub fn control(&self, key: ControlKey) -> Option<Control<'_>> {
        self.groups.iter().find_map(|group| group.index_of(key).map(|index| Control { key, group, index }))
    }

    /// Every control the profile knows, group by group.
    pub fn controls(&self) -> impl Iterator<Item = Control<'_>> {
        self.groups.iter().flat_map(|group| (0..group.count).filter_map(move |index| group.key_at(index).map(|key| Control { key, group, index })))
    }

    /// For a fader-touch control: the fader it touches.
    #[must_use]
    pub fn touched_by(&self, key: ControlKey) -> Option<ControlKey> {
        let control = self.control(key)?;
        let faders = self.groups.get(control.group.touches?)?;
        faders.key_at(control.index)
    }

    /// The LED set of a group, if it has one.
    #[must_use]
    pub fn leds_of(&self, group: &Group) -> Option<&Leds> {
        self.leds.get(group.led?).map(|(_, leds)| leds)
    }
}

/// The profile once every part of `file` is checked.
fn checked(file: ProfileFile, name: String) -> Result<Profile, String> {
    let ports = port_names(file.ports, "ports")?;
    let avoid = port_names(file.avoid, "avoid")?;
    if file.on_connect.len() > MAX_CONNECT_MESSAGES {
        return Err("trop de messages au branchement".to_owned());
    }
    let on_connect = file.on_connect.iter().map(|m| message(m)).collect::<Result<Vec<_>, _>>()?;
    let rgb = file.rgb.map(|r| Ok::<_, String>((hex(&r.prefix)?, hex(&r.suffix)?))).transpose()?;
    if let Some((prefix, _)) = &rgb
        && prefix.first() != Some(&0xF0)
    {
        return Err("le message RGB doit être un système exclusif (F0)".to_owned());
    }
    let leds: Vec<(String, Leds)> = file.leds.into_iter().collect();
    for (set, codes) in &leds {
        check_leds(set, codes, rgb.is_some())?;
    }
    let lcd = file.lcd.map(lcd).transpose()?;
    if file.controls.len() > MAX_GROUPS {
        return Err("trop de groupes de contrôles".to_owned());
    }
    let groups = file.controls.into_iter().map(|g| group(g, &leds, lcd.as_ref())).collect::<Result<Vec<_>, _>>()?;
    check_groups(&groups)?;
    Ok(Profile { name, ports, avoid, on_connect, groups, leds, lcd, rgb, uncertain: file.uncertain })
}

/// Port names: lower case, not empty, not too many.
fn port_names(names: Vec<String>, what: &str) -> Result<Vec<String>, String> {
    if names.len() > MAX_PORT_NAMES || names.iter().any(|n| n.trim().is_empty() || n.len() > 64 || *n != n.to_lowercase()) {
        return Err(format!("« {what} » : des noms en minuscules, non vides, {MAX_PORT_NAMES} au plus"));
    }
    Ok(names)
}

/// Bytes written as hexadecimal pairs separated by spaces (« F0 00 20 »).
pub(crate) fn hex(text: &str) -> Result<Vec<u8>, String> {
    let bytes = text.split_whitespace().map(|pair| if pair.len() == 2 { u8::from_str_radix(pair, 16).ok() } else { None }).collect::<Option<Vec<u8>>>().ok_or_else(|| format!("« {text} » : octets en hexadécimal attendus (« F0 00 20 »)"))?;
    if bytes.len() > MAX_MESSAGE {
        return Err(format!("message de plus de {MAX_MESSAGE} octets"));
    }
    Ok(bytes)
}

/// One whole MIDI message: a status byte then data bytes, or a system
/// exclusive message from `F0` to `F7`.
fn message(text: &str) -> Result<Vec<u8>, String> {
    let bytes = hex(text)?;
    let well_formed = match bytes.as_slice() {
        [0xF0, middle @ .., 0xF7] => middle.iter().all(|b| *b < 0x80),
        [status, data @ ..] if *status >= 0x80 && *status < 0xF0 => !data.is_empty() && data.len() <= 2 && data.iter().all(|b| *b < 0x80),
        _ => false,
    };
    if well_formed { Ok(bytes) } else { Err(format!("« {text} » n'est pas un message MIDI complet")) }
}

/// An LED set's codes: values and colours on 7 bits, channels 1 to 16,
/// colours only with an RGB message.
fn check_leds(set: &str, leds: &Leds, has_rgb: bool) -> Result<(), String> {
    for code in [Some(leds.off), Some(leds.on), Some(leds.available), Some(leds.running), leds.fading].into_iter().flatten() {
        let channel_ok = code.channel.is_none_or(|c| (1..=16).contains(&c));
        let rgb_ok = code.rgb.is_none_or(|c| has_rgb && c.iter().all(|v| *v < 0x80));
        if code.value >= 0x80 || !channel_ok || !rgb_ok {
            return Err(format!("LED « {set} » : valeur, canal ou couleur impossible (ou couleur sans message RGB)"));
        }
    }
    Ok(())
}

/// The scribble strips, checked.
fn lcd(file: LcdFile) -> Result<Lcd, String> {
    let header = hex(&file.header)?;
    let header_ok = header.first() == Some(&0xF0) && header.iter().skip(1).all(|b| *b < 0x80);
    let row_used = u16::from(file.strips) * u16::from(file.width);
    // The last row's last strip must start at a position a data byte holds.
    let last_offset = u16::from(file.rows.saturating_sub(1)) * u16::from(file.row_length) + row_used;
    let sizes_ok = (1..=16).contains(&file.strips) && (1..=16).contains(&file.width) && (1..=2).contains(&file.rows) && u16::from(file.row_length) >= row_used && last_offset <= 128;
    if !header_ok || !sizes_ok {
        return Err("écrans des tranches : en-tête ou tailles impossibles".to_owned());
    }
    Ok(Lcd { header, strips: file.strips, width: file.width, rows: file.rows, row_length: file.row_length })
}

/// A group, checked on its own.
fn group(file: GroupFile, leds: &[(String, Leds)], lcd: Option<&Lcd>) -> Result<Group, String> {
    let label = if file.label.is_empty() { format!("{:?}", file.role) } else { file.label };
    let error = |why: &str| Err(format!("groupe « {label} » : {why}"));
    if !(1..=16).contains(&file.channel) || file.count == 0 || file.count > MAX_GROUP_SIZE {
        return error("canal ou nombre de contrôles impossible");
    }
    let last = u32::from(file.first) + u32::from(file.count) - 1;
    let fits = if file.per_channel || file.kind == ControlKind::PitchBend {
        u32::from(file.channel) + u32::from(file.count) - 1 <= 16 && file.first <= file.kind.max_number() && (file.per_channel || file.count == 1)
    } else {
        last <= u32::from(file.kind.max_number())
    };
    if !fits {
        return error("numéros ou canaux hors des limites du message");
    }
    let roles_ok = match file.role {
        Role::Encoder => file.kind == ControlKind::Cc,
        Role::Touch => matches!(file.kind, ControlKind::Note | ControlKind::Cc) && file.touches.is_some(),
        Role::Button | Role::Pad => matches!(file.kind, ControlKind::Note | ControlKind::Cc | ControlKind::Program),
        Role::Fader | Role::MotorFader | Role::Knob | Role::KnobRing => matches!(file.kind, ControlKind::Cc | ControlKind::Cc14 | ControlKind::Nrpn | ControlKind::PitchBend),
    };
    if !roles_ok || (file.encoding.is_some() && file.role != Role::Encoder) {
        return error("rôle impossible pour ce message");
    }
    let led = match &file.led {
        Some(name) => Some(leds.iter().position(|(n, _)| n == name).ok_or_else(|| format!("groupe « {label} » : LED « {name} » inconnue"))?),
        None => None,
    };
    if led.is_some() && !matches!(file.kind, ControlKind::Note | ControlKind::Cc) {
        return error("des LED sur un message qui n'en porte pas");
    }
    let feedback = file.feedback.map(|f| feedback(f, file.channel, file.count)).transpose().map_err(|e| format!("groupe « {label} » : {e}"))?;
    if let Some(strip) = file.strip
        && lcd.is_none_or(|l| u16::from(strip) + file.count > u16::from(l.strips))
    {
        return error("tranche d'écran absente");
    }
    Ok(Group { label, kind: file.kind, channel: file.channel, first: file.first, count: file.count, per_channel: file.per_channel, role: file.role, encoding: file.encoding, led, feedback, touches: file.touches, strip: file.strip })
}

/// A feedback address, checked for `count` controls on `channel`.
fn feedback(file: FeedbackFile, channel: u8, count: u16) -> Result<Feedback, String> {
    let channel = file.channel.unwrap_or(channel);
    let kind_ok = matches!(file.kind, ControlKind::Cc | ControlKind::Note) && (file.style == RingStyle::Value || file.kind == ControlKind::Cc);
    if !kind_ok || !(1..=16).contains(&channel) || u32::from(file.first) + u32::from(count) - 1 > 127 {
        return Err("adresse de retour impossible".to_owned());
    }
    Ok(Feedback { kind: file.kind, channel, first: file.first, style: file.style })
}

/// The groups together: touch groups point at fader groups of the same
/// size, and no control is in two groups.
fn check_groups(groups: &[Group]) -> Result<(), String> {
    let mut keys = BTreeSet::new();
    for group in groups {
        if let Some(touched) = group.touches {
            let fine = groups.get(touched).is_some_and(|faders| faders.count == group.count && matches!(faders.role, Role::Fader | Role::MotorFader));
            if !fine {
                return Err(format!("groupe « {} » : touche des faders absents", group.label));
            }
        }
        for index in 0..group.count {
            let key = group.key_at(index).ok_or_else(|| format!("groupe « {} » : contrôle impossible", group.label))?;
            if !keys.insert(key) {
                return Err(format!("groupe « {} » : {} déjà dans un autre groupe", group.label, key.label()));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = r#"{
        "name": "Essai",
        "ports": ["essai"],
        "avoid": ["essai mini"],
        "on_connect": ["F0 00 20 29 02 0D 0E 01 F7", "B0 07 00"],
        "controls": [
            { "label": "Faders", "kind": "pitch_bend", "channel": 1, "count": 4, "per_channel": true, "role": "motor_fader" },
            { "label": "Toucher", "kind": "note", "channel": 1, "first": 104, "count": 4, "role": "touch", "touches": 0 },
            { "label": "Pads", "kind": "note", "channel": 1, "first": 36, "count": 8, "role": "pad", "led": "pads" },
            { "label": "Encodeurs", "kind": "cc", "channel": 2, "first": 16, "count": 2, "role": "encoder", "encoding": "sign_bit", "feedback": { "kind": "cc", "first": 48, "style": "mackie_ring" } }
        ],
        "leds": { "pads": { "off": { "value": 0 }, "on": { "value": 3 }, "available": { "value": 9, "channel": 3 }, "running": { "rgb": [0, 127, 0] }, "fading": { "value": 21, "channel": 2 } } },
        "rgb": { "prefix": "F0 00 20 29 02 0D 03 03", "suffix": "F7" }
    }"#;

    fn key(channel: u8, kind: ControlKind, number: u16) -> ControlKey {
        ControlKey::new(channel, kind, number).unwrap()
    }

    #[test]
    fn a_profile_is_read_and_its_controls_found() {
        let profile = Profile::parse(SMALL).unwrap();
        assert_eq!(profile.name, "Essai");
        assert_eq!(profile.on_connect, [vec![0xF0, 0x00, 0x20, 0x29, 0x02, 0x0D, 0x0E, 0x01, 0xF7], vec![0xB0, 0x07, 0x00]]);
        let fader = profile.control(key(3, ControlKind::PitchBend, 0)).unwrap();
        assert_eq!((fader.group.role, fader.index), (Role::MotorFader, 2));
        assert!(profile.control(key(5, ControlKind::PitchBend, 0)).is_none(), "four faders only");
        assert_eq!(profile.touched_by(key(1, ControlKind::Note, 105)), Some(key(2, ControlKind::PitchBend, 0)));
        let encoder = profile.control(key(2, ControlKind::Cc, 17)).unwrap();
        assert_eq!((encoder.group.encoding, encoder.index), (Some(Encoding::SignBit), 1));
        assert_eq!(profile.controls().count(), 4 + 4 + 8 + 2);
        assert!(profile.control(key(1, ControlKind::Cc, 17)).is_none(), "another channel");
    }

    #[test]
    fn a_profile_is_proposed_by_port_name() {
        let profile = Profile::parse(SMALL).unwrap();
        assert!(profile.fit("Essai MIDI 1") > 0);
        assert_eq!(profile.fit("ESSAI MINI"), 0, "a name it avoids");
        assert_eq!(profile.fit("Autre chose"), 0);
    }

    fn refused(change: impl Fn(&mut serde_json::Value)) -> String {
        let mut value: serde_json::Value = serde_json::from_str(SMALL).unwrap();
        change(&mut value);
        Profile::parse(&value.to_string()).unwrap_err()
    }

    #[test]
    fn anything_out_of_range_is_refused_with_the_reason() {
        assert!(refused(|v| v["name"] = "".into()).contains("sans nom"));
        assert!(refused(|v| v["ports"][0] = "Majuscules".into()).contains("minuscules"));
        assert!(refused(|v| v["on_connect"][0] = "F0 00 99".into()).contains("pas un message MIDI complet"));
        assert!(refused(|v| v["on_connect"][0] = "ZZ".into()).contains("hexadécimal"));
        assert!(refused(|v| v["controls"][2]["first"] = 125.into()).contains("hors des limites"));
        assert!(refused(|v| v["controls"][0]["channel"] = 15.into()).contains("hors des limites"), "four faders from channel 15");
        assert!(refused(|v| v["controls"][2]["led"] = "absente".into()).contains("inconnue"));
        assert!(refused(|v| v["controls"][1]["touches"] = 2.into()).contains("faders absents"));
        assert!(refused(|v| v["controls"][3]["kind"] = "note".into()).contains("rôle impossible"));
        assert!(refused(|v| v["controls"][2]["first"] = 104.into()).contains("déjà dans un autre groupe"));
        assert!(refused(|v| v["leds"]["pads"]["on"]["value"] = 128.into()).contains("impossible"));
        assert!(refused(|v| v["leds"]["pads"]["on"]["channel"] = 17.into()).contains("impossible"));
        assert!(refused(|v| v.as_object_mut().unwrap().remove("rgb").map(|_| ()).unwrap()).contains("sans message RGB"));
        assert!(refused(|v| v["inconnu"] = 1.into()).contains("illisible"), "an unknown field is a typo");
        assert!(refused(|v| v["controls"][0]["strip"] = 0.into()).contains("tranche"));
    }
}
