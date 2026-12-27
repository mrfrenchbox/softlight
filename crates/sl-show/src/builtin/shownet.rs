//! « Laser ShowNET »: the lasers with Laserworld's ShowNET mainboard
//! (Laserworld, tarm, RTI), by DMX or Art-Net, in its two modes. Both
//! follow the maker's charts « ShowNET Laser Mainboard - DMX Chart »,
//! firmware 2021010602: DJ Mode (19 channels, how the board is delivered)
//! and Professional Mode (34 channels), chosen in the ShowNET Admin Tool.
//!
//! Unlike the lasers of `laser.rs`, there is no shutter: the first channel
//! is an intensity, dark at 0.
//!
//! Left at 0 (`UNKNOWN`, never set by anything), what they do being named
//! in the add dialog's table:
//! - the operation mode of the DJ mode: above 19 the laser moves, shows
//!   off or follows the sound by itself, and softlight would no longer
//!   have a hand on where it aims;
//! - the channels of the Professional mode that open its setup layer, save
//!   its settings or erase them, and those only that layer reads;
//! - the scan speed, which the maker advises to leave alone (too fast, it
//!   wears the scanners), the safety zone and the white balance: settings
//!   of the laser and of the place, not of a scene.

use super::laser::{STEP, UNKNOWN, other, part};
use crate::fixture_type::{Attribute as A, Channel, FixtureType, Home, Mode, Resolution, Resolution::Coarse, Resolution::Fine};
use crate::functions::{Function, Functions};

/// The type, with its two modes.
pub(super) fn shownet() -> FixtureType {
    FixtureType { manufacturer: "Laserworld".to_owned(), name: "Laser ShowNET".to_owned(), modes: vec![dj(), professional()], wheels: Vec::new() }
}

/// DJ Mode. Its positions are centred at 0, its size is full at 0.
fn dj() -> Mode {
    chart(
        "DJ",
        vec![
            (A::Dimmer, Coarse, Home::ZERO, Vec::new()),
            (A::Gobo1, Coarse, Home::ZERO, Vec::new()),
            (other("Vitesse du motif"), Coarse, Home::ZERO, vec![part("Normale", (0, 15)), part("De l'arrêt à rapide", (16, 255))]),
            (A::Zoom, Coarse, Home::ZERO, vec![part("De grand à petit", (0, 127)), part("Largeur seule", (128, 191)), part("Hauteur seule", (192, 255))]),
            (other("Taille automatique"), Coarse, Home::ZERO, vec![part("Arrêt", (0, 63)), part("Largeur et hauteur", (64, 127)), part("Largeur", (128, 191)), part("Hauteur", (192, 255))]),
            (A::Gobo1Rotation, Coarse, Home::ZERO, vec![part("Angle", (0, 192)), part("Tourne à gauche", (193, 224)), part("Tourne à droite", (225, 255))]),
            (other("Position X"), Fine, Home::ZERO, Vec::new()),
            (other("Position Y"), Fine, Home::ZERO, Vec::new()),
            (
                A::ColorWheel,
                Coarse,
                Home::ZERO,
                vec![part("Couleurs du motif", (0, 15)), part("Une seule couleur", (16, 79)), part("Couleurs remplacées", (80, 143)), part("Changement automatique", (144, 255))],
            ),
            (other("Effet de couleur"), Coarse, Home::ZERO, vec![part("Fondu", (0, 127)), part("Par blocs", (128, 192)), part("Automatique", (193, 255))]),
            strobe(),
            left_alone(Some("Mode piloté en DMX, laissé là"), (0, 19)),
            left_alone(Some("Vitesse de balayage d'origine, laissée là"), (0, 31)),
            left_alone(Some("Zone de sécurité, à régler dans le laser"), (0, 255)),
            left_alone(Some("Baisse dans la zone de sécurité, à régler dans le laser"), (0, 255)),
            (other("Partie effacée"), Coarse, Home::ZERO, vec![part("Quantité", (0, 192)), part("Automatique", (193, 255))]),
            (other("Place de la partie effacée"), Coarse, Home::ZERO, vec![part("Place", (0, 192)), part("Automatique", (193, 255))]),
        ],
    )
}

