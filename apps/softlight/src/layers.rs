//! Per-frame pictures, computed on the graphics card: what each surface
//! plays (its media, then its effects in order, then its colour
//! correction), library thumbnails, and the large preview of the media
//! shown in the inspector. A small copy of each surface's picture is read
//! back (one frame late, without waiting) so pixel-mapped fixtures know
//! the colour under them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui_wgpu::RenderState;
use eframe::wgpu;
use egui::{Color32, Pos2, TextureId};

use crate::assets::Assets;
use crate::gpu_programs::{Clock, Pass, Programs, Target};
use crate::media::{Category, Media, Origin, Params, ShaderSource, Source};
use crate::model::{Focus, Show};
use crate::state::{Adjust, Setting, Value};

/// Size of the copy read back for pixel mapping (64 × 4 bytes = 256, the
/// row alignment copies need).
const SAMPLE_W: u32 = 64;
const SAMPLE_H: u32 = 36;
const SAMPLE_ROW_BYTES: u32 = SAMPLE_W * 4;
/// Library thumbnails and the inspector preview.
const THUMB: (u32, u32) = (96, 54);
const PREVIEW: (u32, u32) = (480, 270);
/// Thumbnails are refreshed every this many frames, to save work.
const THUMB_EVERY: u64 = 3;
/// Read-back states shared with the `map_async` callback.
const PENDING: u8 = 0;
const MAPPED: u8 = 1;
const FAILED: u8 = 2;

#[derive(Debug)]
struct ReadBack {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    in_flight: bool,
}

/// Everything one surface needs on the graphics card.
#[derive(Debug)]
struct SurfaceChain {
    work: [Target; 2],
    picture: Target,
    id: TextureId,
    small: Target,
    ring: [ReadBack; 2],
    /// Slot written this frame, mapped after submission.
    pending: Option<usize>,
    /// Latest colours read back, `SAMPLE_W` × `SAMPLE_H`, top row first.
    samples: Vec<[u8; 4]>,
    /// Whether a picture was drawn this frame.
    drawn: bool,
}

#[derive(Debug)]
struct Gpu {
    programs: Programs,
    chains: Vec<SurfaceChain>,
    sources: HashMap<PathBuf, (Target, u64)>,
    thumbs: HashMap<usize, (Target, TextureId)>,
    thumb_work: Target,
    preview: Option<(Target, TextureId, Target)>,
    correction: ShaderSource,
    copy: ShaderSource,
    rainbow: ShaderSource,
}

#[derive(Debug, Default)]
pub struct Layers {
    gpu: Option<Gpu>,
    frame: u64,
    last_time: f64,
}

/// What a pass needs from the frame, borrowed once.
struct Frame<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    clock: Clock,
}

impl Layers {
    /// Draws every surface's picture, the thumbnails and the preview.
    pub fn update(&mut self, rs: &RenderState, show: &Show, assets: &mut Assets, now: f64) {
        self.frame += 1;
        #[allow(clippy::cast_possible_truncation)] // shader clocks are f32
        let clock = Clock {
            time: now as f32,
            delta: (now - self.last_time).max(0.0) as f32,
            frame: self.frame,
            beat: (now * f64::from(show.bpm) / 60.0) as f32,
            bpm: show.bpm,
        };
        self.last_time = now;
        let gpu = self.gpu.get_or_insert_with(|| Gpu::new(&rs.device));
        let frame = Frame { device: &rs.device, queue: &rs.queue, clock };
        gpu.programs.begin_frame();
        let mut encoder = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pictures") });
        gpu.fit_chains(rs, show.surfaces.len(), show.render_quality.size());
        for index in 0..show.surfaces.len() {
            gpu.draw_surface(&frame, &mut encoder, show, assets, index);
        }
        if self.frame % THUMB_EVERY == 1 {
            gpu.draw_thumbnails(rs, &frame, &mut encoder, show, assets);
        }
        gpu.draw_preview(rs, &frame, &mut encoder, show, assets);
        gpu.programs.finish_frame(&rs.queue);
        rs.queue.submit([encoder.finish()]);
        gpu.after_submit(&rs.device);
    }

