//! What a mode's channels say beyond the canvas attributes: its colour
//! system (« RGBW », « CMY + roue »…) and the channels softlight cannot
//! set yet (« Autres canaux »: control, an amber without red, green and
//! blue, and every GDTF name kept as `Other`, such as framing blades;
//! not the cyan, magenta and yellow flags of a CMY fixture, which take
//! the colour).
//!
//! Pure functions of a patch mode, called by `RealType::of` when the
//! mirror of the patch is rebuilt (`real_types::sync`, start of a frame,
//! window's thread).

use sl_show::{Attribute as Real, Mode};

/// How a fixture mixes its colour, from its channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mixing {
    /// No colour mixing.
    None,
    /// Red, green and blue emitters, maybe with white and amber.
    Rgb {
        /// A white emitter too.
        white: bool,
        /// An amber emitter too: it takes the warm part of the colour
        /// (`patch_bridge/light.rs`).
        amber: bool,
    },
    /// Subtractive cyan, magenta and yellow flags (GDTF `ColorSub_C/M/Y`,
    /// kept as `Other` names): they take the colour's hue, the dimmer its
    /// brightness (`patch_bridge/light.rs`).
    Cmy,
    /// A white emitter alone.
    White,
}

/// A fixture's colour system: its mixing and whether it has a colour wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorSystem {
    /// How it mixes colour.
    pub mixing: Mixing,
    /// It has a colour wheel (`ColorWheel`).
    pub wheel: bool,
}

impl ColorSystem {
    /// The inspector's « Couleur » line: « RGB », « RGBW », « RGBA »,
    /// « CMY + roue », « Roue de couleurs », « Pas de couleur »…
    #[must_use]
    pub fn label(self) -> String {
        let mixing = match self.mixing {
            Mixing::None => return if self.wheel { "Roue de couleurs".to_owned() } else { "Pas de couleur".to_owned() },
            Mixing::Rgb { white, amber } => format!("RGB{}{}", if white { "W" } else { "" }, if amber { "A" } else { "" }),
            Mixing::Cmy => "CMY".to_owned(),
            Mixing::White => "Blanc".to_owned(),
        };
        if self.wheel { format!("{mixing} + roue") } else { mixing }
    }

    /// Whether the colour swatches reach the fixture in DMX: red, green,
    /// blue (with white and amber) or white emitters, and CMY flags take
    /// them (`patch_bridge/light.rs`); a colour wheel alone does not.
    #[must_use]
    pub const fn takes_swatches(self) -> bool {
        matches!(self.mixing, Mixing::Rgb { .. } | Mixing::Cmy | Mixing::White)
    }
}

/// The GDTF reader's name for a channel with no attribute: never listed.
const NO_FEATURE: &str = "NoFeature";

/// Whether the mode has red, green and blue: what `live_values` needs to
/// send a colour.
fn has_rgb(mode: &Mode) -> bool {
    [Real::Red, Real::Green, Real::Blue].iter().all(|a| mode.channel(a).is_some())
}

/// The colour system a mode's channels give.
#[must_use]
pub fn color_system(mode: &Mode) -> ColorSystem {
    let has = |a: Real| mode.channel(&a).is_some();
    let named = |name: &str| mode.channels.iter().any(|c| matches!(&c.attribute, Real::Other(n) if n == name));
    let mixing = if has_rgb(mode) {
        Mixing::Rgb { white: has(Real::White), amber: has(Real::Amber) }
    } else if sl_show::CMY_FLAGS.iter().all(|n| named(n)) {
        Mixing::Cmy
    } else if has(Real::White) {
        Mixing::White
    } else {
        Mixing::None
    };
    ColorSystem { mixing, wheel: has(Real::ColorWheel) }
}

