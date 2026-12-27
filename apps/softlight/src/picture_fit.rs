//! How a media's picture is laid inside its surface, as in MadMapper:
//! stretched to the surface, filling it (cropping what sticks out), or
//! whole inside it (black bars), then zoomed, shifted and turned. The
//! picture keeps its own shape (a 4:3 photo stays 4:3) except when
//! stretched. The graphics card applies it (see the correction shader), so
//! what is drawn and what pixel-mapped fixtures read always agree.
//!
//! Kept in `Surface::frame`. `layers` turns it into the correction pass's
//! inputs for every surface every frame (`picture_size`); the frame
//! controls (`surface_fit_ui`, in the surface inspector and the plan's
//! menu) change it.

use egui::Vec2;

/// How the picture meets the surface's shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Fit {
    /// Distorted to the surface's exact shape.
    Stretch,
    /// Covers the whole surface; what sticks out is cut.
    Fill,
    /// Shown whole; what is below shows where shapes differ.
    Contain,
}

impl Fit {
    /// Every fit, in the order offered.
    pub const ALL: [Self; 3] = [Self::Stretch, Self::Fill, Self::Contain];

    /// Name shown to the user.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Stretch => "Étirer",
            Self::Fill => "Remplir",
            Self::Contain => "Entière",
        }
    }

    /// One sentence for the user, shown on hover.
    #[must_use]
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::Stretch => "L'image prend exactement la forme de la surface (elle peut être déformée).",
            Self::Fill => "L'image garde ses proportions et couvre toute la surface ; ce qui dépasse est coupé.",
            Self::Contain => "L'image garde ses proportions et se voit en entier ; le reste laisse voir ce qui est dessous.",
        }
    }
}

/// Which part of the picture a surface shows, shared by every scene like
/// the shape.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PictureFrame {
    /// How the picture meets the surface's shape.
    pub fit: Fit,
    /// 1 shows the fitted picture; 2 shows half of it, twice as big.
    pub zoom: f32,
    /// Shift of the picture, as a part of its size.
    pub offset: Vec2,
    /// Turn of the picture, in degrees.
    pub rotation: f32,
}

impl Default for PictureFrame {
    fn default() -> Self {
        Self { fit: Fit::Stretch, zoom: 1.0, offset: Vec2::ZERO, rotation: 0.0 }
    }
}

impl PictureFrame {
    /// Whether nothing is set: stretched, no zoom, shift or turn.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// Size of the picture in the surface's own measure (the surface is
    /// `surface_aspect` wide and 1 high), for a picture `picture_aspect`
    /// wide per 1 high.
    #[must_use]
    pub fn picture_size(&self, surface_aspect: f32, picture_aspect: f32) -> Vec2 {
        let (s, p) = (surface_aspect.max(1e-3), picture_aspect.max(1e-3));
        match self.fit {
            Fit::Stretch => Vec2::new(s, 1.0),
            Fit::Fill if p > s => Vec2::new(p, 1.0),
            Fit::Fill => Vec2::new(s, s / p),
            Fit::Contain if p > s => Vec2::new(s, s / p),
            Fit::Contain => Vec2::new(p, 1.0),
        }
    }

    /// Point of the picture (0..1, y down; outside, what is below shows) shown at
    /// surface coordinates `uv`: the same sum as the correction shader,
    /// kept here so tests check it.
    #[cfg(test)]
    #[must_use]
    pub fn picture_uv(&self, uv: egui::Pos2, surface_aspect: f32, picture_aspect: f32) -> egui::Pos2 {
        let size = self.picture_size(surface_aspect, picture_aspect);
        let p = (uv - egui::Pos2::new(0.5, 0.5)) * Vec2::new(surface_aspect, 1.0);
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let turned = Vec2::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos) / self.zoom.max(0.05);
        egui::Pos2::new(turned.x / size.x + 0.5 + self.offset.x, turned.y / size.y + 0.5 + self.offset.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Pos2;

    fn frame(fit: Fit) -> PictureFrame {
        PictureFrame { fit, ..PictureFrame::default() }
    }

    #[test]
    fn stretching_maps_the_surface_onto_the_whole_picture() {
        let f = frame(Fit::Stretch);
        assert!(f.picture_uv(Pos2::new(0.0, 0.0), 2.0, 1.0).distance(Pos2::ZERO) < 1e-5);
        assert!(f.picture_uv(Pos2::new(1.0, 1.0), 2.0, 1.0).distance(Pos2::new(1.0, 1.0)) < 1e-5);
    }

    #[test]
    fn filling_crops_a_wide_picture_on_the_sides() {
        // A 2:1 picture on a square surface: only the middle half shows.
        let f = frame(Fit::Fill);
        assert!((f.picture_uv(Pos2::new(0.0, 0.5), 1.0, 2.0).x - 0.25).abs() < 1e-5);
        assert!((f.picture_uv(Pos2::new(1.0, 0.5), 1.0, 2.0).x - 0.75).abs() < 1e-5);
        assert!((f.picture_uv(Pos2::new(0.5, 0.0), 1.0, 2.0).y - 0.0).abs() < 1e-5);
    }

    #[test]
    fn containing_adds_bars_above_and_below_a_wide_picture() {
        let f = frame(Fit::Contain);
        let top = f.picture_uv(Pos2::new(0.5, 0.0), 1.0, 2.0);
        assert!(top.y < 0.0, "the top of the surface is outside the picture, got {top:?}");
        assert!((f.picture_uv(Pos2::new(0.0, 0.5), 1.0, 2.0).x).abs() < 1e-5);
    }

    #[test]
    fn a_quarter_turn_keeps_a_square_picture_square() {
        let f = PictureFrame { rotation: 90.0, ..frame(Fit::Stretch) };
        let corner = f.picture_uv(Pos2::new(1.0, 0.5), 1.0, 1.0);
        assert!(corner.distance(Pos2::new(0.5, 1.0)) < 1e-5, "{corner:?}");
    }
}
