//! Runs ISF shaders on the graphics card: each shader is turned into a
//! render pipeline once (and again when its file changes), then every pass
//! draws one full-screen triangle into a target texture. A shader that
//! cannot be built is reported and its target stays black: a mistake in a
//! hand-written material never stops the show.
//!
//! Used by `layers` only: `Layers::update` records every pass of a frame
//! between `begin_frame` and `finish_frame`, on the window's thread.
//! Building a program blocks that thread: naga translates the GLSL, the
//! platform's own compiler builds the pipeline, and the error scopes are
//! awaited. It happens the first time a shader is drawn and after its file
//! changes; programs are kept from one show to the next.

use std::borrow::Cow;
use std::collections::HashMap;
use std::num::NonZeroU64;
use std::time::SystemTime;

use eframe::wgpu;

use crate::isf::{self, InputKind};
use crate::media::{Origin, Params, ShaderSource};

/// Format pictures are computed in and shown from: 8-bit values exactly as
/// the shaders write them (gamma-encoded, as in every ISF host), which is
/// what egui expects.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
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
    /// The texture, in `FORMAT`.
    pub texture: wgpu::Texture,
    /// Its plain view, in `FORMAT`: passes draw into it and read it, and
    /// egui shows it as it is.
    pub view: wgpu::TextureView,
    /// Width and height, in pixels.
    pub size: (u32, u32),
}

impl Target {
    /// A picture of `size` pixels (at least 1 × 1) that passes can draw
    /// into, read and copy.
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
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view, size }
    }
}

/// Time values every shader receives.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    /// Seconds on egui's clock (the frame's time): TIME.
    pub time: f32,
    /// Seconds since the previous frame: TIMEDELTA.
    pub delta: f32,
    /// Frames computed so far: FRAMEINDEX.
    pub frame: u64,
    /// Beats elapsed at the show's tempo: BEAT.
    pub beat: f32,
    /// The show's tempo, in beats per minute: BPM.
    pub bpm: f32,
}

/// One pass to draw.
pub struct Pass<'a> {
    /// The shader to run.
    pub source: &'a ShaderSource,
    /// Its settings, 0..1 as stored; `write_uniforms` maps them to each
    /// input's range.
    pub params: &'a Params,
    /// One view per image input of the shader, in order.
    pub images: &'a [&'a wgpu::TextureView],
    /// Where it draws, cleared to black first.
    pub target: &'a Target,
    /// For an effect: how much of it is mixed over the picture below.
    pub mix: f32,
}

/// A shader built for the graphics card.
#[derive(Debug)]
struct Program {
    pipeline: wgpu::RenderPipeline,
    /// Number of image inputs: picks the layout and the bindings.
    images: usize,
    /// The shader's inputs, to lay out its settings (`write_uniforms`).
    inputs: Vec<isf::Input>,
}

/// What building one version of a shader gave.
#[derive(Debug)]
struct Compiled {
    /// The `ShaderSource::version` it was built from.
    version: u64,
    /// The file's date it was built from (`None` for a built-in).
    modified: Option<SystemTime>,
    /// The program, or why it could not be built (`error_of`).
    program: Result<Program, String>,
}

impl Compiled {
    /// Whether this program was built from the shader as it is now. The
    /// file's date counts too: programs outlive a show, and the next show
    /// numbers its files from 0 again, even a file edited in between.
    fn fits(&self, source: &ShaderSource) -> bool {
        self.version == source.version && self.modified == source.modified
    }
}

