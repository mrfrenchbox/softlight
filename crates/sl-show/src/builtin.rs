//! Built-in fixture types for fixtures without a GDTF file: a dimmer,
//! colour fixtures, a basic moving head, LED bars driven pixel by pixel
//! and lasers (`laser.rs`, `shownet.rs`). Real fixtures come from their GDTF files (`sl-gdtf`, the add
//! dialog's GDTF button).
//!
//! `Show::new` puts these types first in every new show, so the constants
//! below are also their indexes in a new show's type list. A show read
//! from a file keeps the types it was saved with (the add dialog offers
//! the ones it lacks: `apps/softlight/src/add_fixtures.rs`).

use crate::fixture_type::{Attribute as A, FixtureType, Home, Resolution, Resolution::Coarse, Resolution::Fine, mode, pixel_mode};

/// Indexes of the built-in types in `types()`. "Gradateur": a dimmer, on
/// one channel or on two (16 bits).
pub const DIMMER: usize = 0;
/// "LED RGB": three colour channels.
pub const RGB: usize = 1;
/// "LED RGBW": four colours, or a dimmer and four colours.
pub const RGBW: usize = 2;
/// "Lyre basique": a basic moving head, pan and tilt on 16 bits.
pub const MOVING_HEAD: usize = 3;
/// "Barre LED RGB 8 pixels": a LED bar of 8 RGB pixels (see `led_bar`).
pub const LED_BAR_RGB_8: usize = 4;
/// "Barre LED RGB 16 pixels".
pub const LED_BAR_RGB_16: usize = 5;
/// "Barre LED RGB 32 pixels".
pub const LED_BAR_RGB_32: usize = 6;
/// "Barre LED RGBW 8 pixels": red, green, blue and white per pixel.
pub const LED_BAR_RGBW_8: usize = 7;
/// "Barre LED RGBW 16 pixels".
pub const LED_BAR_RGBW_16: usize = 8;
/// "Barre LED RGBW 32 pixels".
pub const LED_BAR_RGBW_32: usize = 9;

/// "Laser DMX générique": party lasers, one mode per table of channels.
pub const LASER: usize = 10;
/// "Laser ShowNET": the lasers with Laserworld's ShowNET mainboard.
pub const SHOWNET: usize = 11;

/// « Laser DMX générique ».
mod laser;
/// « Laser ShowNET ».
mod shownet;

/// The pixel counts of the built-in LED bars, in the order of the
/// constants above (RGB bars, then RGBW bars).
const BAR_PIXELS: [u16; 3] = [8, 16, 32];

/// The manufacturer of every built-in type but « Laser ShowNET ».
const GENERIC: &str = "Générique";

/// The built-in types, in the order of the constants above.
#[must_use]
pub fn types() -> Vec<FixtureType> {
    let generic = |name: &str, modes| FixtureType { manufacturer: GENERIC.to_owned(), name: name.to_owned(), modes, wheels: Vec::new() };
    let mut types = vec![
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
    ];
    for white in [false, true] {
        types.extend(BAR_PIXELS.map(|pixels| led_bar(pixels, white)));
    }
    types.push(laser::generic());
    types.push(shownet::shownet());
    types
}

/// A LED bar of `pixels` pixels, RGB or RGBW (`white`), in four modes:
/// each pixel its own colour, the same behind a master dimmer, and the
/// whole bar in one colour, with or without its dimmer (as most bars
/// offer). Behind a dimmer, the colours rest at full, as on « LED RGBW ».
fn led_bar(pixels: u16, white: bool) -> FixtureType {
    let colours = |home: Home| {
        let mut layout: Vec<(A, Resolution, Home)> = vec![(A::Red, Coarse, home), (A::Green, Coarse, home), (A::Blue, Coarse, home)];
        if white {
            layout.push((A::White, Coarse, home));
        }
        layout
    };
    let dimmer = (A::Dimmer, Coarse, Home::ZERO);
    let dimmed: Vec<(A, Resolution, Home)> = std::iter::once(dimmer.clone()).chain(colours(Home::FULL)).collect();
    let modes = vec![
        pixel_mode("Pixels", &[], &colours(Home::ZERO), pixels),
        pixel_mode("Gradateur + pixels", &[dimmer], &colours(Home::FULL), pixels),
        mode("Une couleur", &colours(Home::ZERO)),
        mode("Gradateur + une couleur", &dimmed),
    ];
    let name = format!("Barre LED {} {pixels} pixels", if white { "RGBW" } else { "RGB" });
    FixtureType { manufacturer: GENERIC.to_owned(), name, modes, wheels: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn led_bars_come_in_8_16_and_32_pixels_rgb_and_rgbw() {
        let t = types();
        let bars = [(LED_BAR_RGB_8, 8, 3), (LED_BAR_RGB_16, 16, 3), (LED_BAR_RGB_32, 32, 3), (LED_BAR_RGBW_8, 8, 4), (LED_BAR_RGBW_16, 16, 4), (LED_BAR_RGBW_32, 32, 4)];
        for (index, pixels, colours) in bars {
            let bar = &t[index];
            assert_eq!(bar.name, format!("Barre LED {} {pixels} pixels", if colours == 3 { "RGB" } else { "RGBW" }));
            let names: Vec<&str> = bar.modes.iter().map(|m| m.name.as_str()).collect();
            assert_eq!(names, ["Pixels", "Gradateur + pixels", "Une couleur", "Gradateur + une couleur"]);
            let [pixel, dimmed, whole, whole_dimmed] = [0, 1, 2, 3].map(|m| &bar.modes[m]);
            assert_eq!((pixel.footprint(), pixel.cells()), (pixels * colours, pixels), "{}", bar.name);
            assert_eq!((dimmed.footprint(), dimmed.cells()), (pixels * colours + 1, pixels));
            assert_eq!(dimmed.channels[0].attribute, A::Dimmer, "the master dimmer first");
            assert_eq!(dimmed.channels[0].cell, 0);
            assert_eq!((whole.footprint(), whole.cells()), (colours, 0));
            assert_eq!((whole_dimmed.footprint(), whole_dimmed.cells()), (colours + 1, 0));
            assert!(bar.modes.iter().all(|m| m.check().is_ok()));
        }
    }

    #[test]
    fn built_in_types_have_the_expected_footprints() {
        let t = types();
        assert_eq!(t[DIMMER].modes[0].footprint(), 1);
        assert_eq!(t[DIMMER].modes[1].footprint(), 2);
        assert_eq!(t[RGB].modes[0].footprint(), 3);
        assert_eq!(t[RGBW].modes[1].footprint(), 5);
        assert_eq!(t[MOVING_HEAD].modes[0].footprint(), 11);
        assert_eq!(t[LASER].name, "Laser DMX générique");
        assert_eq!((t[SHOWNET].name.as_str(), t.len()), ("Laser ShowNET", SHOWNET + 1));
    }
}
