//! SVG import and export of surface shapes. Import reads any SVG drawing
//! (paths, rectangles, circles, polygons…), flattens curves into outlines,
//! turns the holes of a path into cut-outs (`svg/rings.rs`)
//! and places them on the stage by the file's page, so files drawn on the
//! same page stay in place with one another; export writes every surface as an SVG in
//! centimetres, so shapes can go back and forth with Illustrator, Inkscape
//! or a CAD tool.
//!
//! Import is reached from the plan (menu and toolbar), the Surfaces tab,
//! the command palette, or an SVG file dropped on the window; export from
//! the Surfaces tab, the inspector or the palette. Everything runs on the
//! window's thread. A view only asks (`import_with_dialog`,
//! `export_with_dialog`); the file dialog opens once the frame is drawn,
//! and the file is read or written, without the application's lock
//! (`deferred.rs`): nothing is redrawn while the dialog is open, output
//! windows included, but the light keeps playing (the playback thread).
//! That is why Live mode opens neither dialog: import and export are then
//! refused, with a line in the status bar. What happened (shapes added,
//! left out, or why nothing was) goes to the status bar too.

use std::fmt::Write as _;
use std::path::Path;

use egui::{Pos2, Rect, Vec2};

use crate::model::Show;
use crate::surfaces::{Cutout, Shape, Surface};

mod rings;

use rings::{Outline, Rule};

/// Straight segments used to approximate one curve.
const CURVE_STEPS: u16 = 12;
/// Width the imported page is scaled to, in metres (less for a tall
/// page: its height stays within 0.6 of this).
const IMPORT_WIDTH: f32 = 8.0;
/// On a small stage, the imported page takes at most this part of its
/// width and depth.
const IMPORT_STAGE_SHARE: f32 = 0.8;
/// A page whose proportions are the stage's to this part is the stage: the
/// shapes keep their real place.
const SAME_PROPORTIONS: f32 = 0.01;
/// SVG units per metre on export (centimetres).
const UNITS_PER_METRE: f32 = 100.0;
/// Outlines with fewer points are not surfaces.
const MIN_POINTS: usize = 3;
/// Most surfaces one import creates: the rest of the drawing is left out
/// (a detailed plan would otherwise slow every frame down).
const MAX_SURFACES: usize = 64;
/// Most holes kept in one surface.
const MAX_HOLES: usize = 64;
/// Most points kept of one outline: a longer one is thinned evenly.
const MAX_POINTS: usize = 2000;

/// What an import added, and what it left out of the drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Imported {
    /// Surfaces added.
    pub added: usize,
    /// Holes cut in them.
    pub holes: usize,
    /// Outlines and holes beyond the limits (`MAX_SURFACES`, `MAX_HOLES`),
    /// not imported.
    pub left_out: usize,
    /// Outlines thinned to `MAX_POINTS` points.
    pub thinned: usize,
}

impl Imported {
    /// The status bar's line about an import of `name`, and whether it
    /// asks to be checked (part of the drawing was left out or thinned).
    #[must_use]
    pub fn summary(&self, name: &str) -> (String, bool) {
        let mut text = format!("« {name} » : {} surface(s) importée(s)", self.added);
        if self.holes > 0 {
            let _ = write!(text, " · {} découpe(s)", self.holes);
        }
        if self.left_out > 0 {
            let _ = write!(text, " · {} forme(s) ignorée(s), au-delà de {MAX_SURFACES}", self.left_out);
        }
        if self.thinned > 0 {
            let _ = write!(text, " · {} contour(s) simplifié(s) à {MAX_POINTS} points", self.thinned);
        }
        (text, self.left_out > 0 || self.thinned > 0)
    }
}

