//! The fusions « Produit » and « Écran » (`state::BLEND_MODES`), drawn on
//! the graphics card. egui lays every shape one way (its colour over what
//! is below, less its transparency): that is « Normal », and « Addition »
//! with a zero transparency (`surface_draw`). A product and a screen need
//! what is below, colour by colour, so a surface in one of them is drawn
//! by a program of its own, in its turn among egui's shapes (a paint
//! callback), with egui's very shader (`blend_draw.wgsl`) and another way
//! of laying its colours:
//!
//! - « Produit »: below × picture. Its white leaves what is below, its
//!   black hides it. Not dimmed by the master: what is below already is,
//!   so the product is dimmed once, exactly.
//! - « Écran »: below + picture × (1 − below). Its black leaves what is
//!   below, its white whitens it. The picture is dimmed by the master
//!   through the blend constant, so this is exact too: in a blackout,
//!   nothing is below and the picture counts for nothing.
//!
//! The opacity mixes each with what is below, as in « Normal ». Pixel
//! mapping mixes the colours it reads back the same way (`Blend::over`):
//! what is sent is what is drawn.
//!
//! The programs are made once per graphics card and kept with egui's
//! renderer (`install`: at the start, and for the pictures of the tests).
//! Without them, or without the surface's picture, the surface is drawn
//! plain, as « Normal », dimmed by the master all the same.
//!
//! Called on the window's thread while the plan and the output views are
//! drawn (`Laying::lay`); egui-wgpu runs the programs when it paints the
//! frame, the plan's or an output window's.

#[cfg(test)]
mod tests;

use std::num::NonZeroU64;
use std::sync::Mutex;

use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, RenderState, ScreenDescriptor};
use egui::{Color32, Mesh, Painter, Shape};
use wgpu::util::DeviceExt;

use crate::layers::Layers;

/// Where `install` notes, in egui's memory, that the programs are there.
const INSTALLED: &str = "softlight-programmes-de-fusion";
/// Bytes of one vertex as egui lays them: position, picture point, colour.
const VERTEX_BYTES: u64 = 5 * 4;
/// Bytes of the program's settings (`Locals` in the shader).
const LOCALS_BYTES: u64 = 16;

/// How a surface is laid over what is below it, as `state::BLEND_MODES`
/// lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    /// It hides what is below, less its transparency.
    Normal,
    /// Its colours add to what is below; its black leaves it.
    Add,
    /// « Produit »: what is below times its colours.
    Multiply,
    /// « Écran »: the inverse of the product of the inverses.
    Screen,
}

impl Blend {
    /// From its index in `state::BLEND_MODES`: « Normal » for no choice or
    /// an unknown one.
    #[must_use]
    pub const fn from_index(index: Option<usize>) -> Self {
        match index {
            Some(1) => Self::Add,
            Some(2) => Self::Multiply,
            Some(3) => Self::Screen,
            _ => Self::Normal,
        }
    }

    /// The master's `level` in a surface's own colours: all of it for what
    /// egui lays, none for the two programs, which apply it exactly
    /// themselves (module header).
    #[must_use]
    pub const fn tint_level(self, level: f32) -> f32 {
        if self.own_program() { 1.0 } else { level }
    }

    /// Whether egui's laying cannot draw it.
    const fn own_program(self) -> bool {
        matches!(self, Self::Multiply | Self::Screen)
    }

    /// `own` laid over `below` with `opacity`, colour by colour, in 0..1
    /// (the values sent, which the graphics card blends): what pixel
    /// mapping reads where surfaces overlap, as the outputs draw it.
    #[must_use]
    pub fn over(self, own: [f32; 3], below: [f32; 3], opacity: f32) -> [f32; 3] {
        std::array::from_fn(|i| {
            // Premultiplied, as egui and the programs lay it.
            let (laid, under) = (own[i] * opacity, below[i]);
            match self {
                Self::Normal => laid + under * (1.0 - opacity),
                Self::Add => (laid + under).min(1.0),
                Self::Multiply => under * (laid + 1.0 - opacity),
                Self::Screen => laid + under * (1.0 - laid),
            }
        })
    }
}

