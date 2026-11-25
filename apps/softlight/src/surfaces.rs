//! Projection surfaces, as in MadMapper: shapes placed on the canvas that
//! each play a media. The shape is shared by the whole show (a correction
//! on site applies to every scene); what the surface plays — media,
//! effects, opacity, visibility — is a setting stored in scenes.
//!
//! Everything that draws or hits a surface reads it here, on the window's
//! thread: the plan (`canvas`, `surface_draw`), the meshes (`fine_mesh`),
//! the output views and pixel mapping (`pixel_map::color_at`, whose DMX is
//! also made by the playback thread, under the application's lock).
//! `local_to_stage` runs for every mesh vertex, so for every surface once
//! per view per frame (plan, inspector preview, each output window). With
//! a fine warp, `stage_to_local` and `covers` search for the point (Newton
//! steps, `warp::solve`) and cost more; hit tests and pixel mapping use
//! them.

use egui::{Pos2, RichText, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{Focus, Show};
use crate::surface_id::SurfaceId;
use crate::warp::{self, WarpGrid};

/// How close, in metres, a found surface position must land on the point.
const SOLVE_TOLERANCE: f32 = 1e-3;

/// The furthest a fine warp moves any point along an axis, in metres (it
/// interpolates its offsets, so never further than the greatest one).
fn reach(grid: &WarpGrid) -> f32 {
    grid.offsets.iter().fold(0.0, |most: f32, offset| most.max(offset.x.abs()).max(offset.y.abs()))
}
use crate::state::{Setting, Value};
use crate::theme;
use crate::widgets::{icon_button, section_header};

/// Geometry of a surface, in stage metres.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Shape {
    /// Corners in order: top-left, top-right, bottom-right, bottom-left.
    Quad([Pos2; 4]),
    /// Three corners.
    Triangle([Pos2; 3]),
    /// An upright ellipse: its centre, and its half width and half height.
    Ellipse {
        center: Pos2,
        radius: Vec2,
    },
    /// Any outline, for example from an SVG file.
    Polygon(Vec<Pos2>),
}

/// A projection surface: its shape, holes, warp, soft edge and picture
/// frame. Shared by every scene; what it plays is in the scenes' settings.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Surface {
    /// What tells it from the others while softlight runs (never saved).
    #[serde(skip)]
    pub id: SurfaceId,
    /// Name shown to the user.
    pub name: String,
    /// The outline, in stage metres.
    pub shape: Shape,
    /// Masks draw black over everything below them.
    pub mask: bool,
    /// Its shape cannot be changed on the plan, and it cannot be deleted.
    pub locked: bool,
    /// Parts of this surface that are not projected (a door, a window…).
    pub cutouts: Vec<Cutout>,
    /// Fine warp, for curved or uneven supports.
    pub warp: Option<WarpGrid>,
    /// Width of the soft edge, as a part of the surface (0 = sharp edge).
    pub feather: f32,
    /// Which part of the picture is shown, and how it is turned.
    pub frame: PictureFrame,
}

pub use crate::picture_fit::{Fit, PictureFrame};

