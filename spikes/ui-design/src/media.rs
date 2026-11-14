//! The media library, sorted like MadMapper: images, videos, materials
//! (generators written as small programs), live streams and effects.
//! Every entry carries a plain explanation of what it does and how to use it.

use std::path::{Path, PathBuf};

/// Library categories, in the order shown in the side bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Image,
    Video,
    Material,
    Live,
    Effect,
}

impl Category {
    pub const ALL: [Self; 5] = [
        Self::Image,
        Self::Video,
        Self::Material,
        Self::Live,
        Self::Effect,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Image => "Images",
            Self::Video => "Vidéos",
            Self::Material => "Matériaux",
            Self::Live => "Flux live",
            Self::Effect => "Effets",
        }
    }

    #[must_use]
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::Image => "Une image fixe (PNG, JPEG). Pratique pour un logo, un fond, un décor.",
            Self::Video => {
                "Un fichier vidéo lu en boucle. Le contenu est figé, mais on peut changer sa vitesse et lui ajouter des effets."
            }
            Self::Material => {
                "Un petit programme qui dessine l'image en direct. Rien n'est enregistré : tout se recalcule à chaque image, donc chaque curseur change le résultat immédiatement, et tout peut suivre le tempo."
            }
            Self::Live => {
                "Une image qui arrive en direct : caméra USB, caméra réseau NDI, ou un autre logiciel par Spout (Windows) ou Syphon (Mac)."
            }
            Self::Effect => {
                "Un traitement posé par-dessus un média : couleur, miroir, kaléidoscope, stroboscope… On les empile sur un look, dans l'ordre."
            }
        }
    }
}

/// Built-in generators ("materials").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generator {
    Solid,
    Gradient,
    Rainbow,
    Waves,
    Plasma,
    Stripes,
    Checker,
    Rings,
    Scanner,
    Noise,
    Stars,
    Fire,
    Strobe,
    Tunnel,
    Pulse,
    Grid,
}

/// Built-in effects, applied on top of a media.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Hue,
    Brightness,
    Invert,
    Mirror,
    Kaleidoscope,
    Pixelate,
    Ripple,
    Posterize,
    BeatStrobe,
    Vignette,
    Scroll,
    Colorize,
}

/// Simulated live inputs (the mock-up has no capture).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Live {
    UsbCamera,
    NdiCamera,
    Spout,
    Silhouette,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Generator(Generator),
    File(PathBuf),
    Live(Live),
    Effect(Effect),
}

/// The five adjustable values every media exposes; each media names the
/// ones it uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub speed: f32,
    pub scale: f32,
    pub hue: f32,
    pub hue2: f32,
    pub amount: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            speed: 0.5,
            scale: 0.5,
            hue: 0.55,
            hue2: 0.85,
            amount: 0.5,
        }
    }
}

/// Which parameter a slider edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param {
    Speed,
    Scale,
    Hue,
    Hue2,
    Amount,
}

