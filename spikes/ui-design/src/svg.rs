//! SVG import and export of surface shapes. Import reads any SVG drawing
//! (paths, rectangles, circles, polygons…), flattens curves into outlines
//! and places them on the stage; export writes every surface as an SVG in
//! centimetres, so shapes can go back and forth with Illustrator, Inkscape
//! or a CAD tool.

use std::fmt::Write as _;
use std::path::Path;

use egui::{Pos2, Vec2};

use crate::model::{STAGE_SIZE, Show};
use crate::surfaces::{Shape, Surface};

/// Straight segments used to approximate one curve.
const CURVE_STEPS: u16 = 12;
/// Width the imported drawing is scaled to, in metres.
const IMPORT_WIDTH: f32 = 8.0;
/// SVG units per metre on export (centimetres).
const UNITS_PER_METRE: f32 = 100.0;
/// Outlines with fewer points are not surfaces.
const MIN_POINTS: usize = 3;

/// Why an SVG could not be imported.
#[derive(Debug)]
pub enum SvgError {
    Read(std::io::Error),
    Parse(String),
    Empty,
}

impl std::fmt::Display for SvgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(e) => write!(f, "lecture impossible : {e}"),
            Self::Parse(e) => write!(f, "SVG illisible : {e}"),
            Self::Empty => write!(f, "aucune forme fermée trouvée"),
        }
    }
}

/// Reads every outline of an SVG document, in SVG units.
pub fn outlines(data: &[u8]) -> Result<Vec<Vec<Pos2>>, SvgError> {
    let tree = usvg::Tree::from_data(data, &usvg::Options::default())
        .map_err(|e| SvgError::Parse(e.to_string()))?;
    let mut found = Vec::new();
    collect(tree.root(), &mut found);
    found.retain(|o| o.len() >= MIN_POINTS);
    if found.is_empty() {
        Err(SvgError::Empty)
    } else {
        Ok(found)
    }
}

fn collect(group: &usvg::Group, out: &mut Vec<Vec<Pos2>>) {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => collect(g, out),
            usvg::Node::Path(p) => {
                if let Some(path) = p.data().clone().transform(p.abs_transform()) {
                    flatten(&path, out);
                }
            }
            usvg::Node::Image(_) | usvg::Node::Text(_) => {}
        }
    }
}

/// Turns one path into outlines, one per sub-path, curves as short lines.
fn flatten(path: &usvg::tiny_skia_path::Path, out: &mut Vec<Vec<Pos2>>) {
    use usvg::tiny_skia_path::PathSegment;
    let mut current: Vec<Pos2> = Vec::new();
    for segment in path.segments() {
        let last = current.last().copied().unwrap_or(Pos2::ZERO);
        match segment {
            PathSegment::MoveTo(p) => {
                finish(&mut current, out);
                current.push(Pos2::new(p.x, p.y));
            }
            PathSegment::LineTo(p) => current.push(Pos2::new(p.x, p.y)),
            PathSegment::QuadTo(c, p) => {
                let (c, p) = (Pos2::new(c.x, c.y), Pos2::new(p.x, p.y));
                current.extend(steps().map(|t| quad_point(last, c, p, t)));
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let (c1, c2, p) = (
                    Pos2::new(c1.x, c1.y),
                    Pos2::new(c2.x, c2.y),
                    Pos2::new(p.x, p.y),
                );
                current.extend(steps().map(|t| cubic_point(last, c1, c2, p, t)));
            }
            PathSegment::Close => finish(&mut current, out),
        }
    }
    finish(&mut current, out);
}

fn finish(current: &mut Vec<Pos2>, out: &mut Vec<Vec<Pos2>>) {
    if current.len() >= MIN_POINTS {
        out.push(std::mem::take(current));
    } else {
        current.clear();
    }
}

fn steps() -> impl Iterator<Item = f32> {
    (1..=CURVE_STEPS).map(|i| f32::from(i) / f32::from(CURVE_STEPS))
}

fn quad_point(a: Pos2, c: Pos2, b: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    Pos2::new(
        u * u * a.x + 2.0 * u * t * c.x + t * t * b.x,
        u * u * a.y + 2.0 * u * t * c.y + t * t * b.y,
    )
}

fn cubic_point(a: Pos2, c1: Pos2, c2: Pos2, b: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Pos2::new(
        w0 * a.x + w1 * c1.x + w2 * c2.x + w3 * b.x,
        w0 * a.y + w1 * c1.y + w2 * c2.y + w3 * b.y,
    )
}

