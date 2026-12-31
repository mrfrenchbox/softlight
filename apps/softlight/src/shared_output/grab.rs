//! Pictures of an output, brought back from the graphics card for other
//! programs: drawn into a texture, copied into a buffer the processor can
//! read, and handed over a frame or two later (`Shot`), without ever
//! waiting for the card. The buffer is read on the sending thread, then
//! comes back here to be filled again.
//!
//! Window's thread, but for `Grabbed`, read on `sl_share`'s threads.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui_wgpu::{RenderState, ScreenDescriptor};
use egui::epaint::ClippedPrimitive;
use sl_share::{Order, Shot};

use crate::threads::lock;

/// Buffers per output: one being sent, one on its way back, one being
/// written. None free: the frame is not sent.
const BUFFERS: usize = 3;
/// What the card answered (`map_async`).
const PENDING: u8 = 0;
const READABLE: u8 = 1;
const LOST: u8 = 2;

/// Buffers that can be written again.
type Free = Arc<Mutex<Vec<wgpu::Buffer>>>;

/// What pictures of one size and one format need.
struct Kept {
    size: (u32, u32),
    order: Order,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// Bytes from one line to the next in a buffer.
    stride: u32,
    free: Free,
    /// Buffers made, wherever they are.
    made: usize,
}

/// The pictures of one output on their way back.
#[derive(Default)]
pub struct Grabber {
    kept: Option<Kept>,
    /// Oldest first, each with what the card answered.
    coming: VecDeque<(Grabbed, Arc<AtomicU8>)>,
}

impl Grabber {
    /// Has the card draw `picture` in `size` pixels and copy it back.
    /// `false`: nothing was drawn (every buffer is in use, or a format other
    /// programs do not take).
    pub fn draw(&mut self, rs: &RenderState, size: (u32, u32), ppp: f32, picture: impl FnOnce() -> Vec<ClippedPrimitive>) -> bool {
        if self.kept.as_ref().is_none_or(|kept| kept.size != size) {
            self.forget();
            self.kept = Kept::new(rs, size);
        }
        let Some(kept) = &mut self.kept else { return false };
        let Some(buffer) = kept.buffer(rs) else { return false };
        let screen = ScreenDescriptor { size_in_pixels: [size.0, size.1], pixels_per_point: ppp };
        crate::output_delay::draw_picture(rs, &kept.view, &picture(), &screen);
        let mut encoder = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sortie partagée") });
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(kept.stride), rows_per_image: Some(size.1) };
        encoder.copy_texture_to_buffer(kept.texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, kept.texture.size());
        rs.queue.submit([encoder.finish()]);
        let answer = Arc::new(AtomicU8::new(PENDING));
        let told = Arc::clone(&answer);
        buffer.map_async(wgpu::MapMode::Read, .., move |result| told.store(if result.is_ok() { READABLE } else { LOST }, Ordering::Release));
        self.coming.push_back((Grabbed { size, stride: kept.stride, order: kept.order, buffer: Some(buffer), free: Arc::clone(&kept.free) }, answer));
        true
    }

    /// The newest picture the card has finished; the older ones are let go.
    pub fn finished(&mut self, device: &wgpu::Device) -> Option<Arc<dyn Shot>> {
        if !self.coming.is_empty() {
            // The card only answers when it is asked; this does not wait.
            // An error is a lost card, which each picture then says.
            let _ = device.poll(wgpu::PollType::Poll);
        }
        let mut newest = None;
        while let Some((_, answer)) = self.coming.front() {
            match answer.load(Ordering::Acquire) {
                PENDING => break,
                READABLE => newest = self.coming.pop_front().map(|(shot, _)| Arc::new(shot) as Arc<dyn Shot>),
                // The card is in trouble: begin again with new buffers.
                _ => {
                    self.forget();
                    return None;
                }
            }
        }
        newest
    }

    /// Drops the pictures on their way: they will never be sent.
    pub fn forget(&mut self) {
        // The buffers being mapped cannot be written again: all are made
        // anew.
        if !self.coming.is_empty() {
            self.coming.clear();
            self.kept = None;
        }
    }
}

impl Kept {
    fn new(rs: &RenderState, size: (u32, u32)) -> Option<Self> {
        let order = match rs.target_format {
            wgpu::TextureFormat::Rgba8Unorm => Order::Rgbx,
            wgpu::TextureFormat::Bgra8Unorm => Order::Bgrx,
            _ => return None,
        };
        let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sortie partagée"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: rs.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let stride = (size.0 * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        Some(Self { size, order, texture, view, stride, free: Free::default(), made: 0 })
    }

    /// A buffer to write, if one is free.
    fn buffer(&mut self, rs: &RenderState) -> Option<wgpu::Buffer> {
        if let Some(buffer) = lock(&self.free).pop() {
            return Some(buffer);
        }
        if self.made >= BUFFERS {
            return None;
        }
        self.made += 1;
        Some(rs.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sortie partagée"),
            size: u64::from(self.stride) * u64::from(self.size.1),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        }))
    }
}

/// A picture in a buffer of the card.
struct Grabbed {
    size: (u32, u32),
    stride: u32,
    order: Order,
    /// Taken when the picture is let go.
    buffer: Option<wgpu::Buffer>,
    free: Free,
}

impl Shot for Grabbed {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn stride(&self) -> u32 {
        self.stride
    }

    fn order(&self) -> Order {
        self.order
    }

    fn read(&self, to: &mut dyn FnMut(&[u8])) {
        if let Some(Ok(bytes)) = self.buffer.as_ref().map(|buffer| buffer.slice(..).get_mapped_range()) {
            to(&bytes);
        }
    }
}

impl Drop for Grabbed {
    fn drop(&mut self) {
        // Pictures forgotten on their way are freed with their list.
        if let Some(buffer) = self.buffer.take() {
            buffer.unmap();
            lock(&self.free).push(buffer);
        }
    }
}
