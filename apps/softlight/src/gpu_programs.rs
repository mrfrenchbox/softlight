//! Runs ISF shaders on the graphics card: each shader is turned into a
//! render pipeline once (and again when its file changes), then every pass
//! draws one full-screen triangle into a target texture. A shader that
//! cannot be built is reported and its target stays black: a mistake in a
//! hand-written material never stops the show.

use std::borrow::Cow;
use std::collections::HashMap;
use std::num::NonZeroU64;

use eframe::wgpu;

use crate::isf::{self, InputKind};
use crate::media::{Origin, Params, ShaderSource};

/// Format pictures are computed in (values as shaders write them).
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Format the interface reads them in, so they show as written.
pub const DISPLAY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Bytes between two passes' settings in the uniform buffer (a multiple of
/// the 256-byte alignment every graphics card accepts).
const UNIFORM_STRIDE: u64 = 512;
/// Passes one frame can record.
const MAX_PASSES: u64 = 512;
/// Bytes of one pass's settings.
const UNIFORM_BYTES: u64 = ((isf::HEADER_SLOTS + isf::MAX_INPUTS) * 16) as u64;

/// Full-screen triangle; `uv` goes from (0,0) bottom-left to (1,1)
/// top-right, as ISF's `isf_FragNormCoord`.
const VERTEX: &str = r"
struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> Out {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: Out;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = p;
    return o;
}
";

/// A texture shaders draw into and read from.
#[derive(Debug)]
pub struct Target {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub size: (u32, u32),
}

impl Target {
    #[must_use]
    pub fn new(device: &wgpu::Device, label: &str, size: (u32, u32)) -> Self {
        let size = (size.0.max(1), size.1.max(1));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[DISPLAY_FORMAT],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view, size }
    }

    /// The view the interface draws with.
    #[must_use]
    pub fn display_view(&self) -> wgpu::TextureView {
        self.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(DISPLAY_FORMAT), ..wgpu::TextureViewDescriptor::default() })
    }
}

/// Time values every shader receives.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pub time: f32,
    pub delta: f32,
    pub frame: u64,
    pub beat: f32,
    pub bpm: f32,
}

/// One pass to draw.
pub struct Pass<'a> {
    pub source: &'a ShaderSource,
    pub params: &'a Params,
    /// One view per image input of the shader, in order.
    pub images: &'a [&'a wgpu::TextureView],
    pub target: &'a Target,
    /// For an effect: how much of it is mixed over the picture below.
    pub mix: f32,
}

#[derive(Debug)]
struct Program {
    pipeline: wgpu::RenderPipeline,
    images: usize,
    inputs: Vec<isf::Input>,
}

#[derive(Debug)]
struct Compiled {
    version: u64,
    program: Result<Program, String>,
}

#[derive(Debug)]
pub struct Programs {
    vertex: wgpu::ShaderModule,
    /// Bind group and pipeline layouts, by number of image inputs.
    layouts: Vec<(wgpu::BindGroupLayout, wgpu::PipelineLayout)>,
    cache: HashMap<Origin, Compiled>,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    staging: Vec<u8>,
    blank: Target,
}

impl Programs {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("isf vertex"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(VERTEX)),
        });
        let layouts = (0..=isf::MAX_IMAGES).map(|images| layout(device, images)).collect();
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("isf sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("isf inputs"),
            size: UNIFORM_STRIDE * MAX_PASSES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let blank = Target::new(device, "blank", (1, 1));
        Self { vertex, layouts, cache: HashMap::new(), sampler, uniforms, staging: Vec::new(), blank }
    }

    /// Starts a new frame of passes.
    pub fn begin_frame(&mut self) {
        self.staging.clear();
    }

    /// Sends this frame's settings to the graphics card. Call before
    /// submitting the commands recorded this frame.
    pub fn finish_frame(&self, queue: &wgpu::Queue) {
        if !self.staging.is_empty() {
            queue.write_buffer(&self.uniforms, 0, &self.staging);
        }
    }

    /// Why a shader cannot run on the graphics card, if it cannot.
    #[must_use]
    pub fn error_of(&self, origin: &Origin) -> Option<&str> {
        self.cache.get(origin).and_then(|c| c.program.as_ref().err()).map(String::as_str)
    }

    /// Records one pass. If the shader cannot run, or the frame has no room
    /// left, the target is cleared to black and `false` is returned.
    pub fn record(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, pass: &Pass<'_>, clock: &Clock) -> bool {
        self.prepare(device, pass.source);
        let offset = self.staging.len() as u64;
        let program = self.cache.get(&pass.source.origin).and_then(|c| c.program.as_ref().ok());
        let Some(program) = program.filter(|_| offset / UNIFORM_STRIDE < MAX_PASSES) else {
            clear(encoder, &pass.target.view);
            return false;
        };
        write_uniforms(&mut self.staging, program, pass, clock);
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.uniforms, offset, size: NonZeroU64::new(UNIFORM_BYTES) }),
            },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
        ];
        for i in 0..program.images {
            let view = pass.images.get(i).copied().unwrap_or(&self.blank.view);
            let binding = u32::try_from(2 + i).unwrap_or(u32::MAX);
            entries.push(wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) });
        }
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("isf pass"),
            layout: &self.layouts[program.images].0,
            entries: &entries,
        });
        let mut render = begin(encoder, &pass.target.view, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
        render.set_pipeline(&program.pipeline);
        render.set_bind_group(0, &bind_group, &[]);
        render.draw(0..3, 0..1);
        true
    }

    /// Builds (or rebuilds after a change) the program of a shader.
    fn prepare(&mut self, device: &wgpu::Device, source: &ShaderSource) {
        let fresh = self.cache.get(&source.origin).is_some_and(|c| c.version == source.version);
        if fresh {
            return;
        }
        let program = build(device, &self.vertex, &self.layouts, source);
        if let Err(e) = &program {
            eprintln!("shader {:?} : {e}", source.origin);
        }
        self.cache.insert(source.origin.clone(), Compiled { version: source.version, program });
    }
}

