//! An Open Fixture Library capability (« ShutterStrobe, effect Strobe,
//! from 1 Hz to 20 Hz ») as a part of a channel's course: its GDTF name,
//! its name for the user, its physical course.

use serde_json::{Map, Value};
use sl_show::functions::{Span, Unit};

use super::ChannelSheet;
use super::wheels::{Kind, Known, Wheels};
use crate::course::{Part, UNUSED, short};

type Sheet = Map<String, Value>;

/// The parts of a channel, in DMX order. `key`: the channel's, which names
/// its wheel when a capability does not.
pub fn parts(channel: &ChannelSheet, key: &str, wheels: &Wheels) -> Vec<Part> {
    let mut parts: Vec<Part> = channel.capabilities().map(|c| part(c, range(c).unwrap_or((0, u32::MAX)), key, wheels)).collect();
    parts.sort_by_key(|p| p.from);
    parts
}

/// The DMX values of a capability; `None`: the whole course.
pub fn range(capability: &Sheet) -> Option<(u32, u32)> {
    let ends = capability.get("dmxRange")?.as_array()?;
    let end = |i: usize| ends.get(i)?.as_u64().map(|v| u32::try_from(v).unwrap_or(u32::MAX));
    Some((end(0)?, end(1)?))
}

fn text<'a>(capability: &'a Sheet, name: &str) -> Option<&'a str> {
    capability.get(name).and_then(Value::as_str).filter(|t| !t.trim().is_empty())
}

/// What a capability does: its GDTF name, what the user reads when the
/// sheet has no comment, and the property that says how much.
struct Does {
    attribute: String,
    name: String,
    course: Option<(Span, Unit)>,
}

impl Does {
    fn new(attribute: impl Into<String>, name: impl Into<String>) -> Self {
        Self { attribute: attribute.into(), name: name.into(), course: None }
    }

    /// With the course of the first of these properties the sheet gives.
    fn by(self, capability: &Sheet, properties: &[&str]) -> Self {
        Self { course: properties.iter().find_map(|p| course(capability, p)), ..self }
    }
}

fn part(capability: &Sheet, range: (u32, u32), key: &str, wheels: &Wheels) -> Part {
    let kind = text(capability, "type").unwrap_or_default();
    let comment = text(capability, "comment").map(short);
    let wheel = wheels.of(capability, key);
    let does = match kind {
        "WheelSlot" | "WheelShake" | "WheelSlotRotation" | "WheelRotation" => on_wheel(capability, kind, wheel, wheels),
        _ => plain(capability, kind),
    };
    let name = match (kind, comment) {
        // What the shutter does is read in its name: it stays there.
        ("ShutterStrobe", Some(comment)) => format!("{} ({comment})", does.name),
        (_, Some(comment)) => comment,
        (_, None) => does.name,
    };
    let slot = kind.starts_with("Wheel").then(|| slot_of(capability)).flatten().filter(|s| wheel.is_some_and(|w| wheels.slot_name(w, *s).is_some()));
    let (physical, unit) = does.course.map_or((None, Unit::None), |(span, unit)| (Some(span), unit));
    Part { physical, unit, wheel: wheel.filter(|_| kind.starts_with("Wheel")).map(|w| w.index), slot, ..Part::named(&does.attribute, &name, range) }
}

/// The slot a capability shows, from 0; `None` between two slots, or along
/// several.
fn slot_of(capability: &Sheet) -> Option<u16> {
    let number = capability.get("slotNumber")?.as_f64()?;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked just before
    let whole = (number.fract() == 0.0 && (1.0..=65535.0).contains(&number)).then_some(number as u16);
    whole?.checked_sub(1)
}

