//! The canvas attributes (`Attribute`, and `AttrSet` for what a fixture
//! has), grouped by feature families as on a lighting console, and the
//! three typical profiles (spot, wash, bar). A fixture added to the patch
//! keeps the profile its real mode suggests (`real_types::fallback_profile`);
//! a fixture with no readable type (the demo, a fixture « hors patch ») is
//! shown with it. A patched fixture's real type (built in or from a GDTF
//! file) lives in the patch: `real_types.rs` mirrors it for the screen,
//! and the inspector, the plan and the timeline offer what it has, while
//! `patch_bridge` sends each attribute to the real type's channel. Also
//! the shape effects that can run on any attribute, computed every frame
//! by `Show::update`.

use std::f32::consts::TAU;

/// One controllable attribute (names follow GDTF families).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Attribute {
    /// The intensity, stored as `Setting::FixtureIntensity`.
    Dimmer,
    /// Shutter flashes. Not sent to the patch yet (`patch_bridge.rs`).
    Strobe,
    /// Horizontal turn of a moving head.
    Pan,
    /// Vertical turn of a moving head.
    Tilt,
    /// How fast pan and tilt move.
    PanTiltSpeed,
    /// Position of the colour wheel.
    ColorWheel,
    /// Colour temperature correction, toward orange.
    Cto,
    /// Pattern of the first gobo wheel.
    Gobo1,
    /// Turning of the first wheel's gobo.
    Gobo1Rotation,
    /// Pattern of the second gobo wheel.
    Gobo2,
    /// Prism in the beam, splitting it.
    Prism,
    /// Turning of the prism.
    PrismRotation,
    /// Beam diameter, closing down (1: fully open).
    Iris,
    /// Diffusion filter, softening the beam.
    Frost,
    /// Beam angle.
    Zoom,
    /// Sharpness of the beam and gobo edges.
    Focus,
    /// The first of a patched type's other channels (automatic shows,
    /// programmes, a second wheel…): what it is depends on the type
    /// (`RealType::extras`), in channel order.
    Extra1,
    /// The second other channel.
    Extra2,
    /// The third.
    Extra3,
    /// The fourth.
    Extra4,
    /// The fifth.
    Extra5,
    /// The sixth.
    Extra6,
    /// The seventh.
    Extra7,
    /// The eighth (more are listed in « Autres canaux », read only).
    Extra8,
}

/// Feature families, in console order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Dimmer and strobe.
    Dimmer,
    /// Pan, tilt and their speed.
    Position,
    /// Colour wheel and CTO.
    Color,
    /// Gobo wheels and their rotation.
    Gobo,
    /// Prism, iris and frost.
    Beam,
    /// Zoom and focus.
    Focus,
    /// A type's other channels (« Autres »).
    Other,
}

impl Family {
    /// Every family, in the inspector's order.
    pub const ALL: [Self; 7] = [Self::Dimmer, Self::Position, Self::Color, Self::Gobo, Self::Beam, Self::Focus, Self::Other];

    /// The family's heading in the inspector.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dimmer => "Dimmer",
            Self::Position => "Position",
            Self::Color => "Couleur",
            Self::Gobo => "Gobo",
            Self::Beam => "Faisceau",
            Self::Focus => "Focus",
            Self::Other => "Autres",
        }
    }
}

impl Attribute {
    /// Every attribute, in the inspector's order (family by family); also
    /// the order of `AttrSet`'s bits.
    pub const ALL: [Self; 24] = [
        Self::Dimmer,
        Self::Strobe,
        Self::Pan,
        Self::Tilt,
        Self::PanTiltSpeed,
        Self::ColorWheel,
        Self::Cto,
        Self::Gobo1,
        Self::Gobo1Rotation,
        Self::Gobo2,
        Self::Prism,
        Self::PrismRotation,
        Self::Iris,
        Self::Frost,
        Self::Zoom,
        Self::Focus,
        Self::Extra1,
        Self::Extra2,
        Self::Extra3,
        Self::Extra4,
        Self::Extra5,
        Self::Extra6,
        Self::Extra7,
        Self::Extra8,
    ];

    /// The other channels' attributes, in order.
    pub const EXTRAS: [Self; 8] = [Self::Extra1, Self::Extra2, Self::Extra3, Self::Extra4, Self::Extra5, Self::Extra6, Self::Extra7, Self::Extra8];

    /// Which other channel it is (0 for `Extra1`), if it is one.
    #[must_use]
    pub fn extra_index(self) -> Option<usize> {
        Self::EXTRAS.iter().position(|e| *e == self)
    }

