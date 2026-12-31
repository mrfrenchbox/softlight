//! What a channel can be for, in the words of a fixture's manual, with its
//! GDTF name behind: the lists of the fixture editor, and how a channel is
//! named to the user.
//!
//! Plain data, read by the application on the window's thread.

use sl_gdtf::attributes;
use sl_show::Attribute;
use sl_show::functions::Unit;

use crate::course::UNUSED;

/// A family of channels, and in it each GDTF name with its French one.
pub type Family = (&'static str, &'static [(&'static str, &'static str)]);

/// The channels offered, by family.
pub const FAMILIES: [Family; 8] = [
    ("Lumière", &[("Dimmer", "Intensité"), ("Shutter1", "Obturateur et strobe"), ("Shutter1Strobe", "Strobe seul")]),
    ("Position", &[("Pan", "Pan"), ("Tilt", "Tilt"), ("PositionMSpeed", "Vitesse pan et tilt")]),
    (
        "Couleur",
        &[
            ("ColorAdd_R", "Rouge"),
            ("ColorAdd_G", "Vert"),
            ("ColorAdd_B", "Bleu"),
            ("ColorAdd_W", "Blanc"),
            ("ColorAdd_WW", "Blanc chaud"),
            ("ColorAdd_CW", "Blanc froid"),
            ("ColorAdd_A", "Ambre"),
            ("ColorAdd_UV", "UV"),
            ("ColorAdd_GY", "Citron vert"),
            ("ColorSub_C", "Cyan (filtre)"),
            ("ColorSub_M", "Magenta (filtre)"),
            ("ColorSub_Y", "Jaune (filtre)"),
            ("CTO", "Température de couleur"),
            ("Color1", "Roue de couleurs"),
            ("Color2", "Seconde roue de couleurs"),
            ("ColorMacro1", "Couleurs toutes faites"),
        ],
    ),
    ("Gobos", &[("Gobo1", "Roue de gobos"), ("Gobo1Pos", "Rotation du gobo"), ("Gobo2", "Seconde roue de gobos"), ("Gobo2Pos", "Rotation du second gobo"), ("AnimationWheel1", "Roue d'animation"), ("AnimationWheel1Pos", "Rotation de la roue d'animation")]),
    ("Faisceau", &[("Zoom", "Zoom"), ("Focus1", "Netteté"), ("Iris", "Iris"), ("Frost1", "Frost (diffusion)"), ("Prism1", "Prisme"), ("Prism1Pos", "Rotation du prisme"), ("Prism2", "Second prisme")]),
    ("Couteaux", &[("Blade1A", "Couteau 1, côté A"), ("Blade1B", "Couteau 1, côté B"), ("Blade2A", "Couteau 2, côté A"), ("Blade2B", "Couteau 2, côté B"), ("Blade3A", "Couteau 3, côté A"), ("Blade3B", "Couteau 3, côté B"), ("Blade4A", "Couteau 4, côté A"), ("Blade4B", "Couteau 4, côté B"), ("ShaperRot", "Rotation des couteaux")]),
    ("Programmes", &[("Effects1", "Programme automatique"), ("Effects1Rate", "Vitesse des programmes"), ("Effects2", "Second programme"), ("SoundSensitivity", "Sensibilité du micro")]),
    ("Divers", &[("Control1", "Réglages et reset"), ("Control2", "Autres réglages"), ("Fan1", "Ventilation"), ("Fog1", "Fumée"), (UNUSED, "Inutilisé (laissé à 0)")]),
];

/// The French name of a GDTF one; itself when the lists do not have it.
#[must_use]
pub fn french(gdtf: &str) -> &str {
    FAMILIES.iter().flat_map(|(_, names)| names.iter()).find(|(name, _)| *name == gdtf).map_or(gdtf, |(_, french)| french)
}

/// What a channel is for, in French.
#[must_use]
pub fn of(attribute: &Attribute) -> &str {
    french(attributes::name(attribute))
}

/// One thing a range of a channel can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Doing {
    /// In the user's words; also the range's first name, by which
    /// softlight tells an open shutter from a closed one.
    pub french: &'static str,
    /// Its GDTF name.
    pub gdtf: &'static str,
    /// What its speeds or places are measured in.
    pub unit: Unit,
}

const fn doing(french: &'static str, gdtf: &'static str, unit: Unit) -> Doing {
    Doing { french, gdtf, unit }
}