fn on_wheel(capability: &Sheet, kind: &str, wheel: Option<Known>, wheels: &Wheels) -> Does {
    let (family, number) = match wheel {
        Some(Known { kind: Kind::Color, number, .. }) => ("Color", number),
        Some(Known { kind: Kind::Prism, number, .. }) => ("Prism", number),
        Some(Known { kind: Kind::Animation, number, .. }) => ("AnimationWheel", number),
        Some(Known { kind: Kind::Gobo, number, .. }) => ("Gobo", number),
        None => ("Gobo", 1),
    };
    let base = format!("{family}{number}");
    let slot = slot_of(capability).and_then(|s| wheels.slot_name(wheel?, s));
    match kind {
        "WheelSlot" => {
            let between = || match capability.get("slotNumber").and_then(Value::as_f64) {
                Some(number) => format!("Entre {} et {}", number.floor(), number.ceil()),
                None => "Défilement".to_owned(),
            };
            Does::new(base, slot.map_or_else(between, str::to_owned))
        }
        "WheelShake" => {
            let name = slot.map_or_else(|| "Tremblement".to_owned(), |s| format!("{s} qui tremble"));
            Does::new(format!("{base}SelectShake"), name).by(capability, &["shakeSpeed"])
        }
        "WheelRotation" => Does::new(format!("{base}WheelSpin"), turning_name(capability)).by(capability, &["speed", "angle"]),
        // Turning a slot chosen by this same channel is another way of
        // choosing it; else it is the rotation's own channel.
        _ if slot.is_some() => Does::new(format!("{base}SelectSpin"), format!("{} qui tourne", slot.unwrap_or_default())).by(capability, &["speed", "angle"]),
        _ if turns(capability) => Does::new(format!("{base}PosRotate"), turning_name(capability)).by(capability, &["speed"]),
        _ => Does::new(format!("{base}Pos"), "Orientation").by(capability, &["angle"]),
    }
}

/// Whether a rotation is a speed, not a position.
fn turns(capability: &Sheet) -> bool {
    ["speed", "speedStart"].iter().any(|p| capability.contains_key(*p))
}

/// « Rotation à droite », « Rotation à gauche », « Arrêt ».
fn turning_name(capability: &Sheet) -> &'static str {
    match course(capability, "speed") {
        Some((s, _)) if s.flat() && s.from.abs() < f32::EPSILON => "Arrêt",
        Some((s, _)) if s.from >= 0.0 && s.to >= 0.0 => "Rotation à droite",
        Some((s, _)) if s.from <= 0.0 && s.to <= 0.0 => "Rotation à gauche",
        _ => "Rotation",
    }
}