/// Every shader's program, built on first use, and what all passes share.
#[derive(Debug)]
pub struct Programs {
    /// The full-screen triangle every pass draws.
    vertex: wgpu::ShaderModule,
    /// Bind group and pipeline layouts, by number of image inputs.
    layouts: Vec<(wgpu::BindGroupLayout, wgpu::PipelineLayout)>,
    /// Programs by where their shader comes from.
    cache: HashMap<Origin, Compiled>,
    /// Linear filtering, shared by every image input.
    sampler: wgpu::Sampler,
    /// Every pass's settings for the frame, `UNIFORM_STRIDE` bytes apart.
    uniforms: wgpu::Buffer,
    /// The same settings while the frame is recorded, sent at once by
    /// `finish_frame`.
    staging: Vec<u8>,
    /// Bound to an image input the pass gives no picture for.
    blank: Target,
    /// A pass of this frame was refused for lack of room (`ran_out`).
    ran_out: bool,
}

/// Whether one more pass fits in the frame, `staged` bytes of settings
/// being already written (`UNIFORM_STRIDE` per pass, `MAX_PASSES` at most).
const fn has_room(staged: u64) -> bool {
    staged / UNIFORM_STRIDE < MAX_PASSES
}

impl Programs {
    /// Makes the shared pieces; shaders are built later, on first use.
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
        Self { vertex, layouts, cache: HashMap::new(), sampler, uniforms, staging: Vec::new(), blank, ran_out: false }
    }

    /// Starts a new frame of passes.
    pub fn begin_frame(&mut self) {
        self.staging.clear();
        self.ran_out = false;
    }

    /// Whether a pass recorded since `begin_frame` found no room left in
    /// the frame: its target is black for that reason alone, so what was
    /// drawn from then on is not the picture its inputs give, and `layers`
    /// keeps none of it. A shader that cannot run does not count: it gives
    /// the same black at every frame, until its file changes.
    #[must_use]
    pub const fn ran_out(&self) -> bool {
        self.ran_out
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
    /// left, the target is cleared to black and `false` is returned. The
    /// first pass of a new or changed shader builds its program, which
    /// blocks (see the module doc).
    pub fn record(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, pass: &Pass<'_>, clock: &Clock) -> bool {
        self.prepare(device, pass.source);
        let offset = self.staging.len() as u64;
        let room = has_room(offset);
        self.ran_out |= !room;
        let program = self.cache.get(&pass.source.origin).and_then(|c| c.program.as_ref().ok());
        let Some(program) = program.filter(|_| room) else {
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
        let fresh = self.cache.get(&source.origin).is_some_and(|c| c.fits(source));
        if fresh {
            return;
        }
        let program = build(device, &self.vertex, &self.layouts, source);
        if let Err(e) = &program {
            crate::error_report::note(format!("shader {:?} : {e}", source.origin));
        }
        self.cache.insert(source.origin.clone(), Compiled { version: source.version, modified: source.modified, program });
    }
}

/// Layouts for a shader with `images` image inputs: its settings at
/// binding 0, the sampler at 1, the images from 2 on.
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

/// Turns a parsed shader into a pipeline: GLSL to naga, then the
/// platform's compiler. Blocks the calling thread while it works.
fn build(device: &wgpu::Device, vertex: &wgpu::ShaderModule, layouts: &[(wgpu::BindGroupLayout, wgpu::PipelineLayout)], source: &ShaderSource) -> Result<Program, String> {
    let shader = source.parsed.as_ref().map_err(Clone::clone)?;
    let module = compile_safely(|| shader.compile())?;
    let images = shader.images().len();
    let layout = &layouts.get(images).ok_or("trop d'images")?.1;
    let pipeline = catch_gpu_errors(device, || {
        let fragment = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("isf"), source: wgpu::ShaderSource::Naga(Cow::Owned(module)) });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
        })
    })?;
    Ok(Program { pipeline, images, inputs: shader.inputs.clone() })
}

/// Runs the shader compiler (naga) on the user's own text: a panic in it
/// becomes a message instead of ending the show.
fn compile_safely<T, E: std::fmt::Display>(compile: impl FnOnce() -> Result<T, E> + std::panic::UnwindSafe) -> Result<T, String> {
    std::panic::catch_unwind(compile)
        .map_err(|_| "le compilateur de shaders a échoué sur ce fichier".to_owned())?
        .map_err(|e| e.to_string())
}

