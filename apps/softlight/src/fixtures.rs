//! Fixture profiles: which attributes a fixture has, grouped by feature
//! families as on a lighting console. In the real software they come from
//! the fixture's GDTF file; the mock-up has three typical profiles. Also the
//! shape effects that can run on any attribute.

use std::f32::consts::TAU;

/// One controllable attribute (names follow GDTF families).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Attribute {
    Dimmer,
    Strobe,
    Pan,
    Tilt,
    PanTiltSpeed,
    ColorWheel,
    Cto,
    Gobo1,
    Gobo1Rotation,
    Gobo2,
    Prism,
    PrismRotation,
    Iris,
    Frost,
    Zoom,
    Focus,
}

/// Feature families, in console order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Dimmer,
    Position,
    Color,
    Gobo,
    Beam,
    Focus,
}

impl Family {
    pub const ALL: [Self; 6] = [Self::Dimmer, Self::Position, Self::Color, Self::Gobo, Self::Beam, Self::Focus];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dimmer => "Dimmer",
            Self::Position => "Position",
            Self::Color => "Couleur",
            Self::Gobo => "Gobo",
            Self::Beam => "Faisceau",
            Self::Focus => "Focus",
        }
    }
}

impl Attribute {
    #[must_use]
    pub const fn family(self) -> Family {
        match self {
            Self::Dimmer | Self::Strobe => Family::Dimmer,
            Self::Pan | Self::Tilt | Self::PanTiltSpeed => Family::Position,
            Self::ColorWheel | Self::Cto => Family::Color,
            Self::Gobo1 | Self::Gobo1Rotation | Self::Gobo2 => Family::Gobo,
            Self::Prism | Self::PrismRotation | Self::Iris | Self::Frost => Family::Beam,
            Self::Zoom | Self::Focus => Family::Focus,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dimmer => "Intensité",
            Self::Strobe => "Strobe",
            Self::Pan => "Pan",
            Self::Tilt => "Tilt",
            Self::PanTiltSpeed => "Vitesse P/T",
            Self::ColorWheel => "Roue couleur",
            Self::Cto => "CTO",
            Self::Gobo1 => "Gobo 1",
            Self::Gobo1Rotation => "Rotation G1",
            Self::Gobo2 => "Gobo 2",
            Self::Prism => "Prisme",
            Self::PrismRotation => "Rotation prisme",
            Self::Iris => "Iris",
            Self::Frost => "Frost",
            Self::Zoom => "Zoom",
            Self::Focus => "Focus",
        }
    }

    /// Value when nothing sets it (0..1).
    #[must_use]
    pub const fn default_value(self) -> f32 {
        match self {
            Self::Pan | Self::Tilt | Self::Gobo1Rotation | Self::PrismRotation => 0.5,
            Self::PanTiltSpeed | Self::Iris => 1.0,
            Self::Zoom => 0.4,
            Self::Focus => 0.5,
            _ => 0.0,
        }
    }
}

/// A fixture type and the attributes it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub name: &'static str,
    pub attributes: &'static [Attribute],
    /// Colour system shown in the colour family.
    pub color: &'static str,
}

impl Profile {
    #[must_use]
    pub fn has(&self, attribute: Attribute) -> bool {
        self.attributes.contains(&attribute)
    }
}

use Attribute as A;

/// A hybrid spot (type Robe MegaPointe): everything.
pub const SPOT: Profile = Profile {
    name: "Spot hybride · 39 canaux (type Robe MegaPointe)",
    attributes: &[A::Dimmer, A::Strobe, A::Pan, A::Tilt, A::PanTiltSpeed, A::ColorWheel, A::Cto, A::Gobo1, A::Gobo1Rotation, A::Gobo2, A::Prism, A::PrismRotation, A::Iris, A::Frost, A::Zoom, A::Focus],
    color: "CMY + roue de couleurs",
};

