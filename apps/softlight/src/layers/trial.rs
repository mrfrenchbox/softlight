//! The pictures of what is tried (`media_trial`): one per surface tried,
//! made with the surface's own effects, frame and colours, and read by the
//! plan alone. The surface's own picture (`SurfaceChain`), which goes to the
//! outputs and to the pixel mapping, is never written here.
//!
//! Called by `Layers::update` once per frame, on the window's thread.

use eframe::egui_wgpu::{RenderState, Renderer};
use eframe::wgpu;
use egui::TextureId;

use super::passes::{Painted, record_picture};
use super::video::{Shot, media_shot};
use super::{Frame, Gpu, image_file};
use crate::assets::Assets;
use crate::gpu_programs::Target;
use crate::model::Show;
use crate::surface_id::SurfaceId;
use crate::video_play::Viewer;

/// The picture tried on one surface.
#[derive(Debug)]
pub(super) struct TrialPicture {
    surface: SurfaceId,
    /// As `SurfaceChain::work`.
    work: [Target; 2],
    /// The finished picture, and its name for egui.
    picture: Target,
    id: TextureId,
    /// A picture was drawn: until then the plan shows what plays.
    drawn: bool,
}

impl Gpu {
    /// The picture tried on a surface, once there is one.
    pub(super) fn trial_texture(&self, surface: SurfaceId) -> Option<TextureId> {
        self.trials.iter().find(|t| t.surface == surface && t.drawn).map(|t| t.id)
    }

    /// The picture behind a texture of `trial_texture` (`Layers::surface_view`).
    pub(super) fn trial_view(&self, texture: TextureId) -> Option<wgpu::TextureView> {
        self.trials.iter().find(|t| t.drawn && t.id == texture).map(|t| t.picture.view.clone())
    }

    /// Frees the pictures of the surfaces `keep` refuses.
    pub(super) fn free_trials(&mut self, renderer: &mut Renderer, keep: impl Fn(&TrialPicture) -> bool) {
        self.trials.retain(|trial| {
            let kept = keep(trial);
            if !kept {
                renderer.free_texture(&trial.id);
            }
            kept
        });
    }

    /// Draws what is tried, every frame. While a video starts or an image
    /// is read, the picture before stays.
    pub(super) fn draw_trials(&mut self, rs: &RenderState, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets) {
        let tried: Vec<(usize, usize, SurfaceId)> = show.tried().into_iter().filter_map(|(s, media)| Some((s, media?, show.surfaces.get(s)?.id))).collect();
        let size = show.render_quality.size();
        if !self.trials.is_empty() {
            self.free_trials(&mut rs.renderer.write(), |t| t.picture.size == size && tried.iter().any(|(_, _, id)| *id == t.surface));
        }
        for (index, media_index, id) in tried {
            let Some(media) = show.library.get(media_index) else { continue };
            let place = self.trials.iter().position(|t| t.surface == id).unwrap_or_else(|| {
                self.trials.push(TrialPicture::new(rs, id, size));
                self.trials.len() - 1
            });
            let shot = media_shot(show, assets, media_index, Viewer::Trial(index), frame.lead);
            if matches!(shot, Some(Shot::Waiting)) || image_file(media).is_some_and(|path| assets.image_waits(path)) {
                continue;
            }
            let Some(trial) = self.trials.get_mut(place) else { continue };
            let painted = Painted { surface: index, media: media_index, shot: shot.as_ref(), work: &trial.work, picture: &trial.picture };
            trial.drawn = record_picture((&mut self.programs, &mut self.sources, &self.internal), frame, encoder, show, assets, &painted);
        }
    }
}

impl TrialPicture {
    fn new(rs: &RenderState, surface: SurfaceId, size: (u32, u32)) -> Self {
        let device = &rs.device;
        let picture = Target::new(device, "trial", size);
        let id = rs.renderer.write().register_native_texture(device, &picture.view, wgpu::FilterMode::Linear);
        Self { surface, work: [Target::new(device, "trial work", size), Target::new(device, "trial work", size)], picture, id, drawn: false }
    }
}