    /// Its place in `ALL` (0..24).
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The family the inspector lists it under.
    #[must_use]
    pub const fn family(self) -> Family {
        match self {
            Self::Dimmer | Self::Strobe => Family::Dimmer,
            Self::Pan | Self::Tilt | Self::PanTiltSpeed => Family::Position,
            Self::ColorWheel | Self::Cto => Family::Color,
            Self::Gobo1 | Self::Gobo1Rotation | Self::Gobo2 => Family::Gobo,
            Self::Prism | Self::PrismRotation | Self::Iris | Self::Frost => Family::Beam,
            Self::Zoom | Self::Focus => Family::Focus,
            Self::Extra1 | Self::Extra2 | Self::Extra3 | Self::Extra4 | Self::Extra5 | Self::Extra6 | Self::Extra7 | Self::Extra8 => Family::Other,
        }
    }

    /// The name the inspector and the timeline lanes show.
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
            Self::Extra1 => "Canal libre 1",
            Self::Extra2 => "Canal libre 2",
            Self::Extra3 => "Canal libre 3",
            Self::Extra4 => "Canal libre 4",
            Self::Extra5 => "Canal libre 5",
            Self::Extra6 => "Canal libre 6",
            Self::Extra7 => "Canal libre 7",
            Self::Extra8 => "Canal libre 8",
        }
    }

    /// The canvas' value when nothing sets it (0..1), for fixtures « hors
    /// patch » and attributes a real type lacks; a patched fixture rests at
    /// its channel's home instead (`Show::attr_default`). « Vitesse P/T »
    /// rests at 0, its fastest on almost every moving head: the same
    /// convention as the motors' limits (`motion::limits::Limits::PRUDENT`).
    #[must_use]
    pub const fn default_value(self) -> f32 {
        match self {
            Self::Pan | Self::Tilt | Self::Gobo1Rotation | Self::PrismRotation => 0.5,
            Self::Iris => 1.0,
            Self::Zoom => 0.4,
            Self::Focus => 0.5,
            _ => 0.0,
        }
    }
}

/// A set of canvas attributes: what a fixture has (its real type's, or
/// its profile's). Copy and tiny, so the inspector and the plan can ask it
/// every frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct AttrSet(u32);

impl AttrSet {
    /// No attribute.
    pub const EMPTY: Self = Self(0);

    /// The set holding exactly `attributes`.
    #[must_use]
    pub fn of(attributes: &[Attribute]) -> Self {
        attributes.iter().fold(Self::EMPTY, |set, a| set.with(*a))
    }

    /// The same set, plus `attribute`.
    #[must_use]
    pub const fn with(self, attribute: Attribute) -> Self {
        Self(self.0 | 1 << attribute.index())
    }

    /// The same set, without `attribute`.
    #[must_use]
    pub const fn without(self, attribute: Attribute) -> Self {
        Self(self.0 & !(1 << attribute.index()))
    }

    /// Whether it holds `attribute`.
    #[must_use]
    pub const fn has(self, attribute: Attribute) -> bool {
        self.0 & (1 << attribute.index()) != 0
    }

    /// Its attributes, in the inspector's order (`Attribute::ALL`).
    pub fn iter(self) -> impl Iterator<Item = Attribute> {
        Attribute::ALL.into_iter().filter(move |a| self.has(*a))
    }
}

/// A fixture type and the attributes it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    /// Shown in the inspector; also what a show file saves, so this text
    /// never changes (`profile_by_name`): an unknown text becomes the spot,
    /// with a warning when the show opens.
    pub name: &'static str,
    /// Short name for the screen (« Spot hybride »); never saved.
    pub label: &'static str,
    /// The list heading and filter chip of fixtures that have no readable
    /// type in the patch (« Spot (hors patch) »); never saved.
    pub unpatched: &'static str,
    /// The only attributes the inspector offers for it.
    pub attributes: &'static [Attribute],
    /// Colour system shown in the colour family.
    pub color: &'static str,
}

impl Profile {
    /// Whether it has `attribute`: the inspector and the plan only show
    /// those it has.
    #[must_use]
    pub fn has(&self, attribute: Attribute) -> bool {
        self.attributes.contains(&attribute)
    }

    /// Its attributes as a set.
    #[must_use]
    pub fn set(&self) -> AttrSet {
        AttrSet::of(self.attributes)
    }
}

use Attribute as A;

