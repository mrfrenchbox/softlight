//! « Essayer »: media chosen for surfaces that show on the plan only, until
//! « Envoyer » plays them for the public. Decided with the user on
//! 24 December 2026 (`docs/roadmap.md`, 2.1).
//!
//! A trial never touches `Show::live` nor `Show::output`: the video
//! outputs, the pixel mapping and the DMX do not know of it. The plan alone
//! reads it (`surface_draw::draw_surfaces`), through pictures of its own
//! (`layers/trial.rs`); its videos have their own viewer
//! (`Viewer::Trial`). « Envoyer » is then the same gesture as a click in the
//! grid.
//!
//! The media grid fills it (`media_grid`), `trial_bar` draws the line at the
//! bottom of the plan, on the window's thread. Never saved.

use egui::{CornerRadius, Rect, RichText, Ui};
use egui_phosphor::regular as icon;

use crate::model::Show;
use crate::state::{Setting, Value};
use crate::surface_id::SurfaceId;
use crate::theme;

/// The width kept for the line at the bottom of the plan.
const BAR: egui::Vec2 = egui::Vec2::new(620.0, 40.0);

/// What is tried, surface by surface (`None`: no media).
#[derive(Debug, Clone, Default)]
pub struct MediaTrial(Vec<(SurfaceId, Option<usize>)>);

impl Show {
    /// Tries `media` on these surfaces (indices): only the plan shows it.
    pub fn try_media(&mut self, surfaces: &[usize], media: Option<usize>) {
        self.stop_trying(surfaces);
        let ids = surfaces.iter().filter_map(|i| self.surfaces.get(*i)).map(|s| (s.id, media));
        self.media_trial.0.extend(ids);
    }

    /// Nothing is tried on these surfaces (indices) any more.
    pub fn stop_trying(&mut self, surfaces: &[usize]) {
        let ids: Vec<SurfaceId> = surfaces.iter().filter_map(|i| self.surfaces.get(*i)).map(|s| s.id).collect();
        self.media_trial.0.retain(|(id, _)| !ids.contains(id));
    }

    /// Lets go of the media tried from this place of the library on: they
    /// are leaving it, and others may take their places.
    pub fn stop_trying_media_from(&mut self, place: usize) {
        self.media_trial.0.retain(|(_, media)| media.is_none_or(|m| m < place));
    }

    /// Nothing is tried any more.
    pub fn cancel_trial(&mut self) {
        self.media_trial.0.clear();
    }

    /// What is tried on a surface: `None` when nothing is, `Some(None)`
    /// when it is tried without media.
    #[must_use]
    pub fn tried_on(&self, surface: usize) -> Option<Option<usize>> {
        let surface = self.surfaces.get(surface).filter(|s| !s.mask)?;
        self.media_trial.0.iter().find(|(id, _)| *id == surface.id).map(|(_, media)| *media)
    }

    /// The surfaces something is tried on, with their media, by index.
    #[must_use]
    pub fn tried(&self) -> Vec<(usize, Option<usize>)> {
        if self.media_trial.0.is_empty() {
            return Vec::new();
        }
        (0..self.surfaces.len()).filter_map(|i| Some((i, self.tried_on(i)?))).collect()
    }

    /// Plays for good what is tried, as if chosen in the grid.
    pub fn send_trial(&mut self) {
        for (surface, media) in self.tried() {
            self.live.set(Setting::SurfaceMedia(surface), Value::Media(media));
            if let Some(played) = media.and_then(|m| self.library.get(m)) {
                self.media_marks.note_played(played);
            }
        }
        self.cancel_trial();
    }
}

/// What is tried, in a few words: « Étoile : Totem ».
fn summary(show: &Show, tried: &[(usize, Option<usize>)]) -> String {
    let Some((surface, media)) = tried.first() else { return String::new() };
    let name = media.and_then(|m| show.library.get(m)).map_or("Aucun", |m| m.name.as_str());
    let first = format!("{} : {name}", show.surfaces.get(*surface).map_or("", |s| s.name.as_str()));
    if tried.len() == 1 { first } else { format!("{first}, et {} autre(s)", tried.len() - 1) }
}

