//! The delay of an output (« Retard » in its inspector,
//! `OutputSettings::latency_ms`): its window shows its picture that much
//! later, to line it up with a slower output (an LED processor, a
//! projector that takes longer to show). Each frame the output is drawn as
//! usual, but into a picture on the graphics card kept in a ring (`Line`),
//! and the window shows the one drawn the delay ago, copied pixel for pixel
//! by a program of its own (`output_delay.wgsl`, `Shown`).
//!
//! The emergency blackout is never delayed: while it is on, the window is
//! drawn as without a delay. Pictures go on being kept meanwhile, so the
//! output stays in step with the slower one once it is lifted. Right after
//! a delay is set or the window changes size, nothing kept is old enough
//! yet: the oldest picture is shown, for at most the delay, as the slower
//! output would hold its own.
//!
//! A ring takes no more of the card's memory than the delay needs, and at
//! most `BUDGET` bytes. Once it is full, a picture goes where they are
//! closest (`Line::make_room`): the ring still spans the delay, with
//! pictures further apart, so a large output with a long delay is renewed
//! less often; the inspector says how often (`rate`). A ring is let go
//! once its output is no longer shown (`Delays::sweep`).
//!
//! Window's thread, under the application's lock, inside each output
//! window's frame (`output_window.rs`). Drawing a picture takes egui-wgpu's
//! renderer for a moment, which eframe does not hold then: it paints a
//! window once its frame is over. A picture is drawn before the frame's
//! new textures reach the card: a text or a picture that appears in this
//! very frame is missing from that one picture only.

#[cfg(test)]
mod tests;

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, RenderState, ScreenDescriptor};
use egui::epaint::ClippedPrimitive;
use egui::{Pos2, Rect};

use crate::canvas_draw::{Scene, Transform};
use crate::outputs::Output;

/// The longest delay, in milliseconds: the inspector's limit. A longer one
/// from a hand-edited file counts as this.
pub const MAX_LATENCY_MS: u32 = 500;
/// Most memory one output's ring takes on the graphics card, in bytes: a
/// whole delay of 500 ms at 60 frames a second for an output in 1920 ×
/// 1080 (32 pictures).
const BUDGET: u64 = 256 << 20;
/// Most pictures one ring keeps, however small.
const MOST_PICTURES: usize = 64;

/// The delay of `output`, in seconds; `None` without one.
fn latency_of(output: &Output) -> Option<f64> {
    let ms = output.settings.latency_ms.min(MAX_LATENCY_MS);
    (ms > 0).then(|| f64::from(ms) / 1000.0)
}

/// How many pictures a ring of pictures of `size` pixels keeps at most: as
/// many as `BUDGET` allows, two at least, `MOST_PICTURES` at most.
fn pictures_for(size: (u32, u32)) -> usize {
    let bytes = u64::from(size.0.max(1)) * u64::from(size.1.max(1)) * 4;
    usize::try_from(BUDGET / bytes).unwrap_or(MOST_PICTURES).clamp(2, MOST_PICTURES)
}

/// About how many times a second, at most, the delayed picture of an
/// output of `resolution` is renewed with a delay of `latency_ms`; as
/// often as the window is drawn when that is less. `None` without a delay.
/// The first two pictures of a full ring stay (one of them is shown): the
/// others share the delay.
#[must_use]
pub fn rate(latency_ms: u32, resolution: (u32, u32)) -> Option<f64> {
    let latency = f64::from(latency_ms.min(MAX_LATENCY_MS)) / 1000.0;
    #[allow(clippy::cast_precision_loss)] // at most MOST_PICTURES
    let shared = pictures_for(resolution).saturating_sub(2).max(1) as f64;
    (latency > 0.0).then(|| shared / latency)
}

/// The delay lines of the output windows, by output.
#[derive(Default)]
pub struct Delays {
    /// The graphics card; none: no delay is possible.
    rs: Option<RenderState>,
    /// The ring of each output shown with a delay, by its id.
    lines: HashMap<u64, Line<wgpu::TextureView>>,
}

impl Delays {
    /// Delays drawn on the card of `rs`, whose renderer is given the copy
    /// program.
    #[must_use]
    pub fn new(rs: Option<RenderState>) -> Self {
        if let Some(rs) = &rs {
            let copier = Copier::new(&rs.device, rs.target_format);
            rs.renderer.write().callback_resources.insert(copier);
        }
        Self { rs, lines: HashMap::new() }
    }