/// The channels softlight cannot set yet, by name, each once, in channel
/// order: control, every GDTF name kept as `Other` (« NoFeature » aside,
/// and the flags of a CMY fixture, which take the colour), and amber, red,
/// green or blue when red, green and blue are not all there (no colour is
/// sent then).
#[must_use]
pub fn other_channels(mode: &Mode) -> Vec<String> {
    let rgb = has_rgb(mode);
    let cmy = color_system(mode).mixing == Mixing::Cmy;
    let mut names: Vec<String> = Vec::new();
    for channel in &mode.channels {
        let name = match &channel.attribute {
            Real::Amber if !rgb => "Amber",
            Real::Control => "Control",
            Real::Red if !rgb => "Red",
            Real::Green if !rgb => "Green",
            Real::Blue if !rgb => "Blue",
            Real::Other(name) if cmy && sl_show::CMY_FLAGS.contains(&name.as_str()) => continue,
            Real::Other(name) if name != NO_FEATURE => name.as_str(),
            _ => continue,
        };
        if !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_show::fixture_type::{Home, Resolution::Coarse, mode};

    fn of(attributes: &[Real]) -> Mode {
        let layout: Vec<(Real, sl_show::fixture_type::Resolution, Home)> = attributes.iter().map(|a| (a.clone(), Coarse, Home::ZERO)).collect();
        mode("M", &layout)
    }

    fn other(name: &str) -> Real {
        Real::Other(name.to_owned())
    }

    #[test]
    fn the_colour_line_names_the_real_system() {
        let label = |attributes: &[Real]| color_system(&of(attributes)).label();
        assert_eq!(label(&[Real::Red, Real::Green, Real::Blue]), "RGB");
        assert_eq!(label(&[Real::Red, Real::Green, Real::Blue, Real::White]), "RGBW");
        assert_eq!(label(&[Real::Red, Real::Green, Real::Blue, Real::Amber]), "RGBA");
        assert_eq!(label(&[other("ColorSub_C"), other("ColorSub_M"), other("ColorSub_Y"), Real::ColorWheel]), "CMY + roue");
        assert_eq!(label(&[Real::ColorWheel, Real::Dimmer]), "Roue de couleurs");
        assert_eq!(label(&[Real::Dimmer]), "Pas de couleur");
    }

    #[test]
    fn emitters_and_cmy_flags_take_the_swatches_a_wheel_alone_does_not() {
        let takes = |attributes: &[Real]| color_system(&of(attributes)).takes_swatches();
        assert!(takes(&[Real::Red, Real::Green, Real::Blue]));
        assert!(takes(&[Real::White]));
        assert!(takes(&[other("ColorSub_C"), other("ColorSub_M"), other("ColorSub_Y")]));
        assert!(takes(&[Real::Dimmer, other("ColorSub_C"), other("ColorSub_M"), other("ColorSub_Y"), Real::ColorWheel]), "« CMY + roue » mixes with its flags");
        assert!(!takes(&[other("ColorSub_C"), other("ColorSub_M")]), "two flags make no colour");
        assert!(!takes(&[Real::ColorWheel]));
    }

    #[test]
    fn other_channels_are_listed_once_by_name() {
        let names = other_channels(&of(&[Real::Shutter, Real::Pan, other("Blade1A"), other("Blade1A"), other("NoFeature"), Real::Amber, Real::Control]));
        assert_eq!(names, ["Blade1A", "Amber", "Control"], "the shutter is the Strobe row");
        // Red and green without blue send nothing: listed too.
        assert_eq!(other_channels(&of(&[Real::Red, Real::Green, Real::Dimmer])), ["Red", "Green"]);
        assert!(other_channels(&of(&[Real::Red, Real::Green, Real::Blue])).is_empty());
        // An amber with red, green and blue takes the colour; the flags of
        // a CMY fixture too, but not two flags alone.
        assert!(other_channels(&of(&[Real::Red, Real::Green, Real::Blue, Real::Amber])).is_empty());
        assert_eq!(other_channels(&of(&[Real::Dimmer, other("ColorSub_C"), other("ColorSub_M"), other("ColorSub_Y"), other("Blade1A")])), ["Blade1A"]);
        assert_eq!(other_channels(&of(&[Real::Dimmer, other("ColorSub_C"), other("ColorSub_M")])), ["ColorSub_C", "ColorSub_M"]);
    }
}
