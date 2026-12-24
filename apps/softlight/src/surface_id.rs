//! What tells one surface from another while softlight runs: a number given
//! when the surface is made or its show opened, kept when the surface
//! moves to another layer, never used twice. Settings know a surface by its
//! index in the show, which changes when layers are swapped or deleted;
//! what is kept for a surface outside the show (the colours pixel mapping
//! reads, `pixel_map::Sampled`) is kept by this.
//!
//! Never saved: a show file's surfaces get new ones when it is opened.
//! Read on the window's thread and, under the application's lock, on the
//! playback thread.

use std::sync::atomic::{AtomicU64, Ordering};

/// The identity of a surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SurfaceId(u64);

impl SurfaceId {
    /// An identity no surface had yet in this run.
    #[must_use]
    pub fn fresh() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// A new identity (a surface read from a file).
impl Default for SurfaceId {
    fn default() -> Self {
        Self::fresh()
    }
}

#[cfg(test)]
mod tests {
    use crate::model::Show;
    use crate::surfaces::{Shape, Surface};
    use egui::Pos2;
    use std::path::Path;

    fn quad(x: f32) -> Surface {
        Surface::new("S", Shape::Quad([Pos2::new(x, 0.0), Pos2::new(x + 1.0, 0.0), Pos2::new(x + 1.0, 1.0), Pos2::new(x, 1.0)]))
    }

    #[test]
    fn a_surface_keeps_its_identity_when_its_layer_moves_and_no_two_share_one() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.add_surface(quad(0.0));
        show.add_surface(quad(2.0));
        let (first, second) = (show.surfaces[0].id, show.surfaces[1].id);
        assert_ne!(first, second);
        show.swap_surfaces(0, 1);
        assert_eq!((show.surfaces[0].id, show.surfaces[1].id), (second, first));
        show.duplicate_surface(0);
        assert_ne!(show.surfaces[2].id, second, "the copy is another surface");
        show.delete_surface(0);
        assert_eq!(show.surfaces[0].id, first);
    }

    #[test]
    fn surfaces_read_from_a_file_each_have_their_own() {
        let text = serde_json::to_string(&vec![quad(0.0), quad(2.0)]).unwrap();
        assert!(!text.contains("\"id\""), "never saved");
        let back: Vec<Surface> = serde_json::from_str(&text).unwrap();
        assert_ne!(back[0].id, back[1].id);
    }
}