/// Professional Mode. Its colour rests on the red, green and blue
/// channels, so the laser takes the colour a scene gives it like any LED
/// fixture; « Couleurs du motif » gives the pattern its own back.
fn professional() -> Mode {
    let centred = |attribute: A| (attribute, Fine, Home::HALF, Vec::new());
    let shrinking = |name: &str| (other(name), Coarse, Home::ZERO, vec![part("De grand à petit", (0, 255))]);
    let setup = |name: &'static str| left_alone(Some(name), (0, 255));
    let mut lines = vec![
        (A::Dimmer, Coarse, Home::ZERO, Vec::new()),
        (A::Gobo1, Coarse, Home::ZERO, Vec::new()),
        (other("Vitesse du motif"), Coarse, eight_bits(128), vec![part("De l'arrêt à normale", (0, 127)), part("Normale", (128, 128)), part("Plus rapide", (129, 255))]),
        centred(other("Position X")),
        centred(other("Position Y")),
        centred(A::Gobo1Rotation),
        shrinking("Taille X"),
        shrinking("Taille Y"),
        (other("Miroir"), Coarse, Home::ZERO, vec![part("Aucun", (0, 63)), part("Gauche et droite", (64, 127)), part("Haut et bas", (128, 191)), part("Les deux", (192, 255))]),
        (
            A::ColorWheel,
            Coarse,
            Home::FULL,
            vec![
                part("Couleurs du motif", (0, 15)),
                part("Du rouge au violet", (16, 207)),
                part("Blanc à moitié", (208, 223)),
                part("Blanc", (224, 239)),
                part("Couleur du projecteur", (240, 255)),
            ],
        ),
        (A::Red, Coarse, Home::FULL, Vec::new()),
        (A::Green, Coarse, Home::FULL, Vec::new()),
        (A::Blue, Coarse, Home::FULL, Vec::new()),
        strobe(),
        left_alone(Some("Vitesse de balayage d'origine, laissée là"), (0, 15)),
        setup("Zone de sécurité, à régler dans le laser"),
        setup("Baisse dans la zone de sécurité, à régler dans le laser"),
        setup("Balance du rouge, à régler dans le laser"),
        setup("Balance du vert, à régler dans le laser"),
        setup("Balance du bleu, à régler dans le laser"),
        left_alone(Some("Réglages du laser, jamais ouverts"), (0, 133)),
        left_alone(Some("Réglages du laser, jamais ouverts"), (0, 31)),
    ];
    // The four corrections of the setup layer, then five channels the maker
    // keeps for later: the next fixture comes after them.
    lines.extend((0..4).map(|_| setup("Correction de l'image, à régler dans le laser")));
    lines.extend((0..5).map(|_| left_alone(None, (0, 255))));
    chart("Professionnel", lines)
}

/// One line of a chart: what it drives, on one or two channels, its
/// resting value, what its ranges do (nothing: one plain course).
type Line = (A, Resolution, Home, Vec<Function>);

/// The strobe, the same in both modes.
fn strobe() -> Line {
    (other("Strobe"), Coarse, Home::ZERO, vec![part("Sans strobe", (0, 15)), part("Strobe, de lent à rapide", (16, 255))])
}

/// A channel left at 0 whatever is asked, with what `values` do when the
/// chart says it.
fn left_alone(use_: Option<&str>, values: (u8, u8)) -> Line {
    (other(UNKNOWN), Coarse, Home::ZERO, use_.map(|name| part(name, values)).into_iter().collect())
}

/// A resting value given on 8 bits.
fn eight_bits(value: u8) -> Home {
    Home::exact(u16::from(value) * STEP)
}

