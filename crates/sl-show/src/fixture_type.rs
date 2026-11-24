//! What a kind of fixture is made of: its modes, and in each mode the
//! channels in order, each driving one attribute at 8 or 16 bits with a
//! resting value. Types come from GDTF files (`sl-gdtf`, read when the
//! user picks one in the add dialog) or are built in for simple fixtures
//! (dimmer, RGB…, `builtin.rs`).
//!
//! Read on the window's thread: by the renderer on each frame (offsets,
//! resolutions, resting values), by the patch's checks, and by the patch
//! view and add dialog. `sl-store` saves types with the show.

/// What a channel controls, named after GDTF attribute families.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Attribute {
    /// Overall light level.
    Dimmer,
    /// Shutter: open, closed or strobe.
    Shutter,
    /// Horizontal movement of a moving head.
    Pan,
    /// Vertical movement of a moving head.
    Tilt,
    /// How fast pan and tilt move.
    PanTiltSpeed,
    /// Red emitter (additive colour mixing).
    Red,
    /// Green emitter.
    Green,
    /// Blue emitter.
    Blue,
    /// White emitter (warm, cold or plain white).
    White,
    /// Amber (or red-yellow) emitter.
    Amber,
    /// Colour temperature correction (CTO, CTC, CTB).
    Cto,
    /// First colour wheel.
    ColorWheel,
    /// First gobo wheel.
    Gobo1,
    /// Rotation or position of the first wheel's gobo.
    Gobo1Rotation,
    /// Second gobo wheel.
    Gobo2,
    /// First prism.
    Prism,
    /// Rotation of the first prism.
    PrismRotation,
    /// Iris: size of the beam.
    Iris,
    /// First frost filter.
    Frost,
    /// Beam angle.
    Zoom,
    /// Sharpness of the beam's edge or gobo.
    Focus,
    /// Fixture control (reset, lamp on and off, settings).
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
    /// DMX channels taken: 1 or 2.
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
    /// What the channel drives.
    pub attribute: Attribute,
    /// Slot from the fixture's address: 0 is the address itself.
    pub offset: u16,
    /// 8 bits (one slot) or 16 bits (two slots, coarse first).
    pub resolution: Resolution,
    /// Value when nothing sets it, 0.0..=1.0 (pan and tilt rest in the
    /// middle, a shutter rests open).
    pub home: Home,
}

/// A resting value, kept exact for comparisons: an integer on the 16-bit
/// scale (0..=65535), which a show file stores and gives back as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Home(u16);

impl Home {
    /// 0 %.
    pub const ZERO: Self = Self(0);
    /// The middle: 0x8000, which is 128 on 8 bits.
    pub const HALF: Self = Self(0x8000);
    /// 100 %.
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

    /// The value on 0.0..=1.0, as the renderer uses it.
    #[must_use]
    pub fn unit(self) -> f32 {
        f32::from(self.0) / f32::from(u16::MAX)
    }
}

/// A DMX mode of a fixture type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mode {
    /// The mode's name, as the maker gives it ("Standard", "16 bits"…).
    pub name: String,
    /// Its channels, each at its own offset; [`Mode::check`] says which
    /// lists are valid.
    pub channels: Vec<Channel>,
}

/// Why a mode cannot be used: a show holding it could not be opened again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeError {
    /// A channel goes past slot 512.
    BeyondUniverse,
    /// Two channels use this slot (1-based, relative to the fixture).
    Overlap { slot: u16 },
}

impl std::fmt::Display for ModeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BeyondUniverse => write!(f, "un canal dépasse le canal 512"),
            Self::Overlap { slot } => write!(f, "deux canaux sur le canal {slot} du projecteur"),
        }
    }
}

impl Mode {
    /// The rule every mode follows, checked the same way when a GDTF file
    /// is read, when a type is added to the show (`Command::AddType`) and
    /// when a show file is read back: every slot within the 512 of a
    /// universe, no slot used by two channels. An attribute may repeat
    /// (pixel bars do).
    pub fn check(&self) -> Result<(), ModeError> {
        let mut used = [false; sl_dmx::DMX_SLOTS];
        for channel in &self.channels {
            for slot in channel.offset..channel.offset.saturating_add(channel.resolution.width()) {
                let taken = used.get_mut(usize::from(slot)).ok_or(ModeError::BeyondUniverse)?;
                if *taken {
                    return Err(ModeError::Overlap { slot: slot + 1 });
                }
                *taken = true;
            }
        }
        Ok(())
    }

    /// Number of DMX channels the mode takes. A broken type with offsets
    /// near the top of `u16` saturates, so it is refused at patch time
    /// instead of wrapping to a tiny footprint.
    #[must_use]
    pub fn footprint(&self) -> u16 {
        self.channels.iter().map(|c| c.offset.saturating_add(c.resolution.width())).max().unwrap_or(0)
    }

    /// The first channel driving `attribute`, if the mode has one.
    #[must_use]
    pub fn channel(&self, attribute: &Attribute) -> Option<&Channel> {
        self.channels.iter().find(|c| &c.attribute == attribute)
    }
}

/// A kind of fixture (one GDTF file, or a built-in type).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureType {
    /// The maker's name ("Générique" for the built-in types).
    pub manufacturer: String,
    /// The fixture's model name.
    pub name: String,
    /// Its DMX modes; fixtures refer to one by its index here.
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
    fn a_mode_must_keep_each_slot_for_one_channel_within_512() {
        let fine_pan = Channel { attribute: Attribute::Pan, offset: 0, resolution: Fine, home: Home::HALF };
        let tilt_on_fine_byte = Channel { attribute: Attribute::Tilt, offset: 1, resolution: Coarse, home: Home::HALF };
        let overlapping = Mode { name: "M".to_owned(), channels: vec![fine_pan.clone(), tilt_on_fine_byte] };
        assert_eq!(overlapping.check(), Err(ModeError::Overlap { slot: 2 }));
        let past_the_end = Mode { name: "M".to_owned(), channels: vec![Channel { offset: 511, ..fine_pan.clone() }] };
        assert_eq!(past_the_end.check(), Err(ModeError::BeyondUniverse));
        let pixels = mode("Pixels", &[(Attribute::Red, Coarse, Home::ZERO), (Attribute::Red, Coarse, Home::ZERO)]);
        assert_eq!(pixels.check(), Ok(()), "an attribute may repeat (pixels)");
    }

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
