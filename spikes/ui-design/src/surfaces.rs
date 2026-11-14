//! Projection surfaces, as in MadMapper: shapes placed on the canvas that
//! each show a picture, stacked in layer order. A quad's four corners can
//! be dragged to fit a real wall, screen or object; a mask hides what is
//! under it. Shapes can come from SVG files.

use egui::{Color32, Pos2, RichText, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{Focus, Show};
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

/// What a surface shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Content {
    /// The picture currently playing on a grid track.
    Track(usize),
    /// One library entry, always playing.
    Media(usize),
    /// A flat colour.
    Color(Color32),
}

#[derive(Debug, Clone)]
pub struct Surface {
    pub name: String,
    pub shape: Shape,
    pub content: Content,
    pub opacity: f32,
    /// Masks draw black over everything below them.
    pub mask: bool,
    pub visible: bool,
    pub locked: bool,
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
        let points = self.outline();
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

impl Surface {
    #[must_use]
    pub fn new(name: &str, shape: Shape, content: Content) -> Self {
        Self {
            name: name.to_owned(),
            shape,
            content,
            opacity: 1.0,
            mask: false,
            visible: true,
            locked: false,
        }
    }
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

/// Demo surfaces: a warped quad on a side wall, a triangle, a circle and a mask.
#[must_use]
pub fn demo(library: &[crate::media::Media]) -> Vec<Surface> {
    let find = |name: &str| library.iter().position(|m| m.name == name);
    let content = |name: &str| find(name).map_or(Content::Color(theme::ACCENT), Content::Media);
    let mut mask = Surface::new(
        "Masque poutre",
        Shape::Quad([
            Pos2::new(15.0, 1.9),
            Pos2::new(19.6, 1.7),
            Pos2::new(19.6, 2.2),
            Pos2::new(15.0, 2.4),
        ]),
        Content::Color(Color32::BLACK),
    );
    mask.mask = true;
    vec![
        Surface::new(
            "Mur gauche",
            Shape::Quad([
                Pos2::new(0.6, 0.7),
                Pos2::new(4.9, 1.1),
                Pos2::new(4.7, 3.7),
                Pos2::new(0.8, 4.1),
            ]),
            Content::Track(0),
        ),
        Surface::new(
            "Pyramide",
            Shape::Triangle([
                Pos2::new(17.3, 0.5),
                Pos2::new(19.6, 4.0),
                Pos2::new(15.0, 4.0),
            ]),
            content("Grille"),
        ),
        Surface::new(
            "Ballon",
            Shape::Ellipse {
                center: Pos2::new(18.7, 5.6),
                radius: Vec2::new(0.9, 0.9),
            },
            content("Plasma"),
        ),
        mask,
    ]
}

/// Side bar section: surfaces from top layer to bottom, with order controls.
pub fn surface_list(ui: &mut Ui, show: &mut Show) {
    section_header(ui, "Surfaces · calques", Some(show.surfaces.len()));
    let mut action: Option<(usize, i32)> = None;
    for index in (0..show.surfaces.len()).rev() {
        let selected = show.focus == Focus::Surface(index);
        ui.horizontal(|ui| {
            let s = &mut show.surfaces[index];
            let tag = if s.mask { " · masque" } else { "" };
            let text = RichText::new(format!("{}  {}{tag}", s.shape.icon(), s.name))
                .color(if selected { theme::ACCENT } else { theme::TEXT });
            let row = ui.add(
                egui::Button::selectable(selected, text)
                    .min_size(Vec2::new(0.0, theme::ROW_HEIGHT)),
            );
            let clicked = row
                .on_hover_text("Clic : sélectionner · les calques du haut passent devant")
                .clicked();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let eye = if s.visible {
                    icon::EYE
                } else {
                    icon::EYE_SLASH
                };
                if icon_button(ui, eye, "Afficher / masquer", false).clicked() {
                    s.visible = !s.visible;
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
}

/// Adds a new surface on top and selects it.
pub fn add_surface(show: &mut Show, kind: &str) {
    let number = show.surfaces.len() + 1;
    let shape = new_shape(kind);
    let name = format!("{} {number}", shape.kind_label());
    show.surfaces
        .push(Surface::new(&name, shape, Content::Track(0)));
    show.focus = Focus::Surface(show.surfaces.len() - 1);
}

/// Moves a surface one layer up (+1) or down (-1), keeping it selected.
pub fn move_layer(show: &mut Show, index: usize, direction: i32) {
    let target = if direction > 0 {
        index + 1
    } else {
        index.wrapping_sub(1)
    };
    if target < show.surfaces.len() {
        show.surfaces.swap(index, target);
        show.focus = Focus::Surface(target);
    }
}

/// Removes a surface and clears the focus.
pub fn delete_surface(show: &mut Show, index: usize) {
    if index < show.surfaces.len() {
        show.surfaces.remove(index);
        show.focus = Focus::Fixtures;
    }
}

/// Copies a surface slightly offset, on top.
pub fn duplicate_surface(show: &mut Show, index: usize) {
    if let Some(mut copy) = show.surfaces.get(index).cloned() {
        copy.name = format!("{} (copie)", copy.name);
        copy.shape.translate(Vec2::new(0.5, 0.5));
        show.surfaces.push(copy);
        show.focus = Focus::Surface(show.surfaces.len() - 1);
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

    #[test]
    fn translate_moves_every_point() {
        let mut tri = Shape::Triangle([Pos2::ZERO, Pos2::new(1.0, 0.0), Pos2::new(0.0, 1.0)]);
        tri.translate(Vec2::new(2.0, 3.0));
        assert_eq!(tri.handles()[0], Pos2::new(2.0, 3.0));
    }
}
