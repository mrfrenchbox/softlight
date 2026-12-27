//! « Laser DMX générique »: the party lasers that have no GDTF file. Their
//! makers do not agree on the order of the channels, so each mode follows
//! the table printed in the manual of lasers on sale (named above each),
//! and the add dialog shows the channels in order, to be compared with the
//! manual of the user's own laser.
//!
//! In all of them the first channel chooses what the laser obeys: off from
//! 0 to 49, the DMX from 200 to 255. It is described as a shutter, closed
//! and open. Between the two, the laser plays by itself or to the sound:
//! left out, softlight would no longer have a hand on where it aims.
//!
//! The resting values put a pattern in the middle of its course, at half
//! its size, still: a pattern shrunk to a point holds all the light in one
//! beam.

use super::GENERIC;
use crate::fixture_type::{Attribute as A, Channel, FixtureType, Home, Mode, Resolution::Coarse};
use crate::functions::{Function, Functions, NamedRange, Range, Slot, Unit, Wheel};

/// One DMX step of an 8-bit channel on the 16-bit scale.
pub(super) const STEP: u16 = 257;
/// The first channel's values that turn a laser off.
const OFF: (u8, u8) = (0, 49);
/// Its values that play patterns that stay still.
const STILL: (u8, u8) = (150, 199);
/// Its values that hand the laser to the DMX.
const DMX: (u8, u8) = (200, 255);
/// The middle of a course of 0 to 127, followed by automatic movements.
const MIDDLE_OF_HALF: u8 = 64;
/// The middle of a whole course.
const MIDDLE: u8 = 128;
/// The name the GDTF reader gives a channel nobody knows the use of: never
/// shown, never set.
pub(super) const UNKNOWN: &str = "NoFeature";
/// The colours of the « Motifs et couleurs » mode, in channel order: name,
/// first value, last value, sRGB.
const COLOURS: [(&str, u8, u8, [u8; 3]); 7] = [
    ("Blanc", 0, 39, [255, 255, 255]),
    ("Jaune", 40, 79, [255, 230, 0]),
    ("Violet", 80, 119, [200, 0, 255]),
    ("Cyan", 120, 159, [0, 230, 255]),
    ("Rouge", 160, 199, [255, 0, 0]),
    ("Vert", 200, 239, [0, 255, 0]),
    ("Bleu", 240, 255, [0, 0, 255]),
];

/// The type, with its four modes.
pub(super) fn generic() -> FixtureType {
    let colours = Wheel { name: "Couleurs".to_owned(), slots: COLOURS.iter().map(|(name, _, _, rgb)| Slot { name: (*name).to_owned(), color: Some(*rgb), image: None }).collect() };
    FixtureType {
        manufacturer: GENERIC.to_owned(),
        name: "Laser DMX générique".to_owned(),
        modes: vec![patterns_and_rotations(), patterns_and_colours(), beams(), simple_patterns()],
        wheels: vec![colours],
    }
}

/// Laserworld CS-1000RGB.
fn patterns_and_rotations() -> Mode {
    let turns = || vec![part("Angle", (0, 127)), part("Automatique", (128, 255))];
    let moves = || vec![part("Position", (0, 127)), part("Automatique", (128, 255))];
    laser(
        "Motifs et rotations",
        vec![
            switch(false),
            (A::Gobo1, 0, Vec::new()),
            (A::Gobo1Rotation, 0, vec![part("Angle", (0, 127)), part("Tourne à gauche", (128, 191)), part("Tourne à droite", (192, 255))]),
            (other("Rotation axe X"), 0, turns()),
            (other("Rotation axe Y"), 0, turns()),
            (other("Position X"), MIDDLE_OF_HALF, moves()),
            (other("Position Y"), MIDDLE_OF_HALF, moves()),
            (other("Taille X"), MIDDLE, Vec::new()),
            (other("Taille Y"), MIDDLE, Vec::new()),
            (other("Tracé"), 0, Vec::new()),
            (other("Balayage"), 0, vec![part("Vitesse", (0, 127)), part("Points", (128, 255))]),
        ],
    )
}

/// Laserworld EL-900RGB. Its manual says nothing of its last three
/// channels: they stay at 0, and the next fixture comes after them.
fn patterns_and_colours() -> Mode {
    let sets = COLOURS.iter().zip(0u16..).map(|((name, from, to, _), slot)| NamedRange { name: (*name).to_owned(), range: range((*from, *to)), physical: None, slot: Some(slot) }).collect();
    let colours = Function { attribute: "Color1".to_owned(), wheel: Some(0), sets, ..part("Couleurs", (0, 255)) };
    laser(
        "Motifs et couleurs",
        vec![
            switch(true),
            (A::Gobo1, 0, Vec::new()),
            (other("Strobe"), 0, Vec::new()),
            (A::ColorWheel, 0, vec![colours]),
            (other("Position X"), MIDDLE, Vec::new()),
            (other("Position Y"), MIDDLE, Vec::new()),
            (other("Vitesse de balayage"), 0, Vec::new()),
            (other("Vitesse des motifs"), MIDDLE, Vec::new()),
            (A::Zoom, MIDDLE, Vec::new()),
            (other(UNKNOWN), 0, Vec::new()),
            (other(UNKNOWN), 0, Vec::new()),
            (other(UNKNOWN), 0, Vec::new()),
        ],
    )
}

