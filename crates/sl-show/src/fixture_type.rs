//! What a kind of fixture is made of: its modes, and in each mode the
//! channels in order, each driving one attribute at 8 or 16 bits with a
//! resting value. Types come from GDTF files (later) or are built in for
//! simple fixtures (dimmer, RGB…).

/// What a channel controls, named after GDTF attribute families.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Attribute {
    Dimmer,
    Shutter,
    Pan,
    Tilt,
    PanTiltSpeed,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Cto,
    ColorWheel,
    Gobo1,
    Gobo1Rotation,
    Gobo2,
    Prism,
    PrismRotation,
    Iris,
    Frost,
    Zoom,
    Focus,
    Control,
    /// Anything else, by its GDTF name.
    Other(String),
}

impl Attribute {
    /// Whether this attribute is light output: the master scales it and
    /// the emergency blackout cuts it.
    #[must_use]
    pub const fn is_intensity(&self) -> bool {
        matches!(self, Self::Dimmer | Self::Red | Self::Green | Self::Blue | Self::White | Self::Amber)
    }
}

/// How many DMX channels a value takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// One channel, 0..=255.
    Coarse,
    /// Two channels (coarse then fine), 0..=65535.
    Fine,
}

impl Resolution {
    #[must_use]
    pub const fn width(self) -> u16 {
        match self {
            Self::Coarse => 1,
            Self::Fine => 2,
        }
    }
}

/// One attribute of a mode, starting at `offset` (0 = the fixture's first
/// channel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub attribute: Attribute,
    pub offset: u16,
    pub resolution: Resolution,
    /// Value when nothing sets it, 0.0..=1.0 (pan and tilt rest in the
    /// middle, a shutter rests open).
    pub home: Home,
}

/// A resting value, kept exact for comparisons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Home(u16);

impl Home {
    pub const ZERO: Self = Self(0);
    pub const HALF: Self = Self(0x8000);
    pub const FULL: Self = Self(0xFFFF);

    /// A resting value on the 16-bit scale (0..=65535).
    #[must_use]
    pub const fn exact(value: u16) -> Self {
        Self(value)
    }

    /// The value on the 16-bit scale, as given to [`Home::exact`].
    #[must_use]
    pub const fn raw(self) -> u16 {
        self.0
    }

    #[must_use]
    pub fn unit(self) -> f32 {
        f32::from(self.0) / f32::from(u16::MAX)
    }
}

/// A DMX mode of a fixture type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mode {
    pub name: String,
    pub channels: Vec<Channel>,
}

impl Mode {
    /// Number of DMX channels the mode takes. A broken type with offsets
    /// near the top of `u16` saturates, so it is refused at patch time
    /// instead of wrapping to a tiny footprint.
    #[must_use]
    pub fn footprint(&self) -> u16 {
        self.channels.iter().map(|c| c.offset.saturating_add(c.resolution.width())).max().unwrap_or(0)
    }

    #[must_use]
    pub fn channel(&self, attribute: &Attribute) -> Option<&Channel> {
        self.channels.iter().find(|c| &c.attribute == attribute)
    }
}

/// A kind of fixture (one GDTF file, or a built-in type).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureType {
    pub manufacturer: String,
    pub name: String,
    pub modes: Vec<Mode>,
}

/// Builds a mode from attributes in channel order: a fine attribute takes
/// two channels.
#[must_use]
pub fn mode(name: &str, layout: &[(Attribute, Resolution, Home)]) -> Mode {
    let mut offset = 0;
    let channels = layout
        .iter()
        .map(|(attribute, resolution, home)| {
            let channel = Channel { attribute: attribute.clone(), offset, resolution: *resolution, home: *home };
            offset += resolution.width();
            channel
        })
        .collect();
    Mode { name: name.to_owned(), channels }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Resolution::{Coarse, Fine};

    #[test]
    fn a_fine_attribute_takes_two_channels() {
        let m = mode("Standard", &[(Attribute::Pan, Fine, Home::HALF), (Attribute::Tilt, Fine, Home::HALF), (Attribute::Dimmer, Coarse, Home::ZERO)]);
        assert_eq!(m.footprint(), 5);
        assert_eq!(m.channel(&Attribute::Tilt).map(|c| c.offset), Some(2));
        assert_eq!(m.channel(&Attribute::Dimmer).map(|c| c.offset), Some(4));
        assert!(m.channel(&Attribute::Zoom).is_none());
    }

    #[test]
    fn colour_channels_count_as_intensity() {
        assert!(Attribute::Red.is_intensity());
        assert!(Attribute::Dimmer.is_intensity());
        assert!(!Attribute::Pan.is_intensity());
        assert!(!Attribute::Shutter.is_intensity());
    }

    #[test]
    fn a_footprint_never_wraps_around() {
        let m = Mode { name: "Cassé".to_owned(), channels: vec![Channel { attribute: Attribute::Pan, offset: u16::MAX - 1, resolution: Fine, home: Home::ZERO }] };
        assert_eq!(m.footprint(), u16::MAX);
    }

    #[test]
    fn homes_are_exact_halves_and_ends() {
        assert!((Home::HALF.unit() - 0.5).abs() < 1e-4);
        assert!((Home::FULL.unit() - 1.0).abs() < f32::EPSILON);
    }
}
