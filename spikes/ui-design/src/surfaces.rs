//! Projection surfaces, as in MadMapper: shapes placed on the canvas that
//! each play a media. The shape is shared by the whole show (a correction
//! on site applies to every scene); what the surface plays — media,
//! effects, opacity, visibility — is a setting stored in scenes.

use egui::{Pos2, RichText, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{Focus, Show};
use crate::state::{Setting, Value};
use crate::theme;
use crate::widgets::{icon_button, section_header};

/// Geometry of a surface, in stage metres.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// Corners in order: top-left, top-right, bottom-right, bottom-left.
    Quad([Pos2; 4]),
    Triangle([Pos2; 3]),
    Ellipse {
        center: Pos2,
        radius: Vec2,
    },
    /// Any outline, for example from an SVG file.
    Polygon(Vec<Pos2>),
}

#[derive(Debug, Clone)]
pub struct Surface {
    pub name: String,
    pub shape: Shape,
    /// Masks draw black over everything below them.
    pub mask: bool,
    pub locked: bool,
    /// Parts of this surface that are not projected (a door, a window…).
    pub cutouts: Vec<Cutout>,
}

/// A hole in one surface, drawn like a quad or point by point. Its points
/// are in the surface's own coordinates (0..1 across it), so the hole
/// follows when the surface is moved or warped.
#[derive(Debug, Clone, PartialEq)]
pub struct Cutout {
    pub points: Vec<Pos2>,
}

impl Cutout {
    /// A rectangular hole in the middle of the surface.
    #[must_use]
    pub fn centered() -> Self {
        Self {
            points: vec![Pos2::new(0.38, 0.35), Pos2::new(0.62, 0.35), Pos2::new(0.62, 0.65), Pos2::new(0.38, 0.65)],
        }
    }

    /// Whether a point in surface coordinates is inside the hole.
    #[must_use]
    pub fn contains(&self, uv: Pos2) -> bool {
        point_in_polygon(&self.points, uv)
    }
}

