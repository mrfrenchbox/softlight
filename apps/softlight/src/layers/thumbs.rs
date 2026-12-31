//! The library's thumbnails, each drawn into a small texture of its own
//! that stays while its entry is in the library.
//!
//! Only those on screen are drawn: the views ask for them
//! (`Layers::thumbnail`), and a folder of hundreds of files may just have
//! been added. An image's or a video's is one small picture of its file
//! (`assets/thumbnails.rs`), drawn once: it stays that picture for as long
//! as the show is open, even if the file is replaced on disk. Until it
//! comes, and while the file cannot be read, there is no thumbnail: the
//! views show an icon. A material's is drawn again while it moves. A
//! camera's is its last picture while something else reads it: a thumbnail
//! never turns a camera on.
//!
//! Called by `Layers::update` once per frame, on the window's thread.

use std::collections::BTreeSet;

use eframe::egui_wgpu::RenderState;
use eframe::wgpu;
use egui::TextureId;

use super::passes::draw_whole;
use super::still::{Fingerprint, keeps, kept_after_draw, subject, thumbnail_fingerprint};
use super::video::{Shot, file_shot, seen_shot};
use super::{Frame, Gpu, THUMB};
use crate::assets::{Assets, Stream};
use crate::gpu_programs::Target;
use crate::media::{Media, Source};
use crate::model::Show;

/// The thumbnails are gone through every this many frames, to save work
/// (the still ones already drawn are then left as they are).
pub(super) const EVERY: u64 = 3;

/// A library entry's thumbnail.
#[derive(Debug)]
pub(super) struct Thumb {
    /// The picture, `THUMB` pixels.
    target: Target,
    /// `target` as registered with egui.
    pub id: TextureId,
    /// The entry it shows (`still::subject`): another one may take its place
    /// in the library.
    of: Fingerprint,
    /// The fingerprint of the still picture in `target`, if it is one: not
    /// drawn again while the entry asks for that very picture.
    pub kept: Option<Fingerprint>,
}

impl Thumb {
    fn new(rs: &RenderState, media: &Media) -> Self {
        let target = Target::new(&rs.device, "thumbnail", THUMB);
        let id = rs.renderer.write().register_native_texture(&rs.device, &target.view, wgpu::FilterMode::Linear);
        Self { target, id, of: subject(media), kept: None }
    }

    /// The picture on the graphics card, for the tests.
    #[cfg(test)]
    pub fn picture(&self) -> &wgpu::Texture {
        &self.target.texture
    }
}

impl Gpu {
    /// The thumbnails of the entries on screen (`asked`) when they are due,
    /// and those of the files whose picture came after they left it.
    pub(super) fn draw_thumbnails(&mut self, rs: &RenderState, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets, asked: &BTreeSet<usize>) {
        if asked.is_empty() || frame.serial % EVERY != 1 {
            return;
        }
        self.forget_thumbnails(rs, &show.library);
        for (index, media) in show.library.iter().enumerate() {
            let came = matches!(&media.source, Source::File(path) if assets.thumbnails.is_ready(path));
            if came || asked.contains(&index) {
                self.draw_thumbnail(rs, frame, encoder, show, assets, (index, media));
            }
        }
    }

    /// Lets go of the thumbnails whose entry left the library or is another
    /// one now (an addition undone, then other files added).
    fn forget_thumbnails(&mut self, rs: &RenderState, library: &[Media]) {
        self.thumbs.retain(|index, thumb| {
            let stays = library.get(*index).is_some_and(|media| subject(media) == thumb.of);
            if !stays {
                rs.renderer.write().free_texture(&thumb.id);
            }
            stays
        });
    }

    /// Draws one thumbnail, unless the picture there is the one wanted, or
    /// its file or its camera gives none now.
    fn draw_thumbnail(&mut self, rs: &RenderState, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets, (index, media): (usize, &Media)) {
        let kept = self.thumbs.get(&index).and_then(|thumb| thumb.kept);
        let shot = match &media.source {
            Source::Shader(_) => None,
            // Drawn once: its file is not read again. A laser drawing is
            // drawn by the view itself.
            Source::File(_) if kept.is_some() => return,
            Source::Laser(_) => return,
            Source::File(path) => file_shot(assets, path, media.category),
            Source::Camera(input) => seen_shot(assets, input),
        };
        if shot.is_none() && !matches!(media.source, Source::Shader(_)) {
            return;
        }
        let params = show.media_params(index);
        let wanted = thumbnail_fingerprint(media, &params, THUMB, &self.internal, shot.as_ref().and_then(Shot::state));
        if keeps(wanted, kept) {
            return;
        }
        let thumb = self.thumbs.entry(index).or_insert_with(|| Thumb::new(rs, media));
        let drawn = draw_whole(&mut self.programs, &mut self.sources, &self.internal, frame, encoder, assets, (media, shot.as_ref()), &params, &self.thumb_work, &thumb.target);
        thumb.kept = kept_after_draw(wanted, drawn && !self.programs.ran_out(), true);
        if let Source::File(path) = &media.source
            && thumb.kept.is_some()
        {
            assets.thumbnails.drawn(path);
            self.sources.videos.let_go(&Stream::Thumbnail(path.clone()));
        }
    }
}
