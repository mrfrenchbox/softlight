//! Per-frame pictures: one layer per track whose look plays a picture (with
//! its effect stack applied), library thumbnails, and the large preview of
//! the media shown in the inspector. Each picture is uploaded as a texture.

use std::collections::HashMap;

use egui::{Color32, Pos2, TextureHandle, TextureId, TextureOptions};

use crate::assets::Assets;
use crate::media::Source;
use crate::model::{Look, Show, stage_to_uv};
use crate::render::{self, Buffer, LAYER_H, LAYER_W, THUMB_H, THUMB_W};

/// Thumbnails are refreshed every this many frames, to save work.
const THUMB_EVERY: u64 = 3;

#[derive(Default)]
pub struct Layers {
    buffers: Vec<Option<Buffer>>,
    textures: HashMap<usize, TextureHandle>,
    thumbs: HashMap<usize, TextureHandle>,
    media_textures: HashMap<usize, TextureHandle>,
    preview: Option<TextureHandle>,
    frame: u64,
}

impl std::fmt::Debug for Layers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Layers")
            .field("tracks", &self.buffers.len())
            .field("thumbs", &self.thumbs.len())
            .finish()
    }
}

impl Layers {
    /// Renders every playing picture and refreshes the textures.
    pub fn update(&mut self, ctx: &egui::Context, show: &Show, assets: &mut Assets, now: f64) {
        self.frame += 1;
        self.buffers = show
            .tracks
            .iter()
            .map(|t| {
                t.active_look()
                    .and_then(|look| render_look(show, look, assets, now, (LAYER_W, LAYER_H)))
            })
            .collect();
        for (index, buffer) in self.buffers.iter().enumerate() {
            if let Some(buffer) = buffer {
                upload(
                    ctx,
                    &mut self.textures,
                    index,
                    &format!("layer-{index}"),
                    buffer,
                );
            }
        }
        if self.frame % THUMB_EVERY == 1 {
            for (index, media) in show.library.iter().enumerate() {
                let thumb = assets.render(media, now, show.bpm, THUMB_W, THUMB_H);
                upload(
                    ctx,
                    &mut self.thumbs,
                    index,
                    &format!("thumb-{index}"),
                    &thumb,
                );
            }
        }
        self.update_surface_media(ctx, show, assets, now);
        self.update_preview(ctx, show, assets, now);
    }

    /// Renders the library entries that surfaces show directly.
    fn update_surface_media(
        &mut self,
        ctx: &egui::Context,
        show: &Show,
        assets: &mut Assets,
        now: f64,
    ) {
        let used: std::collections::BTreeSet<usize> = show
            .surfaces
            .iter()
            .filter(|s| s.visible)
            .filter_map(|s| match s.content {
                crate::surfaces::Content::Media(m) => Some(m),
                _ => None,
            })
            .collect();
        for media in used {
            if let Some(entry) = show.library.get(media) {
                let picture = assets.render(entry, now, show.bpm, LAYER_W, LAYER_H);
                upload(
                    ctx,
                    &mut self.media_textures,
                    media,
                    &format!("media-{media}"),
                    &picture,
                );
            }
        }
    }

    /// Texture of a library entry shown on a surface.
    #[must_use]
    pub fn media_texture(&self, media: usize) -> Option<TextureId> {
        self.media_textures.get(&media).map(TextureHandle::id)
    }

    fn update_preview(&mut self, ctx: &egui::Context, show: &Show, assets: &mut Assets, now: f64) {
        let picture = match show.focus {
            crate::model::Focus::Media(index) => show
                .library
                .get(index)
                .map(|m| assets.render(m, now, show.bpm, LAYER_W, LAYER_H)),
            crate::model::Focus::Look(track, scene) => show
                .look(track, scene)
                .and_then(|look| render_look(show, look, assets, now, (LAYER_W, LAYER_H))),
            crate::model::Focus::Fixtures | crate::model::Focus::Surface(_) => None,
        };
        let Some(picture) = picture else {
            self.preview = None;
            return;
        };
        let image = picture.to_color_image();
        match &mut self.preview {
            Some(handle) => handle.set(image, TextureOptions::LINEAR),
            None => self.preview = Some(ctx.load_texture("preview", image, TextureOptions::LINEAR)),
        }
    }

    /// Texture of a track's picture, if it plays one.
    #[must_use]
    pub fn texture(&self, track: usize) -> Option<TextureId> {
        self.buffers.get(track).and_then(Option::as_ref)?;
        self.textures.get(&track).map(TextureHandle::id)
    }

    #[must_use]
    pub fn thumbnail(&self, media: usize) -> Option<TextureId> {
        self.thumbs.get(&media).map(TextureHandle::id)
    }

    #[must_use]
    pub fn preview(&self) -> Option<TextureId> {
        self.preview.as_ref().map(TextureHandle::id)
    }

    /// Colour of a track's picture at a stage position.
    #[must_use]
    pub fn sample(&self, track: usize, pos: Pos2) -> Option<Color32> {
        let buffer = self.buffers.get(track)?.as_ref()?;
        let (u, v) = stage_to_uv(pos);
        let [r, g, b] = buffer.sample(u, v).map(render::byte);
        Some(Color32::from_rgb(r, g, b))
    }
}

/// The picture of a look: its media, then each effect in order.
pub fn render_look(
    show: &Show,
    look: &Look,
    assets: &mut Assets,
    now: f64,
    (w, h): (usize, usize),
) -> Option<Buffer> {
    let media = show.library.get(look.media?)?;
    let mut picture = assets.render(media, now, show.bpm, w, h);
    for slot in &look.effects {
        if let Some(Source::Effect(effect)) = show.library.get(slot.media).map(|m| &m.source) {
            picture = render::apply(*effect, slot.amount, &picture, now, show.bpm);
        }
    }
    Some(picture)
}

fn upload(
    ctx: &egui::Context,
    map: &mut HashMap<usize, TextureHandle>,
    key: usize,
    name: &str,
    buffer: &Buffer,
) {
    let image = buffer.to_color_image();
    match map.get_mut(&key) {
        Some(handle) => handle.set(image, TextureOptions::LINEAR),
        None => {
            map.insert(key, ctx.load_texture(name, image, TextureOptions::LINEAR));
        }
    }
}
