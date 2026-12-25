//! The colours of a surface's picture, brought back from the graphics card
//! for pixel mapping: the picture is shrunk to `SAMPLE_W` × `SAMPLE_H`
//! (`Copies::small`), copied to a buffer, and read a frame or so later,
//! without waiting for the card.
//!
//! Called by `layers` for each surface, every frame, on the window's
//! thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use eframe::wgpu;

use super::still::is_newer;
use crate::gpu_programs::Target;
use crate::pixel_map::{CopyRead, SAMPLE_H, SAMPLE_W};
use crate::surface_id::SurfaceId;

/// Bytes of a row of the copy.
const ROW_BYTES: u32 = SAMPLE_W * 4;
/// Read-back states shared with the `map_async` callback.
const PENDING: u8 = 0;
const MAPPED: u8 = 1;
const FAILED: u8 = 2;

/// One buffer the small copy of a surface's picture is read back through.
#[derive(Debug)]
struct Slot {
    /// `SAMPLE_W` × `SAMPLE_H` RGBA pixels, mappable for reading.
    buffer: wgpu::Buffer,
    /// `PENDING`, `MAPPED` or `FAILED`, set by the `map_async` callback.
    state: Arc<AtomicU8>,
    /// A copy was made into `buffer` and not read yet: not reused meanwhile.
    in_flight: bool,
    /// The frame that copy was made in: of two copies that come back
    /// together, the later one's colours are the ones kept.
    serial: u64,
    /// The surface that copy is the picture of.
    owner: Option<SurfaceId>,
}

/// The small copies of one surface's picture, and the colours last read.
#[derive(Debug)]
pub(super) struct Copies {
    /// The picture shrunk to `SAMPLE_W` × `SAMPLE_H`.
    pub small: Target,
    /// Two buffers, so a new copy can start while the previous one is still
    /// on its way back.
    ring: [Slot; 2],
    /// Slot written this frame, mapped after submission.
    pending: Option<usize>,
    /// Latest colours read back, top row first.
    colors: Vec<[u8; 4]>,
    /// The frame the copy in `colors` was made in (0: none yet), and the
    /// surface it is the picture of.
    serial: u64,
    owner: Option<SurfaceId>,
}

impl Copies {
    pub fn new(device: &wgpu::Device) -> Self {
        Self { small: Target::new(device, "sample", (SAMPLE_W, SAMPLE_H)), ring: [Slot::new(device), Slot::new(device)], pending: None, colors: Vec::new(), serial: 0, owner: None }
    }

    /// A frame begins: nothing is written yet.
    pub const fn begin(&mut self) {
        self.pending = None;
    }

    /// Records the copy of `small`, the picture of `owner`, into a buffer,
    /// if one is free (both can still be on their way back); `submitted`
    /// starts reading it. Returns whether a copy was recorded.
    pub fn start(&mut self, encoder: &mut wgpu::CommandEncoder, owner: Option<SurfaceId>) -> bool {
        let Some(place) = self.ring.iter().position(|slot| !slot.in_flight) else { return false };
        let slot = &mut self.ring[place];
        encoder.copy_texture_to_buffer(
            self.small.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &slot.buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ROW_BYTES), rows_per_image: Some(SAMPLE_H) },
            },
            wgpu::Extent3d { width: SAMPLE_W, height: SAMPLE_H, depth_or_array_layers: 1 },
        );
        slot.owner = owner;
        self.pending = Some(place);
        true
    }

    /// The frame numbered `serial` was handed to the graphics card: starts
    /// reading the copy it makes, if it makes one.
    pub fn submitted(&mut self, serial: u64) {
        let Some(place) = self.pending.take() else { return };
        let slot = &mut self.ring[place];
        slot.in_flight = true;
        slot.serial = serial;
        slot.state.store(PENDING, Ordering::Release);
        let state = Arc::clone(&slot.state);
        slot.buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            state.store(if result.is_ok() { MAPPED } else { FAILED }, Ordering::Release);
        });
    }

    /// Takes the colours of the copies the graphics card finished: the
    /// newest one's are kept (two can come back together, in any order).
    /// `false` when a copy is lost.
    pub fn collect(&mut self) -> bool {
        let mut whole = true;
        for slot in &mut self.ring {
            if !slot.in_flight {
                continue;
            }
            whole &= match slot.state.load(Ordering::Acquire) {
                MAPPED => slot.read(&mut self.colors, (&mut self.serial, &mut self.owner)),
                FAILED => false,
                _ => continue,
            };
            slot.in_flight = false;
        }
        whole
    }

    /// The colours last read, and whose; `None` until some were.
    pub fn latest(&self) -> Option<CopyRead<'_>> {
        self.owner.map(|owner| CopyRead { owner, serial: self.serial, size: (SAMPLE_W, SAMPLE_H), colors: &self.colors })
    }
}

impl Slot {
    fn new(device: &wgpu::Device) -> Self {
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pixel mapping"),
                size: u64::from(ROW_BYTES * SAMPLE_H),
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            state: Arc::new(AtomicU8::new(PENDING)),
            in_flight: false,
            serial: 0,
            owner: None,
        }
    }

    /// Reads a copy the graphics card finished, then gives its buffer back.
    /// Its colours replace `colors` only when the copy is newer than the
    /// one they hold (`serial` and `owner`, brought up to date); `colors`
    /// is filled in place, without allocating once it has its size. `false`
    /// when they could not be read.
    fn read(&self, colors: &mut Vec<[u8; 4]>, (serial, owner): (&mut u64, &mut Option<SurfaceId>)) -> bool {
        let read = match self.buffer.slice(..).get_mapped_range() {
            Ok(view) => {
                if is_newer(self.serial, *serial) {
                    colors.clear();
                    colors.extend_from_slice(view.as_chunks::<4>().0);
                    *serial = self.serial;
                    *owner = self.owner;
                }
                true
            }
            Err(_) => false,
        };
        self.buffer.unmap();
        read
    }
}
