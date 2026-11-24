//! Built-in fixture types for fixtures without a GDTF file: a dimmer,
//! colour fixtures and a basic moving head. Real fixtures come from their
//! GDTF files (`sl-gdtf`, the add dialog's GDTF button).
//!
//! `Show::new` puts these types first in every new show, so the constants
//! below are also their indexes in a new show's type list. A show read
//! from a file keeps the types it was saved with.

use crate::fixture_type::{Attribute as A, FixtureType, Home, Resolution::Coarse, Resolution::Fine, mode};

/// Indexes of the built-in types in `types()`. "Gradateur": a dimmer, on
/// one channel or on two (16 bits).
pub const DIMMER: usize = 0;
/// "LED RGB": three colour channels.
pub const RGB: usize = 1;
/// "LED RGBW": four colours, or a dimmer and four colours.
pub const RGBW: usize = 2;
/// "Lyre basique": a basic moving head, pan and tilt on 16 bits.
pub const MOVING_HEAD: usize = 3;

/// The built-in types, in the order of the constants above.
#[must_use]
pub fn types() -> Vec<FixtureType> {
    let generic = |name: &str, modes| FixtureType { manufacturer: "Générique".to_owned(), name: name.to_owned(), modes };
    vec![
        generic("Gradateur", vec![mode("1 canal", &[(A::Dimmer, Coarse, Home::ZERO)]), mode("16 bits", &[(A::Dimmer, Fine, Home::ZERO)])]),
        generic("LED RGB", vec![mode("3 canaux", &[(A::Red, Coarse, Home::ZERO), (A::Green, Coarse, Home::ZERO), (A::Blue, Coarse, Home::ZERO)])]),
        generic(
            "LED RGBW",
            vec![
                mode("4 canaux", &[(A::Red, Coarse, Home::ZERO), (A::Green, Coarse, Home::ZERO), (A::Blue, Coarse, Home::ZERO), (A::White, Coarse, Home::ZERO)]),
                mode(
                    "5 canaux (gradateur)",
                    &[(A::Dimmer, Coarse, Home::ZERO), (A::Red, Coarse, Home::FULL), (A::Green, Coarse, Home::FULL), (A::Blue, Coarse, Home::FULL), (A::White, Coarse, Home::FULL)],
                ),
            ],
        ),
        generic(
            "Lyre basique",
            vec![mode(
                "Standard",
                &[
                    (A::Pan, Fine, Home::HALF),
                    (A::Tilt, Fine, Home::HALF),
                    (A::PanTiltSpeed, Coarse, Home::ZERO),
                    (A::Dimmer, Coarse, Home::ZERO),
                    (A::Shutter, Coarse, Home::FULL),
                    (A::ColorWheel, Coarse, Home::ZERO),
                    (A::Gobo1, Coarse, Home::ZERO),
                    (A::Zoom, Coarse, Home::HALF),
                    (A::Focus, Coarse, Home::HALF),
                ],
            )],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_types_have_the_expected_footprints() {
        let t = types();
        assert_eq!(t[DIMMER].modes[0].footprint(), 1);
        assert_eq!(t[DIMMER].modes[1].footprint(), 2);
        assert_eq!(t[RGB].modes[0].footprint(), 3);
        assert_eq!(t[RGBW].modes[1].footprint(), 5);
        assert_eq!(t[MOVING_HEAD].modes[0].footprint(), 11);
    }
}