/// The line at the bottom of the plan (`rect`) while something is tried:
/// what, « Envoyer », « Autre média », « Annuler ».
pub fn trial_bar(ui: &mut Ui, rect: Rect, show: &mut Show) {
    let tried = show.tried();
    if tried.is_empty() {
        return;
    }
    let width = BAR.x.min(rect.width() - 2.0 * theme::UNIT);
    let place = Rect::from_min_size(egui::pos2(rect.center().x - width / 2.0, rect.bottom() - BAR.y - 5.0 * theme::UNIT), egui::vec2(width, BAR.y));
    let mut line = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let frame = egui::Frame::new().fill(theme::BG_PANEL).stroke(egui::Stroke::new(1.0, theme::ACCENT)).corner_radius(CornerRadius::same(theme::RADIUS)).inner_margin(6.0);
    frame.show(&mut line, |ui| {
        ui.label(RichText::new(format!("{}  ESSAI", icon::EYE)).strong().color(theme::ACCENT)).on_hover_text("Visible sur le plan seulement : le public ne le voit pas");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Annuler").on_hover_text("Oublier l'essai : rien n'a changé pour le public").clicked() {
                show.cancel_trial();
            }
            if ui.button("Autre média").on_hover_text("Rouvrir la grille pour ces surfaces").clicked() {
                let surfaces: Vec<usize> = tried.iter().map(|(s, _)| *s).collect();
                show.choose_media(&surfaces);
            }
            let send = egui::Button::new(RichText::new(format!("{}  Envoyer", icon::PAPER_PLANE_TILT)).color(theme::BG_PANEL)).fill(theme::ACCENT);
            if ui.add(send).on_hover_text("Jouer pour de bon, aussi sur les sorties vidéo").clicked() {
                show.send_trial();
            }
            let text = summary(show, &tried);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(text).truncate()));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surfaces::{Shape, Surface};
    use egui::Pos2;
    use std::path::Path;

    fn show() -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        for name in ["Étoile", "Panneau", "Cache"] {
            show.add_surface(Surface::new(name, Shape::Quad([Pos2::ZERO, Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)])));
        }
        show.surfaces[2].mask = true;
        show.library = ["/v/Totem.mp4", "/v/Lave.mov"].map(|p| crate::media::from_file(Path::new(p)).unwrap()).to_vec();
        show
    }

    fn played(show: &mut Show) -> [Option<usize>; 2] {
        show.update(show.now + 0.1);
        [0, 1].map(|s| show.output.media(Setting::SurfaceMedia(s)))
    }

    #[test]
    fn a_trial_changes_nothing_that_goes_out_until_it_is_sent() {
        let mut show = show();
        show.set_surface_media(0, 0);
        show.try_media(&[0, 1, 2], Some(1));
        assert_eq!(played(&mut show), [Some(0), None]);
        assert_eq!(show.tried(), [(0, Some(1)), (1, Some(1))], "never a mask");
        assert_eq!(show.media_marks.recent_in(&show.library), [0], "tried is not played");
        show.send_trial();
        assert_eq!(played(&mut show), [Some(1), Some(1)]);
        assert!(show.tried().is_empty());
        assert_eq!(show.media_marks.recent_in(&show.library), [1, 0]);
    }

    #[test]
    fn a_cancelled_trial_leaves_what_plays() {
        let mut show = show();
        show.set_surface_media(0, 0);
        show.try_media(&[0], None);
        assert_eq!(show.tried_on(0), Some(None));
        show.cancel_trial();
        assert_eq!((show.tried_on(0), played(&mut show)), (None, [Some(0), None]));
        show.try_media(&[0], Some(0));
        show.set_surface_media(0, 1);
        assert_eq!(show.tried_on(0), None, "a media dropped on it plays: the plan shows it");
    }

    #[test]
    fn a_trial_follows_its_surface_and_forgets_a_media_that_leaves() {
        let mut show = show();
        show.try_media(&[1], Some(1));
        show.try_media(&[0], Some(0));
        show.delete_surface(0);
        assert_eq!(show.tried(), [(0, Some(1))]);
        show.stop_trying_media_from(1);
        assert!(show.tried().is_empty());
    }

    #[test]
    fn a_tried_video_plays_apart_and_does_not_move_the_public_s() {
        use crate::video_play::Viewer;
        let mut show = show();
        show.try_media(&[1], Some(0));
        show.update(0.0);
        show.update(5.0);
        let time = |show: &Show, viewer| show.videos.showing(viewer).map(|s| s.want.head.time);
        assert_eq!(time(&show, Viewer::Trial(1)), Some(5.0));
        assert_eq!(time(&show, Viewer::Surface(1)), None);
        show.set_surface_media(0, 0);
        show.update(6.0);
        assert_eq!(time(&show, Viewer::Surface(0)), Some(0.0), "from its start, not from where the trial is");
        show.update(7.0);
        assert_eq!(time(&show, Viewer::Surface(0)), Some(1.0));
    }

    #[test]
    fn the_line_says_what_is_tried() {
        let mut show = show();
        show.try_media(&[0], Some(0));
        assert_eq!(summary(&show, &show.tried()), "Étoile : Totem");
        show.try_media(&[1], Some(1));
        assert_eq!(summary(&show, &show.tried()), "Étoile : Totem, et 1 autre(s)");
    }
}