    /// Draws `output` into its window's `rect` with its delay: keeps this
    /// frame's picture and shows the one drawn the delay ago. `false`: the
    /// window is to be drawn as without a delay (none set, the blackout,
    /// no graphics card).
    pub fn show(&mut self, ui: &egui::Ui, scene: &Scene<'_>, output: &Output, rect: Rect) -> bool {
        let (Some(latency), Some(rs)) = (latency_of(output), self.rs.as_ref()) else { return false };
        let ctx = ui.ctx();
        let ppp = ctx.pixels_per_point();
        let size = in_pixels(rect, ppp);
        let now = ui.input(|i| i.time);
        let line = self.lines.entry(output.id).or_default();
        if line.size != size {
            *line = Line { size, ..Line::default() };
        }
        let shown = line.frame(now, latency, |spare| {
            let picture = spare.unwrap_or_else(|| new_picture(rs, size));
            let screen = ScreenDescriptor { size_in_pixels: [size.0, size.1], pixels_per_point: ppp };
            draw_picture(rs, &picture, &drawn(ctx, scene, output, rect, ppp), &screen);
            picture
        });
        let Some(view) = shown.filter(|_| !scene.show.blackout).cloned() else { return false };
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(rect, Shown { view, bound: Mutex::new(None) }));
        true
    }

    /// The graphics card the outputs are drawn on.
    pub const fn card(&self) -> Option<&RenderState> {
        self.rs.as_ref()
    }

    /// Lets go of the rings of the outputs not shown since the last call:
    /// once per frame, after the output windows.
    pub fn sweep(&mut self) {
        self.lines.retain(|_, line| std::mem::take(&mut line.used));
    }

    /// Lets go of every ring: another show is in place.
    pub fn forget(&mut self) {
        self.lines.clear();
    }
}

/// `rect`, in points at `ppp` pixels per point, as whole pixels (one at
/// least): the size of the window's pictures.
fn in_pixels(rect: Rect, ppp: f32) -> (u32, u32) {
    let size = (rect.size() * ppp).round();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a window's size, one at least
    let whole = |v: f32| v.max(1.0) as u32;
    (whole(size.x), whole(size.y))
}

/// What the output's window would show now, ready for egui's renderer,
/// from the picture's top left corner: drawn on a layer of its own, then
/// taken off it so the window does not show it too. Also for the network
/// (`shared_output`).
pub(crate) fn drawn(ctx: &egui::Context, scene: &Scene<'_>, output: &Output, rect: Rect, ppp: f32) -> Vec<ClippedPrimitive> {
    let layer = egui::LayerId::new(egui::Order::Background, egui::Id::new(("softlight-retard", output.id)));
    let target = Rect::from_min_size(Pos2::ZERO, rect.size());
    let local = Scene { t: Transform { origin: scene.t.origin - rect.min.to_vec2(), zoom: scene.t.zoom }, ..*scene };
    // The picture is cleared to black before it is drawn.
    crate::output_view::draw_on_black(&egui::Painter::new(ctx.clone(), layer, target), &local, output, target);
    let list = ctx.graphics_mut(|layers| std::mem::take(layers.entry(layer)));
    ctx.tessellate(list.all_entries().cloned().collect(), ppp)
}

/// A picture of `size` pixels on the card of `rs`, in the windows' format.
fn new_picture(rs: &RenderState, size: (u32, u32)) -> wgpu::TextureView {
    let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("retard d'une sortie"),
        size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: rs.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Draws `primitives` into `picture`, cleared to black first, as egui's
/// renderer draws a window.
pub(crate) fn draw_picture(rs: &RenderState, picture: &wgpu::TextureView, primitives: &[ClippedPrimitive], screen: &ScreenDescriptor) {
    let mut encoder = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("retard d'une sortie") });
    let mut renderer = rs.renderer.write();
    let prepared = renderer.update_buffers(&rs.device, &rs.queue, &mut encoder, primitives, screen);
    let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store };
    let attachment = wgpu::RenderPassColorAttachment { view: picture, depth_slice: None, resolve_target: None, ops };
    let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("retard d'une sortie"), color_attachments: &[Some(attachment)], ..Default::default() });
    renderer.render(&mut pass.forget_lifetime(), primitives, screen);
    drop(renderer);
    // Given to the card before eframe draws the window, which fills
    // egui's buffers again.
    rs.queue.submit(prepared.into_iter().chain([encoder.finish()]));
}

/// The pictures of one output, oldest first, each with the time it was
/// drawn (`P`: a picture on the card, a plain number in the tests).
#[derive(Debug)]
struct Line<P> {
    /// Size of its pictures, in pixels.
    size: (u32, u32),
    /// Pictures kept, oldest first, with the time each was drawn.
    kept: VecDeque<(f64, P)>,
    /// Pictures no longer needed, drawn again rather than made anew.
    spare: Vec<P>,
    /// Shown since the last sweep.
    used: bool,
}

