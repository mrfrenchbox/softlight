//! A fixture type's wheels (GDTF `Wheels`): each slot's name, its colour
//! (given in CIE xyY, turned into sRGB here) and its picture, a PNG of the
//! archive's `wheels/` folder named by `MediaFileName`.
//!
//! Bounded: wheels, slots and pictures beyond the limits below are left
//! out with a warning, so a damaged or absurd file cannot fill the show.
//! Pictures are kept as the file holds them (PNG bytes); the application
//! decodes them when it first shows them.
//!
//! Called once per file by `description::parse_with_media`, on the
//! caller's thread.

use std::sync::Arc;

use roxmltree::Node;
use sl_show::functions::{Image, Slot, Wheel};

/// Wheels read per type at most.
const MAX_WHEELS: usize = 32;
/// Slots read per wheel at most.
const MAX_SLOTS: usize = 256;
/// Largest picture kept, in bytes (real gobo pictures are a few dozen
/// kilobytes).
pub const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
/// All the pictures of one type together, in bytes.
const MAX_IMAGES_BYTES: usize = 32 * 1024 * 1024;

/// Reads the wheels of a `FixtureType` element. `media` gives the bytes of
/// an archive file by its path (`wheels/image_0001.png`), at most
/// `MAX_IMAGE_BYTES + 1` of them, or `None`.
pub fn read(fixture: Node<'_, '_>, media: &mut dyn FnMut(&str) -> Option<Vec<u8>>, warnings: &mut Vec<String>) -> Vec<Wheel> {
    let nodes: Vec<Node<'_, '_>> = fixture.descendants().filter(|n| n.has_tag_name("Wheel") && n.parent().is_some_and(|p| p.has_tag_name("Wheels"))).collect();
    if nodes.len() > MAX_WHEELS {
        warnings.push(format!("{} roues au-delà de {MAX_WHEELS} ignorées", nodes.len() - MAX_WHEELS));
    }
    let mut images = Pictures { media, seen: std::collections::HashMap::new(), total: 0, missing: 0, too_big: 0 };
    let wheels: Vec<Wheel> = nodes.into_iter().take(MAX_WHEELS).map(|node| one_wheel(node, &mut images, warnings)).collect();
    for (i, wheel) in wheels.iter().enumerate() {
        if wheels.get(..i).is_some_and(|before| before.iter().any(|w| w.name == wheel.name)) {
            warnings.push(format!("deux roues s'appellent « {} » : les fonctions désignent la première", wheel.name));
        }
    }
    if images.missing > 0 {
        warnings.push(format!("{} image(s) de roue absente(s) de l'archive : leur nom est affiché à la place", images.missing));
    }
    if images.too_big > 0 {
        warnings.push(format!("{} image(s) de roue trop grosse(s) ignorée(s)", images.too_big));
    }
    wheels
}

/// One `Wheel` and its slots.
fn one_wheel(node: Node<'_, '_>, images: &mut Pictures<'_>, warnings: &mut Vec<String>) -> Wheel {
    let name = node.attribute("Name").unwrap_or("Roue").to_owned();
    let nodes: Vec<Node<'_, '_>> = node.children().filter(|n| n.has_tag_name("Slot")).collect();
    if nodes.len() > MAX_SLOTS {
        warnings.push(format!("roue « {name} » : {} emplacements au-delà de {MAX_SLOTS} ignorés", nodes.len() - MAX_SLOTS));
    }
    let slots = nodes
        .into_iter()
        .take(MAX_SLOTS)
        .zip(1usize..)
        .map(|(slot, number)| Slot {
            name: slot.attribute("Name").map(str::trim).filter(|n| !n.is_empty()).map_or_else(|| format!("{name} {number}"), str::to_owned),
            color: slot.attribute("Color").and_then(xyy_to_srgb),
            image: slot.attribute("MediaFileName").filter(|m| !m.trim().is_empty()).and_then(|m| images.get(m.trim())),
        })
        .collect();
    Wheel { name, slots }
}

/// The pictures read so far, and what was left out.
struct Pictures<'a> {
    /// Reads an archive file.
    media: &'a mut dyn FnMut(&str) -> Option<Vec<u8>>,
    /// Each file asked so far, read once and shared by every slot that
    /// names it (two wheels often show the same gobos).
    seen: std::collections::HashMap<String, Option<Image>>,
    /// Bytes kept so far.
    total: usize,
    /// Pictures named but not in the archive.
    missing: usize,
    /// Pictures over the size limits.
    too_big: usize,
}

impl Pictures<'_> {
    /// The picture of a `MediaFileName`: `wheels/<name>`, with `.png` added
    /// when the name has no extension.
    fn get(&mut self, name: &str) -> Option<Image> {
        let file = if name.contains('.') { format!("wheels/{name}") } else { format!("wheels/{name}.png") };
        if let Some(known) = self.seen.get(&file.to_lowercase()) {
            return known.clone();
        }
        let image = self.read(&file);
        self.seen.insert(file.to_lowercase(), image.clone());
        image
    }

    /// Reads one picture file, within the size limits.
    fn read(&mut self, file: &str) -> Option<Image> {
        let Some(bytes) = (self.media)(file) else {
            self.missing += 1;
            return None;
        };
        if bytes.len() > MAX_IMAGE_BYTES || self.total + bytes.len() > MAX_IMAGES_BYTES {
            self.too_big += 1;
            return None;
        }
        self.total += bytes.len();
        Some(Image(Arc::from(bytes)))
    }
}

