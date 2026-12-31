//! What a kind of fixture is made of: its modes, and in each mode the
//! channels in order, each driving one attribute at 8 or 16 bits with a
//! resting value, for the whole fixture or for one of its cells (the
//! pixels of a LED bar). Types come from GDTF files (`sl-gdtf`, read when
//! the user picks one in the add dialog) or are built in for simple
//! fixtures (dimmer, RGB, LED bars…, `builtin.rs`).
//!
//! Read on the window's thread: by the renderer on each frame (offsets,
//! resolutions, resting values), by the patch's checks, and by the patch
//! view and add dialog. `sl-store` saves types with the show.

use crate::functions::{Functions, Range, Wheel};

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

/// The GDTF names of the cyan, magenta and yellow flags of subtractive
/// colour mixing, kept as `Attribute::Other`: a fixture that has all three
/// mixes its colour with them. Not light output: the master and the
/// blackout act on its dimmer.
pub const CMY_FLAGS: [&str; 3] = ["ColorSub_C", "ColorSub_M", "ColorSub_Y"];

/// How the GDTF names of the light sources softlight does not mix itself
/// begin (UV, lime, cyan…), kept as `Attribute::Other`.
const EMITTERS: [&str; 2] = ["ColorAdd_", "ColorRGB_"];

impl Attribute {
    /// Whether this attribute is light output: the master scales it and
    /// the emergency blackout cuts it. A source softlight does not mix
    /// (`EMITTERS`) is one: without a dimmer before it, nothing else would
    /// put it out.
    #[must_use]
    pub fn is_intensity(&self) -> bool {
        match self {
            Self::Dimmer | Self::Red | Self::Green | Self::Blue | Self::White | Self::Amber => true,
            Self::Other(name) => EMITTERS.iter().any(|start| name.starts_with(start)),
            _ => false,
        }
    }
}

/// How many DMX channels a value takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// One channel, 0..=255.
    Coarse,
    /// Two channels (coarse then fine), 0..=65535.
    Fine,
    /// Two channels that do not follow each other, 0..=65535: the coarse
    /// one at the channel's offset, the fine one at this slot (counted
    /// like the offset). Many moving heads send Pan, Tilt, then their two
    /// fine channels.
    Split(u16),
}

impl Resolution {
    /// DMX channels taken: 1 or 2.
    #[must_use]
    pub const fn width(self) -> u16 {
        match self {
            Self::Coarse => 1,
            Self::Fine | Self::Split(_) => 2,
        }
    }

    /// One DMX step on the 16-bit scale: 257 on 8 bits, 1 on 16.
    #[must_use]
    pub const fn step(self) -> u16 {
        match self {
            Self::Coarse => 257,
            Self::Fine | Self::Split(_) => 1,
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
    /// 8 bits (one slot) or 16 bits (two slots, side by side or not).
    pub resolution: Resolution,
    /// Value when nothing sets it, 0.0..=1.0 (pan and tilt rest in the
    /// middle, a shutter rests open).
    pub home: Home,
    /// The part of the fixture it belongs to: 0 for the whole fixture,
    /// 1 and up for its cells (the pixels of a LED bar, in order along it,
    /// the heads of a multi-head). At most [`MAX_CELLS`].
    pub cell: u16,
    /// What the channel does along its course (functions, named ranges),
    /// as its GDTF file says; empty for built-in types and types saved
    /// before softlight read them.
    pub functions: Functions,
}

/// The GDTF name of a function that dims.
const DIMMER: &str = "Dimmer";

impl Channel {
    /// A channel with no functions described: a built-in type's.
    #[must_use]
    pub fn plain(attribute: Attribute, offset: u16, resolution: Resolution, home: Home, cell: u16) -> Self {
        Self { attribute, offset, resolution, home, cell, functions: Functions::default() }
    }

    /// The slot of its fine byte, on 16 bits.
    #[must_use]
    pub const fn fine_slot(&self) -> Option<u16> {
        match self.resolution {
            Resolution::Coarse => None,
            Resolution::Fine => Some(self.offset.saturating_add(1)),
            Resolution::Split(fine) => Some(fine),
        }
    }

    /// Where the light goes from out to full, on a dimmer that does
    /// something else on the rest of its course (« 0 to 189: dimmer, 190
    /// to 250: strobe », as cheap PARs often have). `None`: all along.
    #[must_use]
    pub fn dimming(&self) -> Option<Range> {
        let functions = self.functions.all();
        if self.attribute != Attribute::Dimmer || functions.len() < 2 {
            return None;
        }
        let mut dimming = functions.iter().skip_while(|f| f.attribute != DIMMER).take_while(|f| f.attribute == DIMMER).map(|f| f.range);
        let first = dimming.next()?;
        Some(dimming.fold(first, |all, next| Range::new(all.from, all.to.max(next.to))))
    }

    /// The slots it takes, coarse then fine, counted like its offset.
    pub fn slots(&self) -> impl Iterator<Item = u16> + use<> {
        std::iter::once(self.offset).chain(self.fine_slot())
    }
}

/// Most cells a mode can have: each needs at least one of the 512 slots.
pub const MAX_CELLS: u16 = 512;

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
    /// A channel belongs to a cell numbered beyond [`MAX_CELLS`].
    TooManyCells { cell: u16 },
}

impl std::fmt::Display for ModeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BeyondUniverse => write!(f, "un canal dépasse le canal 512"),
            Self::Overlap { slot } => write!(f, "deux canaux sur le canal {slot} du projecteur"),
            Self::TooManyCells { cell } => write!(f, "un canal est sur le pixel {cell} ({MAX_CELLS} au plus)"),
        }
    }
}