impl Params {
    /// The value of one parameter.
    #[must_use]
    pub const fn get(&self, param: Param) -> f32 {
        match param {
            Param::Speed => self.speed,
            Param::Scale => self.scale,
            Param::Hue => self.hue,
            Param::Hue2 => self.hue2,
            Param::Amount => self.amount,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Media {
    pub name: String,
    pub category: Category,
    pub source: Source,
    pub params: Params,
}

impl Media {
    /// The sliders this media shows, with their labels.
    #[must_use]
    pub fn sliders(&self) -> Vec<(Param, &'static str)> {
        match &self.source {
            Source::Generator(g) => generator_sliders(*g),
            Source::Effect(e) => vec![(Param::Amount, effect_amount_label(*e))],
            Source::File(_) if self.category == Category::Video => {
                vec![(Param::Speed, "Vitesse de lecture")]
            }
            Source::File(_) => vec![],
            Source::Live(_) => vec![(Param::Amount, "Contraste")],
        }
    }

    /// What it does and how to use it, in plain words.
    #[must_use]
    pub fn explanation(&self) -> &'static str {
        match &self.source {
            Source::Generator(g) => generator_text(*g),
            Source::Effect(e) => effect_text(*e),
            Source::Live(l) => live_text(*l),
            Source::File(_) => self.category.explanation(),
        }
    }
}

fn generator_sliders(g: Generator) -> Vec<(Param, &'static str)> {
    use Param::{Amount, Hue, Hue2, Scale, Speed};
    match g {
        Generator::Solid => vec![(Hue, "Couleur"), (Amount, "Saturation")],
        Generator::Gradient => vec![
            (Hue, "Couleur A"),
            (Hue2, "Couleur B"),
            (Speed, "Défilement"),
        ],
        Generator::Rainbow | Generator::Waves | Generator::Stripes => {
            vec![
                (Speed, "Vitesse"),
                (Scale, "Taille"),
                (Hue, "Couleur"),
                (Hue2, "Couleur 2"),
            ]
        }
        Generator::Plasma | Generator::Tunnel => {
            vec![(Speed, "Vitesse"), (Scale, "Zoom"), (Hue, "Teinte")]
        }
        Generator::Checker | Generator::Grid => vec![
            (Speed, "Vitesse"),
            (Scale, "Nombre de cases"),
            (Hue, "Couleur"),
        ],
        Generator::Rings | Generator::Pulse => {
            vec![(Speed, "Vitesse"), (Scale, "Espacement"), (Hue, "Couleur")]
        }
        Generator::Scanner => vec![(Speed, "Vitesse"), (Amount, "Largeur"), (Hue, "Couleur")],
        Generator::Noise => vec![
            (Speed, "Vitesse"),
            (Scale, "Grain"),
            (Hue, "Teinte"),
            (Amount, "Contraste"),
        ],
        Generator::Stars => vec![
            (Speed, "Scintillement"),
            (Amount, "Densité"),
            (Hue, "Couleur"),
        ],
        Generator::Fire => vec![(Speed, "Vitesse"), (Amount, "Hauteur des flammes")],
        Generator::Strobe => vec![
            (Amount, "Durée du flash"),
            (Hue, "Couleur"),
            (Speed, "Division du tempo"),
        ],
    }
}

const fn generator_text(g: Generator) -> &'static str {
    match g {
        Generator::Solid => {
            "Une couleur unie. Le plus simple : utile pour colorer tout un mur de LED d'un coup."
        }
        Generator::Gradient => {
            "Un fondu entre deux couleurs qui défile lentement. Idéal pour un fond calme."
        }
        Generator::Rainbow => {
            "Toutes les couleurs qui défilent. Sur des barres LED, donne un arc-en-ciel qui court."
        }
        Generator::Waves => {
            "Des vagues de lumière qui traversent l'image ; la vitesse suit le tempo."
        }
        Generator::Plasma => {
            "Des formes organiques qui se mélangent. Classique des clubs, très fluide."
        }
        Generator::Stripes => "Des bandes qui défilent : sur des barres LED, c'est un chenillard.",
        Generator::Checker => "Un damier qui alterne au tempo. Effet très graphique sur un écran.",
        Generator::Rings => "Des cercles qui partent du centre, comme une onde dans l'eau.",
        Generator::Scanner => {
            "Une ligne qui balaie de gauche à droite et revient, comme un scanner."
        }
        Generator::Noise => "Un bruit doux et mouvant, façon fumée ou nuage. Bon fond discret.",
        Generator::Stars => "Des points qui scintillent au hasard. Joli sur des LED clairsemées.",
        Generator::Fire => "Des flammes qui montent du bas de l'image.",
        Generator::Strobe => "Un flash calé sur le tempo. La durée règle la dureté de l'effet.",
        Generator::Tunnel => "Un tunnel qui défile vers le centre. Effet d'aspiration.",
        Generator::Pulse => "L'image entière respire au rythme du tempo.",
        Generator::Grid => "Une grille dont les cases s'allument une à une.",
    }
}

const fn effect_amount_label(e: Effect) -> &'static str {
    match e {
        Effect::Hue => "Rotation de teinte",
        Effect::Brightness => "Luminosité",
        Effect::Invert | Effect::Mirror | Effect::Vignette => "Intensité",
        Effect::Kaleidoscope => "Nombre de facettes",
        Effect::Pixelate => "Taille des pixels",
        Effect::Ripple => "Amplitude",
        Effect::Posterize => "Nombre de niveaux",
        Effect::BeatStrobe => "Durée du flash",
        Effect::Scroll => "Vitesse",
        Effect::Colorize => "Couleur",
    }
}

const fn effect_text(e: Effect) -> &'static str {
    match e {
        Effect::Hue => {
            "Fait tourner toutes les couleurs du média. Une vidéo bleue devient rouge, verte…"
        }
        Effect::Brightness => "Assombrit ou éclaircit le média sans changer la piste.",
        Effect::Invert => "Inverse les couleurs : le noir devient blanc.",
        Effect::Mirror => "Recopie la moitié gauche sur la droite : image symétrique.",
        Effect::Kaleidoscope => "Découpe l'image en facettes tournantes autour du centre.",
        Effect::Pixelate => "Agrandit les pixels : rendu rétro, et très lisible sur des LED.",
        Effect::Ripple => "Fait onduler l'image comme sous l'eau.",
        Effect::Posterize => "Réduit le nombre de couleurs : aplats francs, style affiche.",
        Effect::BeatStrobe => "Coupe l'image en rythme : un flash par temps.",
        Effect::Vignette => "Assombrit les bords pour concentrer le regard au centre.",
        Effect::Scroll => "Fait défiler l'image horizontalement en boucle.",
        Effect::Colorize => "Teinte tout le média d'une seule couleur, en gardant la lumière.",
    }
}