/// Makes the programs on the graphics card of `rs`, and notes in `ctx`
/// that its surfaces may use them.
pub fn install(ctx: &egui::Context, rs: &RenderState) {
    let programs = Programs::new(&rs.device, rs.target_format);
    rs.renderer.write().callback_resources.insert(programs);
    ctx.data_mut(|data| data.insert_temp(egui::Id::new(INSTALLED), true));
}

/// Whether `install` was called for this context.
fn installed(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(egui::Id::new(INSTALLED))).unwrap_or(false)
}

/// How one surface's mesh is laid this frame.
#[derive(Clone, Copy)]
pub struct Laying<'a> {
    pub blend: Blend,
    /// The master's level for this surface: 0 in a blackout, 1 for what is
    /// tried on it.
    pub level: f32,
    /// Where the surface's picture is on the graphics card.
    pub layers: &'a Layers,
}

impl Laying<'_> {
    /// Lays `mesh` (tinted as `surface_draw` tints it) with `painter`: as
    /// any egui shape, or by its own program for « Produit » and « Écran ».
    pub fn lay(&self, painter: &Painter, mesh: Mesh) {
        let picture = if self.blend.own_program() && installed(painter.ctx()) { self.layers.surface_view(mesh.texture_id) } else { None };
        let Some(picture) = picture else {
            painter.add(Shape::mesh(self.plain(mesh)));
            return;
        };
        let rect = mesh.calc_bounds();
        let draw = Draw { mesh, picture, blend: self.blend, level: self.level, ready: Mutex::new(None) };
        painter.add(egui_wgpu::Callback::new_paint_callback(rect, draw));
    }

    /// `mesh` as « Normal » lays it: its colours, left undimmed for a
    /// program, dimmed by the master here.
    fn plain(&self, mut mesh: Mesh) -> Mesh {
        if self.blend.own_program() {
            for vertex in &mut mesh.vertices {
                vertex.color = dimmed(vertex.color, self.level);
            }
        }
        mesh
    }
}

/// A premultiplied colour dimmed to `level`, its opacity kept.
fn dimmed(color: Color32, level: f32) -> Color32 {
    let [r, g, b, a] = color.to_array();
    let scale = |c: u8| crate::render::byte(f32::from(c) / 255.0 * level);
    Color32::from_rgba_premultiplied(scale(r), scale(g), scale(b), a)
}

/// One surface drawn by a program, in its turn among egui's shapes.
struct Draw {
    mesh: Mesh,
    picture: wgpu::TextureView,
    blend: Blend,
    level: f32,
    /// Its buffers and bindings, made by `prepare` for `paint`.
    ready: Mutex<Option<Ready>>,
}

/// What `paint` binds.
struct Ready {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    locals: wgpu::BindGroup,
    picture: wgpu::BindGroup,
    count: u32,
}

impl CallbackTrait for Draw {
    fn prepare(&self, device: &wgpu::Device, _queue: &wgpu::Queue, screen: &ScreenDescriptor, _encoder: &mut wgpu::CommandEncoder, resources: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let ready = resources.get::<Programs>().and_then(|programs| programs.ready(device, screen, &self.mesh, &self.picture));
        if let Ok(mut slot) = self.ready.lock() {
            *slot = ready;
        }
        Vec::new()
    }

    fn paint(&self, info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, resources: &CallbackResources) {
        let Some(pipeline) = resources.get::<Programs>().and_then(|programs| programs.pipeline(self.blend)) else { return };
        let Ok(slot) = self.ready.lock() else { return };
        let Some(ready) = slot.as_ref() else { return };
        // egui narrowed the viewport to the callback's rectangle; the mesh
        // is in the window's points, as egui's own. Its clip stays.
        let [width, height] = info.screen_size_px;
        #[allow(clippy::cast_precision_loss)] // a window's size in pixels
        pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
        pass.set_pipeline(pipeline);
        let level = f64::from(self.level.clamp(0.0, 1.0));
        pass.set_blend_constant(wgpu::Color { r: level, g: level, b: level, a: 1.0 });
        pass.set_bind_group(0, &ready.locals, &[]);
        pass.set_bind_group(1, &ready.picture, &[]);
        pass.set_vertex_buffer(0, ready.vertices.slice(..));
        pass.set_index_buffer(ready.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..ready.count, 0, 0..1);
    }
}