const SHUTTER: &[Doing] = &[
    doing("Fermé", "Shutter1", Unit::None),
    doing("Ouvert", "Shutter1", Unit::None),
    doing("Strobe", "Shutter1Strobe", Unit::Frequency),
    doing("Strobe aléatoire", "Shutter1StrobeRandom", Unit::Frequency),
    doing("Pulsation", "Shutter1StrobePulse", Unit::Frequency),
];
const DIMMER: &[Doing] = &[doing("Intensité", "Dimmer", Unit::Percent), doing("Strobe", "Shutter1Strobe", Unit::Frequency), doing("Ouvert", "Shutter1", Unit::None), doing("Fermé", "Shutter1", Unit::None)];
const COLORS: &[Doing] = &[doing("Couleurs", "Color1", Unit::None), doing("Position libre", "Color1WheelIndex", Unit::Angle), doing("Roue qui tourne", "Color1WheelSpin", Unit::AngularSpeed), doing("Couleurs au hasard", "Color1WheelRandom", Unit::None)];
const GOBOS: &[Doing] = &[doing("Gobos", "Gobo1", Unit::None), doing("Gobos qui tremblent", "Gobo1SelectShake", Unit::Frequency), doing("Roue qui tourne", "Gobo1WheelSpin", Unit::AngularSpeed), doing("Gobos au hasard", "Gobo1WheelRandom", Unit::None)];
const GOBO_TURN: &[Doing] = &[doing("Position", "Gobo1Pos", Unit::Angle), doing("Tourne à gauche", "Gobo1PosRotate", Unit::None), doing("Arrêt", "Gobo1PosRotate", Unit::None), doing("Tourne à droite", "Gobo1PosRotate", Unit::None)];
const PRISM: &[Doing] = &[doing("Sans prisme", "Prism1", Unit::None), doing("Prisme", "Prism1", Unit::None), doing("Prisme qui tourne", "Prism1PosRotate", Unit::AngularSpeed)];
const PRISM_TURN: &[Doing] = &[doing("Position", "Prism1Pos", Unit::Angle), doing("Tourne à gauche", "Prism1PosRotate", Unit::None), doing("Arrêt", "Prism1PosRotate", Unit::None), doing("Tourne à droite", "Prism1PosRotate", Unit::None)];
const PAN: &[Doing] = &[doing("Pan", "Pan", Unit::Angle), doing("Tourne sans fin", "PanRotate", Unit::AngularSpeed)];
const TILT: &[Doing] = &[doing("Tilt", "Tilt", Unit::Angle), doing("Tourne sans fin", "TiltRotate", Unit::AngularSpeed)];

/// What the ranges of a channel for `attribute` can do. Empty for the
/// others: their ranges do what the channel is for, or nothing.
#[must_use]
pub fn doings(attribute: &Attribute) -> &'static [Doing] {
    match attribute {
        Attribute::Shutter => SHUTTER,
        Attribute::Dimmer => DIMMER,
        Attribute::ColorWheel => COLORS,
        Attribute::Gobo1 => GOBOS,
        Attribute::Gobo1Rotation => GOBO_TURN,
        Attribute::Prism => PRISM,
        Attribute::PrismRotation => PRISM_TURN,
        Attribute::Pan => PAN,
        Attribute::Tilt => TILT,
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_channel_offered_has_a_name_of_its_own() {
        let all: Vec<_> = FAMILIES.iter().flat_map(|(_, names)| names.iter()).collect();
        for (i, (gdtf, french)) in all.iter().enumerate() {
            assert!(all.iter().skip(i + 1).all(|(g, f)| g != gdtf && f != french), "{gdtf}, {french}");
            assert!(gdtf.is_ascii() && !gdtf.contains(' '), "{gdtf}");
        }
        assert_eq!((of(&Attribute::Red), of(&Attribute::Other("Blade9Z".to_owned()))), ("Rouge", "Blade9Z"));
    }

    #[test]
    fn a_range_does_something_its_channel_can_do() {
        for (attribute, first) in [(Attribute::Shutter, "Fermé"), (Attribute::Dimmer, "Intensité"), (Attribute::Gobo1Rotation, "Position")] {
            assert_eq!(doings(&attribute)[0].french, first);
            assert!(doings(&attribute).iter().any(|d| attributes::attribute(d.gdtf) == attribute));
        }
        assert!(doings(&Attribute::Red).is_empty());
    }
}
