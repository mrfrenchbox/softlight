//! The materials, live inputs and effects that come with softlight. They
//! are ordinary ISF files (in `materials/`), built into the program so they
//! are always there; a user's own files sit next to them in the library.
//!
//! Built into the program with `include_str!`: nothing is read from disk.
//! `media::library` and `document.rs` make library entries of `BUILTIN`;
//! `layers` runs `CORRECTION`, `COPY`, the three `VIDEO_` conversions and
//! "Arc-en-ciel" for its own passes.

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

/// Last pass of every surface's picture: its frame (fit, zoom, turn,
/// shift) and its colour correction.
pub const CORRECTION: &str = include_str!("../materials/interne-correction.fs");
/// Plain copy: draws image and video files into a picture.
pub const COPY: &str = include_str!("../materials/interne-copie.fs");
/// Shrinks pictures for pixel mapping, each pixel the average of the area it
/// covers.
pub const REDUCE: &str = include_str!("../materials/interne-reduction.fs");
/// A video picture in YUV 4:2:0 planes (`ffmpeg`), to RGB.
pub const VIDEO_YUV: &str = include_str!("../materials/interne-video-yuv.fs");
/// A HAP picture, as the graphics card unpacks its blocks, to RGB.
pub const VIDEO_HAP: &str = include_str!("../materials/interne-video-hap.fs");
/// A video picture in RGBA, its transparency multiplied in.
pub const VIDEO_RGBA: &str = include_str!("../materials/interne-video-rgba.fs");

/// The starting point offered to write a new material
/// (`Show::new_user_material` writes it to a file).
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
        let all = BUILTIN.iter().copied().chain([("correction", CORRECTION), ("copie", COPY), ("réduction", REDUCE), ("modèle", TEMPLATE), ("vidéo YUV", VIDEO_YUV), ("vidéo HAP", VIDEO_HAP), ("vidéo RVBA", VIDEO_RGBA)]);
        for (name, source) in all {
            let shader = Shader::parse(source).unwrap_or_else(|e| panic!("{name}: {e}"));
            if let Err(e) = shader.compile() {
                panic!("{name}: {e}\n{}", shader.to_glsl());
            }
            assert!(!shader.description.is_empty(), "{name} needs a description");
        }
    }

    /// The built-ins whose picture changes only with their settings: a
    /// surface that plays nothing else is computed once and kept
    /// (`layers`). Every other built-in reads the clock.
    const STILL: [&str; 8] = ["Couleur unie", "Luminosité", "Inverser", "Miroir", "Pixeliser", "Postériser", "Vignette", "Coloriser"];

    #[test]
    fn the_built_ins_that_do_not_read_the_clock_are_known() {
        let still: Vec<&str> = BUILTIN.iter().filter(|(_, source)| !Shader::parse(source).unwrap().reads_clock).map(|(name, _)| *name).collect();
        assert_eq!(still, STILL, "a built-in changed sides: check it, then update this list");
        let animated = BUILTIN.len() - still.len();
        assert_eq!(animated, 24, "the 15 other materials, the 4 live inputs and 5 effects follow TIME or BEAT");
    }

    #[test]
    fn softlight_s_own_passes_do_not_read_the_clock() {
        // The last pass of every surface and the plain copy: if one read
        // the clock, no picture could ever be kept.
        assert!(!Shader::parse(CORRECTION).unwrap().reads_clock);
        assert!(!Shader::parse(COPY).unwrap().reads_clock);
        assert!(!Shader::parse(REDUCE).unwrap().reads_clock);
        for video in [VIDEO_YUV, VIDEO_HAP, VIDEO_RGBA] {
            assert!(!Shader::parse(video).unwrap().reads_clock, "a paused video is a still picture");
        }
        // The rainbow shown below an effect alone moves with the tempo: an
        // effect's thumbnail and preview are never still.
        let rainbow = BUILTIN.iter().find(|(name, _)| *name == "Arc-en-ciel").map(|(_, source)| *source).unwrap();
        assert!(Shader::parse(rainbow).unwrap().reads_clock);
        assert!(Shader::parse(TEMPLATE).unwrap().reads_clock, "a new material starts with a wave on the beat");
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