/// Scales and centres outlines on the stage, keeping their proportions.
#[must_use]
pub fn fit_to_stage(outlines: &[Vec<Pos2>]) -> Vec<Vec<Pos2>> {
    let all = outlines.iter().flatten();
    let (min, max) = all.fold(
        (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let size = (max - min).max(Vec2::splat(1e-3));
    let scale = (IMPORT_WIDTH / size.x).min(IMPORT_WIDTH * 0.6 / size.y);
    let offset = STAGE_SIZE.to_pos2() / 2.0 - size * scale / 2.0;
    outlines
        .iter()
        .map(|o| o.iter().map(|p| offset + (*p - min) * scale).collect())
        .collect()
}

/// Adds one surface per outline of an SVG document; returns how many.
pub fn import_data(show: &mut Show, name: &str, data: &[u8]) -> Result<usize, SvgError> {
    let fitted = fit_to_stage(&outlines(data)?);
    for (index, outline) in fitted.iter().enumerate() {
        let label = format!("{name} {}", index + 1);
        show.add_surface(Surface::new(&label, Shape::Polygon(outline.clone())));
    }
    Ok(fitted.len())
}

pub fn import_file(show: &mut Show, path: &Path) -> Result<usize, SvgError> {
    let data = std::fs::read(path).map_err(SvgError::Read)?;
    let name = path
        .file_stem()
        .map_or_else(|| "SVG".to_owned(), |s| s.to_string_lossy().into_owned());
    import_data(show, &name, &data)
}

/// Writes every surface as an SVG document, in centimetres.
#[must_use]
pub fn export(surfaces: &[Surface]) -> String {
    let (w, h) = (
        STAGE_SIZE.x * UNITS_PER_METRE,
        STAGE_SIZE.y * UNITS_PER_METRE,
    );
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n"
    );
    for s in surfaces {
        let name = escape(&s.name);
        let fill = if s.mask { "#000000" } else { "none" };
        if !s.cutouts.is_empty() || s.warp.as_ref().is_some_and(|g| !g.is_flat()) {
            // One path: the outline as warped, then each hole (even-odd).
            let mut d = ring_path(&s.stage_outline());
            for hole in s.cutout_outlines().into_iter().filter(|h| h.len() >= 3) {
                d.push(' ');
                d.push_str(&ring_path(&hole));
            }
            let _ = writeln!(out, "  <path id=\"{name}\" d=\"{d}\" fill=\"{fill}\" fill-rule=\"evenodd\" stroke=\"#f2a93b\"/>");
            continue;
        }
        // Writing into a String cannot fail.
        let _ = match &s.shape {
            Shape::Ellipse { center, radius } => writeln!(
                out,
                "  <ellipse id=\"{name}\" cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{fill}\" stroke=\"#f2a93b\"/>",
                center.x * UNITS_PER_METRE,
                center.y * UNITS_PER_METRE,
                radius.x * UNITS_PER_METRE,
                radius.y * UNITS_PER_METRE
            ),
            shape => {
                let points: Vec<String> = shape
                    .handles()
                    .iter()
                    .map(|p| format!("{:.1},{:.1}", p.x * UNITS_PER_METRE, p.y * UNITS_PER_METRE))
                    .collect();
                writeln!(
                    out,
                    "  <polygon id=\"{name}\" points=\"{}\" fill=\"{fill}\" stroke=\"#f2a93b\"/>",
                    points.join(" ")
                )
            }
        };
    }
    out.push_str("</svg>\n");
    out
}

/// A closed sub-path through stage points, in SVG units.
fn ring_path(points: &[Pos2]) -> String {
    let coords: Vec<String> = points.iter().map(|p| format!("{:.1},{:.1}", p.x * UNITS_PER_METRE, p.y * UNITS_PER_METRE)).collect();
    format!("M {} Z", coords.join(" L "))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Asks for an SVG file and imports it. Errors are reported on stderr.
pub fn import_with_dialog(show: &mut Show) {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("SVG", &["svg"])
        .pick_file()
    else {
        return;
    };
    if let Err(e) = import_file(show, &path) {
        eprintln!("import SVG : {e}");
    }
}

/// Asks where to save and writes the surfaces as SVG.
pub fn export_with_dialog(show: &Show) {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("SVG", &["svg"])
        .set_file_name("surfaces.svg")
        .save_file()
    else {
        return;
    };
    if let Err(e) = std::fs::write(&path, export(&show.surfaces)) {
        eprintln!("export SVG : {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50">
        <rect x="0" y="0" width="40" height="20"/>
        <circle cx="70" cy="25" r="10"/>
        <path d="M 10 30 Q 20 50 30 30 Z"/>
    </svg>"#;

    #[test]
    fn rectangles_circles_and_curves_become_outlines() {
        let found = outlines(SAMPLE.as_bytes()).unwrap();
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|o| o.len() >= MIN_POINTS));
    }

    #[test]
    fn imported_shapes_fit_on_the_stage() {
        let fitted = fit_to_stage(&outlines(SAMPLE.as_bytes()).unwrap());
        for p in fitted.iter().flatten() {
            assert!(p.x >= 0.0 && p.x <= STAGE_SIZE.x && p.y >= 0.0 && p.y <= STAGE_SIZE.y);
        }
    }

    #[test]
    fn export_then_import_gives_the_same_number_of_shapes() {
        let surfaces = vec![
            Surface::new(
                "A & B",
                Shape::Triangle([Pos2::ZERO, Pos2::new(1.0, 0.0), Pos2::new(0.0, 1.0)]),
            ),
            Surface::new(
                "Rond",
                Shape::Ellipse {
                    center: Pos2::new(5.0, 5.0),
                    radius: Vec2::splat(1.0),
                },
            ),
        ];
        let text = export(&surfaces);
        assert!(text.contains("A &amp; B"));
        assert_eq!(outlines(text.as_bytes()).unwrap().len(), 2);
    }

    #[test]
    fn cutouts_are_exported_as_holes() {
        let mut wall = Surface::new("Mur", Shape::Quad([Pos2::ZERO, Pos2::new(4.0, 0.0), Pos2::new(4.0, 2.0), Pos2::new(0.0, 2.0)]));
        wall.cutouts.push(crate::surfaces::Cutout::centered());
        let text = export(&[wall]);
        assert!(text.contains("fill-rule=\"evenodd\""));
        assert_eq!(text.matches(" Z").count(), 2, "{text}");
        assert!(outlines(text.as_bytes()).is_ok());
    }

    #[test]
    fn garbage_is_refused_with_a_reason() {
        assert!(matches!(outlines(b"not svg"), Err(SvgError::Parse(_))));
        assert!(matches!(
            outlines(br#"<svg xmlns="http://www.w3.org/2000/svg"></svg>"#),
            Err(SvgError::Empty)
        ));
    }
}