    /// Texture of what a surface plays, if it plays something.
    #[must_use]
    pub fn surface_texture(&self, surface: usize) -> Option<TextureId> {
        let chain = self.gpu.as_ref()?.chains.get(surface)?;
        chain.drawn.then_some(chain.id)
    }

    #[must_use]
    pub fn thumbnail(&self, media: usize) -> Option<TextureId> {
        self.gpu.as_ref()?.thumbs.get(&media).map(|(_, id)| *id)
    }

    #[must_use]
    pub fn preview(&self) -> Option<TextureId> {
        self.gpu.as_ref()?.preview.as_ref().map(|(_, id, _)| *id)
    }

    /// Width per height of a media's picture: a file's own size, or the
    /// shape materials are drawn in.
    #[must_use]
    pub fn media_aspect(&self, media: &Media) -> f32 {
        const DRAWN: f32 = 16.0 / 9.0;
        match &media.source {
            Source::File(path) => self.gpu.as_ref().and_then(|g| g.sources.get(path)).map_or(DRAWN, |(t, _)| aspect_of(t.size)),
            Source::Shader(_) => DRAWN,
        }
    }

    /// Why a shader cannot run on the graphics card, if it cannot.
    #[must_use]
    pub fn shader_error(&self, media: &Media) -> Option<&str> {
        let Source::Shader(source) = &media.source else { return None };
        self.gpu.as_ref()?.programs.error_of(&source.origin)
    }

    /// Colour of the canvas at a stage point: the topmost visible surface
    /// there, black under a mask, `None` where no surface plays.
    #[must_use]
    pub fn canvas_color(&self, show: &Show, pos: Pos2) -> Option<Color32> {
        let index = (0..show.surfaces.len()).rev().find(|i| surface_visible(show, *i) && show.surfaces[*i].covers(pos))?;
        let surface = &show.surfaces[index];
        if surface.mask {
            return Some(Color32::BLACK);
        }
        let chain = self.gpu.as_ref()?.chains.get(index).filter(|c| c.drawn)?;
        // Same order as the drawn mesh: spread over the group, then the frame.
        let uv = if show.output.index(Setting::SurfaceSpan(index)).is_some() {
            let bounds = show.picture_bounds(index);
            let size = bounds.size().max(egui::Vec2::splat(1e-3));
            Pos2::new((pos.x - bounds.left()) / size.x, (pos.y - bounds.top()) / size.y)
        } else {
            surface.stage_to_local(pos)
        };
        let [r, g, b, _] = sample(&chain.samples, uv)?;
        let opacity = show.output.number(Setting::SurfaceOpacity(index), 1.0).clamp(0.0, 1.0);
        let dim = |c: u8| crate::render::byte(f32::from(c) / 255.0 * opacity);
        Some(Color32::from_rgb(dim(r), dim(g), dim(b)))
    }
}

/// The read-back colour nearest to `uv` (0..1, top row first).
fn sample(samples: &[[u8; 4]], uv: Pos2) -> Option<[u8; 4]> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // clamped to the grid
    let (x, y) = (
        ((uv.x.clamp(0.0, 1.0) * SAMPLE_W as f32) as u32).min(SAMPLE_W - 1),
        ((uv.y.clamp(0.0, 1.0) * SAMPLE_H as f32) as u32).min(SAMPLE_H - 1),
    );
    samples.get((y * SAMPLE_W + x) as usize).copied()
}

impl Gpu {
    fn new(device: &wgpu::Device) -> Self {
        let internal = |name: &'static str, text: &str| ShaderSource::new(Origin::BuiltIn(name), text.to_owned(), 0, None);
        let rainbow = crate::builtin_shaders::BUILTIN.iter().find(|(n, _)| *n == "Arc-en-ciel").map_or("", |(_, t)| t);
        Self {
            programs: Programs::new(device),
            chains: Vec::new(),
            sources: HashMap::new(),
            thumbs: HashMap::new(),
            thumb_work: Target::new(device, "thumb work", THUMB),
            preview: None,
            correction: internal("interne:correction", crate::builtin_shaders::CORRECTION),
            copy: internal("interne:copie", crate::builtin_shaders::COPY),
            rainbow: internal("interne:arc-en-ciel", rainbow),
        }
    }