impl Mode {
    /// The rule every mode follows, checked the same way when a GDTF file
    /// is read, when a type is added to the show (`Command::AddType`) and
    /// when a show file is read back: every slot within the 512 of a
    /// universe, no slot used by two channels, no cell beyond
    /// [`MAX_CELLS`]. An attribute may repeat (each pixel of a bar has its
    /// red).
    pub fn check(&self) -> Result<(), ModeError> {
        if let Some(channel) = self.channels.iter().find(|c| c.cell > MAX_CELLS) {
            return Err(ModeError::TooManyCells { cell: channel.cell });
        }
        let mut used = [false; sl_dmx::DMX_SLOTS];
        for channel in &self.channels {
            for slot in channel.slots() {
                let taken = used.get_mut(usize::from(slot)).ok_or(ModeError::BeyondUniverse)?;
                if *taken {
                    return Err(ModeError::Overlap { slot: slot.saturating_add(1) });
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
        self.channels.iter().flat_map(Channel::slots).map(|slot| slot.saturating_add(1)).max().unwrap_or(0)
    }

    /// The first channel driving `attribute`, if the mode has one, in
    /// whichever cell.
    #[must_use]
    pub fn channel(&self, attribute: &Attribute) -> Option<&Channel> {
        self.channels.iter().find(|c| &c.attribute == attribute)
    }

    /// How many cells (pixels) the mode has: the highest cell number of
    /// its channels, 0 when every channel acts on the whole fixture.
    #[must_use]
    pub fn cells(&self) -> u16 {
        self.channels.iter().map(|c| c.cell).max().unwrap_or(0)
    }
}

/// A kind of fixture (one GDTF file, or a built-in type).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FixtureType {
    /// The maker's name ("Générique" for the built-in types).
    pub manufacturer: String,
    /// The fixture's model name.
    pub name: String,
    /// Its DMX modes; fixtures refer to one by its index here.
    pub modes: Vec<Mode>,
    /// Its wheels (colours, gobos…), which channel functions refer to by
    /// their place here; empty when the file has none, for built-in types
    /// and for types saved before softlight read them.
    pub wheels: Vec<Wheel>,
}

/// Builds a mode from attributes in channel order: a fine attribute takes
/// two channels. Every channel acts on the whole fixture.
#[must_use]
pub fn mode(name: &str, layout: &[(Attribute, Resolution, Home)]) -> Mode {
    pixel_mode(name, layout, &[], 0)
}

/// Builds a mode of the whole fixture's channels (`whole`, such as a
/// master dimmer), then `pixels` cells one after the other, each with the
/// channels of `pixel`, all in channel order.
#[must_use]
pub fn pixel_mode(name: &str, whole: &[(Attribute, Resolution, Home)], pixel: &[(Attribute, Resolution, Home)], pixels: u16) -> Mode {
    let mut offset: u16 = 0;
    let mut channels = Vec::with_capacity(whole.len() + pixel.len() * usize::from(pixels));
    let cells = std::iter::once((0, whole)).chain((1..=pixels).map(|cell| (cell, pixel)));
    for (cell, layout) in cells {
        for (attribute, resolution, home) in layout {
            channels.push(Channel::plain(attribute.clone(), offset, *resolution, *home, cell));
            offset = offset.saturating_add(resolution.width());
        }
    }
    Mode { name: name.to_owned(), channels }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Resolution::{Coarse, Fine};

    #[test]
    fn a_mode_must_keep_each_slot_for_one_channel_within_512() {
        let fine_pan = Channel::plain(Attribute::Pan, 0, Fine, Home::HALF, 0);
        let tilt_on_fine_byte = Channel::plain(Attribute::Tilt, 1, Coarse, Home::HALF, 0);
        let overlapping = Mode { name: "M".to_owned(), channels: vec![fine_pan.clone(), tilt_on_fine_byte] };
        assert_eq!(overlapping.check(), Err(ModeError::Overlap { slot: 2 }));
        let past_the_end = Mode { name: "M".to_owned(), channels: vec![Channel { offset: 511, ..fine_pan.clone() }] };
        assert_eq!(past_the_end.check(), Err(ModeError::BeyondUniverse));
        let pixels = mode("Pixels", &[(Attribute::Red, Coarse, Home::ZERO), (Attribute::Red, Coarse, Home::ZERO)]);
        assert_eq!(pixels.check(), Ok(()), "an attribute may repeat (pixels)");
    }

    #[test]
    fn a_fine_channel_may_sit_apart_from_its_coarse_one() {
        // Pan, Tilt, Pan fine, Tilt fine.
        let split = |attribute, offset, fine| Channel::plain(attribute, offset, Resolution::Split(fine), Home::HALF, 0);
        let head = Mode { name: "M".to_owned(), channels: vec![split(Attribute::Pan, 0, 2), split(Attribute::Tilt, 1, 3)] };
        assert_eq!((head.check(), head.footprint()), (Ok(()), 4));
        assert_eq!(head.channels[1].slots().collect::<Vec<_>>(), [1, 3]);
        let shared = Mode { name: "M".to_owned(), channels: vec![split(Attribute::Pan, 0, 1), split(Attribute::Tilt, 1, 3)] };
        assert_eq!(shared.check(), Err(ModeError::Overlap { slot: 2 }));
        let alone = Mode { name: "M".to_owned(), channels: vec![split(Attribute::Pan, 4, 4)] };
        assert_eq!(alone.check(), Err(ModeError::Overlap { slot: 5 }), "its fine byte on itself");
        let past = Mode { name: "M".to_owned(), channels: vec![split(Attribute::Pan, 0, 512)] };
        assert_eq!(past.check(), Err(ModeError::BeyondUniverse));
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
        assert!(Attribute::Other("ColorAdd_UV".to_owned()).is_intensity(), "a source of its own");
        assert!(!Attribute::Other(CMY_FLAGS[0].to_owned()).is_intensity(), "a filter");
    }

    #[test]
    fn a_footprint_never_wraps_around() {
        let m = Mode { name: "Cassé".to_owned(), channels: vec![Channel::plain(Attribute::Pan, u16::MAX - 1, Fine, Home::ZERO, 0)] };
        assert_eq!(m.footprint(), u16::MAX);
    }

    #[test]
    fn a_pixel_mode_repeats_one_cell_after_the_whole_fixture_s_channels() {
        let bar = pixel_mode("Pixels", &[(Attribute::Dimmer, Coarse, Home::ZERO)], &[(Attribute::Red, Coarse, Home::ZERO), (Attribute::Green, Coarse, Home::ZERO), (Attribute::Blue, Fine, Home::ZERO)], 8);
        assert_eq!(bar.footprint(), 1 + 8 * 4);
        assert_eq!(bar.cells(), 8);
        assert_eq!(bar.check(), Ok(()));
        let at = |cell: u16, attribute: Attribute| bar.channels.iter().find(|c| c.cell == cell && c.attribute == attribute).map(|c| c.offset);
        assert_eq!(at(0, Attribute::Dimmer), Some(0), "the whole fixture first");
        assert_eq!(at(1, Attribute::Red), Some(1), "pixel 1 next");
        assert_eq!(at(2, Attribute::Red), Some(5));
        assert_eq!(at(8, Attribute::Blue), Some(31), "pixel 8 last, its blue on 16 bits");
        assert_eq!(mode("Une couleur", &[(Attribute::Red, Coarse, Home::ZERO)]).cells(), 0, "no pixels");
    }

    #[test]
    fn a_cell_number_must_fit_a_universe() {
        let pixel = |cell: u16| Mode { name: "M".to_owned(), channels: vec![Channel::plain(Attribute::Red, 0, Coarse, Home::ZERO, cell)] };
        assert_eq!(pixel(MAX_CELLS).check(), Ok(()));
        assert_eq!(pixel(MAX_CELLS + 1).check(), Err(ModeError::TooManyCells { cell: MAX_CELLS + 1 }));
        assert!(ModeError::TooManyCells { cell: 600 }.to_string().contains("600"));
    }

    #[test]
    fn homes_are_exact_halves_and_ends() {
        assert!((Home::HALF.unit() - 0.5).abs() < 1e-4);
        assert!((Home::FULL.unit() - 1.0).abs() < f32::EPSILON);
    }
}