const fn live_text(l: Live) -> &'static str {
    match l {
        Live::UsbCamera => {
            "Une webcam ou une carte de capture branchée en USB. (Simulée dans la maquette.)"
        }
        Live::NdiCamera => "Une caméra ou un logiciel qui diffuse en NDI sur le réseau. (Simulée.)",
        Live::Spout => {
            "L'image d'un autre logiciel sur le même PC, par exemple TouchDesigner. (Simulée.)"
        }
        Live::Silhouette => {
            "La silhouette détectée par la caméra : sert de masque ou fait réagir les effets. (Simulée.)"
        }
    }
}

/// The built-in library plus the sample files found in `samples`.
#[must_use]
pub fn library(samples: &Path) -> Vec<Media> {
    let mut list = Vec::new();
    list.extend(files_in(samples));
    list.extend(MATERIALS.iter().map(|(name, g, hue)| Media {
        name: (*name).to_owned(),
        category: Category::Material,
        source: Source::Generator(*g),
        params: Params {
            hue: *hue,
            ..Params::default()
        },
    }));
    list.extend(
        LIVES
            .iter()
            .map(|(name, l)| media(name, Category::Live, Source::Live(*l))),
    );
    list.extend(
        EFFECTS
            .iter()
            .map(|(name, e)| media(name, Category::Effect, Source::Effect(*e))),
    );
    list
}

fn media(name: &str, category: Category, source: Source) -> Media {
    Media {
        name: name.to_owned(),
        category,
        source,
        params: Params::default(),
    }
}

/// Classifies a file by extension, for the library and for dropped files.
#[must_use]
pub fn from_file(path: &Path) -> Option<Media> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let category = match ext.as_str() {
        "png" | "jpg" | "jpeg" => Category::Image,
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "m4v" => Category::Video,
        _ => return None,
    };
    let name = path.file_stem()?.to_string_lossy().into_owned();
    Some(media(&name, category, Source::File(path.to_path_buf())))
}

fn files_in(dir: &Path) -> Vec<Media> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    files.sort();
    files.iter().filter_map(|p| from_file(p)).collect()
}

const MATERIALS: [(&str, Generator, f32); 16] = [
    ("Couleur unie", Generator::Solid, 0.08),
    ("Dégradé", Generator::Gradient, 0.6),
    ("Arc-en-ciel", Generator::Rainbow, 0.0),
    ("Vagues", Generator::Waves, 0.58),
    ("Plasma", Generator::Plasma, 0.75),
    ("Bandes", Generator::Stripes, 0.08),
    ("Damier", Generator::Checker, 0.9),
    ("Cercles", Generator::Rings, 0.5),
    ("Scanner", Generator::Scanner, 0.0),
    ("Fumée", Generator::Noise, 0.62),
    ("Étoiles", Generator::Stars, 0.15),
    ("Feu", Generator::Fire, 0.05),
    ("Stroboscope", Generator::Strobe, 0.0),
    ("Tunnel", Generator::Tunnel, 0.7),
    ("Pulsation", Generator::Pulse, 0.95),
    ("Grille", Generator::Grid, 0.45),
];

const LIVES: [(&str, Live); 4] = [
    ("Caméra USB", Live::UsbCamera),
    ("NDI · Caméra scène", Live::NdiCamera),
    ("Spout · TouchDesigner", Live::Spout),
    ("Silhouette caméra", Live::Silhouette),
];

const EFFECTS: [(&str, Effect); 12] = [
    ("Teinte", Effect::Hue),
    ("Luminosité", Effect::Brightness),
    ("Inverser", Effect::Invert),
    ("Miroir", Effect::Mirror),
    ("Kaléidoscope", Effect::Kaleidoscope),
    ("Pixeliser", Effect::Pixelate),
    ("Ondulation", Effect::Ripple),
    ("Postériser", Effect::Posterize),
    ("Strobe au tempo", Effect::BeatStrobe),
    ("Vignette", Effect::Vignette),
    ("Défilement", Effect::Scroll),
    ("Coloriser", Effect::Colorize),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_sorted_by_extension() {
        assert_eq!(
            from_file(Path::new("a/clip.MOV")).map(|m| m.category),
            Some(Category::Video)
        );
        assert_eq!(
            from_file(Path::new("logo.png")).map(|m| m.category),
            Some(Category::Image)
        );
        assert!(from_file(Path::new("notes.txt")).is_none());
        assert!(from_file(Path::new("noext")).is_none());
    }

    #[test]
    fn library_has_every_built_in_category() {
        let lib = library(Path::new("does-not-exist"));
        for category in [Category::Material, Category::Live, Category::Effect] {
            assert!(lib.iter().any(|m| m.category == category));
        }
        assert!(lib.iter().all(|m| !m.explanation().is_empty()));
    }
}
