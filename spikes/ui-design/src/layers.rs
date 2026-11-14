//! Per-frame pictures: what each surface plays (media with its effects,
//! as set by the output state), library thumbnails, and the large preview
//! of the media shown in the inspector. Also answers "what colour is the
//! canvas here", for pixel-mapped fixtures.

use std::collections::HashMap;

use egui::{Color32, Pos2, TextureHandle, TextureId, TextureOptions};

use crate::assets::Assets;
use crate::media::Source;
use crate::model::{Focus, Show};
use crate::render::{self, Buffer, LAYER_H, LAYER_W, THUMB_H, THUMB_W};
use crate::state::{Adjust, Setting, Value};

/// Thumbnails are refreshed every this many frames, to save work.
const THUMB_EVERY: u64 = 3;

#[derive(Default)]
pub struct Layers {
    surface_pictures: Vec<Option<Buffer>>,
    surface_textures: HashMap<usize, TextureHandle>,
    thumbs: HashMap<usize, TextureHandle>,
    preview: Option<TextureHandle>,
    frame: u64,
}

impl std::fmt::Debug for Layers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Layers")
            .field("surfaces", &self.surface_pictures.len())
            .finish()
    }
}

impl Layers {
    /// Renders every surface's picture and refreshes the textures.
    pub fn update(&mut self, ctx: &egui::Context, show: &Show, assets: &mut Assets, now: f64) {
        self.frame += 1;
        self.surface_pictures = (0..show.surfaces.len())
            .map(|i| surface_picture(show, i, assets, now, show.render_quality.size()))
            .collect();
        for (index, picture) in self.surface_pictures.iter().enumerate() {
            if let Some(picture) = picture {
                upload(
                    ctx,
                    &mut self.surface_textures,
                    index,
                    &format!("surface-{index}"),
                    picture,
                );
            }
        }
        if self.frame % THUMB_EVERY == 1 {
            for (index, media) in show.library.iter().enumerate() {
                let thumb = assets.render(
                    media,
                    &show.media_params(index),
                    now,
                    show.bpm,
                    (THUMB_W, THUMB_H),
                );
                upload(
                    ctx,
                    &mut self.thumbs,
                    index,
                    &format!("thumb-{index}"),
                    &thumb,
                );
            }
        }
        self.update_preview(ctx, show, assets, now);
    }

    fn update_preview(&mut self, ctx: &egui::Context, show: &Show, assets: &mut Assets, now: f64) {
        let picture = match show.focus {
            Focus::Media(index) => show.library.get(index).map(|m| {
                assets.render(
                    m,
                    &show.media_params(index),
                    now,
                    show.bpm,
                    (LAYER_W, LAYER_H),
                )
            }),
            _ => None,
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

    /// Texture of what a surface plays, if it plays something.
    #[must_use]
    pub fn surface_texture(&self, surface: usize) -> Option<TextureId> {
        self.surface_pictures
            .get(surface)
            .and_then(Option::as_ref)?;
        self.surface_textures.get(&surface).map(TextureHandle::id)
    }

    #[must_use]
    pub fn thumbnail(&self, media: usize) -> Option<TextureId> {
        self.thumbs.get(&media).map(TextureHandle::id)
    }

    #[must_use]
    pub fn preview(&self) -> Option<TextureId> {
        self.preview.as_ref().map(TextureHandle::id)
    }

    /// Colour of the canvas at a stage point: the topmost visible surface
    /// there, black under a mask, `None` where no surface plays.
    #[must_use]
    pub fn canvas_color(&self, show: &Show, pos: Pos2) -> Option<Color32> {
        let index = (0..show.surfaces.len())
            .rev()
            .find(|i| surface_visible(show, *i) && show.surfaces[*i].covers(pos))?;
        let surface = &show.surfaces[index];
        if surface.mask {
            return Some(Color32::BLACK);
        }
        let picture = self.surface_pictures.get(index)?.as_ref()?;
        // Same order as the drawn mesh: spread over the group, then the frame.
        let uv = if show.output.index(Setting::SurfaceSpan(index)).is_some() {
            let bounds = show.picture_bounds(index);
            let size = bounds.size().max(egui::Vec2::splat(1e-3));
            egui::Pos2::new((pos.x - bounds.left()) / size.x, (pos.y - bounds.top()) / size.y)
        } else {
            surface.stage_to_local(pos)
        };
        let uv = surface.frame.picture_uv(uv);
        let opacity = show.output.number(Setting::SurfaceOpacity(index), 1.0);
        let [r, g, b] = picture.sample(uv.x, uv.y).map(|c| render::byte(c * opacity));
        Some(Color32::from_rgb(r, g, b))
    }
}

/// Whether a surface is shown in the output state.
#[must_use]
pub fn surface_visible(show: &Show, index: usize) -> bool {
    show.output.get(Setting::SurfaceVisible(index)) != Some(&Value::Flag(false))
}

/// The picture of a surface: its media, then each of its effects in order.
fn surface_picture(show: &Show, index: usize, assets: &mut Assets, now: f64, size: (usize, usize)) -> Option<Buffer> {
    if !surface_visible(show, index) || show.surfaces[index].mask {
        return None;
    }
    let media_index = show.output.media(Setting::SurfaceMedia(index))?;
    let media = show.library.get(media_index)?;
    let mut picture = assets.render(
        media,
        &show.surface_params(index, media_index),
        now,
        show.bpm,
        size,
    );
    for slot in show.output.effects(Setting::SurfaceEffects(index)) {
        if let Some(Source::Effect(effect)) = show.library.get(slot.media).map(|m| &m.source) {
            picture = render::apply(*effect, slot.amount, &picture, now, show.bpm);
        }
    }
    let adjust = |a: Adjust| show.output.number(Setting::SurfaceAdjust(index, a), a.neutral());
    let correction = render::Correction {
        brightness: adjust(Adjust::Brightness),
        contrast: adjust(Adjust::Contrast),
        saturation: adjust(Adjust::Saturation),
        hue: adjust(Adjust::Hue),
    };
    Some(render::correct(&picture, correction))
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