/// A hybrid spot (type Robe MegaPointe): everything.
pub const SPOT: Profile = Profile {
    name: "Spot hybride · 39 canaux (type Robe MegaPointe)",
    label: "Spot hybride",
    unpatched: "Spot (hors patch)",
    attributes: &[A::Dimmer, A::Strobe, A::Pan, A::Tilt, A::PanTiltSpeed, A::ColorWheel, A::Cto, A::Gobo1, A::Gobo1Rotation, A::Gobo2, A::Prism, A::PrismRotation, A::Iris, A::Frost, A::Zoom, A::Focus],
    color: "CMY + roue de couleurs",
};

/// A moving LED wash (type Martin MAC Aura): no gobo, no prism.
pub const WASH: Profile = Profile {
    name: "Wash LED motorisé · 19 canaux (type Martin MAC Aura)",
    label: "Wash LED",
    unpatched: "Wash (hors patch)",
    attributes: &[A::Dimmer, A::Strobe, A::Pan, A::Tilt, A::PanTiltSpeed, A::Cto, A::Zoom],
    color: "RGBW",
};

/// A pixel LED bar: dimmer, strobe and colour per pixel.
pub const BAR: Profile = Profile {
    name: "Barre LED · 10 pixels RGB · 32 canaux",
    label: "Barre LED",
    unpatched: "Barre (hors patch)",
    attributes: &[A::Dimmer, A::Strobe],
    color: "RGB par pixel",
};

/// The profiles above, as saved in a show file: by name, the full text,
/// which never changes. Each canvas fixture keeps its own: the fallback
/// for fixtures without a readable type in the patch. An unknown name
/// comes back as the spot, which has every attribute (`document::from_text`
/// warns about it, through `known`).
pub mod profile_by_name {
    use super::{BAR, Profile, SPOT, WASH};

    /// Writes the profile's name.
    pub fn serialize<S: serde::Serializer>(profile: &Profile, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(profile.name)
    }

    /// The profile of that name, or the spot for a name it does not know.
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Profile, D::Error> {
        let name: String = serde::Deserialize::deserialize(deserializer)?;
        Ok(known(&name).unwrap_or(SPOT))
    }

    /// The profile saved under that name, if softlight knows it.
    #[must_use]
    pub fn known(name: &str) -> Option<Profile> {
        [SPOT, WASH, BAR].into_iter().find(|p| p.name == name)
    }
}

/// Shape of an attribute effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Wave {
    /// A smooth swing.
    Sine,
    /// Rises steadily, then jumps back.
    Ramp,
    /// High for half a cycle, low for the other half.
    Square,
    /// A new random level at each cycle.
    Random,
    /// A smooth swing twice per cycle: with a plain sine on the other
    /// axis, a figure eight (the Palettes panel's movements).
    Double,
    /// Glides softly from one random level to the next, one per cycle
    /// (« aléatoire doux » of the Palettes panel's movements).
    Drift,
    /// The drift upside down: the mirror of `Drift` (« Symétrique »).
    DriftInverted,
}

impl Wave {
    /// Every shape, in the order the effect editor offers them.
    pub const ALL: [Self; 4] = [Self::Sine, Self::Ramp, Self::Square, Self::Random];

    /// The name the effect editor shows.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sine => "Sinus",
            Self::Ramp => "Rampe",
            Self::Square => "Créneau",
            Self::Random => "Aléatoire",
            Self::Double => "Sinus double",
            Self::Drift => "Aléatoire doux",
            Self::DriftInverted => "Aléatoire doux inversé",
        }
    }

    /// Value of the wave (-1..1) at a phase in cycles. f64: a show that has
    /// run for days still places each cycle exactly (the fraction is taken
    /// before narrowing).
    #[must_use]
    pub fn at(self, cycles: f64) -> f32 {
        #[allow(clippy::cast_possible_truncation)] // a fraction of a cycle, 0..1
        let f = cycles.rem_euclid(1.0) as f32;
        match self {
            Self::Sine => (f * TAU).sin(),
            Self::Ramp => f * 2.0 - 1.0,
            Self::Square => if f < 0.5 { 1.0 } else { -1.0 },
            Self::Random => random_level(cycles.floor()),
            Self::Double => (f * 2.0 * TAU).sin(),
            Self::Drift => {
                let (from, to) = (random_level(cycles.floor()), random_level(cycles.floor() + 1.0));
                let eased = (1.0 - (f * std::f32::consts::PI).cos()) * 0.5;
                from + (to - from) * eased
            }
            Self::DriftInverted => -Self::Drift.at(cycles),
        }
    }
}

/// The random wave's level (-1..1) for the cycle starting at `step`.
fn random_level(step: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation)] // a step counter
    let step = step as i64;
    let hashed = (step.wrapping_mul(2_654_435_761) >> 7) & 0xFF;
    #[allow(clippy::cast_precision_loss)] // 0..=255
    let v = hashed as f32 / 127.5 - 1.0;
    v
}