    /// One chain per surface, at the chosen picture size.
    fn fit_chains(&mut self, rs: &RenderState, count: usize, size: (u32, u32)) {
        let device = &rs.device;
        for chain in &mut self.chains {
            if chain.picture.size != size {
                chain.work = [Target::new(device, "work", size), Target::new(device, "work", size)];
                chain.picture = Target::new(device, "picture", size);
                rs.renderer.write().update_egui_texture_from_wgpu_texture(device, &chain.picture.display_view(), wgpu::FilterMode::Linear, chain.id);
            }
        }
        while self.chains.len() < count {
            let picture = Target::new(device, "picture", size);
            let id = rs.renderer.write().register_native_texture(device, &picture.display_view(), wgpu::FilterMode::Linear);
            self.chains.push(SurfaceChain {
                work: [Target::new(device, "work", size), Target::new(device, "work", size)],
                picture,
                id,
                small: Target::new(device, "sample", (SAMPLE_W, SAMPLE_H)),
                ring: [read_back(device), read_back(device)],
                pending: None,
                samples: Vec::new(),
                drawn: false,
            });
        }
    }

    fn draw_surface(&mut self, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets, index: usize) {
        let Some(chain) = self.chains.get_mut(index) else { return };
        chain.drawn = false;
        chain.pending = None;
        if !surface_visible(show, index) || show.surfaces[index].mask {
            return;
        }
        let Some((media_index, media)) = show.output.media(Setting::SurfaceMedia(index)).and_then(|m| show.library.get(m).map(|e| (m, e))) else { return };
        let params = show.surface_params(index, media_index);
        let mut current = 0;
        let Some(picture_aspect) = draw_media(&mut self.programs, &mut self.sources, &self.copy, &self.rainbow, frame, encoder, assets, media, &params, &chain.work[0]) else {
            return;
        };
        for slot in show.output.effects(Setting::SurfaceEffects(index)) {
            let Some(Source::Shader(effect)) = show.library.get(slot.media).map(|m| &m.source) else { continue };
            let effect_params = show.media_params(slot.media);
            let (from, to) = (&chain.work[current], &chain.work[1 - current]);
            let pass = Pass { source: effect, params: &effect_params, images: &[&from.view], target: to, mix: slot.amount };
            if self.programs.record(frame.device, encoder, &pass, &frame.clock) {
                current = 1 - current;
            }
        }
        let correction = correction_params(show, index, picture_aspect);
        let pass = Pass { source: &self.correction, params: &correction, images: &[&chain.work[current].view], target: &chain.picture, mix: 1.0 };
        self.programs.record(frame.device, encoder, &pass, &frame.clock);
        let shrink = Pass { source: &self.copy, params: &Params::default(), images: &[&chain.picture.view], target: &chain.small, mix: 1.0 };
        self.programs.record(frame.device, encoder, &shrink, &frame.clock);
        chain.drawn = true;
        if let Some(slot) = chain.ring.iter().position(|r| !r.in_flight) {
            copy_to_buffer(encoder, &chain.small, &chain.ring[slot].buffer);
            chain.pending = Some(slot);
        }
    }

    fn draw_thumbnails(&mut self, rs: &RenderState, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets) {
        for (index, media) in show.library.iter().enumerate() {
            let (target, _) = self.thumbs.entry(index).or_insert_with(|| {
                let target = Target::new(&rs.device, "thumbnail", THUMB);
                let id = rs.renderer.write().register_native_texture(&rs.device, &target.display_view(), wgpu::FilterMode::Linear);
                (target, id)
            });
            let params = show.media_params(index);
            if media.category == Category::Effect {
                draw_effect_demo(&mut self.programs, &self.rainbow, frame, encoder, media, &params, &self.thumb_work, target);
            } else {
                draw_media(&mut self.programs, &mut self.sources, &self.copy, &self.rainbow, frame, encoder, assets, media, &params, target);
            }
        }
    }