/// A GDTF colour « x,y,Y » (CIE 1931) as an sRGB colour of full
/// brightness: the filter's hue, whatever its transmission.
#[must_use]
pub fn xyy_to_srgb(text: &str) -> Option<[u8; 3]> {
    let mut parts = text.split(',').map(|p| p.trim().parse::<f64>().ok());
    let (x, y) = (parts.next()??, parts.next()??);
    if !(x.is_finite() && y.is_finite()) || y <= 0.0 || x < 0.0 || x + y > 1.0 {
        return None;
    }
    let (cx, cz) = (x / y, (1.0 - x - y) / y);
    // XYZ (Y = 1) to linear sRGB (D65).
    let linear = [3.2406 * cx - 1.5372 - 0.4986 * cz, -0.9689 * cx + 1.8758 + 0.0415 * cz, 0.0557 * cx - 0.2040 + 1.0570 * cz].map(|c: f64| c.max(0.0));
    let peak = linear.iter().copied().fold(0.0, f64::max);
    if peak <= 0.0 {
        return None;
    }
    Some(linear.map(|c| encode(c / peak)))
}

/// An sRGB colour as a GDTF one (« x,y,Y »), its light counted in percent
/// of white; `None` for black, which is no colour of light. The way back
/// (`xyy_to_srgb`) gives the same hue at full brightness.
#[must_use]
pub fn srgb_to_xyy(color: [u8; 3]) -> Option<String> {
    let [r, g, b] = color.map(|c| {
        let c = f64::from(c) / 255.0;
        if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    });
    let (x, y, z) = (0.4124 * r + 0.3576 * g + 0.1805 * b, 0.2126 * r + 0.7152 * g + 0.0722 * b, 0.0193 * r + 0.1192 * g + 0.9505 * b);
    let sum = x + y + z;
    (sum > 0.0).then(|| format!("{:.6},{:.6},{:.4}", x / sum, y / sum, y * 100.0))
}

/// A linear 0..=1 value as an 8-bit sRGB one.
fn encode(linear: f64) -> u8 {
    let c = if linear <= 0.003_130_8 { 12.92 * linear } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..=255
    let byte = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    byte
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_red_and_blue_filters_keep_their_colour() {
        assert_eq!(xyy_to_srgb("0.3127,0.3290,100"), Some([255, 255, 255]), "D65 white");
        let red = xyy_to_srgb("0.64,0.33,21.26").unwrap();
        assert!(red[0] == 255 && red[1] < 30 && red[2] < 30, "{red:?}");
        let blue = xyy_to_srgb("0.15,0.06,7.22").unwrap();
        assert!(blue[2] == 255 && blue[0] < 30, "{blue:?}");
        assert_eq!(xyy_to_srgb("rouge"), None);
        assert_eq!(xyy_to_srgb("0.5,0"), None);
    }

    #[test]
    fn a_colour_goes_and_comes_back() {
        for color in [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255], [255, 191, 0], [255, 105, 180], [13, 200, 255]] {
            assert_eq!(srgb_to_xyy(color).and_then(|c| xyy_to_srgb(&c)), Some(color));
        }
        assert_eq!(srgb_to_xyy([0, 0, 0]), None);
    }

    #[test]
    fn slots_get_their_names_colours_and_pictures() {
        let xml = r#"<FixtureType><Wheels><Wheel Name="Gobos">
            <Slot Name="Open"/><Slot Name="Étoile" MediaFileName="etoile"/><Slot MediaFileName="absente"/><Slot Name="Énorme" MediaFileName="gros.png"/>
        </Wheel></Wheels></FixtureType>"#;
        let document = roxmltree::Document::parse(xml).unwrap();
        let mut media = |path: &str| match path {
            "wheels/etoile.png" => Some(vec![1, 2, 3]),
            "wheels/gros.png" => Some(vec![0; MAX_IMAGE_BYTES + 1]),
            _ => None,
        };
        let mut warnings = Vec::new();
        let wheels = read(document.root_element(), &mut media, &mut warnings);
        let slots = &wheels[0].slots;
        assert_eq!(slots.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Open", "Étoile", "Gobos 3", "Énorme"]);
        assert_eq!(slots[1].image.as_ref().map(|i| i.0.len()), Some(3));
        assert!(slots[2].image.is_none() && slots[3].image.is_none());
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn a_picture_named_twice_is_read_once_and_shared() {
        let xml = r#"<FixtureType><Wheels><Wheel Name="A"><Slot Name="Étoile" MediaFileName="etoile"/></Wheel><Wheel Name="B"><Slot Name="Étoile" MediaFileName="ETOILE"/></Wheel></Wheels></FixtureType>"#;
        let document = roxmltree::Document::parse(xml).unwrap();
        let mut reads = 0;
        let mut media = |_: &str| {
            reads += 1;
            Some(vec![7; 10])
        };
        let wheels = read(document.root_element(), &mut media, &mut Vec::new());
        assert_eq!(reads, 1);
        let (a, b) = (wheels[0].slots[0].image.as_ref().unwrap(), wheels[1].slots[0].image.as_ref().unwrap());
        assert!(Arc::ptr_eq(&a.0, &b.0), "one copy in memory");
    }
}