fn plain(capability: &Sheet, kind: &str) -> Does {
    match kind {
        "NoFunction" => Does::new(UNUSED, "Sans effet"),
        "ShutterStrobe" => shutter(capability),
        "StrobeSpeed" => Does::new("StrobeRate", "Vitesse du strobe").by(capability, &["speed"]),
        "StrobeDuration" => Does::new("StrobeDuration", "Durée des éclairs").by(capability, &["duration"]),
        "Intensity" => Does::new("Dimmer", "Dimmer"),
        "ColorIntensity" => color(text(capability, "color").unwrap_or_default()),
        "ColorPreset" => Does::new("ColorMacro1", "Couleur"),
        "ColorTemperature" => Does::new("CTC", "Température de couleur").by(capability, &["colorTemperature"]),
        "Pan" => Does::new("Pan", "Pan").by(capability, &["angle"]),
        "Tilt" => Does::new("Tilt", "Tilt").by(capability, &["angle"]),
        "PanContinuous" => Does::new("PanRotate", "Pan sans fin").by(capability, &["speed"]),
        "TiltContinuous" => Does::new("TiltRotate", "Tilt sans fin").by(capability, &["speed"]),
        "PanTiltSpeed" => Does::new("PositionMSpeed", "Vitesse des mouvements").by(capability, &["duration"]),
        "Effect" => Does::new("Effects1", text(capability, "effectName").or_else(|| text(capability, "effectPreset")).map_or_else(|| "Programme".to_owned(), short)),
        "EffectSpeed" => Does::new("Effects1Rate", "Vitesse du programme"),
        "EffectDuration" => Does::new("Effects1Rate", "Durée du programme").by(capability, &["duration"]),
        "EffectParameter" => Does::new("Effects1Adjust1", "Réglage du programme"),
        "SoundSensitivity" => Does::new("SoundSensitivity", "Sensibilité au son"),
        "BeamAngle" | "Zoom" => Does::new("Zoom", "Zoom").by(capability, &["angle"]),
        "BeamPosition" => Does::new("BeamPosition", "Place du faisceau"),
        "Focus" => Does::new("Focus1", "Netteté"),
        "Iris" => Does::new("Iris", "Iris").by(capability, &["openPercent"]),
        "IrisEffect" => Does::new("IrisPulse", text(capability, "effectName").map_or_else(|| "Effet d'iris".to_owned(), short)),
        "Frost" => Does::new("Frost1", "Frost").by(capability, &["frostIntensity"]),
        "FrostEffect" => Does::new("Frost1Ramp", text(capability, "effectName").map_or_else(|| "Effet de frost".to_owned(), short)),
        "Prism" => Does::new("Prism1", "Prisme"),
        "PrismRotation" if turns(capability) => Does::new("Prism1PosRotate", turning_name(capability)).by(capability, &["speed"]),
        "PrismRotation" => Does::new("Prism1Pos", "Orientation du prisme").by(capability, &["angle"]),
        "BladeInsertion" => Does::new(format!("Blade{}A", blade(capability)), "Couteau"),
        "BladeRotation" => Does::new(format!("Blade{}Rot", blade(capability)), "Angle du couteau").by(capability, &["angle"]),
        "BladeSystemRotation" => Does::new("ShaperRot", "Rotation des couteaux").by(capability, &["angle"]),
        "Fog" | "FogOutput" => Does::new("Fog1", "Fumée"),
        "FogType" => Does::new("FogType", text(capability, "fogType").unwrap_or("Fumée")),
        "Maintenance" => Does::new("Control1", "Entretien"),
        "Rotation" => Does::new("Rotation", turning_name(capability)).by(capability, &["speed", "angle"]),
        "Speed" => Does::new("Speed", "Vitesse"),
        "Time" => Does::new("Time", "Durée").by(capability, &["time"]),
        _ => Does::new("Generic", "Autre"),
    }
}

fn shutter(capability: &Sheet) -> Does {
    let random = capability.get("randomTiming").and_then(Value::as_bool) == Some(true);
    let sound = capability.get("soundControlled").and_then(Value::as_bool) == Some(true);
    let (attribute, name) = match text(capability, "shutterEffect").unwrap_or_default() {
        "Open" => ("Shutter1", "Ouvert"),
        "Closed" => ("Shutter1", "Fermé"),
        "Strobe" if random => ("Shutter1StrobeRandom", "Strobe aléatoire"),
        "Strobe" => ("Shutter1Strobe", "Strobe"),
        "Pulse" | "RampUpDown" => ("Shutter1StrobePulse", "Pulsation"),
        "RampUp" => ("Shutter1StrobePulseOpen", "Montée"),
        "RampDown" => ("Shutter1StrobePulseClose", "Descente"),
        _ => ("Shutter1StrobeEffect", "Effet de strobe"),
    };
    let name = if sound { format!("{name} au son") } else { name.to_owned() };
    // A percentage is no number of flashes per second.
    let does = Does::new(attribute, name).by(capability, &["speed"]);
    Does { course: does.course.filter(|(_, unit)| *unit == Unit::Frequency), ..does }
}

