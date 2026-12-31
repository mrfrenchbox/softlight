//! What a QLC+ channel, and each of its ranges, does: from its preset
//! when it has one, else from its group and its words, in English as QLC+
//! sheets are written.

use roxmltree::Node;
use sl_show::functions::{Span, Unit};

use super::{child, range_name};
use crate::course::{Part, UNUSED};

/// What a channel is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kind {
    /// Its GDTF name.
    pub attribute: String,
    /// The same before its family is numbered.
    pub base: &'static str,
    /// The family its attribute is numbered in, when a fixture may have
    /// several (« Gobo »).
    pub family: Option<&'static str>,
    /// Its ranges are the slots of a wheel.
    pub wheel: bool,
    /// Where it rests, when its kind says (0..255).
    pub home: Option<u32>,
    /// One of its ranges changes what another channel does.
    pub aliased: bool,
}

impl Kind {
    fn of(attribute: &'static str) -> Self {
        Self { attribute: attribute.to_owned(), base: attribute, family: None, wheel: false, home: None, aliased: false }
    }

    /// One of a family, numbered in the order of the sheet.
    fn one_of(attribute: &'static str, family: &'static str) -> Self {
        Self { family: Some(family), ..Self::of(attribute) }
    }

    fn wheel(attribute: &'static str, family: &'static str) -> Self {
        Self { wheel: true, ..Self::one_of(attribute, family) }
    }

    fn resting(self, home: u32) -> Self {
        Self { home: Some(home), ..self }
    }
}

/// What a channel is.
pub fn channel(node: Node<'_, '_>) -> Kind {
    let text = |name: &str| child(node, name).and_then(|n| n.text()).unwrap_or_default().trim();
    let preset = node.attribute("Preset").unwrap_or_default();
    let name = node.attribute("Name").unwrap_or_default().to_lowercase();
    let slots = super::children(node, "Capability").filter(|r| shows_a_slot(*r)).count();
    let kind = by_preset(preset.strip_suffix("Fine").unwrap_or(preset)).unwrap_or_else(|| by_group(text("Group"), text("Colour"), &name, slots));
    let aliased = super::children(node, "Capability").any(|r| child(r, "Alias").is_some());
    Kind { aliased, ..kind }
}

/// Whether a range shows one place of a wheel, with its picture or its
/// colour.
pub fn shows_a_slot(range: Node<'_, '_>) -> bool {
    matches!(range.attribute("Preset"), Some("ColorMacro" | "ColorDoubleMacro" | "GoboMacro")) || range.attribute("Color").is_some() || range.attribute("Res").is_some()
}

fn by_preset(preset: &str) -> Option<Kind> {
    if let Some(source) = preset.strip_prefix("Intensity") {
        return Some(match source {
            "MasterDimmer" | "Dimmer" => Kind::of("Dimmer"),
            "Hue" => Kind::of("HSB_Hue"),
            "Saturation" => Kind::of("HSB_Saturation"),
            "Lightness" | "Value" => Kind::of("HSB_Brightness"),
            color => Kind::of(color_attribute(color)?),
        });
    }
    Some(match preset {
        "PositionPan" => Kind::of("Pan"),
        "PositionTilt" => Kind::of("Tilt"),
        "PositionXAxis" => Kind::of("XYZ_X"),
        "PositionYAxis" => Kind::of("XYZ_Y"),
        "ColorMacro" => Kind::of("ColorMacro1"),
        "ColorWheel" => Kind::wheel("Color1", "Color"),
        "ColorRGBMixer" => Kind::of("ColorMixer"),
        "ColorCTOMixer" => Kind::of("CTO"),
        "ColorCTCMixer" => Kind::of("CTC"),
        "ColorCTBMixer" => Kind::of("CTB"),
        "GoboWheel" => Kind::wheel("Gobo1", "Gobo"),
        "GoboIndex" => Kind::one_of("Gobo1Pos", "GoboPos"),
        "ShutterStrobeSlowFast" | "ShutterStrobeFastSlow" => Kind::of("Shutter1Strobe"),
        "ShutterIrisMinToMax" => Kind::of("Iris").resting(255),
        "ShutterIrisMaxToMin" | "ShutterIris" => Kind::of("Iris"),
        "BeamFocusNearFar" | "BeamFocusFarNear" | "BeamFocus" => Kind::of("Focus1"),
        "BeamZoomSmallBig" | "BeamZoomBigSmall" | "BeamZoom" => Kind::of("Zoom"),
        "PrismRotationSlowFast" | "PrismRotationFastSlow" => Kind::one_of("Prism1PosRotate", "PrismPos"),
        "NoFunction" => Kind::of(UNUSED),
        speed if speed.starts_with("SpeedPan") || speed.starts_with("SpeedTilt") => Kind::of("PositionMSpeed"),
        _ => return None,
    })
}