fn layout(device: &wgpu::Device, images: usize) -> (wgpu::BindGroupLayout, wgpu::PipelineLayout) {
    let mut entries = vec![
        wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: NonZeroU64::new(UNIFORM_BYTES) },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        },
    ];
    for i in 0..images {
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: u32::try_from(2 + i).unwrap_or(u32::MAX),
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
    }
    let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("isf"), entries: &entries });
    let pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("isf"),
        bind_group_layouts: &[Some(&group)],
        immediate_size: 0,
    });
    (group, pipeline)
}

fn build(device: &wgpu::Device, vertex: &wgpu::ShaderModule, layouts: &[(wgpu::BindGroupLayout, wgpu::PipelineLayout)], source: &ShaderSource) -> Result<Program, String> {
    let shader = source.parsed.as_ref().map_err(Clone::clone)?;
    let module = shader.compile().map_err(|e| e.to_string())?;
    let images = shader.images().len();
    let layout = &layouts.get(images).ok_or("trop d'images")?.1;
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let fragment = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("isf"), source: wgpu::ShaderSource::Naga(Cow::Owned(module)) });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("isf"),
        layout: Some(layout),
        vertex: wgpu::VertexState { module: vertex, entry_point: Some("vs_main"), compilation_options: wgpu::PipelineCompilationOptions::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module: &fragment,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(FORMAT.into())],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    if let Some(error) = pollster::block_on(scope.pop()) {
        return Err(error.to_string());
    }
    Ok(Program { pipeline, images, inputs: shader.inputs.clone() })
}

/// Appends one pass's settings, as the shader's uniform block expects.
fn write_uniforms(staging: &mut Vec<u8>, program: &Program, pass: &Pass<'_>, clock: &Clock) {
    let mut slots = [[0.0_f32; 4]; isf::HEADER_SLOTS + isf::MAX_INPUTS];
    #[allow(clippy::cast_precision_loss)] // sizes and frame counts fit
    let (w, h, frame) = (pass.target.size.0 as f32, pass.target.size.1 as f32, clock.frame as f32);
    slots[0] = [clock.time, clock.delta, w, h];
    slots[1] = [frame, clock.beat, clock.bpm, pass.mix];
    slots[2] = [2026.0, 11.0, 14.0, clock.time];
    for (index, input) in program.inputs.iter().enumerate().take(isf::MAX_INPUTS) {
        let value = pass.params.values[index];
        slots[isf::HEADER_SLOTS + index] = match &input.kind {
            InputKind::Float { min, max, .. } => [min + value[0] * (max - min), 0.0, 0.0, 0.0],
            InputKind::Bool { .. } | InputKind::Event => [if value[0] > 0.5 { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            InputKind::Long { values, .. } => [long_value(values, value[0]), 0.0, 0.0, 0.0],
            InputKind::Point { min, max, .. } => [min[0] + value[0] * (max[0] - min[0]), min[1] + value[1] * (max[1] - min[1]), 0.0, 0.0],
            InputKind::Color { .. } => value,
            InputKind::Image => [0.0; 4],
        };
    }
    for slot in &slots {
        for v in slot {
            staging.extend_from_slice(&v.to_le_bytes());
        }
    }
    let stride = usize::try_from(UNIFORM_STRIDE).unwrap_or(512);
    staging.resize(staging.len().div_ceil(stride) * stride, 0);
}

/// The list entry chosen by a 0..1 value.
#[must_use]
pub fn long_value(values: &[i32], unit: f32) -> f32 {
    if values.is_empty() {
        return unit;
    }
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // short lists, clamped
    let index = (unit.clamp(0.0, 1.0) * (values.len() - 1) as f32).round() as usize;
    #[allow(clippy::cast_precision_loss)] // small list values
    let v = values[index.min(values.len() - 1)] as f32;
    v
}

fn begin<'e>(encoder: &'e mut wgpu::CommandEncoder, view: &'e wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("isf"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// Clears a target to black.
pub fn clear(encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
    drop(begin(encoder, view, wgpu::LoadOp::Clear(wgpu::Color::BLACK)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_values_follow_the_slider() {
        assert!((long_value(&[1, 2, 4, 8], 0.0) - 1.0).abs() < f32::EPSILON);
        assert!((long_value(&[1, 2, 4, 8], 1.0) - 8.0).abs() < f32::EPSILON);
        assert!((long_value(&[1, 2, 4, 8], 0.4) - 2.0).abs() < f32::EPSILON);
        assert!((long_value(&[], 0.3) - 0.3).abs() < f32::EPSILON);
    }
}