/// An effect running on one attribute of one fixture.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AttributeEffect {
    /// The shape of one cycle.
    pub wave: Wave,
    /// Length of one cycle, in bars.
    pub bars: f32,
    /// Amplitude around the base value (0..1).
    pub size: f32,
    /// Offset of this fixture in the cycle (0..1), set from its place in the group.
    pub phase: f32,
    /// « Adapter à la lyre »: on pan and tilt, the cycle is lengthened to
    /// what the fixture's motor can follow (`motion::fit`). On by default,
    /// also for effects saved before it existed; written only when off.
    #[serde(default = "crate::motion::adapt_by_default", skip_serializing_if = "crate::motion::is_adapting")]
    pub adapt: bool,
}

impl AttributeEffect {
    /// The attribute's value after the effect, from its base value, at
    /// `beats` on the show's beat clock (`Show::beat_clock`).
    #[must_use]
    pub fn apply(&self, base: f32, beats: f64) -> f32 {
        let cycles = beats / f64::from(self.bars.max(0.0625) * 4.0) + f64::from(self.phase);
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
    fn every_attribute_has_its_own_bit_in_inspector_order() {
        for (i, a) in Attribute::ALL.into_iter().enumerate() {
            assert_eq!(a.index(), i, "{a:?}");
        }
        let set = AttrSet::of(&[Attribute::Zoom, Attribute::Pan]);
        assert!(set.has(Attribute::Pan) && set.has(Attribute::Zoom) && !set.has(Attribute::Tilt));
        assert_eq!(set.iter().collect::<Vec<_>>(), vec![Attribute::Pan, Attribute::Zoom], "family order");
        assert_eq!(WASH.set().iter().count(), WASH.attributes.len());
    }

    #[test]
    fn profile_names_never_change() {
        // Show files store these texts: changing one would turn every saved
        // fixture of that profile into a spot, without a warning.
        assert_eq!(SPOT.name, "Spot hybride · 39 canaux (type Robe MegaPointe)");
        assert_eq!(WASH.name, "Wash LED motorisé · 19 canaux (type Martin MAC Aura)");
        assert_eq!(BAR.name, "Barre LED · 10 pixels RGB · 32 canaux");
        assert_eq!([SPOT.label, WASH.label, BAR.label], ["Spot hybride", "Wash LED", "Barre LED"]);
    }

    #[test]
    fn waves_stay_within_range() {
        for wave in Wave::ALL {
            for i in 0..100 {
                let v = wave.at(f64::from(i) * 0.037);
                assert!((-1.0..=1.0).contains(&v), "{wave:?} gave {v}");
            }
        }
    }

    #[test]
    fn an_effect_stays_exact_after_days_of_running() {
        let fx = AttributeEffect { wave: Wave::Ramp, bars: 1.0, size: 1.0, phase: 0.0, adapt: true };
        // A week at 128 BPM, plus one beat: a quarter into a 4-beat cycle.
        let week = 128.0 * 60.0 * 24.0 * 7.0;
        let early = fx.apply(0.5, 1.0);
        let late = fx.apply(0.5, week + 1.0);
        assert!((early - late).abs() < 1e-4, "{early} then {late}");
    }

    #[test]
    fn the_double_sine_swings_twice_per_cycle() {
        for i in 0..20 {
            let at = f64::from(i) * 0.05;
            assert!((Wave::Double.at(at) - Wave::Sine.at(at * 2.0)).abs() < 1e-5);
        }
    }

    #[test]
    fn the_drift_glides_between_random_levels_without_jumping() {
        // On each whole cycle it is on the random wave's level…
        for step in 0..8 {
            let at = f64::from(step);
            assert!((Wave::Drift.at(at) - Wave::Random.at(at)).abs() < 1e-5, "step {step}");
        }
        // …and between two, it never jumps.
        let mut before = Wave::Drift.at(0.0);
        for i in 1..=800 {
            let now = Wave::Drift.at(f64::from(i) * 0.01);
            assert!((now - before).abs() < 0.05, "a jump at {i}: {before} then {now}");
            before = now;
        }
    }

    #[test]
    fn effects_are_offset_by_phase_along_a_group() {
        let a = AttributeEffect { wave: Wave::Sine, bars: 1.0, size: 1.0, phase: 0.0, adapt: true };
        let b = AttributeEffect { phase: 0.25, ..a };
        assert!((a.apply(0.5, 0.0) - 0.5).abs() < 1e-5);
        assert!((b.apply(0.5, 0.0) - 1.0).abs() < 1e-5);
    }
}