impl<P> Default for Line<P> {
    fn default() -> Self {
        Self { size: (0, 0), kept: VecDeque::new(), spare: Vec::new(), used: false }
    }
}

impl<P> Line<P> {
    /// One frame at `now`, for a delay of `latency`: puts aside the
    /// pictures no longer needed, keeps this frame's when there is room
    /// (`draw` draws it, into a spare picture when there is one), and
    /// gives the picture to show.
    fn frame(&mut self, now: f64, latency: f64, draw: impl FnOnce(Option<P>) -> P) -> Option<&P> {
        self.used = true;
        let before = now - latency;
        self.forget_before(before);
        if self.make_room(now) {
            let picture = draw(self.spare.pop());
            self.kept.push_back((now, picture));
        }
        self.shown(before)
    }

    /// Puts aside the pictures older than needed: those followed by one
    /// drawn at `before` or earlier, nearer to it.
    fn forget_before(&mut self, before: f64) {
        while self.kept.get(1).is_some_and(|(time, _)| *time <= before) {
            if let Some((_, picture)) = self.kept.pop_front() {
                self.spare.push(picture);
            }
        }
    }

    /// Whether the picture of `now` can be kept: the ring has room, or a
    /// picture can go (put aside) where the pictures, `now`'s counted, are
    /// closest. Never one of the first two, one of which is shown: a ring
    /// of two pictures waits for the older one to be put aside.
    fn make_room(&mut self, now: f64) -> bool {
        if self.kept.back().is_some_and(|(newest, _)| *newest >= now) {
            // This frame's picture is kept already.
            return false;
        }
        if self.kept.len() < pictures_for(self.size) {
            return true;
        }
        let times: Vec<f64> = self.kept.iter().map(|(time, _)| *time).chain([now]).collect();
        // Each window of three: the gap left if its middle one goes.
        let closest = times.windows(3).enumerate().skip(1).min_by(|(_, a), (_, b)| (a[2] - a[0]).total_cmp(&(b[2] - b[0])));
        let Some((first, _)) = closest else { return false };
        if let Some((_, picture)) = self.kept.remove(first + 1) {
            self.spare.push(picture);
        }
        true
    }

    /// The picture to show for `before`: of the two drawn around it, the
    /// nearer; while none is that old, the oldest.
    fn shown(&self, before: f64) -> Option<&P> {
        let later = self.kept.iter().position(|(time, _)| *time > before).unwrap_or(self.kept.len());
        let older = later.checked_sub(1).and_then(|i| self.kept.get(i));
        let nearer = match (older, self.kept.get(later)) {
            (Some(older), Some(newer)) if newer.0 - before < before - older.0 => newer,
            (Some(older), _) => older,
            (None, newer) => newer?,
        };
        Some(&nearer.1)
    }
}

/// A kept picture shown in its window, in egui's turn.
struct Shown {
    view: wgpu::TextureView,
    /// Its binding, made by `prepare` for `paint`.
    bound: Mutex<Option<wgpu::BindGroup>>,
}

impl CallbackTrait for Shown {
    fn prepare(&self, device: &wgpu::Device, _queue: &wgpu::Queue, _screen: &ScreenDescriptor, _encoder: &mut wgpu::CommandEncoder, resources: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let bound = resources.get::<Copier>().map(|copier| copier.bind(device, &self.view));
        if let Ok(mut slot) = self.bound.lock() {
            *slot = bound;
        }
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, resources: &CallbackResources) {
        let Some(copier) = resources.get::<Copier>() else { return };
        let Ok(slot) = self.bound.lock() else { return };
        let Some(bound) = slot.as_ref() else { return };
        // egui set the viewport to the callback's rectangle: the window,
        // which the picture covers.
        pass.set_pipeline(&copier.pipeline);
        pass.set_bind_group(0, bound, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// The program that copies a kept picture into its window, kept with
/// egui-wgpu's renderer.
struct Copier {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Copier {
    /// The program for windows of `format`, the pictures' own.
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("retard"), source: wgpu::ShaderSource::Wgsl(include_str!("output_delay.wgsl").into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("retard : image"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { multisampled: false, sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2 },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("retard"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("retard"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_main"), buffers: &[], compilation_options: wgpu::PipelineCompilationOptions::default() },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                // Copied as it is: same format, same size, nothing blended.
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        // Pixel for pixel: the picture has the window's size.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("retard"), mag_filter: wgpu::FilterMode::Nearest, min_filter: wgpu::FilterMode::Nearest, ..Default::default() });
        Self { pipeline, layout, sampler }
    }

    /// The binding of the picture `view`.
    fn bind(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("retard : image"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) }],
        })
    }
}
