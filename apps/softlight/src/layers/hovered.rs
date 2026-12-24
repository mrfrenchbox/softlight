//! The one picture of the media grid that moves: the video under the
//! pointer (`MediaGrid::moving`). Materials already move in their
//! thumbnail; a video's thumbnail is one picture of it, so it is played
//! here instead, small, in a loop, by a player of its own that keeps to one
//! core (`Videos::hovered`).
//!
//! What is being shown comes first: when frames already come slowly, the
//! video stays its still thumbnail, until the pointer goes to another one.
//!
//! Called by `Layers::update` once per frame, on the window's thread.

use eframe::egui_wgpu::{RenderState, Renderer};
use eframe::wgpu;
use egui::TextureId;

use super::passes::draw_whole;
use super::still::video_file;
use super::video::{Shot, hovered_shot};
use super::{Frame, Gpu, THUMB};
use crate::assets::Assets;
use crate::gpu_programs::Target;
use crate::model::Show;

/// Seconds between two frames, on average, over which softlight is taken to
/// be slow already (24 pictures per second).
const SLOW: f32 = 1.0 / 24.0;
/// The share of the last frame in that average.
const SHARE: f32 = 0.1;
/// The longest a frame counts for: the window hidden for a minute is not a
/// slow window.
const LONGEST: f32 = 0.2;

/// The moving picture, and whether it may move.
#[derive(Debug, Default)]
pub(super) struct Hovered {
    /// Its texture, as registered with egui, and where the video is drawn
    /// first (as `Gpu::thumb_work`).
    picture: Option<(Target, TextureId, Target)>,
    /// The library entry `picture` shows now.
    shown: Option<usize>,
    /// The entry left still because frames came slowly.
    refused: Option<usize>,
    /// Seconds between two frames, on average.
    pace: f32,
}

impl Hovered {
    /// The moving picture of a library entry, if it is the one shown.
    pub fn texture(&self, media: usize) -> Option<TextureId> {
        self.picture.as_ref().filter(|_| self.shown == Some(media)).map(|(_, id, _)| *id)
    }

    /// Frees its texture (another show is put in place).
    pub fn release(&mut self, renderer: &mut Renderer) {
        if let Some((_, id, _)) = self.picture.take() {
            renderer.free_texture(&id);
        }
        (self.shown, self.refused) = (None, None);
    }

    /// Whether `media` may move now that a frame took `delta` seconds. Once
    /// refused, it stays still: stopped and started again and again, it
    /// would cost more than it shows.
    fn allows(&mut self, media: Option<usize>, delta: f32) -> bool {
        self.pace += (delta.min(LONGEST) - self.pace) * SHARE;
        if self.refused != media {
            self.refused = None;
        }
        if self.pace > SLOW {
            self.refused = media;
        }
        media.is_some() && self.refused.is_none()
    }
}

impl Gpu {
    /// Draws the video under the media grid's pointer, or stops it. Until
    /// its first picture comes, the still thumbnail stays.
    pub(super) fn draw_hovered(&mut self, rs: &RenderState, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets) {
        let moving = show.media_grid.as_ref().and_then(|grid| grid.moving(show.now));
        let video = moving.and_then(|(index, seconds)| show.library.get(index).and_then(|media| Some((index, seconds, media, video_file(media)?))));
        let allowed = self.hovered.allows(video.map(|v| v.0), frame.clock.delta);
        let Some((index, seconds, media, path)) = video.filter(|_| allowed) else {
            self.hovered.shown = None;
            assets.videos.only_hovered(None);
            return;
        };
        let shot = hovered_shot(assets, path, seconds);
        if !matches!(shot, Shot::Picture { .. }) {
            self.hovered.shown = self.hovered.shown.filter(|shown| *shown == index);
            return;
        }
        let (target, _, work) = self.hovered.picture.get_or_insert_with(|| {
            let target = Target::new(&rs.device, "hovered", THUMB);
            let id = rs.renderer.write().register_native_texture(&rs.device, &target.view, wgpu::FilterMode::Linear);
            (target, id, Target::new(&rs.device, "hovered work", THUMB))
        });
        let params = show.media_params(index);
        let drawn = draw_whole(&mut self.programs, &mut self.sources, &self.internal, frame, encoder, assets, (media, Some(&shot)), &params, work, target);
        self.hovered.shown = drawn.then_some(index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_window_keeps_the_picture_still_until_the_pointer_moves_on() {
        let mut hovered = Hovered::default();
        assert!(hovered.allows(Some(1), 1.0 / 60.0));
        assert!(!hovered.allows(None, 1.0 / 60.0), "nothing under the pointer");
        for _ in 0..60 {
            hovered.allows(Some(1), 0.1);
        }
        assert!(!hovered.allows(Some(1), 0.1));
        for _ in 0..60 {
            assert!(!hovered.allows(Some(1), 1.0 / 60.0), "fast again: still refused");
        }
        assert!(hovered.allows(Some(2), 1.0 / 60.0), "another one");
    }
}