    fn draw_preview(&mut self, rs: &RenderState, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets) {
        let Focus::Media(index) = show.focus else { return };
        let Some(media) = show.library.get(index) else { return };
        let (target, _, work) = self.preview.get_or_insert_with(|| {
            let target = Target::new(&rs.device, "preview", PREVIEW);
            let id = rs.renderer.write().register_native_texture(&rs.device, &target.display_view(), wgpu::FilterMode::Linear);
            (target, id, Target::new(&rs.device, "preview work", PREVIEW))
        });
        let params = show.media_params(index);
        if media.category == Category::Effect {
            draw_effect_demo(&mut self.programs, &self.rainbow, frame, encoder, media, &params, work, target);
        } else {
            draw_media(&mut self.programs, &mut self.sources, &self.copy, &self.rainbow, frame, encoder, assets, media, &params, target);
        }
    }

    /// Starts reading back this frame's small copies, and collects the ones
    /// the graphics card already finished, without waiting.
    fn after_submit(&mut self, device: &wgpu::Device) {
        for chain in &mut self.chains {
            if let Some(slot) = chain.pending.take() {
                let read_back = &mut chain.ring[slot];
                read_back.in_flight = true;
                read_back.state.store(PENDING, Ordering::Release);
                let state = Arc::clone(&read_back.state);
                read_back.buffer.map_async(wgpu::MapMode::Read, .., move |result| {
                    state.store(if result.is_ok() { MAPPED } else { FAILED }, Ordering::Release);
                });
            }
        }
        // Non-blocking: only runs callbacks of work the GPU already finished.
        let _ = device.poll(wgpu::PollType::Poll);
        for chain in &mut self.chains {
            for read_back in &mut chain.ring {
                match read_back.state.load(Ordering::Acquire) {
                    MAPPED if read_back.in_flight => {
                        if let Ok(view) = read_back.buffer.slice(..).get_mapped_range() {
                            chain.samples = view.as_chunks::<4>().0.to_vec();
                        }
                        read_back.buffer.unmap();
                        read_back.in_flight = false;
                    }
                    FAILED => read_back.in_flight = false,
                    _ => {}
                }
            }
        }
    }
}

/// Draws a media (shader, image or video) into `target`. Returns the
/// picture's own width per height when something was drawn.
#[allow(clippy::too_many_arguments)] // the pieces of one frame, passed apart to satisfy the borrow checker
fn draw_media(
    programs: &mut Programs,
    sources: &mut HashMap<PathBuf, (Target, u64)>,
    copy: &ShaderSource,
    rainbow: &ShaderSource,
    frame: &Frame<'_>,
    encoder: &mut wgpu::CommandEncoder,
    assets: &mut Assets,
    media: &Media,
    params: &Params,
    target: &Target,
) -> Option<f32> {
    let drawn = |ok: bool, aspect: f32| ok.then_some(aspect);
    let target_aspect = aspect_of(target.size);
    match &media.source {
        Source::Shader(source) if media.category == Category::Effect => {
            // An effect alone has nothing below it: show it on a rainbow.
            let pass = Pass { source: rainbow, params: &Params::default(), images: &[], target, mix: 1.0 };
            programs.record(frame.device, encoder, &pass, &frame.clock);
            let _ = source;
            Some(target_aspect)
        }
        Source::Shader(source) => {
            let pass = Pass { source, params, images: &[], target, mix: 1.0 };
            drawn(programs.record(frame.device, encoder, &pass, &frame.clock), target_aspect)
        }
        Source::File(path) => {
            let Some(picture) = assets.frame(path, media.category == Category::Video) else {
                crate::gpu_programs::clear(encoder, &target.view);
                return None;
            };
            let entry = sources.entry(path.clone()).or_insert_with(|| (Target::new(frame.device, "file", picture.size), 0));
            if entry.0.size != picture.size {
                *entry = (Target::new(frame.device, "file", picture.size), 0);
            }
            if entry.1 != picture.version {
                upload(frame.queue, &entry.0, picture.rgba);
                entry.1 = picture.version;
            }
            let aspect = aspect_of(entry.0.size);
            let pass = Pass { source: copy, params: &Params::default(), images: &[&entry.0.view], target, mix: 1.0 };
            drawn(programs.record(frame.device, encoder, &pass, &frame.clock), aspect)
        }
    }
}