/// Why an SVG could not be imported.
#[derive(Debug)]
pub enum SvgError {
    /// The file could not be read.
    Read(std::io::Error),
    /// Not an SVG document: the parser's message.
    Parse(String),
    /// No outline of at least `MIN_POINTS` points.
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

/// Reads every shape of an SVG document and the size of its page, in SVG
/// units, with how many lines were left out.
fn read(data: &[u8]) -> Result<(Vec<Outline>, Vec2, usize), SvgError> {
    let tree = usvg::Tree::from_data(data, &usvg::Options::default())
        .map_err(|e| SvgError::Parse(e.to_string()))?;
    let mut found = (Vec::new(), 0);
    collect(tree.root(), &mut found);
    let (shapes, left_out) = found;
    if shapes.is_empty() {
        return Err(SvgError::Empty);
    }
    Ok((shapes, Vec2::new(tree.size().width(), tree.size().height()), left_out))
}

/// The shapes of a group, and how many lines its paths left out.
fn collect(group: &usvg::Group, out: &mut (Vec<Outline>, usize)) {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => collect(g, out),
            usvg::Node::Path(p) => {
                if let Some(path) = p.data().clone().transform(p.abs_transform()) {
                    let mut lines = Vec::new();
                    flatten(&path, &mut lines);
                    // Lines only drawn, not filled: each one bounds something.
                    let rule = match p.fill().map(usvg::Fill::rule) {
                        Some(usvg::FillRule::NonZero) => Rule::NonZero,
                        Some(usvg::FillRule::EvenOdd) | None => Rule::EvenOdd,
                    };
                    let (shapes, left_out) = rings::shapes(lines, rule);
                    out.0.extend(shapes);
                    out.1 += left_out;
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

/// Where a point of the file lands on the stage: `offset + p * scale`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Placing {
    scale: f32,
    offset: Vec2,
}

impl Placing {
    /// The page of size `page` laid on a stage of size `stage` (metres). A
    /// page of the stage's proportions is the stage itself (what softlight
    /// exports, a plan drawn to scale): every shape at its real place. Any
    /// other is scaled to 8 m wide at most (4.8 m tall) and at most 80 % of
    /// the stage, and centred on `center`. The page counts rather than the
    /// drawing in it, so files drawn on the same page fall in place with
    /// one another; a drawing that sticks out of its page (`drawn`, the
    /// rectangle around it) makes the page larger.
    fn of(page: Vec2, drawn: Rect, center: Pos2, stage: Vec2) -> Self {
        let sheet = Rect::from_min_size(Pos2::ZERO, page);
        if sheet.expand(page.max_elem() * SAME_PROPORTIONS).contains_rect(drawn) && ((page.x * stage.y) / (page.y * stage.x) - 1.0).abs() < SAME_PROPORTIONS {
            return Self { scale: stage.x / page.x, offset: Vec2::ZERO };
        }
        let sheet = sheet.union(drawn);
        let size = sheet.size().max(Vec2::splat(1e-3));
        let room = Vec2::new(IMPORT_WIDTH, IMPORT_WIDTH * 0.6).min(stage * IMPORT_STAGE_SHARE);
        let scale = (room.x / size.x).min(room.y / size.y);
        Self { scale, offset: center.to_vec2() - sheet.center().to_vec2() * scale }
    }

    fn on_stage(self, line: &[Pos2]) -> Vec<Pos2> {
        line.iter().map(|p| (p.to_vec2() * self.scale + self.offset).to_pos2()).collect()
    }
}

/// The shapes one import keeps: the first `MAX_SURFACES`, the first
/// `MAX_HOLES` holes of each, every line thinned to `MAX_POINTS` points at
/// most; with what was left out (`already` lines before that).
fn capped(mut found: Vec<Outline>, already: usize) -> (Vec<Outline>, Imported) {
    let mut left_out = already + found.len().saturating_sub(MAX_SURFACES);
    found.truncate(MAX_SURFACES);
    let mut thinned = 0;
    let mut holes = 0;
    let mut kept_line = |line: &mut Vec<Pos2>| {
        thinned += usize::from(line.len() > MAX_POINTS);
        *line = thin(std::mem::take(line), MAX_POINTS);
    };
    for shape in &mut found {
        left_out += shape.holes.len().saturating_sub(MAX_HOLES);
        shape.holes.truncate(MAX_HOLES);
        holes += shape.holes.len();
        kept_line(&mut shape.outer);
        shape.holes.iter_mut().for_each(&mut kept_line);
    }
    let imported = Imported { added: found.len(), holes, left_out, thinned };
    (found, imported)
}

/// `points` with at most `max` of them, taken evenly (the first stays).
fn thin(points: Vec<Pos2>, max: usize) -> Vec<Pos2> {
    if points.len() <= max || max == 0 {
        return points;
    }
    let len = points.len();
    (0..max).filter_map(|i| points.get(i * len / max).copied()).collect()
}

/// An SVG document read and reduced to what one import keeps, in SVG
/// units: everything that needs no show. A file picked in the dialog is
/// read and parsed this far without the application's lock (`read_file`,
/// from `deferred.rs`), then `place` puts it on the stage under it.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    /// The shapes kept (up to `MAX_SURFACES`, their lines thinned).
    shapes: Vec<Outline>,
    /// The size of the file's page.
    page: Vec2,
    /// What was kept and left out.
    imported: Imported,
}

/// Reads the shapes one import keeps from an SVG document.
pub fn drawing(data: &[u8]) -> Result<Drawing, SvgError> {
    let (shapes, page, left_out) = read(data)?;
    let (shapes, imported) = capped(shapes, left_out);
    Ok(Drawing { shapes, page, imported })
}

/// Reads an SVG file from the disk: the name its surfaces will carry (the
/// file's) and its drawing, or why it cannot be imported. Touches no show:
/// may block on the disk and on a big drawing without holding anything.
pub fn read_file(path: &Path) -> (String, Result<Drawing, SvgError>) {
    let name = path.file_stem().map_or_else(|| "SVG".to_owned(), |s| s.to_string_lossy().into_owned());
    let read = std::fs::read(path).map_err(SvgError::Read).and_then(|data| drawing(&data));
    (name, read)
}

/// Adds one surface per shape of a drawing, named `name` and a number, its
/// holes as cut-outs, where its page is laid (`Placing::of`, around the
/// middle of the plan's view, `Show::new_item_center`); returns what was
/// added and left out.
pub fn place(show: &mut Show, name: &str, drawing: &Drawing) -> Imported {
    let drawn = Rect::from_points(&drawing.shapes.iter().flat_map(|s| &s.outer).copied().collect::<Vec<_>>());
    let placing = Placing::of(drawing.page, drawn, show.new_item_center(), show.stage.size());
    for (index, shape) in drawing.shapes.iter().enumerate() {
        let mut surface = Surface::new(&format!("{name} {}", index + 1), Shape::Polygon(placing.on_stage(&shape.outer)));
        for hole in &shape.holes {
            let points = placing.on_stage(hole).into_iter().map(|p| surface.stage_to_local(p)).collect();
            surface.cutouts.push(Cutout { points });
        }
        show.add_surface(surface);
    }
    drawing.imported
}

/// Adds one surface per shape of an SVG document (up to `MAX_SURFACES`);
/// see `place`.
#[cfg(test)]
pub fn import_data(show: &mut Show, name: &str, data: &[u8]) -> Result<Imported, SvgError> {
    Ok(place(show, name, &drawing(data)?))
}

/// Places what `read_file` gave. Returns the status bar's line about the
/// import and whether it is an error or asks to be checked.
pub fn import_read(show: &mut Show, name: &str, read: Result<Drawing, SvgError>) -> (String, bool) {
    match read {
        Ok(drawing) => place(show, name, &drawing).summary(name),
        Err(e) => (format!("import SVG de « {name} » impossible : {e}"), true),
    }
}

/// Imports an SVG file at once (one dropped on the window); its surfaces
/// are named after the file. Returns the status bar's line, as
/// `import_read` does.
pub fn import_file(show: &mut Show, path: &Path) -> (String, bool) {
    let (name, read) = read_file(path);
    import_read(show, &name, read)
}

/// Writes every surface as an SVG document, in centimetres, on a page the
/// size of the stage (`stage`, metres): what lies beyond the stage stays
/// in the file, outside the page.
#[must_use]
pub fn export(surfaces: &[Surface], stage: Vec2) -> String {
    let (w, h) = (stage.x * UNITS_PER_METRE, stage.y * UNITS_PER_METRE);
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
            Shape::Ellipse { center, radius, turn } => {
                let (x, y) = (center.x * UNITS_PER_METRE, center.y * UNITS_PER_METRE);
                let turned = if *turn == 0.0 { String::new() } else { format!(" transform=\"rotate({turn} {x} {y})\"") };
                writeln!(
                    out,
                    "  <ellipse id=\"{name}\" cx=\"{x}\" cy=\"{y}\" rx=\"{}\" ry=\"{}\"{turned} fill=\"{fill}\" stroke=\"#f2a93b\"/>",
                    radius.x * UNITS_PER_METRE,
                    radius.y * UNITS_PER_METRE
                )
            }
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

/// Asks for an SVG file to import: the dialog opens once this frame is
/// drawn (`deferred.rs`), and what happened goes to the status bar. In
/// Live mode nothing opens (no file dialog then, and the layout is
/// locked): the status bar says so.
pub fn import_with_dialog(ctx: &egui::Context) {
    crate::deferred::ask(ctx, crate::deferred::Ask::ImportSvg);
}

/// Asks where to save the surfaces as SVG: the dialog opens once this
/// frame is drawn (`deferred.rs`), and what happened goes to the status
/// bar. Not in Live mode either (no file dialog then).
pub fn export_with_dialog(ctx: &egui::Context) {
    crate::deferred::ask(ctx, crate::deferred::Ask::ExportSvg);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50">
        <rect x="0" y="0" width="40" height="20"/>
        <circle cx="70" cy="25" r="10"/>
        <path d="M 10 30 Q 20 50 30 30 Z"/>
    </svg>"#;

    /// Every shape of a document, without its page.
    fn outlines(data: &[u8]) -> Result<Vec<Outline>, SvgError> {
        read(data).map(|(shapes, ..)| shapes)
    }

    #[test]
    fn rectangles_circles_and_curves_become_outlines() {
        let found = outlines(SAMPLE.as_bytes()).unwrap();
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|o| o.outer.len() >= MIN_POINTS && o.holes.is_empty()));
    }

    /// The rectangle around every surface of `show`.
    fn around(show: &Show) -> Rect {
        Rect::from_points(&show.surfaces.iter().flat_map(|s| s.shape.handles()).collect::<Vec<_>>())
    }

    /// A show whose stage is `stage` metres, its view centred on `center`.
    fn show_of(stage: Vec2, center: Pos2) -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.stage = crate::model::Stage::new(stage.x, stage.y);
        show.aids.view_center = Some(center);
        show
    }