/// The two programs on one graphics card, kept with egui-wgpu's renderer.
struct Programs {
    multiply: wgpu::RenderPipeline,
    screen: wgpu::RenderPipeline,
    locals: wgpu::BindGroupLayout,
    picture: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Programs {
    /// Both programs for pictures drawn into `format`, with egui's
    /// bindings and vertices.
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("fusions"), source: wgpu::ShaderSource::Wgsl(include_str!("blend_draw.wgsl").into()) });
        let locals = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fusions : réglages"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: NonZeroU64::new(LOCALS_BYTES) },
                count: None,
            }],
        });
        let picture = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fusions : image"),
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
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("fusions"), bind_group_layouts: &[Some(&locals), Some(&picture)], immediate_size: 0 });
        let pipeline = |label: &str, color: wgpu::BlendComponent| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: VERTEX_BYTES,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Uint32],
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    // As egui's renderer: it blends in gamma, unless the
                    // window's format is sRGB.
                    entry_point: Some(if format.is_srgb() { "fs_main_linear_framebuffer" } else { "fs_main_gamma_framebuffer" }),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState {
                            color,
                            // egui's own, so the window's alpha is the same.
                            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::OneMinusDstAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            // below × laid + below × (1 − its opacity)
            multiply: pipeline("fusion Produit", wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add }),
            // laid × master + below × (1 − laid)
            screen: pipeline("fusion Écran", wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Constant, dst_factor: wgpu::BlendFactor::OneMinusSrc, operation: wgpu::BlendOperation::Add }),
            locals,
            picture,
            // As egui's for a picture registered with linear filtering.
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { label: Some("fusions"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
        }
    }

    /// The program of `blend`; `None` for the two egui lays itself.
    const fn pipeline(&self, blend: Blend) -> Option<&wgpu::RenderPipeline> {
        match blend {
            Blend::Multiply => Some(&self.multiply),
            Blend::Screen => Some(&self.screen),
            Blend::Normal | Blend::Add => None,
        }
    }

    /// The buffers and bindings of `mesh` over `picture`, for a frame of
    /// `screen`; `None` for an empty mesh.
    fn ready(&self, device: &wgpu::Device, screen: &ScreenDescriptor, mesh: &Mesh, picture: &wgpu::TextureView) -> Option<Ready> {
        let count = u32::try_from(mesh.indices.len()).ok().filter(|count| *count > 0)?;
        let buffer = |label: &str, contents: &[u8], usage: wgpu::BufferUsages| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let vertices = buffer("fusions : sommets", &vertex_bytes(mesh), wgpu::BufferUsages::VERTEX);
        let indices = buffer("fusions : triangles", &mesh.indices.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>(), wgpu::BufferUsages::INDEX);
        let settings = buffer("fusions : réglages", &locals_bytes(screen), wgpu::BufferUsages::UNIFORM);
        let locals = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("fusions : réglages"), layout: &self.locals, entries: &[wgpu::BindGroupEntry { binding: 0, resource: settings.as_entire_binding() }] });
        let picture = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fusions : image"),
            layout: &self.picture,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(picture) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) }],
        });
        Some(Ready { vertices, indices, locals, picture, count })
    }
}

/// The vertices of `mesh` as egui's shader reads them: position and
/// picture point in points (four floats), then the colour's four bytes.
fn vertex_bytes(mesh: &Mesh) -> Vec<u8> {
    mesh.vertices
        .iter()
        .flat_map(|v| {
            let floats = [v.pos.x, v.pos.y, v.uv.x, v.uv.y].map(f32::to_le_bytes);
            floats.into_iter().flatten().chain(v.color.to_array())
        })
        .collect()
}

/// The program's settings: the screen's size in points, dithering on (as
/// eframe's renderer), and the unused padding.
fn locals_bytes(screen: &ScreenDescriptor) -> Vec<u8> {
    #[allow(clippy::cast_precision_loss)] // a window's size in pixels
    let points = screen.size_in_pixels.map(|pixels| pixels as f32 / screen.pixels_per_point);
    [points[0].to_le_bytes(), points[1].to_le_bytes(), 1u32.to_le_bytes(), 0u32.to_le_bytes()].concat()
}