/// Laserworld FX series, QTX Starscape: beams rather than patterns.
fn beams() -> Mode {
    laser(
        "Faisceaux rouge, vert, bleu",
        vec![
            switch(false),
            (A::Red, 0, Vec::new()),
            (A::Green, 0, Vec::new()),
            (A::Blue, 0, Vec::new()),
            (other("Strobe"), 0, vec![part("Sans strobe", (0, 4)), part("Strobe, de rapide à lent", (5, 255))]),
            // From fast to slow, stopped at the very end.
            (other("Vitesse de rotation"), 255, Vec::new()),
            (other("Sens de rotation"), 150, vec![part("Tourne à droite", (0, 99)), part("Arrêt", (100, 199)), part("Tourne à gauche", (200, 255))]),
        ],
    )
}

/// Lightmaxx Club Four. Its two speeds go from fast to slow.
fn simple_patterns() -> Mode {
    laser(
        "Motifs simples",
        vec![
            switch(true),
            (A::Gobo1, 0, Vec::new()),
            (other("Position X"), MIDDLE, Vec::new()),
            (other("Position Y"), MIDDLE, Vec::new()),
            (other("Vitesse de balayage"), 0, Vec::new()),
            (other("Vitesse des motifs"), MIDDLE, Vec::new()),
            (A::Zoom, MIDDLE, Vec::new()),
        ],
    )
}

/// One channel of a table: what it drives, its resting value, what its
/// ranges do (nothing: one plain course).
type Line = (A, u8, Vec<Function>);

/// The first channel, which rests off. `still`: the laser tells still
/// patterns from moving ones there.
fn switch(still: bool) -> Line {
    let mut parts = vec![part("Fermé", OFF), part("Ouvert", DMX)];
    if still {
        parts.push(part("Motifs fixes", STILL));
    }
    (A::Shutter, 0, parts)
}

/// A mode of 8-bit channels, in order.
fn laser(name: &str, lines: Vec<Line>) -> Mode {
    let channel = |(offset, (attribute, home, parts)): (u16, Line)| Channel { functions: Functions::new(parts), ..Channel::plain(attribute, offset, Coarse, Home::exact(u16::from(home) * STEP), 0) };
    Mode { name: name.to_owned(), channels: (0u16..).zip(lines).map(channel).collect() }
}

/// A channel softlight has no attribute of its own for, by its name on
/// screen.
pub(super) fn other(name: &str) -> A {
    A::Other(name.to_owned())
}

/// The part of a channel's course between two DMX values.
pub(super) fn part(name: &str, values: (u8, u8)) -> Function {
    let range = range(values);
    Function { name: name.to_owned(), attribute: name.to_owned(), range, default: range.from, physical: None, unit: Unit::None, wheel: None, depends_on: None, sets: Vec::new() }
}

/// 8-bit values, both included, on the 16-bit scale.
fn range((from, to): (u8, u8)) -> Range {
    Range::new(u16::from(from) * STEP, u16::from(to) * STEP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_can_be_patched_and_starts_with_what_lights_it() {
        let laser = generic();
        let sizes: Vec<(&str, u16)> = laser.modes.iter().map(|m| (m.name.as_str(), m.footprint())).collect();
        assert_eq!(sizes, [("Motifs et rotations", 11), ("Motifs et couleurs", 12), ("Faisceaux rouge, vert, bleu", 7), ("Motifs simples", 7)]);
        for mode in &laser.modes {
            mode.check().unwrap();
            let first = &mode.channels[0];
            assert_eq!((first.attribute.clone(), first.offset, first.home), (A::Shutter, 0, Home::ZERO), "{}", mode.name);
            let at = |value: u16| first.functions.at(value * STEP).map(|(_, f)| f.name.as_str());
            assert_eq!((at(0), at(49), at(255)), (Some("Fermé"), Some("Fermé"), Some("Ouvert")), "{}", mode.name);
            assert_eq!((at(50), at(149)), (None, None), "what it plays by itself is not offered");
        }
    }

    #[test]
    fn a_channel_s_ranges_never_overlap_and_the_resting_value_is_in_one() {
        for mode in generic().modes {
            for channel in mode.channels.iter().filter(|c| !c.functions.is_empty()) {
                let parts = channel.functions.all();
                assert!(parts.windows(2).all(|w| w[0].range.to < w[1].range.from), "{} · {:?}", mode.name, channel.attribute);
                assert!(channel.functions.at(channel.home.raw()).is_some(), "{} · {:?}", mode.name, channel.attribute);
            }
        }
    }

    #[test]
    fn the_colours_are_the_slots_of_its_wheel() {
        let laser = generic();
        let colour = laser.modes[1].channel(&A::ColorWheel).unwrap();
        let sets = &colour.functions.all()[0].sets;
        assert_eq!(sets.len(), laser.wheels[0].slots.len());
        assert!(sets.iter().zip(&laser.wheels[0].slots).all(|(set, slot)| set.name == slot.name));
        assert_eq!(sets.last().map(|s| s.range.to), Some(u16::MAX), "the whole course is named");
    }
}