/// Runs `work` with every kind of graphics card error caught and returned
/// as a message. Validation is not enough: the platform's own shader
/// compiler (DX12 on Windows, Metal on macOS) reports its refusals as
/// internal errors, and a full video memory as out of memory.
fn catch_gpu_errors<T>(device: &wgpu::Device, work: impl FnOnce() -> T) -> Result<T, String> {
    let out_of_memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let value = work();
    // Popped innermost first, as wgpu requires (it panics otherwise).
    let errors = [validation.pop(), internal.pop(), out_of_memory.pop()].map(pollster::block_on);
    match errors.into_iter().flatten().next() {
        Some(error) => Err(error.to_string()),
        None => Ok(value),
    }
}

/// Notes graphics card errors that no error scope caught (console and
/// errors file, `error_report.rs`), instead of
/// wgpu's default of ending the program: during a show, the outputs and
/// the DMX keep running. Installed once, where the device is first reached.
pub fn report_uncaught_errors(device: &wgpu::Device) {
    device.on_uncaptured_error(std::sync::Arc::new(|error: wgpu::Error| {
        crate::error_report::note(format!("carte graphique : {error}"));
    }));
}

/// Appends one pass's settings, as the shader's uniform block expects.
fn write_uniforms(staging: &mut Vec<u8>, program: &Program, pass: &Pass<'_>, clock: &Clock) {
    let mut slots = [[0.0_f32; 4]; isf::HEADER_SLOTS + isf::MAX_INPUTS];
    #[allow(clippy::cast_precision_loss)] // sizes and frame counts fit
    let (w, h, frame) = (pass.target.size.0 as f32, pass.target.size.1 as f32, clock.frame as f32);
    slots[0] = [clock.time, clock.delta, w, h];
    slots[1] = [frame, clock.beat, clock.bpm, pass.mix];
    // DATE (year, month, day, seconds): a fixed day for now, and TIME in
    // place of the seconds since midnight.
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
    fn a_panic_in_the_shader_compiler_becomes_a_message() {
        let crashed = compile_safely(|| -> Result<(), String> { panic!("naga") });
        assert_eq!(crashed, Err("le compilateur de shaders a échoué sur ce fichier".to_owned()));
        let refused = compile_safely(|| Err::<(), _>("ligne 3 : erreur"));
        assert_eq!(refused, Err("ligne 3 : erreur".to_owned()));
    }

    #[test]
    fn a_program_built_from_an_older_copy_of_its_file_is_not_reused() {
        let saved = SystemTime::UNIX_EPOCH;
        let edited = saved + std::time::Duration::from_secs(60);
        let origin = Origin::File("materiaux/plasma.fs".into());
        let built = Compiled { version: 0, modified: Some(saved), program: Err(String::new()) };
        assert!(built.fits(&ShaderSource::new(origin.clone(), String::new(), 0, Some(saved))));
        assert!(!built.fits(&ShaderSource::new(origin, String::new(), 0, Some(edited))));
    }

    #[test]
    fn a_frame_has_room_for_a_fixed_number_of_passes() {
        assert!(has_room(0));
        assert!(has_room((MAX_PASSES - 1) * UNIFORM_STRIDE), "the last pass that fits");
        assert!(!has_room(MAX_PASSES * UNIFORM_STRIDE), "the uniform buffer is full");
        assert!(!has_room((MAX_PASSES + 3) * UNIFORM_STRIDE));
    }

    #[test]
    fn list_values_follow_the_slider() {
        assert!((long_value(&[1, 2, 4, 8], 0.0) - 1.0).abs() < f32::EPSILON);
        assert!((long_value(&[1, 2, 4, 8], 1.0) - 8.0).abs() < f32::EPSILON);
        assert!((long_value(&[1, 2, 4, 8], 0.4) - 2.0).abs() < f32::EPSILON);
        assert!((long_value(&[], 0.3) - 0.3).abs() < f32::EPSILON);
    }
}