/// A hole in one surface, drawn like a quad or point by point. Its points
/// are in the surface's own coordinates (0..1 across it), so the hole
/// follows when the surface is moved or warped.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Cutout {
    /// The hole's outline, in surface coordinates (0..1).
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
    let Some(&last) = points.last() else { return false };
    let mut inside = false;
    // Each edge, from the point before (the last one, first) to this one.
    let mut b = last;
    for &a in points {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        b = a;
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

    /// The rectangle around the shape (its warp aside), without allocating:
    /// the plan's caption counts what lies outside the stage every frame.
    #[must_use]
    pub fn bounds(&self) -> egui::Rect {
        let around = |points: &[Pos2]| points.iter().fold(egui::Rect::NOTHING, |r, p| r.union(egui::Rect::from_min_max(*p, *p)));
        match self {
            Self::Quad(p) => around(p),
            Self::Triangle(p) => around(p),
            Self::Polygon(p) => around(p),
            Self::Ellipse { center, radius } => egui::Rect::from_center_size(*center, *radius * 2.0),
        }
    }

    /// The outline as points, for drawing and SVG export (a new list each
    /// time: hit tests use `contains`, which allocates nothing).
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

    /// Whether a stage point is inside the shape (even-odd rule; an
    /// ellipse exactly). Allocates nothing: pixel mapping asks it for every
    /// pixel of every LED bar, every frame (`Surface::covers`).
    #[must_use]
    pub fn contains(&self, p: Pos2) -> bool {
        match self {
            Self::Quad(points) => point_in_polygon(points, p),
            Self::Triangle(points) => point_in_polygon(points, p),
            Self::Polygon(points) => point_in_polygon(points, p),
            Self::Ellipse { center, radius } => {
                if radius.x <= 0.0 || radius.y <= 0.0 {
                    return false;
                }
                let d = p - *center;
                (d.x / radius.x).powi(2) + (d.y / radius.y).powi(2) <= 1.0
            }
        }
    }

    /// Stage position of a point given in the shape's own coordinates
    /// (0..1 across it). A quad is laid in perspective.
    #[must_use]
    pub fn local_to_stage(&self, uv: Pos2) -> Pos2 {
        match self {
            Self::Quad(c) => warp::quad_point(c, uv),
            other => {
                let b = other.bounds();
                Pos2::new(b.left() + uv.x * b.width(), b.top() + uv.y * b.height())
            }
        }
    }

    /// The shape's own coordinates (0..1 across it) of a stage point.
    #[must_use]
    pub fn stage_to_local(&self, p: Pos2) -> Pos2 {
        match self {
            Self::Quad(c) => {
                let uv = warp::quad_uv(c, p);
                // A twisted quad can make the solver diverge: fall back to
                // the bounds, which is always defined.
                if uv.x.is_finite() && uv.y.is_finite() { uv } else { self.bounds_local(p) }
            }
            _ => self.bounds_local(p),
        }
    }

    /// Position of a point across the shape's bounds (0..1), without
    /// allocating.
    fn bounds_local(&self, p: Pos2) -> Pos2 {
        let b = self.bounds();
        let size = b.size().max(Vec2::splat(1e-3));
        Pos2::new((p.x - b.left()) / size.x, (p.y - b.top()) / size.y)
    }

    /// Real width per height of the shape: for a quad, its average edges
    /// (so a quad seen in perspective keeps the wall's proportions).
    #[must_use]
    pub fn physical_aspect(&self) -> f32 {
        let aspect = match self {
            Self::Quad(c) => (c[0].distance(c[1]) + c[3].distance(c[2])) / (c[0].distance(c[3]) + c[1].distance(c[2])).max(1e-3),
            other => {
                let b = other.bounds();
                b.width() / b.height().max(1e-3)
            }
        };
        aspect.max(1e-3)
    }

    /// Moves and stretches the shape to fill `rect` exactly; a quad becomes
    /// that rectangle.
    pub fn fit_into(&mut self, rect: egui::Rect) {
        let from = self.bounds();
        let size = from.size().max(Vec2::splat(1e-3));
        let map = |p: Pos2| rect.min + (p - from.min) / size * rect.size();
        match self {
            Self::Quad(c) => *c = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()],
            Self::Triangle(p) => p.iter_mut().for_each(|q| *q = map(*q)),
            Self::Polygon(p) => p.iter_mut().for_each(|q| *q = map(*q)),
            Self::Ellipse { center, radius } => {
                *center = rect.center();
                *radius = rect.size() / 2.0;
            }
        }
    }

    /// The outline in the shape's own coordinates.
    #[must_use]
    pub fn local_outline(&self) -> Vec<Pos2> {
        match self {
            Self::Quad(_) => vec![Pos2::ZERO, Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)],
            other => {
                let outline = other.outline();
                let b = egui::Rect::from_points(&outline);
                let size = b.size().max(Vec2::splat(1e-3));
                outline.iter().map(|p| Pos2::new((p.x - b.left()) / size.x, (p.y - b.top()) / size.y)).collect()
            }
        }
    }

    /// Whether a point in the shape's own coordinates (0..1 across it) is
    /// inside it: `local_outline` without allocating, for `Surface::covers`.
    #[must_use]
    pub fn contains_local(&self, uv: Pos2) -> bool {
        match self {
            Self::Quad(_) => (0.0..=1.0).contains(&uv.x) && (0.0..=1.0).contains(&uv.y),
            other => {
                let b = other.bounds();
                let size = b.size().max(Vec2::splat(1e-3));
                other.contains(b.min + uv.to_vec2() * size)
            }
        }
    }

    /// Name of the shape's kind, shown to the user.
    #[must_use]
    pub const fn kind_label(&self) -> &'static str {
        match self {
            Self::Quad(_) => "Quad",
            Self::Triangle(_) => "Triangle",
            Self::Ellipse { .. } => "Cercle",
            Self::Polygon(_) => "Forme libre",
        }
    }

    /// Icon of the shape's kind, for lists.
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
    /// A plain surface: not a mask, unlocked, no hole, warp or soft edge,
    /// picture stretched.
    #[must_use]
    pub fn new(name: &str, shape: Shape) -> Self {
        Self {
            id: SurfaceId::fresh(),
            name: name.to_owned(),
            shape,
            mask: false,
            locked: false,
            cutouts: Vec::new(),
            warp: None,
            feather: 0.0,
            frame: PictureFrame::default(),
        }
    }

    /// The fine warp, if one is set and moved.
    fn active_warp(&self) -> Option<&WarpGrid> {
        self.warp.as_ref().filter(|g| !g.is_flat())
    }

    /// Stage position of a point in the surface's own coordinates (0..1),
    /// with the perspective and the fine warp.
    #[must_use]
    pub fn local_to_stage(&self, uv: Pos2) -> Pos2 {
        let base = self.shape.local_to_stage(uv);
        self.warp.as_ref().map_or(base, |g| base + g.offset_at(uv))
    }

    /// The surface's own coordinates (0..1) of a stage point. With a fine
    /// warp the point is searched for (`warp::solve`); when the search
    /// fails, the answer without the warp is kept.
    #[must_use]
    pub fn stage_to_local(&self, p: Pos2) -> Pos2 {
        let start = self.shape.stage_to_local(p);
        let Some(_) = self.active_warp() else { return start };
        let uv = warp::solve(|uv| self.local_to_stage(uv), p, start);
        // Keep the answer only if it really lands on the point.
        let found = uv.x.is_finite() && uv.y.is_finite() && self.local_to_stage(uv).distance(p) < SOLVE_TOLERANCE;
        if found { uv } else { start }
    }

    /// The outline on stage, following the fine warp.
    #[must_use]
    pub fn stage_outline(&self) -> Vec<Pos2> {
        match self.active_warp() {
            Some(_) => densify(&self.shape.local_outline()).into_iter().map(|uv| self.local_to_stage(uv)).collect(),
            None => self.shape.outline(),
        }
    }

    /// Whether a stage point is on the projected part of the surface:
    /// inside the shape and outside every cut-out.
    #[must_use]
    pub fn covers(&self, p: Pos2) -> bool {
        self.covered_at(p).is_some()
    }

    /// The surface's own coordinates (0..1) of a stage point on its
    /// projected part (`covers`), `None` elsewhere: for those who need both,
    /// without searching for the point twice (a fine warp searches).
    #[must_use]
    pub fn covered_at(&self, p: Pos2) -> Option<Pos2> {
        // Too far for even the most moved point of a fine warp: no search.
        let near = |grid: &WarpGrid| self.shape.bounds().expand(reach(grid) + SOLVE_TOLERANCE).contains(p);
        if !self.active_warp().map_or_else(|| self.shape.contains(p), near) {
            return None;
        }
        let uv = self.stage_to_local(p);
        if self.active_warp().is_some() && !self.shape.contains_local(uv) {
            return None;
        }
        (!self.cutouts.iter().any(|c| c.contains(uv))).then_some(uv)
    }

    /// Stage outline of each cut-out, following the warp of the surface.
    #[must_use]
    pub fn cutout_outlines(&self) -> Vec<Vec<Pos2>> {
        self.cutouts.iter().map(|c| densify(&c.points).into_iter().map(|uv| self.local_to_stage(uv)).collect()).collect()
    }

    /// Stage positions of the fine warp's points.
    #[must_use]
    pub fn warp_points(&self) -> Vec<Pos2> {
        self.warp.as_ref().map_or_else(Vec::new, |g| (0..g.offsets.len()).map(|i| self.local_to_stage(g.point_uv(i))).collect())
    }

    /// Moves one point of the fine warp to a stage position.
    pub fn set_warp_point(&mut self, index: usize, to: Pos2) {
        let Some(grid) = &self.warp else { return };
        let base = self.shape.local_to_stage(grid.point_uv(index));
        if let Some(offset) = self.warp.as_mut().and_then(|g| g.offsets.get_mut(index)) {
            *offset = to - base;
        }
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

/// A fresh shape of each kind around the stage point `c`, ready to be
/// dragged into place. Sizes are in metres whatever the stage.
#[must_use]
pub fn new_shape(kind: &str, c: Pos2) -> Shape {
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

/// Demo surfaces: the central screen, the left wall (a quad seen at an
/// angle, with a door cut out), a pyramid, the content the LED bars sample
/// and a mask over a structural beam ("poutre").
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
            let Some(s) = show.surfaces.get(index) else { return };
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
                if let Some(surface) = show.surfaces.get_mut(index) {
                    crate::widgets::lock_button(ui, &mut surface.locked);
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
    let editable = show.layout_editable();
    if let Some((index, direction)) = action.filter(|_| editable) {
        move_layer(show, index, direction);
    }
    ui.add_space(theme::UNIT * 0.5);
    ui.add_enabled_ui(editable, |ui| ui.horizontal(|ui| {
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
            crate::svg::import_with_dialog(ui.ctx());
        }
        if icon_button(
            ui,
            icon::FILE_ARROW_UP,
            "Exporter les surfaces en SVG",
            false,
        )
        .clicked()
        {
            crate::svg::export_with_dialog(ui.ctx());
        }
    }));
    ui.label(
        RichText::new(
            "Glisse un média de l'onglet Médias sur une surface du plan pour le jouer dessus.",
        )
        .small()
        .color(theme::TEXT_FAINT),
    );
}

/// Adds a new surface on top, in the middle of the plan's view
/// (`Show::new_item_center`), and selects it.
pub fn add_surface(show: &mut Show, kind: &str) {
    let number = show.surfaces.len() + 1;
    let shape = new_shape(kind, show.new_item_center());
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
    fn a_new_surface_lands_in_the_middle_of_the_view() {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        show.stage = crate::model::Stage::new(40.0, 20.0);
        add_surface(&mut show, "quad");
        assert!(show.surfaces[0].shape.bounds().center().distance(Pos2::new(20.0, 10.0)) < 1e-4, "no view yet: the stage's middle");
        show.aids.view_center = Some(Pos2::new(31.0, 4.0));
        for kind in ["quad", "triangle", "cercle"] {
            add_surface(&mut show, kind);
            let bounds = show.surfaces.last().map(|s| s.shape.bounds()).unwrap();
            assert!((bounds.center().x - 31.0).abs() < 1e-4 && (bounds.center().y - 4.0).abs() < 0.2, "{kind}: {bounds:?}");
        }
        assert!((show.surfaces[1].shape.bounds().width() - 4.0).abs() < 1e-4, "sizes stay in metres");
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
    fn points_far_from_a_fine_warp_are_refused_as_the_search_would() {
        let mut surface = Surface::new("Mur", Shape::Quad([Pos2::new(1.0, 0.0), Pos2::new(3.0, 0.2), Pos2::new(4.0, 2.0), Pos2::new(0.0, 2.3)]));
        let mut grid = WarpGrid::new(4, 3);
        for (offset, (x, y)) in grid.offsets.iter_mut().zip([(-0.2, 0.1), (0.3, -0.1), (0.0, 0.25), (0.15, 0.0)].into_iter().cycle()) {
            *offset = Vec2::new(x, y);
        }
        surface.warp = Some(grid);
        for (col, row) in (0..60u8).flat_map(|col| (0..40u8).map(move |row| (col, row))) {
            let p = Pos2::new(f32::from(col) * 0.1 - 1.0, f32::from(row) * 0.1 - 1.0);
            let uv = surface.stage_to_local(p);
            let searched = surface.shape.contains_local(uv).then_some(uv);
            assert_eq!(surface.covered_at(p), searched, "{p:?}");
        }
    }

    #[test]
    fn dragging_a_corner_warps_the_quad() {
        let mut quad = unit_quad();
        quad.set_handle(2, Pos2::new(3.0, 2.0));
        assert_eq!(quad.handles()[2], Pos2::new(3.0, 2.0));
        assert!(quad.contains(Pos2::new(2.4, 1.2)));
    }

    #[test]
    fn hit_tests_without_allocating_agree_with_the_drawn_outline() {
        let shapes = [
            unit_quad(),
            Shape::Triangle([Pos2::new(0.0, 0.0), Pos2::new(3.0, 0.5), Pos2::new(1.0, 2.0)]),
            Shape::Polygon(vec![Pos2::new(0.0, 0.0), Pos2::new(2.0, 0.0), Pos2::new(2.0, 2.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 2.0)]),
            Shape::Ellipse { center: Pos2::new(1.0, 1.0), radius: Vec2::new(1.0, 0.6) },
        ];
        let points = [Pos2::new(0.5, 0.3), Pos2::new(1.0, 1.5), Pos2::new(1.9, 0.2), Pos2::new(2.5, 1.0), Pos2::new(-0.2, 0.5), Pos2::new(1.0, 0.9)];
        for shape in &shapes {
            for p in points {
                assert_eq!(shape.contains(p), point_in_polygon(&shape.outline(), p), "{shape:?} at {p:?}");
                let uv = shape.stage_to_local(p);
                assert_eq!(shape.contains_local(uv), point_in_polygon(&shape.local_outline(), uv), "{shape:?} at {uv:?}");
            }
        }
        assert!(!point_in_polygon(&[], Pos2::ZERO), "no outline, nothing inside");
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
