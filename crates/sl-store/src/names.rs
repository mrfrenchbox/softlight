//! Attributes as they are written in show files: a stable text name, so a
//! file stays readable when softlight's code changes. Used by the show
//! file's writer and reader, for every channel and every stored value.

use sl_show::Attribute;

/// Put before a GDTF name softlight does not know (`Attribute::Other`),
/// so such a name can never be read back as one of softlight's own.
const PREFIX_OTHER: &str = "autre:";

/// Stable name of an attribute.
#[must_use]
pub fn attribute_name(attribute: &Attribute) -> String {
    let name = match attribute {
        Attribute::Dimmer => "dimmer",
        Attribute::Shutter => "shutter",
        Attribute::Pan => "pan",
        Attribute::Tilt => "tilt",
        Attribute::PanTiltSpeed => "pan_tilt_speed",
        Attribute::Red => "red",
        Attribute::Green => "green",
        Attribute::Blue => "blue",
        Attribute::White => "white",
        Attribute::Amber => "amber",
        Attribute::Cto => "cto",
        Attribute::ColorWheel => "color_wheel",
        Attribute::Gobo1 => "gobo1",
        Attribute::Gobo1Rotation => "gobo1_rotation",
        Attribute::Gobo2 => "gobo2",
        Attribute::Prism => "prism",
        Attribute::PrismRotation => "prism_rotation",
        Attribute::Iris => "iris",
        Attribute::Frost => "frost",
        Attribute::Zoom => "zoom",
        Attribute::Focus => "focus",
        Attribute::Control => "control",
        Attribute::Other(name) => return format!("{PREFIX_OTHER}{name}"),
    };
    name.to_owned()
}

/// The attribute of a stored name; unknown names are kept as `Other`.
#[must_use]
pub fn parse_attribute(name: &str) -> Attribute {
    match name {
        "dimmer" => Attribute::Dimmer,
        "shutter" => Attribute::Shutter,
        "pan" => Attribute::Pan,
        "tilt" => Attribute::Tilt,
        "pan_tilt_speed" => Attribute::PanTiltSpeed,
        "red" => Attribute::Red,
        "green" => Attribute::Green,
        "blue" => Attribute::Blue,
        "white" => Attribute::White,
        "amber" => Attribute::Amber,
        "cto" => Attribute::Cto,
        "color_wheel" => Attribute::ColorWheel,
        "gobo1" => Attribute::Gobo1,
        "gobo1_rotation" => Attribute::Gobo1Rotation,
        "gobo2" => Attribute::Gobo2,
        "prism" => Attribute::Prism,
        "prism_rotation" => Attribute::PrismRotation,
        "iris" => Attribute::Iris,
        "frost" => Attribute::Frost,
        "zoom" => Attribute::Zoom,
        "focus" => Attribute::Focus,
        "control" => Attribute::Control,
        other => Attribute::Other(other.strip_prefix(PREFIX_OTHER).unwrap_or(other).to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_attribute_reads_back_the_same() {
        let all = [
            Attribute::Dimmer, Attribute::Shutter, Attribute::Pan, Attribute::Tilt, Attribute::PanTiltSpeed, Attribute::Red, Attribute::Green,
            Attribute::Blue, Attribute::White, Attribute::Amber, Attribute::Cto, Attribute::ColorWheel, Attribute::Gobo1, Attribute::Gobo1Rotation,
            Attribute::Gobo2, Attribute::Prism, Attribute::PrismRotation, Attribute::Iris, Attribute::Frost, Attribute::Zoom, Attribute::Focus,
            Attribute::Control, Attribute::Other("Blade1A".to_owned()),
            // Names that look like ours must not be mistaken for them.
            Attribute::Other("dimmer".to_owned()), Attribute::Other("autre:x".to_owned()), Attribute::Other(String::new()),
        ];
        for attribute in all {
            assert_eq!(parse_attribute(&attribute_name(&attribute)), attribute);
        }
    }
}
