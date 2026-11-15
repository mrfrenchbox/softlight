//! Attributes as the user sees them: a French name and a family, in the
//! order a lighting technician expects (intensity, colour, position,
//! beam, focus, control).

use sl_show::Attribute;

/// Families of attributes, in display order.
pub const FAMILIES: [&str; 7] = ["Intensité", "Couleur", "Position", "Faisceau", "Focus", "Contrôle", "Autres"];

/// The family (index into [`FAMILIES`]) and name of an attribute.
#[must_use]
pub fn describe(attribute: &Attribute) -> (usize, String) {
    let (family, name) = match attribute {
        Attribute::Dimmer => (0, "Gradateur"),
        Attribute::Shutter => (0, "Obturateur / strobe"),
        Attribute::Red => (1, "Rouge"),
        Attribute::Green => (1, "Vert"),
        Attribute::Blue => (1, "Bleu"),
        Attribute::White => (1, "Blanc"),
        Attribute::Amber => (1, "Ambre"),
        Attribute::Cto => (1, "Température (CTO)"),
        Attribute::ColorWheel => (1, "Roue de couleurs"),
        Attribute::Pan => (2, "Pan"),
        Attribute::Tilt => (2, "Tilt"),
        Attribute::PanTiltSpeed => (2, "Vitesse pan/tilt"),
        Attribute::Gobo1 => (3, "Gobo 1"),
        Attribute::Gobo1Rotation => (3, "Rotation gobo 1"),
        Attribute::Gobo2 => (3, "Gobo 2"),
        Attribute::Prism => (3, "Prisme"),
        Attribute::PrismRotation => (3, "Rotation prisme"),
        Attribute::Iris => (3, "Iris"),
        Attribute::Frost => (3, "Frost"),
        Attribute::Zoom => (4, "Zoom"),
        Attribute::Focus => (4, "Net"),
        Attribute::Control => (5, "Contrôle"),
        Attribute::Other(name) => return (6, name.clone()),
    };
    (family, name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_family_index_is_valid_and_unknown_names_are_kept() {
        assert!(describe(&Attribute::Focus).0 < FAMILIES.len());
        assert_eq!(describe(&Attribute::Other("Blade1A".to_owned())), (6, "Blade1A".to_owned()));
    }
}
