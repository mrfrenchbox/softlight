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

/// The GDTF name of a softlight attribute: `attribute` reads it back as
/// the same one.
#[must_use]
pub fn name(attribute: &Attribute) -> &str {
    match attribute {
        Attribute::Dimmer => "Dimmer",
        Attribute::Shutter => "Shutter1",
        Attribute::Pan => "Pan",
        Attribute::Tilt => "Tilt",
        Attribute::PanTiltSpeed => "PositionMSpeed",
        Attribute::Red => "ColorAdd_R",
        Attribute::Green => "ColorAdd_G",
        Attribute::Blue => "ColorAdd_B",
        Attribute::White => "ColorAdd_W",
        Attribute::Amber => "ColorAdd_A",
        Attribute::Cto => "CTO",
        Attribute::ColorWheel => "Color1",
        Attribute::Gobo1 => "Gobo1",
        Attribute::Gobo1Rotation => "Gobo1Pos",
        Attribute::Gobo2 => "Gobo2",
        Attribute::Prism => "Prism1",
        Attribute::PrismRotation => "Prism1Pos",
        Attribute::Iris => "Iris",
        Attribute::Frost => "Frost1",
        Attribute::Zoom => "Zoom",
        Attribute::Focus => "Focus1",
        Attribute::Control => "Control1",
        Attribute::Other(name) => name,
    }
}

/// The feature a GDTF attribute belongs to (« Position.PanTilt »): how
/// other consoles sort it. What is not recognised goes to `Control`.
#[must_use]
pub fn feature(gdtf: &str) -> &'static str {
    let starts = |starts: &[&str]| starts.iter().any(|s| gdtf.starts_with(s));
    match gdtf {
        "Dimmer" => "Dimmer.Dimmer",
        "Pan" | "Tilt" => "Position.PanTilt",
        _ if starts(&["ColorAdd_", "ColorSub_", "ColorRGB_"]) => "Color.RGB",
        _ if starts(&["Color", "CTO", "CTC", "CTB", "HSB_", "CIE_"]) => "Color.Color",
        _ if starts(&["Gobo", "Animation"]) => "Gobo.Gobo",
        _ if starts(&["Blade", "Shaper"]) => "Shapers.Shapers",
        _ if starts(&["Zoom", "Focus"]) => "Focus.Focus",
        _ if starts(&["Shutter", "Strobe", "Iris", "Frost", "Prism", "Effects"]) => "Beam.Beam",
        _ => "Control.Control",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_name_is_read_back_as_the_same_attribute() {
        use Attribute as A;
        for a in [A::Dimmer, A::Shutter, A::Pan, A::Tilt, A::PanTiltSpeed, A::Red, A::Green, A::Blue, A::White, A::Amber, A::Cto, A::ColorWheel, A::Gobo1, A::Gobo1Rotation, A::Gobo2, A::Prism, A::PrismRotation, A::Iris, A::Frost, A::Zoom, A::Focus, A::Control, A::Other("ColorAdd_UV".to_owned())] {
            assert_eq!(attribute(name(&a)), a);
        }
    }

    #[test]
    fn an_attribute_goes_to_the_feature_consoles_sort_it_in() {
        assert_eq!(["Pan", "ColorAdd_UV", "Color1WheelSpin", "Gobo2Pos", "Shutter1Strobe", "Ventilation"].map(feature), ["Position.PanTilt", "Color.RGB", "Color.Color", "Gobo.Gobo", "Beam.Beam", "Control.Control"]);
    }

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