    #[test]
    fn a_page_is_centred_in_the_view_and_at_most_8_m_or_80_percent_of_the_stage() {
        // The page is 100 × 50; the drawing goes from 0 to 80 across.
        for (stage, width) in [(Vec2::new(20.0, 12.0), 8.0), (Vec2::new(200.0, 90.0), 8.0), (Vec2::new(6.0, 4.0), 4.8)] {
            let center = Pos2::new(stage.x * 0.3, stage.y * 0.6);
            let mut show = show_of(stage, center);
            assert_eq!(import_data(&mut show, "Plan", SAMPLE.as_bytes()).unwrap(), Imported { added: 3, holes: 0, left_out: 0, thinned: 0 });
            let drawn = around(&show);
            assert!((drawn.left() - (center.x - width / 2.0)).abs() < 1e-3, "{stage:?}: {drawn:?}");
            assert!((drawn.width() - width * 0.8).abs() < 1e-3, "{stage:?}: {drawn:?}");
            assert!((drawn.top() - (center.y - width / 4.0)).abs() < 1e-3, "{stage:?}: {drawn:?}");
        }
    }

    #[test]
    fn files_drawn_on_the_same_page_fall_in_place_with_one_another() {
        let file = |shape: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50">{shape}</svg>"#);
        let (left, right) = (r#"<rect x="0" y="0" width="50" height="50"/>"#, r#"<rect x="50" y="0" width="20" height="50"/>"#);
        let mut show = show_of(Vec2::new(20.0, 12.0), Pos2::new(10.0, 6.0));
        import_data(&mut show, "Gauche", file(left).as_bytes()).unwrap();
        import_data(&mut show, "Droite", file(right).as_bytes()).unwrap();
        let bounds: Vec<Rect> = show.surfaces.iter().map(|s| s.shape.bounds()).collect();
        assert!((bounds[0].right() - bounds[1].left()).abs() < 1e-3, "{bounds:?}");
        assert!((bounds[0].height() - bounds[1].height()).abs() < 1e-3, "the same scale: {bounds:?}");
    }

    #[test]
    fn a_drawing_out_of_its_page_is_still_seen_whole() {
        let text = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50"><rect x="-100" y="0" width="300" height="50"/></svg>"#;
        let center = Pos2::new(10.0, 6.0);
        let mut show = show_of(Vec2::new(20.0, 12.0), center);
        import_data(&mut show, "Large", text.as_bytes()).unwrap();
        let drawn = around(&show);
        assert!((drawn.width() - 8.0).abs() < 1e-3 && drawn.center().distance(center) < 1e-3, "{drawn:?}");
    }

    #[test]
    fn what_softlight_exports_comes_back_at_its_place_holes_included() {
        let mut show = show_of(Vec2::new(20.0, 12.0), Pos2::new(3.0, 3.0));
        let mut wall = Surface::new("Mur", Shape::Quad([Pos2::new(2.0, 1.0), Pos2::new(6.0, 1.0), Pos2::new(6.0, 3.0), Pos2::new(2.0, 3.0)]));
        wall.cutouts.push(Cutout::centered());
        let text = export(std::slice::from_ref(&wall), show.stage.size());
        assert_eq!(import_data(&mut show, "Retour", text.as_bytes()).unwrap(), Imported { added: 1, holes: 1, left_out: 0, thinned: 0 });
        let back = &show.surfaces[0];
        assert!(back.shape.bounds().min.distance(Pos2::new(2.0, 1.0)) < 2e-3 && back.shape.bounds().max.distance(Pos2::new(6.0, 3.0)) < 2e-3);
        for (x, y) in [(4.0, 2.0), (2.5, 1.5), (5.9, 2.9), (3.6, 1.8), (3.4, 1.8), (7.0, 2.0)] {
            let p = Pos2::new(x, y);
            assert_eq!(back.covers(p), wall.covers(p), "{p:?}");
        }
    }

    #[test]
    fn a_hole_drawn_in_a_path_is_a_cut_out() {
        // A frame: the inner line turns the other way (non-zero rule).
        let frame = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 0 H10 V10 H0 Z M3 3 V7 H7 V3 Z"/></svg>"#;
        let mut show = show_of(Vec2::new(20.0, 12.0), Pos2::new(10.0, 6.0));
        let imported = import_data(&mut show, "Cadre", frame.as_bytes()).unwrap();
        assert_eq!((imported.added, imported.holes), (1, 1));
        assert!(imported.summary("Cadre").0.contains("1 découpe(s)"));
        assert!(!show.surfaces[0].covers(Pos2::new(10.0, 6.0)), "nothing is projected in the hole");
        assert!(show.surfaces[0].covers(Pos2::new(8.0, 4.0)));
    }

    #[test]
    fn the_svg_page_is_the_stage() {
        let text = export(&[], Vec2::new(60.0, 40.0));
        assert!(text.contains(r#"width="6000" height="4000" viewBox="0 0 6000 4000""#), "{text}");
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
                    turn: 0.0,
                },
            ),
        ];
        let text = export(&surfaces, Vec2::new(20.0, 12.0));
        assert!(text.contains("A &amp; B"));
        assert_eq!(outlines(text.as_bytes()).unwrap().len(), 2);
    }