/// A mode from its lines, each after the channels of the one before.
fn chart(name: &str, lines: Vec<Line>) -> Mode {
    let channels = lines.into_iter().scan(0u16, |next, (attribute, resolution, home, parts)| {
        let offset = *next;
        *next += resolution.width();
        Some(Channel { functions: Functions::new(parts), ..Channel::plain(attribute, offset, resolution, home, 0) })
    });
    Mode { name: name.to_owned(), channels: channels.collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The channel numbers of the maker's chart (1 = the first) that
    /// `attribute` starts at in `mode`.
    fn numbers(mode: &Mode, attribute: &A) -> Vec<u16> {
        mode.channels.iter().filter(|c| &c.attribute == attribute).map(|c| c.offset + 1).collect()
    }

    #[test]
    fn both_modes_take_the_channels_of_the_maker_s_charts() {
        let sizes: Vec<u16> = shownet().modes.iter().map(Mode::footprint).collect();
        assert_eq!(sizes, [19, 34]);
        let [dj, pro] = [dj(), professional()];
        for mode in [&dj, &pro] {
            mode.check().unwrap();
        }
        let at = |mode: &Mode, name: &str| numbers(mode, &other(name));
        assert_eq!([&A::Dimmer, &A::Gobo1, &A::Zoom, &A::Gobo1Rotation, &A::ColorWheel].map(|a| numbers(&dj, a)), [[1], [2], [4], [6], [11]]);
        assert_eq!(["Vitesse du motif", "Taille automatique", "Position X", "Position Y", "Effet de couleur", "Strobe", "Partie effacée", "Place de la partie effacée"].map(|n| at(&dj, n)), [[3], [5], [7], [9], [12], [13], [18], [19]]);
        assert_eq!([&A::Dimmer, &A::Gobo1, &A::Gobo1Rotation, &A::ColorWheel, &A::Red, &A::Green, &A::Blue].map(|a| numbers(&pro, a)), [[1], [2], [8], [13], [14], [15], [16]]);
        assert_eq!(["Vitesse du motif", "Position X", "Position Y", "Taille X", "Taille Y", "Miroir", "Strobe"].map(|n| at(&pro, n)), [[3], [4], [6], [10], [11], [12], [17]]);
    }

    #[test]
    fn it_rests_dark_centred_at_full_size_and_plays_at_normal_speed() {
        let resting = |mode: &Mode, attribute: &A| mode.channel(attribute).unwrap().home.raw();
        for mode in shownet().modes {
            assert_eq!(resting(&mode, &A::Dimmer), 0, "{}", mode.name);
        }
        let [dj, pro] = [dj(), professional()];
        assert_eq!([resting(&dj, &other("Position X")), resting(&dj, &A::Zoom)], [0, 0], "0 is the centre, and the full size");
        assert_eq!([resting(&pro, &other("Position X")), resting(&pro, &A::Gobo1Rotation)], [0x8000; 2], "128 is the centre");
        assert_eq!([resting(&pro, &other("Taille X")), resting(&pro, &other("Vitesse du motif")) / STEP], [0, 128]);
    }

    #[test]
    fn what_plays_by_itself_or_changes_its_settings_is_left_at_zero() {
        let unknown = other(UNKNOWN);
        assert_eq!(numbers(&dj(), &unknown), [14, 15, 16, 17], "mode, scan speed, safety zone");
        assert_eq!(numbers(&professional(), &unknown), (18..=34).collect::<Vec<u16>>(), "the setup layer above all: 24 and 25");
        for channel in shownet().modes.iter().flat_map(|m| &m.channels).filter(|c| c.attribute == unknown) {
            assert_eq!(channel.home, Home::ZERO, "channel {}", channel.offset + 1);
        }
    }

    #[test]
    fn a_channel_s_ranges_follow_each_other_and_hold_its_resting_value() {
        for mode in shownet().modes {
            for channel in mode.channels.iter().filter(|c| !c.functions.is_empty()) {
                let parts = channel.functions.all();
                assert!(parts.windows(2).all(|w| w[0].range.to / STEP + 1 == w[1].range.from / STEP), "{} · {}", mode.name, channel.offset + 1);
                assert!(channel.functions.at(channel.home.raw()).is_some(), "{} · {}", mode.name, channel.offset + 1);
            }
        }
    }
}