fn color_attribute(color: &str) -> Option<&'static str> {
    Some(match color {
        "Red" => "ColorAdd_R",
        "Green" => "ColorAdd_G",
        "Blue" => "ColorAdd_B",
        "Cyan" => "ColorAdd_C",
        "Magenta" => "ColorAdd_M",
        "Yellow" => "ColorAdd_Y",
        "Amber" => "ColorAdd_RY",
        "White" => "ColorAdd_W",
        "UV" => "ColorAdd_UV",
        "Lime" => "ColorAdd_GY",
        "Indigo" => "ColorAdd_BM",
        _ => return None,
    })
}

/// `name` in lower case; `slots`: its ranges that show a place of a wheel.
fn by_group(group: &str, colour: &str, name: &str, slots: usize) -> Kind {
    let says = |words: &[&str]| words.iter().any(|w| name.contains(w));
    // « Rotating gobos » is a wheel, « Gobo rotation » turns one.
    let turns = slots < 2 && says(&["rotat", "index", "spin", "rot."]) && !name.ends_with("wheel");
    match group {
        "Intensity" => color_attribute(colour).map_or_else(|| Kind::of("Dimmer"), Kind::of),
        "Pan" if turns || says(&["continuous", "endless"]) => Kind::of("PanRotate"),
        "Tilt" if turns || says(&["continuous", "endless"]) => Kind::of("TiltRotate"),
        "Pan" => Kind::of("Pan"),
        "Tilt" => Kind::of("Tilt"),
        "Colour" if says(&["wheel"]) => Kind::wheel("Color1", "Color"),
        "Colour" if says(&["temperature", "ctc"]) => Kind::of("CTC"),
        "Colour" if says(&["cto"]) => Kind::of("CTO"),
        "Colour" => Kind::wheel("ColorMacro1", "ColorMacro"),
        "Gobo" if turns => Kind::one_of("Gobo1Pos", "GoboPos"),
        "Gobo" => Kind::wheel("Gobo1", "Gobo"),
        "Prism" if turns => Kind::one_of("Prism1Pos", "PrismPos"),
        "Prism" => Kind::one_of("Prism1", "Prism"),
        "Shutter" if says(&["iris"]) => Kind::of("Iris"),
        "Shutter" => Kind::of("Shutter1"),
        "Speed" if says(&["pan", "tilt", "move", "position", "p/t", "head"]) => Kind::of("PositionMSpeed"),
        "Speed" if says(&["strob", "shutter", "flash"]) => Kind::of("Shutter1Strobe"),
        "Speed" => Kind::of("Effects1Rate"),
        "Beam" if says(&["focus"]) => Kind::of("Focus1"),
        "Beam" if says(&["zoom"]) => Kind::of("Zoom"),
        "Beam" if says(&["iris"]) => Kind::of("Iris"),
        "Beam" if says(&["frost", "diffus"]) => Kind::of("Frost1"),
        "Beam" => Kind::of("BeamShape"),
        "Effect" if says(&["frost"]) => Kind::of("Frost1"),
        "Effect" => Kind::one_of("Effects1", "Effects"),
        "Maintenance" => Kind::of("Control1"),
        "Nothing" => Kind::of(UNUSED),
        _ => Kind::of("Generic"),
    }
}

/// Whether the only range of a channel adds nothing to its preset.
pub fn says_nothing(preset: &str, parts: &[Part]) -> bool {
    !preset.is_empty() && parts.len() == 1
}

