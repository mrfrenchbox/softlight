//! Renders the canvas content (generated pattern mixed with video) into an
//! off-screen texture that the UI, the output window and the LED sampler share.

use eframe::wgpu;
use eframe::wgpu::util::DeviceExt;

use super::{CANVAS_FORMAT, CANVAS_HEIGHT, CANVAS_WIDTH};

/// Bytes per RGBA8 pixel.
const BYTES_PER_PIXEL: u32 = 4;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    time: f32,
    video_mix: f32,
    aspect: f32,
    pad: f32,
}

#[derive(Debug)]
pub struct ContentRenderer {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    params: wgpu::Buffer,
    video_texture: wgpu::Texture,
    /// Kept so the canvas texture lives as long as its view.
    _canvas_texture: wgpu::Texture,
    pub canvas_view: wgpu::TextureView,
}

impl ContentRenderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("content.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("content"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(CANVAS_FORMAT.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let canvas_texture = canvas_texture(device, "canvas", CANVAS_FORMAT, true);
        let canvas_view = canvas_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let video_texture = canvas_texture_for_video(device);
        let video_view = video_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("content params"),
            contents: bytemuck::bytes_of(&Params::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("content"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&video_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            pipeline,
            bind_group,
            params,
            video_texture,
            _canvas_texture: canvas_texture,
            canvas_view,
        }
    }

    /// Uploads one decoded RGBA video frame of the canvas size.
    pub fn upload_video_frame(&self, queue: &wgpu::Queue, rgba: &[u8]) {
        queue.write_texture(
            self.video_texture.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(CANVAS_WIDTH * BYTES_PER_PIXEL),
                rows_per_image: Some(CANVAS_HEIGHT),
            },
            canvas_extent(),
        );
    }

    /// Records the content render pass into `encoder`.
    pub fn render(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        time: f32,
        video_mix: f32,
    ) {
        #[allow(clippy::cast_precision_loss)] // canvas sizes are small integers
        let aspect = CANVAS_WIDTH as f32 / CANVAS_HEIGHT as f32;
        let params = Params {
            time,
            video_mix,
            aspect,
            pad: 0.0,
        };
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("content"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.canvas_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

use bytemuck::Zeroable as _;

pub const fn canvas_extent() -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: CANVAS_WIDTH,
        height: CANVAS_HEIGHT,
        depth_or_array_layers: 1,
    }
}

fn canvas_texture(
    device: &wgpu::Device,
    label: &str,
    format: wgpu::TextureFormat,
    render_target: bool,
) -> wgpu::Texture {
    let mut usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
    if render_target {
        usage |= wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    }
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: canvas_extent(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn canvas_texture_for_video(device: &wgpu::Device) -> wgpu::Texture {
    canvas_texture(device, "video", wgpu::TextureFormat::Rgba8Unorm, false)
}
