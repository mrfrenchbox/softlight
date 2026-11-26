//! GDTF attribute names to softlight attributes. GDTF numbers repeated
//! attributes ("Gobo1", "Gobo2", "Shutter1"…); names softlight does not
//! know yet are kept as they are, so nothing is lost.
//!
//! Called by `description.rs` for every DMX channel read.

use sl_show::Attribute;

/// The softlight attribute for a GDTF attribute name.
#[must_use]
pub fn attribute(gdtf: &str) -> Attribute {
    match gdtf {
        "Dimmer" => Attribute::Dimmer,
        "Pan" => Attribute::Pan,
        "Tilt" => Attribute::Tilt,
        "PanTiltSpeed" | "PositionMSpeed" | "PositionMSpeedMode" => Attribute::PanTiltSpeed,
        "ColorAdd_R" | "ColorRGB_Red" => Attribute::Red,
        "ColorAdd_G" | "ColorRGB_Green" => Attribute::Green,
        "ColorAdd_B" | "ColorRGB_Blue" => Attribute::Blue,
        "ColorAdd_W" | "ColorAdd_WW" | "ColorAdd_CW" => Attribute::White,
        "ColorAdd_A" | "ColorAdd_RY" => Attribute::Amber,
        "CTO" | "CTC" | "CTB" => Attribute::Cto,
        "Color1" | "Color1WheelIndex" | "Color1WheelSpin" => Attribute::ColorWheel,
        "Gobo1" | "Gobo1WheelIndex" | "Gobo1WheelSpin" => Attribute::Gobo1,
        "Gobo1Pos" | "Gobo1PosRotate" | "Gobo1PosShake" => Attribute::Gobo1Rotation,
        "Gobo2" | "Gobo2WheelIndex" | "Gobo2WheelSpin" => Attribute::Gobo2,
        "Prism1" => Attribute::Prism,
        "Prism1Pos" | "Prism1PosRotate" => Attribute::PrismRotation,
        "Iris" | "IrisStrobe" | "IrisPulse" => Attribute::Iris,
        "Frost1" => Attribute::Frost,
        "Zoom" | "ZoomModeSpot" | "ZoomModeBeam" => Attribute::Zoom,
        "Focus1" | "Focus" => Attribute::Focus,
        name if name.starts_with("Shutter1") => Attribute::Shutter,
        // The first control channel; the next ones keep their own names, so a
        // command for one never reaches another (`Control2`…).
        "Control1" | "Control" => Attribute::Control,
        other => Attribute::Other(other.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_gdtf_names_map_to_softlight_attributes() {
        assert_eq!(attribute("Dimmer"), Attribute::Dimmer);
        assert_eq!(attribute("ColorAdd_R"), Attribute::Red);
        assert_eq!(attribute("Shutter1Strobe"), Attribute::Shutter);
        assert_eq!(attribute("Gobo1PosRotate"), Attribute::Gobo1Rotation);
        assert_eq!(attribute("Control1"), Attribute::Control);
        assert_eq!(attribute("Control2"), Attribute::Other("Control2".to_owned()), "its own channel");
    }

    #[test]
    fn unknown_names_are_kept() {
        assert_eq!(attribute("Blade1A"), Attribute::Other("Blade1A".to_owned()));
    }
}