/// A moving LED wash (type Martin MAC Aura): no gobo, no prism.
pub const WASH: Profile = Profile {
    name: "Wash LED motorisé · 19 canaux (type Martin MAC Aura)",
    attributes: &[A::Dimmer, A::Strobe, A::Pan, A::Tilt, A::PanTiltSpeed, A::Cto, A::Zoom],
    color: "RGBW",
};

/// A pixel LED bar: dimmer, strobe and colour per pixel.
pub const BAR: Profile = Profile {
    name: "Barre LED · 10 pixels RGB · 32 canaux",
    attributes: &[A::Dimmer, A::Strobe],
    color: "RGB par pixel",
};

/// The profiles above, as saved in a show file: by name. They stand in for
/// fixture types until the real patch takes over (fusion step 4); an
/// unknown name comes back as the spot, which has every attribute.
pub mod profile_by_name {
    use super::{BAR, Profile, SPOT, WASH};

    pub fn serialize<S: serde::Serializer>(profile: &Profile, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(profile.name)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Profile, D::Error> {
        let name: String = serde::Deserialize::deserialize(deserializer)?;
        Ok([SPOT, WASH, BAR].into_iter().find(|p| p.name == name).unwrap_or(SPOT))
    }
}

/// Shape of an attribute effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Wave {
    Sine,
    Ramp,
    Square,
    Random,
}

impl Wave {
    pub const ALL: [Self; 4] = [Self::Sine, Self::Ramp, Self::Square, Self::Random];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sine => "Sinus",
            Self::Ramp => "Rampe",
            Self::Square => "Créneau",
            Self::Random => "Aléatoire",
        }
    }

    /// Value of the wave (-1..1) at a phase in cycles.
    #[must_use]
    pub fn at(self, cycles: f32) -> f32 {
        let f = cycles.rem_euclid(1.0);
        match self {
            Self::Sine => (f * TAU).sin(),
            Self::Ramp => f * 2.0 - 1.0,
            Self::Square => if f < 0.5 { 1.0 } else { -1.0 },
            Self::Random => {
                #[allow(clippy::cast_possible_truncation)] // a step counter
                let step = cycles.floor() as i64;
                let hashed = (step.wrapping_mul(2_654_435_761) >> 7) & 0xFF;
                #[allow(clippy::cast_precision_loss)] // 0..=255
                let v = hashed as f32 / 127.5 - 1.0;
                v
            }
        }
    }
}

/// An effect running on one attribute of one fixture.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AttributeEffect {
    pub wave: Wave,
    /// Length of one cycle, in bars.
    pub bars: f32,
    /// Amplitude around the base value (0..1).
    pub size: f32,
    /// Offset of this fixture in the cycle (0..1), set from its place in the group.
    pub phase: f32,
}

impl AttributeEffect {
    /// The attribute's value after the effect, from its base value.
    #[must_use]
    pub fn apply(&self, base: f32, beats: f32) -> f32 {
        let cycles = beats / (self.bars.max(0.0625) * 4.0) + self.phase;
        (base + self.wave.at(cycles) * self.size * 0.5).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_profile_lists_only_what_it_has() {
        assert!(SPOT.has(Attribute::Gobo1));
        assert!(!WASH.has(Attribute::Gobo1));
        assert!(WASH.has(Attribute::Pan));
        assert!(!BAR.has(Attribute::Pan));
    }

    #[test]
    fn waves_stay_within_range() {
        for wave in Wave::ALL {
            for i in 0..100 {
                #[allow(clippy::cast_precision_loss)]
                let v = wave.at(i as f32 * 0.037);
                assert!((-1.0..=1.0).contains(&v), "{wave:?} gave {v}");
            }
        }
    }

    #[test]
    fn effects_are_offset_by_phase_along_a_group() {
        let a = AttributeEffect { wave: Wave::Sine, bars: 1.0, size: 1.0, phase: 0.0 };
        let b = AttributeEffect { phase: 0.25, ..a };
        assert!((a.apply(0.5, 0.0) - 0.5).abs() < 1e-5);
        assert!((b.apply(0.5, 0.0) - 1.0).abs() < 1e-5);
    }
}