/// An effect shown on a rainbow, for its thumbnail and preview.
#[allow(clippy::too_many_arguments)] // the pieces of one frame, passed apart to satisfy the borrow checker
fn draw_effect_demo(programs: &mut Programs, rainbow: &ShaderSource, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, media: &Media, params: &Params, work: &Target, target: &Target) {
    let Source::Shader(effect) = &media.source else { return };
    let below = Pass { source: rainbow, params: &Params::default(), images: &[], target: work, mix: 1.0 };
    programs.record(frame.device, encoder, &below, &frame.clock);
    let pass = Pass { source: effect, params, images: &[&work.view], target, mix: 1.0 };
    programs.record(frame.device, encoder, &pass, &frame.clock);
}

/// The colour correction of a surface, as the correction shader's inputs
/// (input 0 is the picture).
fn correction_params(show: &Show, index: usize, picture_aspect: f32) -> Params {
    let mut params = Params::default();
    for (slot, adjust) in Adjust::ALL.into_iter().enumerate() {
        params.values[slot + 1][0] = show.output.number(Setting::SurfaceAdjust(index, adjust), adjust.neutral());
    }
    // The picture frame: inputs 5 to 11 of the correction shader.
    let frame = show.surfaces.get(index).map(|s| s.frame).unwrap_or_default();
    let surface_aspect = show.surface_aspect(index);
    let size = frame.picture_size(surface_aspect, picture_aspect);
    let values = [surface_aspect, size.x, size.y, frame.zoom, frame.rotation, frame.offset.x, frame.offset.y];
    for (slot, value) in values.into_iter().enumerate() {
        params.values[5 + slot][0] = value;
    }
    params
}

/// Width per height of a picture size.
fn aspect_of((w, h): (u32, u32)) -> f32 {
    #[allow(clippy::cast_precision_loss)] // picture sizes
    let aspect = w.max(1) as f32 / h.max(1) as f32;
    aspect
}

fn upload(queue: &wgpu::Queue, target: &Target, rgba: &[u8]) {
    let (w, h) = target.size;
    if rgba.len() < (w as usize) * (h as usize) * 4 {
        return;
    }
    queue.write_texture(
        target.texture.as_image_copy(),
        rgba,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
}

fn read_back(device: &wgpu::Device) -> ReadBack {
    ReadBack {
        buffer: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixel mapping"),
            size: u64::from(SAMPLE_ROW_BYTES * SAMPLE_H),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
        state: Arc::new(AtomicU8::new(PENDING)),
        in_flight: false,
    }
}

fn copy_to_buffer(encoder: &mut wgpu::CommandEncoder, small: &Target, buffer: &wgpu::Buffer) {
    encoder.copy_texture_to_buffer(
        small.texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SAMPLE_ROW_BYTES), rows_per_image: Some(SAMPLE_H) },
        },
        wgpu::Extent3d { width: SAMPLE_W, height: SAMPLE_H, depth_or_array_layers: 1 },
    );
}

/// Whether a surface is shown in the output state.
#[must_use]
pub fn surface_visible(show: &Show, index: usize) -> bool {
    show.output.get(Setting::SurfaceVisible(index)) != Some(&Value::Flag(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampling_picks_the_nearest_read_back_colour() {
        let mut samples = vec![[0u8; 4]; (SAMPLE_W * SAMPLE_H) as usize];
        samples[0] = [255, 0, 0, 255];
        let last = samples.len() - 1;
        samples[last] = [0, 0, 255, 255];
        assert_eq!(sample(&samples, Pos2::new(0.0, 0.0)), Some([255, 0, 0, 255]));
        assert_eq!(sample(&samples, Pos2::new(1.0, 1.0)), Some([0, 0, 255, 255]));
        assert_eq!(sample(&[], Pos2::new(0.5, 0.5)), None);
    }
}