    #[test]
    fn turned_surfaces_are_exported_as_they_lie() {
        let quad = Shape::Quad([Pos2::new(2.0, 1.0), Pos2::new(6.0, 1.0), Pos2::new(6.0, 3.0), Pos2::new(2.0, 3.0)]);
        let oval = Shape::Ellipse { center: Pos2::new(12.0, 6.0), radius: Vec2::new(3.0, 1.0), turn: 0.0 };
        for shape in [quad, oval] {
            let surface = Surface::new("Tournée", shape).turned_to(40.0);
            let stage = Vec2::new(20.0, 12.0);
            let mut show = show_of(stage, Pos2::new(3.0, 3.0));
            import_data(&mut show, "Retour", export(std::slice::from_ref(&surface), stage).as_bytes()).unwrap();
            let back = show.surfaces[0].shape.bounds();
            assert!(back.min.distance(surface.shape.bounds().min) < 2e-2 && back.max.distance(surface.shape.bounds().max) < 2e-2, "{back:?} instead of {:?}", surface.shape.bounds());
        }
    }

    #[test]
    fn cutouts_are_exported_as_holes() {
        let mut wall = Surface::new("Mur", Shape::Quad([Pos2::ZERO, Pos2::new(4.0, 0.0), Pos2::new(4.0, 2.0), Pos2::new(0.0, 2.0)]));
        wall.cutouts.push(crate::surfaces::Cutout::centered());
        let text = export(&[wall], Vec2::new(20.0, 12.0));
        assert!(text.contains("fill-rule=\"evenodd\""));
        assert_eq!(text.matches(" Z").count(), 2, "{text}");
        assert!(outlines(text.as_bytes()).is_ok());
    }

