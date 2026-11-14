//! LED pixel sampler: a compute pass reads the canvas colour under every
//! LED pixel, then the result is copied into a small ring of read-back
//! buffers so the CPU never waits for the GPU.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use eframe::wgpu;
use eframe::wgpu::util::DeviceExt;

/// Read-back buffers in flight; three keeps one free while two are pending.
const RING_SIZE: usize = 3;
/// Threads per compute workgroup, must match `sample.wgsl`.
const WORKGROUP_SIZE: u32 = 64;
/// Bytes per packed RGBA8 sample.
const SAMPLE_BYTES: u64 = 4;
/// Map states shared with the `map_async` callback.
const PENDING: u8 = 0;
const MAPPED: u8 = 1;
const FAILED: u8 = 2;

#[derive(Debug)]
struct ReadBack {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    in_flight: bool,
    submitted_frame: u64,
}

/// Latest colours read back, with how many frames old they are.
#[derive(Debug, Clone, Default)]
pub struct Samples {
    pub colors: Vec<[u8; 4]>,
    pub latency_frames: u64,
}

#[derive(Debug)]
pub struct PixelSampler {
    pipeline: wgpu::ComputePipeline,
    bind_group: wgpu::BindGroup,
    colors: wgpu::Buffer,
    ring: Vec<ReadBack>,
    count: u32,
    latest: Samples,
    /// Frame at which the colours in `latest` were sampled.
    latest_frame: u64,
}

impl PixelSampler {
    pub fn new(
        device: &wgpu::Device,
        canvas_view: &wgpu::TextureView,
        positions: &[[f32; 2]],
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("sample.wgsl"));
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("led sampler"),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let count = u32::try_from(positions.len()).unwrap_or(u32::MAX);
        let size = u64::from(count.max(1)) * SAMPLE_BYTES;
        let position_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("led positions"),
            contents: bytemuck::cast_slice(positions),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let colors = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("led colors"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("led sampler"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(canvas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: position_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: colors.as_entire_binding(),
                },
            ],
        });
        let ring = (0..RING_SIZE)
            .map(|_| read_back_buffer(device, size))
            .collect();
        Self {
            pipeline,
            bind_group,
            colors,
            ring,
            count,
            latest: Samples::default(),
            latest_frame: 0,
        }
    }

    /// Records sampling and a copy into a free read-back buffer, if any.
    /// Returns the ring slot used, to be passed to [`Self::after_submit`].
    pub fn record(&mut self, encoder: &mut wgpu::CommandEncoder) -> Option<usize> {
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("led sampler"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.dispatch_workgroups(self.count.div_ceil(WORKGROUP_SIZE), 1, 1);
        }
        let slot = self.ring.iter().position(|r| !r.in_flight)?;
        encoder.copy_buffer_to_buffer(&self.colors, 0, &self.ring[slot].buffer, 0, None);
        Some(slot)
    }

    /// Starts mapping the slot written this frame. Call after `queue.submit`.
    pub fn after_submit(&mut self, slot: Option<usize>, frame: u64) {
        let Some(read_back) = slot.and_then(|s| self.ring.get_mut(s)) else {
            return;
        };
        read_back.in_flight = true;
        read_back.submitted_frame = frame;
        read_back.state.store(PENDING, Ordering::Release);
        let state = Arc::clone(&read_back.state);
        read_back
            .buffer
            .map_async(wgpu::MapMode::Read, .., move |result| {
                state.store(
                    if result.is_ok() { MAPPED } else { FAILED },
                    Ordering::Release,
                );
            });
    }

    /// Collects any finished read-back without blocking.
    pub fn collect(&mut self, device: &wgpu::Device, frame: u64) -> &Samples {
        // Non-blocking: only runs callbacks of work the GPU already finished.
        let _ = device.poll(wgpu::PollType::Poll);
        if let Some(read_back) = self
            .ring
            .iter()
            .filter(|r| r.in_flight && r.state.load(Ordering::Acquire) == MAPPED)
            .max_by_key(|r| r.submitted_frame)
        {
            self.latest.colors = read_colors(&read_back.buffer);
            self.latest_frame = read_back.submitted_frame;
        }
        // Recomputed every call so a stalled read-back shows a growing delay.
        self.latest.latency_frames = frame.saturating_sub(self.latest_frame);
        for read_back in &mut self.ring {
            match read_back.state.load(Ordering::Acquire) {
                MAPPED if read_back.in_flight => {
                    read_back.buffer.unmap();
                    read_back.in_flight = false;
                }
                FAILED => read_back.in_flight = false,
                _ => {}
            }
        }
        &self.latest
    }
}

fn read_back_buffer(device: &wgpu::Device, size: u64) -> ReadBack {
    ReadBack {
        buffer: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("led read-back"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
        state: Arc::new(AtomicU8::new(PENDING)),
        in_flight: false,
        submitted_frame: 0,
    }
}

/// Copies the mapped colours out; an unreadable mapping yields no colours.
fn read_colors(buffer: &wgpu::Buffer) -> Vec<[u8; 4]> {
    let Ok(view) = buffer.slice(..).get_mapped_range() else {
        return Vec::new();
    };
    view.as_chunks::<4>().0.to_vec()
}
