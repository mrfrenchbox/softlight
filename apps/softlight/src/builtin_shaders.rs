//! The materials, live inputs and effects that come with softlight. They
//! are ordinary ISF files (in `materials/`), built into the program so they
//! are always there; a user's own files sit next to them in the library.

/// Display name and ISF source of each built-in, in library order.
pub const BUILTIN: [(&str, &str); 32] = [
    ("Couleur unie", include_str!("../materials/couleur-unie.fs")),
    ("Dégradé", include_str!("../materials/degrade.fs")),
    ("Arc-en-ciel", include_str!("../materials/arc-en-ciel.fs")),
    ("Vagues", include_str!("../materials/vagues.fs")),
    ("Plasma", include_str!("../materials/plasma.fs")),
    ("Bandes", include_str!("../materials/bandes.fs")),
    ("Damier", include_str!("../materials/damier.fs")),
    ("Cercles", include_str!("../materials/cercles.fs")),
    ("Scanner", include_str!("../materials/scanner.fs")),
    ("Fumée", include_str!("../materials/fumee.fs")),
    ("Étoiles", include_str!("../materials/etoiles.fs")),
    ("Feu", include_str!("../materials/feu.fs")),
    ("Stroboscope", include_str!("../materials/stroboscope.fs")),
    ("Tunnel", include_str!("../materials/tunnel.fs")),
    ("Pulsation", include_str!("../materials/pulsation.fs")),
    ("Grille", include_str!("../materials/grille.fs")),
    ("Caméra USB", include_str!("../materials/live-camera-usb.fs")),
    ("NDI · Caméra scène", include_str!("../materials/live-camera-ndi.fs")),
    ("Spout · TouchDesigner", include_str!("../materials/live-spout.fs")),
    ("Silhouette caméra", include_str!("../materials/live-silhouette.fs")),
    ("Teinte", include_str!("../materials/effet-teinte.fs")),
    ("Luminosité", include_str!("../materials/effet-luminosite.fs")),
    ("Inverser", include_str!("../materials/effet-inverser.fs")),
    ("Miroir", include_str!("../materials/effet-miroir.fs")),
    ("Kaléidoscope", include_str!("../materials/effet-kaleidoscope.fs")),
    ("Pixeliser", include_str!("../materials/effet-pixeliser.fs")),
    ("Ondulation", include_str!("../materials/effet-ondulation.fs")),
    ("Postériser", include_str!("../materials/effet-posteriser.fs")),
    ("Strobe au tempo", include_str!("../materials/effet-strobe.fs")),
    ("Vignette", include_str!("../materials/effet-vignette.fs")),
    ("Défilement", include_str!("../materials/effet-defilement.fs")),
    ("Coloriser", include_str!("../materials/effet-coloriser.fs")),
];

/// Colour correction applied to every surface's picture.
pub const CORRECTION: &str = include_str!("../materials/interne-correction.fs");
/// Plain copy, used to shrink pictures for pixel mapping.
pub const COPY: &str = include_str!("../materials/interne-copie.fs");

/// The starting point offered to write a new material.
pub const TEMPLATE: &str = r#"/*{
    "DESCRIPTION": "Mon matériau : décris ici ce qu'il fait.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 4.0},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [0.2, 0.6, 1.0, 1.0]}
    ]
}*/

// Format ISF, comme dans MadMapper. Chaque réglage déclaré dans "INPUTS"
// apparaît dans l'inspecteur, avec MIDI et tempo.
// Variables utiles :
//   isf_FragNormCoord  position du pixel, de (0,0) en bas à gauche à (1,1)
//   RENDERSIZE         taille de l'image en pixels
//   TIME               secondes écoulées
//   BEAT               temps (battements) écoulés au tempo du show
// Pour un effet, ajoute {"NAME": "inputImage", "TYPE": "image"} et lis
// l'image du dessous avec IMG_THIS_PIXEL(inputImage).

void main() {
    vec2 uv = isf_FragNormCoord;
    float onde = 0.5 + 0.5 * sin((uv.x - BEAT * vitesse * 0.25) * 6.2831853);
    gl_FragColor = vec4(couleur.rgb * onde, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isf::Shader;

    #[test]
    fn every_built_in_shader_compiles() {
        let all = BUILTIN.iter().copied().chain([("correction", CORRECTION), ("copie", COPY), ("modèle", TEMPLATE)]);
        for (name, source) in all {
            let shader = Shader::parse(source).unwrap_or_else(|e| panic!("{name}: {e}"));
            if let Err(e) = shader.compile() {
                panic!("{name}: {e}\n{}", shader.to_glsl());
            }
            assert!(!shader.description.is_empty(), "{name} needs a description");
        }
    }

    #[test]
    fn effects_read_the_picture_below_and_materials_do_not() {
        for (name, source) in BUILTIN {
            let shader = Shader::parse(source).unwrap_or_else(|e| panic!("{name}: {e}"));
            let filter = shader.categories.iter().any(|c| c == "Filter");
            assert_eq!(shader.is_filter(), filter, "{name}");
        }
    }
}