/// Whether a point is inside a closed outline (even-odd rule).
#[must_use]
pub fn point_in_polygon(points: &[Pos2], p: Pos2) -> bool {
    let mut inside = false;
    let mut j = points.len().saturating_sub(1);
    for i in 0..points.len() {
        let (a, b) = (points[i], points[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

impl Shape {
    /// Handle points that can be dragged.
    #[must_use]
    pub fn handles(&self) -> Vec<Pos2> {
        match self {
            Self::Quad(p) => p.to_vec(),
            Self::Triangle(p) => p.to_vec(),
            Self::Ellipse { center, radius } => vec![
                *center + Vec2::new(radius.x, 0.0),
                *center + Vec2::new(0.0, radius.y),
            ],
            Self::Polygon(p) => p.clone(),
        }
    }

    /// Moves one handle to a new position.
    pub fn set_handle(&mut self, index: usize, pos: Pos2) {
        match self {
            Self::Quad(p) => set_point(p, index, pos),
            Self::Triangle(p) => set_point(p, index, pos),
            Self::Polygon(p) => set_point(p, index, pos),
            Self::Ellipse { center, radius } => match index {
                0 => radius.x = (pos.x - center.x).abs().max(0.1),
                _ => radius.y = (pos.y - center.y).abs().max(0.1),
            },
        }
    }

    /// Moves the whole shape.
    pub fn translate(&mut self, delta: Vec2) {
        match self {
            Self::Quad(p) => p.iter_mut().for_each(|q| *q += delta),
            Self::Triangle(p) => p.iter_mut().for_each(|q| *q += delta),
            Self::Polygon(p) => p.iter_mut().for_each(|q| *q += delta),
            Self::Ellipse { center, .. } => *center += delta,
        }
    }

    /// The outline as points, for drawing, hit testing and SVG export.
    #[must_use]
    pub fn outline(&self) -> Vec<Pos2> {
        match self {
            Self::Ellipse { center, radius } => (0..48)
                .map(|i| {
                    #[allow(clippy::cast_precision_loss)] // 48 steps
                    let a = i as f32 / 48.0 * std::f32::consts::TAU;
                    *center + Vec2::new(a.cos() * radius.x, a.sin() * radius.y)
                })
                .collect(),
            other => other.handles(),
        }
    }

    /// Whether a stage point is inside the shape (even-odd rule).
    #[must_use]
    pub fn contains(&self, p: Pos2) -> bool {
        point_in_polygon(&self.outline(), p)
    }

    /// Stage position of a point given in the surface's own coordinates
    /// (0..1 across it). On a quad this follows the warp.
    #[must_use]
    pub fn local_to_stage(&self, uv: Pos2) -> Pos2 {
        match self {
            Self::Quad(c) => bilinear(c, uv),
            other => {
                let b = egui::Rect::from_points(&other.outline());
                Pos2::new(b.left() + uv.x * b.width(), b.top() + uv.y * b.height())
            }
        }
    }

    /// The surface's own coordinates (0..1 across it) of a stage point.
    #[must_use]
    pub fn stage_to_local(&self, p: Pos2) -> Pos2 {
        match self {
            Self::Quad(c) => {
                let uv = inverse_bilinear(c, p);
                // A twisted quad can make the solver diverge: fall back to
                // the bounds, which is always defined.
                if uv.x.is_finite() && uv.y.is_finite() { uv } else { self.bounds_local(p) }
            }
            _ => self.bounds_local(p),
        }
    }

    /// Position of a point across the shape's bounds (0..1).
    fn bounds_local(&self, p: Pos2) -> Pos2 {
        let b = egui::Rect::from_points(&self.outline());
        let size = b.size().max(Vec2::splat(1e-3));
        Pos2::new((p.x - b.left()) / size.x, (p.y - b.top()) / size.y)
    }

    #[must_use]
    pub const fn kind_label(&self) -> &'static str {
        match self {
            Self::Quad(_) => "Quad",
            Self::Triangle(_) => "Triangle",
            Self::Ellipse { .. } => "Cercle",
            Self::Polygon(_) => "Forme libre",
        }
    }

    #[must_use]
    pub const fn icon(&self) -> &'static str {
        match self {
            Self::Quad(_) => icon::SQUARE,
            Self::Triangle(_) => icon::TRIANGLE,
            Self::Ellipse { .. } => icon::CIRCLE,
            Self::Polygon(_) => icon::POLYGON,
        }
    }
}

fn set_point(points: &mut [Pos2], index: usize, pos: Pos2) {
    if let Some(p) = points.get_mut(index) {
        *p = pos;
    }
}

/// Point of a quad at (u, v), corners in order TL, TR, BR, BL.
#[must_use]
pub fn bilinear(c: &[Pos2; 4], uv: Pos2) -> Pos2 {
    let top = c[0] + (c[1] - c[0]) * uv.x;
    let bottom = c[3] + (c[2] - c[3]) * uv.x;
    top + (bottom - top) * uv.y
}

/// (u, v) of a stage point in a quad, by Newton steps on `bilinear`.
#[must_use]
fn inverse_bilinear(c: &[Pos2; 4], p: Pos2) -> Pos2 {
    let mut uv = Pos2::new(0.5, 0.5);
    for _ in 0..12 {
        let error = bilinear(c, uv) - p;
        let du = (c[1] - c[0]) * (1.0 - uv.y) + (c[2] - c[3]) * uv.y;
        let dv = (c[3] - c[0]) * (1.0 - uv.x) + (c[2] - c[1]) * uv.x;
        let det = du.x * dv.y - du.y * dv.x;
        if det.abs() < 1e-9 {
            break;
        }
        uv.x -= (error.x * dv.y - error.y * dv.x) / det;
        uv.y -= (du.x * error.y - du.y * error.x) / det;
    }
    uv
}

impl Surface {
    #[must_use]
    pub fn new(name: &str, shape: Shape) -> Self {
        Self {
            name: name.to_owned(),
            shape,
            mask: false,
            locked: false,
            cutouts: Vec::new(),
        }
    }

    /// Whether a stage point is on the projected part of the surface:
    /// inside the shape and outside every cut-out.
    #[must_use]
    pub fn covers(&self, p: Pos2) -> bool {
        if !self.shape.contains(p) {
            return false;
        }
        let uv = self.shape.stage_to_local(p);
        !self.cutouts.iter().any(|c| c.contains(uv))
    }

    /// Stage outline of each cut-out, following the warp of the surface.
    #[must_use]
    pub fn cutout_outlines(&self) -> Vec<Vec<Pos2>> {
        self.cutouts.iter().map(|c| densify(&c.points).into_iter().map(|uv| self.shape.local_to_stage(uv)).collect()).collect()
    }
}

/// Adds points along each edge so a straight edge in surface coordinates
/// can bend with a warped quad.
#[must_use]
pub fn densify(points: &[Pos2]) -> Vec<Pos2> {
    const STEPS: usize = 8;
    let mut out = Vec::with_capacity(points.len() * STEPS);
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        for s in 0..STEPS {
            #[allow(clippy::cast_precision_loss)] // 8 steps
            let t = s as f32 / STEPS as f32;
            out.push(*a + (b - *a) * t);
        }
    }
    out
}

/// New shapes are created around this stage point.
const NEW_AT: Pos2 = Pos2::new(10.0, 6.0);

/// A fresh shape of each kind, ready to be dragged into place.
#[must_use]
pub fn new_shape(kind: &str) -> Shape {
    let c = NEW_AT;
    match kind {
        "triangle" => Shape::Triangle([
            c + Vec2::new(0.0, -1.5),
            c + Vec2::new(1.6, 1.2),
            c + Vec2::new(-1.6, 1.2),
        ]),
        "cercle" => Shape::Ellipse {
            center: c,
            radius: Vec2::new(1.5, 1.5),
        },
        _ => Shape::Quad([
            c + Vec2::new(-2.0, -1.2),
            c + Vec2::new(2.0, -1.2),
            c + Vec2::new(2.0, 1.2),
            c + Vec2::new(-2.0, 1.2),
        ]),
    }
}

/// Demo surfaces: the LED screen content, a warped quad on a side wall, a
/// pyramid, a balloon and a mask.
#[must_use]
pub fn demo() -> Vec<Surface> {
    let mut mask = Surface::new(
        "Masque poutre",
        Shape::Quad([
            Pos2::new(15.0, 1.9),
            Pos2::new(19.6, 1.7),
            Pos2::new(19.6, 2.2),
            Pos2::new(15.0, 2.4),
        ]),
    );
    mask.mask = true;
    let mut wall = Surface::new(
        "Mur gauche",
        Shape::Quad([
            Pos2::new(0.6, 0.7),
            Pos2::new(4.9, 1.1),
            Pos2::new(4.7, 3.7),
            Pos2::new(0.8, 4.1),
        ]),
    );
    // A door in the wall that must stay dark.
    wall.cutouts.push(Cutout {
        points: vec![Pos2::new(0.62, 0.45), Pos2::new(0.84, 0.45), Pos2::new(0.84, 1.0), Pos2::new(0.62, 1.0)],
    });
    vec![
        Surface::new(
            "Écran central",
            Shape::Quad([
                Pos2::new(5.6, 0.8),
                Pos2::new(14.4, 0.8),
                Pos2::new(14.4, 3.6),
                Pos2::new(5.6, 3.6),
            ]),
        ),
        wall,
        Surface::new(
            "Pyramide",
            Shape::Triangle([
                Pos2::new(17.3, 0.5),
                Pos2::new(19.6, 4.0),
                Pos2::new(15.0, 4.0),
            ]),
        ),
        // Not inside any output: only the LED bars and wash sample it.
        Surface::new(
            "Contenu LED (pixel mapping)",
            Shape::Quad([
                Pos2::new(1.3, 4.5),
                Pos2::new(18.7, 4.5),
                Pos2::new(18.7, 7.9),
                Pos2::new(1.3, 7.9),
            ]),
        ),
        mask,
    ]
}

/// Surfaces tab: layers from top to bottom, with order controls.
pub fn surface_list(ui: &mut Ui, show: &mut Show) {
    section_header(
        ui,
        "Surfaces · calques (le haut passe devant)",
        Some(show.surfaces.len()),
    );
    let mut action: Option<(usize, i32)> = None;
    for index in (0..show.surfaces.len()).rev() {
        let selected = show.focus == Focus::Surface(index);
        let visible = show.live.get(Setting::SurfaceVisible(index)) != Some(&Value::Flag(false));
        let media = show
            .live
            .media(Setting::SurfaceMedia(index))
            .and_then(|m| show.library.get(m))
            .map(|m| m.name.clone());
        ui.horizontal(|ui| {
            let s = &show.surfaces[index];
            let detail = if s.mask {
                "masque".to_owned()
            } else {
                media.unwrap_or_else(|| "vide".to_owned())
            };
            let text = RichText::new(format!("{}  {}", s.shape.icon(), s.name))
                .color(if selected { theme::ACCENT } else { theme::TEXT });
            let clicked = ui
                .add(egui::Button::selectable(selected, text))
                .on_hover_text("Clic : sélectionner et régler")
                .clicked();
            ui.label(RichText::new(detail).small().color(theme::TEXT_FAINT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let eye = if visible { icon::EYE } else { icon::EYE_SLASH };
                if icon_button(
                    ui,
                    eye,
                    "Afficher / masquer (mémorisé dans la scène)",
                    false,
                )
                .clicked()
                {
                    show.live
                        .set(Setting::SurfaceVisible(index), Value::Flag(!visible));
                }
                if icon_button(ui, icon::ARROW_DOWN, "Descendre d'un calque", false).clicked() {
                    action = Some((index, -1));
                }
                if icon_button(ui, icon::ARROW_UP, "Monter d'un calque", false).clicked() {
                    action = Some((index, 1));
                }
            });
            if clicked {
                show.focus = Focus::Surface(index);
            }
        });
    }
    if let Some((index, direction)) = action {
        move_layer(show, index, direction);
    }
    ui.add_space(theme::UNIT * 0.5);
    ui.horizontal(|ui| {
        for (kind, glyph, tip) in [
            ("quad", icon::SQUARE, "Ajouter un quad (Q)"),
            ("triangle", icon::TRIANGLE, "Ajouter un triangle"),
            ("cercle", icon::CIRCLE, "Ajouter un cercle"),
        ] {
            if icon_button(ui, glyph, tip, false).clicked() {
                add_surface(show, kind);
            }
        }
        if icon_button(ui, icon::FILE_ARROW_DOWN, "Importer des formes SVG", false).clicked() {
            crate::svg::import_with_dialog(show);
        }
        if icon_button(
            ui,
            icon::FILE_ARROW_UP,
            "Exporter les surfaces en SVG",
            false,
        )
        .clicked()
        {
            crate::svg::export_with_dialog(show);
        }
    });
    ui.label(
        RichText::new(
            "Glisse un média de l'onglet Médias sur une surface du plan pour le jouer dessus.",
        )
        .small()
        .color(theme::TEXT_FAINT),
    );
}

/// Adds a new surface on top and selects it.
pub fn add_surface(show: &mut Show, kind: &str) {
    let number = show.surfaces.len() + 1;
    let shape = new_shape(kind);
    let name = format!("{} {number}", shape.kind_label());
    show.add_surface(Surface::new(&name, shape));
}

/// Moves a surface one layer up (+1) or down (-1), keeping it selected.
pub fn move_layer(show: &mut Show, index: usize, direction: i32) {
    let target = if direction > 0 {
        index + 1
    } else {
        index.wrapping_sub(1)
    };
    if target < show.surfaces.len() {
        show.swap_surfaces(index, target);
        show.focus = Focus::Surface(target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_quad() -> Shape {
        Shape::Quad([
            Pos2::new(0.0, 0.0),
            Pos2::new(2.0, 0.0),
            Pos2::new(2.0, 1.0),
            Pos2::new(0.0, 1.0),
        ])
    }

    #[test]
    fn points_inside_and_outside_a_quad() {
        let quad = unit_quad();
        assert!(quad.contains(Pos2::new(1.0, 0.5)));
        assert!(!quad.contains(Pos2::new(3.0, 0.5)));
        assert!(quad.stage_to_local(Pos2::new(1.0, 0.5)).distance(Pos2::new(0.5, 0.5)) < 1e-4);
    }

    #[test]
    fn local_coordinates_follow_a_warped_quad() {
        let mut quad = unit_quad();
        quad.set_handle(2, Pos2::new(3.0, 2.0));
        for uv in [Pos2::new(0.2, 0.7), Pos2::new(0.9, 0.1), Pos2::new(0.5, 0.5)] {
            let back = quad.stage_to_local(quad.local_to_stage(uv));
            assert!(back.distance(uv) < 1e-3, "{uv:?} came back as {back:?}");
        }
    }

    #[test]
    fn a_cutout_removes_part_of_a_surface() {
        let mut surface = Surface::new("Mur", unit_quad());
        surface.cutouts.push(Cutout::centered());
        assert!(!surface.covers(Pos2::new(1.0, 0.5)));
        assert!(surface.covers(Pos2::new(0.2, 0.2)));
    }

    #[test]
    fn dragging_a_corner_warps_the_quad() {
        let mut quad = unit_quad();
        quad.set_handle(2, Pos2::new(3.0, 2.0));
        assert_eq!(quad.handles()[2], Pos2::new(3.0, 2.0));
        assert!(quad.contains(Pos2::new(2.4, 1.2)));
    }

    #[test]
    fn ellipse_handles_set_its_radii() {
        let mut circle = Shape::Ellipse {
            center: Pos2::new(5.0, 5.0),
            radius: Vec2::splat(1.0),
        };
        circle.set_handle(0, Pos2::new(8.0, 5.0));
        assert!(circle.contains(Pos2::new(7.5, 5.0)));
        assert!(!circle.contains(Pos2::new(5.0, 6.5)));
    }
}