/// One range of a channel; `None` when it has no readable values.
pub fn range(node: Node<'_, '_>, of: &Kind) -> Option<Part> {
    let value = |name: &str| node.attribute(name)?.trim().parse::<u32>().ok();
    let range = (value("Min")?, value("Max")?);
    let preset = node.attribute("Preset").unwrap_or_default();
    let name = range_name(node);
    let words = name.to_lowercase();
    let attribute = by_range_preset(preset, of).unwrap_or_else(|| by_words(&words, of));
    let resource = |name: &str| node.attribute(name)?.trim().parse::<f32>().ok();
    let physical = match preset {
        "StrobeFrequency" | "PulseFrequency" | "RampUpFrequency" | "RampDownFrequency" => resource("Res1").and_then(|hz| Span::new(hz, hz)),
        "StrobeFreqRange" | "PulseFreqRange" | "RampUpFreqRange" | "RampDownFreqRange" => resource("Res1").zip(resource("Res2")).and_then(|(from, to)| Span::new(from, to)),
        _ => turning(preset),
    };
    let unit = if physical.is_some() && preset.contains("Freq") { Unit::Frequency } else { Unit::None };
    Some(Part { physical, unit, ..Part::named(&attribute, &spoken(preset, &name), range) })
}

/// The name of a range: softlight reads « open » and « closed » in it.
fn spoken(preset: &str, name: &str) -> String {
    let lower = name.to_lowercase();
    match preset {
        "ShutterOpen" if !lower.contains("open") => format!("Ouvert ({name})"),
        "ShutterClose" if !lower.contains("close") => format!("Fermé ({name})"),
        _ => name.to_owned(),
    }
}

fn by_range_preset(preset: &str, of: &Kind) -> Option<String> {
    // The family's own number: « Gobo2 » turning is « Gobo2WheelSpin ».
    let base = of.attribute.trim_end_matches("Pos").to_owned();
    Some(match preset {
        "ShutterOpen" | "ShutterClose" => "Shutter1".to_owned(),
        p if p.starts_with("StrobeRandom") => "Shutter1StrobeRandom".to_owned(),
        p if p.starts_with("Strobe") => "Shutter1Strobe".to_owned(),
        p if p.starts_with("Pulse") => "Shutter1StrobePulse".to_owned(),
        p if p.starts_with("RampUp") => "Shutter1StrobePulseOpen".to_owned(),
        p if p.starts_with("RampDown") => "Shutter1StrobePulseClose".to_owned(),
        "GoboShakeMacro" => format!("{base}SelectShake"),
        "PrismEffectOn" | "PrismEffectOff" => "Prism1".to_owned(),
        "RotationIndexed" if of.family.is_some() => format!("{base}Pos"),
        p if p.starts_with("Rotation") && of.wheel => format!("{base}WheelSpin"),
        p if p.starts_with("Rotation") && of.family.is_some() => format!("{base}PosRotate"),
        "LampOn" | "LampOff" => "LampControl".to_owned(),
        p if p.starts_with("Reset") => "Control1".to_owned(),
        "NoFunction" => UNUSED.to_owned(),
        _ => return None,
    })
}

/// `words` in lower case. Only what cannot be mistaken: the rest is what
/// its channel is.
fn by_words(words: &str, of: &Kind) -> String {
    let nothing = matches!(words, "no function" | "nothing" | "no effect" | "not used" | "unused" | "reserved" | "no functions");
    if nothing {
        return UNUSED.to_owned();
    }
    if words.contains("strob") && matches!(of.attribute.as_str(), "Shutter1" | "Dimmer") {
        return "Shutter1Strobe".to_owned();
    }
    of.attribute.clone()
}

/// Which way a range turns, from slow (1 %) to fast (100 %), right counted
/// up.
fn turning(preset: &str) -> Option<Span> {
    let way = preset.strip_prefix("Rotation")?;
    if way == "Stop" {
        return Span::new(0.0, 0.0);
    }
    let (sign, speeds) = match (way.strip_prefix("Clockwise"), way.strip_prefix("CounterClockwise")) {
        (Some(speeds), _) => (1.0, speeds),
        (_, Some(speeds)) => (-1.0, speeds),
        _ => return None,
    };
    match speeds {
        "SlowToFast" => Span::new(sign, sign * 100.0),
        "FastToSlow" => Span::new(sign * 100.0, sign),
        _ => None,
    }
}