    #[test]
    fn a_huge_drawing_is_capped_and_says_what_it_left_out() {
        let rects: String = (0..MAX_SURFACES + 6).map(|i| format!("<rect x=\"{}\" y=\"0\" width=\"1\" height=\"1\"/>", i * 2)).collect();
        let text = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 2">{rects}</svg>"#);
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let imported = import_data(&mut show, "Grille", text.as_bytes()).unwrap();
        assert_eq!(imported, Imported { added: MAX_SURFACES, holes: 0, left_out: 6, thinned: 0 });
        assert_eq!(show.surfaces.len(), MAX_SURFACES);
        let (line, check) = imported.summary("Grille");
        assert!(check, "part of the drawing is missing");
        assert!(line.contains("6 forme(s) ignorée(s)"), "{line}");
        let (plain, check) = Imported { added: 3, holes: 0, left_out: 0, thinned: 0 }.summary("Plan");
        assert!(!check && plain.contains("3 surface(s)"), "{plain}");
    }

    #[test]
    fn a_long_outline_is_thinned_evenly() {
        let long: Vec<Pos2> = (0..5000u16).map(|i| Pos2::new(f32::from(i), 0.0)).collect();
        let line = |outer| Outline { outer, holes: Vec::new() };
        let mut holed = line(vec![Pos2::ZERO; 3]);
        holed.holes = vec![vec![Pos2::ZERO; 3]; MAX_HOLES + 2];
        let (kept, imported) = capped(vec![line(long), holed], 1);
        assert_eq!(imported, Imported { added: 2, holes: MAX_HOLES, left_out: 3, thinned: 1 });
        let first = &kept[0].outer;
        assert_eq!(first.len(), MAX_POINTS);
        assert_eq!(first[0], Pos2::ZERO, "the first point stays");
        assert!(first.windows(2).all(|w| w[0].x < w[1].x), "in order");
        assert_eq!(kept[1].outer.len(), 3, "a short outline is untouched");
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