fn color(name: &str) -> Does {
    let (attribute, label) = match name {
        "Red" => ("ColorAdd_R", "Rouge"),
        "Green" => ("ColorAdd_G", "Vert"),
        "Blue" => ("ColorAdd_B", "Bleu"),
        "Cyan" => ("ColorAdd_C", "Cyan"),
        "Magenta" => ("ColorAdd_M", "Magenta"),
        "Yellow" => ("ColorAdd_Y", "Jaune"),
        "Amber" => ("ColorAdd_RY", "Ambre"),
        "White" => ("ColorAdd_W", "Blanc"),
        "Warm White" => ("ColorAdd_WW", "Blanc chaud"),
        "Cold White" => ("ColorAdd_CW", "Blanc froid"),
        "UV" => ("ColorAdd_UV", "UV"),
        "Lime" => ("ColorAdd_GY", "Lime"),
        "Indigo" => ("ColorAdd_BM", "Indigo"),
        _ => ("ColorAdd_W", "Couleur"),
    };
    Does::new(attribute, label)
}

/// The number of a blade: from the top, clockwise.
fn blade(capability: &Sheet) -> u64 {
    match capability.get("blade") {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(1),
        Some(Value::String(side)) => match side.as_str() {
            "Right" => 2,
            "Bottom" => 3,
            "Left" => 4,
            _ => 1,
        },
        _ => 1,
    }
}

/// The physical course of a property: `speedStart` and `speedEnd`, or
/// `speed` alone.
fn course(capability: &Sheet, property: &str) -> Option<(Span, Unit)> {
    let read = |name: &str| capability.get(name).and_then(|v| quantity(v, property));
    let (from, to) = match read(property) {
        Some(one) => (one, one),
        None => (read(&format!("{property}Start"))?, read(&format!("{property}End"))?),
    };
    // One in hertz, the other as « stop »: 0 is 0 in any unit.
    let unit = if from.1 == Unit::Percent && from.0.abs() < f32::EPSILON { to.1 } else { from.1 };
    let same = unit == to.1 || to.0.abs() < f32::EPSILON;
    Some((Span::new(from.0, to.0).filter(|_| same)?, unit))
}

/// A quantity with its unit (« 10.5Hz », « 540deg », « fast CW »).
fn quantity(value: &Value, property: &str) -> Option<(f32, Unit)> {
    if let Some(number) = value.as_f64() {
        #[allow(clippy::cast_possible_truncation)] // a rounding, for the screen
        return Some((number as f32, Unit::None));
    }
    let text = value.as_str()?.trim();
    if let Some(percent) = keyword(text) {
        return Some((percent, Unit::Percent));
    }
    let digits = text.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))?;
    let (number, unit) = text.split_at_checked(digits)?;
    let number: f32 = number.parse().ok()?;
    // A speed of rotation is said in turns, a strobe's in flashes.
    let rotation = property == "speed";
    match unit.trim() {
        "Hz" => Some((number, Unit::Frequency)),
        "bpm" => Some((number / 60.0, Unit::Frequency)),
        "rpm" if rotation => Some((number * 6.0, Unit::AngularSpeed)),
        "deg" => Some((number, Unit::Angle)),
        "%" => Some((number, Unit::Percent)),
        "s" => Some((number, Unit::Time)),
        "ms" => Some((number / 1000.0, Unit::Time)),
        "K" => Some((number, Unit::Temperature)),
        _ => None,
    }
}

/// The library's words for percentages.
fn keyword(word: &str) -> Option<f32> {
    Some(match word {
        "fast reverse" | "fast CCW" | "warm" | "CTO" | "left" | "top" => -100.0,
        "slow reverse" | "slow CCW" => -1.0,
        "stop" | "instant" | "off" | "default" | "closed" | "center" | "out" => 0.0,
        "slow" | "slow CW" | "short" | "near" | "dark" | "weak" | "narrow" | "low" | "small" => 1.0,
        "fast" | "fast CW" | "long" | "far" | "bright" | "cold" | "CTB" | "strong" | "wide" | "right" | "bottom" | "high" | "big" | "in" | "open" => 100.0,
        _ => return None,
    })
}
