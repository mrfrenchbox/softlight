//! One decoded picture, in the form the graphics card takes: compressed
//! blocks (HAP), the planes of a YUV picture (most videos through ffmpeg)
//! or plain RGBA pixels. A picture is shared (`Arc`) between the decoder
//! that made it and whoever shows it; its buffer, megabytes long, goes back
//! to the decoder's `Pool` when the last one lets go of it, so a playing
//! video allocates no new picture.
//!
//! Made on a decoder's threads, read on the window's thread, which compares
//! `Picture::serial` to know whether it already has that picture.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::colors::YuvColors;

/// Spent buffers a pool keeps of each kind; more than a decoder holds at
/// once is only freed.
const POOL_SIZE: usize = 16;
/// Most bytes a pool keeps: a few pictures of the largest size.
const POOL_BYTES: usize = 96 << 20;

/// The pixels of a picture.
#[derive(Debug)]
pub enum Pixels {
    /// HAP textures, as the graphics card takes them.
    Blocks(sl_hap::Frame),
    /// Planes Y, U and V one after the other, 8 bits, no padding. U and V
    /// have half the width and half the height, rounded up.
    Yuv420 {
        /// The three planes.
        data: Vec<u8>,
        /// How to read their values.
        colors: YuvColors,
    },
    /// RGBA, 8 bits per channel, straight (not premultiplied) alpha.
    Rgba {
        /// The pixels, top row first.
        data: Vec<u8>,
        /// Every pixel is opaque.
        opaque: bool,
    },
}

/// One decoded picture.
#[derive(Debug)]
pub struct Picture {
    serial: u64,
    size: (u32, u32),
    pixels: Pixels,
    pool: Arc<Pool>,
}

impl Picture {
    /// A picture of `size` pixels, whose buffer goes back to `pool`.
    #[must_use]
    pub fn new(size: (u32, u32), pixels: Pixels, pool: &Arc<Pool>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            serial: NEXT.fetch_add(1, Ordering::Relaxed),
            size,
            pixels,
            pool: Arc::clone(pool),
        }
    }

    /// A number no other picture of this run has, never 0.
    #[must_use]
    pub const fn serial(&self) -> u64 {
        self.serial
    }

    /// Width and height, in pixels.
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The pixels.
    #[must_use]
    pub const fn pixels(&self) -> &Pixels {
        &self.pixels
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        let empty = Pixels::Rgba {
            data: Vec::new(),
            opaque: true,
        };
        match std::mem::replace(&mut self.pixels, empty) {
            Pixels::Blocks(frame) => self.pool.give_frame(frame),
            Pixels::Yuv420 { data, .. } | Pixels::Rgba { data, .. } => self.pool.give_bytes(data),
        }
    }
}

/// Spent buffers of a decoder's pictures, filled again by later ones.
/// At most `POOL_SIZE` of each kind and `POOL_BYTES` in all are kept.
#[derive(Debug, Default)]
pub struct Pool {
    bytes: Mutex<Spent<Vec<u8>>>,
    frames: Mutex<Spent<sl_hap::Frame>>,
}

/// Buffers kept, each with its bytes, and their total.
#[derive(Debug)]
struct Spent<T> {
    kept: Vec<(T, usize)>,
    bytes: usize,
}

impl<T> Default for Spent<T> {
    fn default() -> Self {
        Self { kept: Vec::new(), bytes: 0 }
    }
}

impl Pool {
    /// A spent byte buffer (its old content still in it), or a new one.
    #[must_use]
    pub fn take_bytes(&self) -> Vec<u8> {
        take(&self.bytes).unwrap_or_default()
    }

    /// A spent HAP frame, or a new one.
    #[must_use]
    pub fn take_frame(&self) -> sl_hap::Frame {
        take(&self.frames).unwrap_or_default()
    }

    fn give_bytes(&self, bytes: Vec<u8>) {
        let size = bytes.capacity();
        if size > 0 {
            give(&self.bytes, bytes, size);
        }
    }

    /// Takes back a HAP frame that never became a picture.
    pub fn give_frame(&self, frame: sl_hap::Frame) {
        let size = frame.textures().iter().map(|t| t.data().len()).sum();
        give(&self.frames, frame, size);
    }

    /// Lets go of every buffer kept (the pictures changed size).
    pub fn clear(&self) {
        *lock(&self.bytes) = Spent::default();
        *lock(&self.frames) = Spent::default();
    }
}

/// The lock is held for a push or a pop only.
fn lock<T>(spent: &Mutex<Spent<T>>) -> std::sync::MutexGuard<'_, Spent<T>> {
    spent.lock().unwrap_or_else(PoisonError::into_inner)
}

fn take<T>(spent: &Mutex<Spent<T>>) -> Option<T> {
    let mut spent = lock(spent);
    let (buffer, size) = spent.kept.pop()?;
    spent.bytes = spent.bytes.saturating_sub(size);
    Some(buffer)
}

fn give<T>(spent: &Mutex<Spent<T>>, buffer: T, size: usize) {
    let mut spent = lock(spent);
    if spent.kept.len() < POOL_SIZE && spent.bytes.saturating_add(size) <= POOL_BYTES {
        spent.kept.push((buffer, size));
        spent.bytes += size;
    }
}

/// Bytes of a YUV 4:2:0 picture: `(luma plane, one colour plane)`; `None`
/// when they cannot be counted.
#[must_use]
pub fn yuv420_bytes((w, h): (u32, u32)) -> Option<(usize, usize)> {
    let plane = |w: u32, h: u32| usize::try_from(w).ok()?.checked_mul(usize::try_from(h).ok()?);
    Some((plane(w, h)?, plane(w.div_ceil(2), h.div_ceil(2))?))
}

/// Bytes of an RGBA picture, if they can be counted.
#[must_use]
pub fn rgba_bytes((w, h): (u32, u32)) -> Option<usize> {
    usize::try_from(w).ok()?.checked_mul(usize::try_from(h).ok()?)?.checked_mul(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba(data: Vec<u8>, pool: &Arc<Pool>) -> Picture {
        Picture::new((2, 2), Pixels::Rgba { data, opaque: true }, pool)
    }

    #[test]
    fn a_spent_picture_s_buffer_is_filled_again() {
        let pool = Arc::new(Pool::default());
        let picture = Arc::new(rgba(Vec::with_capacity(4096), &pool));
        let shown = Arc::clone(&picture);
        drop(picture);
        assert_eq!(pool.take_bytes().capacity(), 0, "still shown somewhere");
        drop(shown);
        assert_eq!(pool.take_bytes().capacity(), 4096);
        assert_eq!(pool.take_bytes().capacity(), 0, "given once");
    }

    #[test]
    fn every_picture_has_its_own_number() {
        let pool = Arc::new(Pool::default());
        let (a, b) = (rgba(vec![0; 16], &pool), rgba(vec![0; 16], &pool));
        assert!(a.serial() > 0 && b.serial() > a.serial());
        assert_eq!(a.size(), (2, 2));
    }

    #[test]
    fn a_pool_keeps_only_so_many_buffers() {
        let pool = Arc::new(Pool::default());
        for _ in 0..3 * POOL_SIZE {
            pool.give_bytes(vec![0; 16]);
        }
        let kept = std::iter::from_fn(|| Some(pool.take_bytes()).filter(|b| !b.is_empty())).count();
        assert_eq!(kept, POOL_SIZE);
    }

    #[test]
    fn a_pool_keeps_only_so_many_bytes_and_forgets_them_when_asked() {
        let pool = Arc::new(Pool::default());
        // 4K RGBA pictures: 33 MB each.
        let large = 3840 * 2160 * 4;
        for _ in 0..POOL_SIZE {
            pool.give_bytes(Vec::with_capacity(large));
        }
        let kept = std::iter::from_fn(|| Some(pool.take_bytes()).filter(|b| b.capacity() > 0)).count();
        assert_eq!(kept, POOL_BYTES / large, "{} MB at most", POOL_BYTES >> 20);
        // Taken back, they count no more: room again.
        pool.give_bytes(Vec::with_capacity(large));
        assert_eq!(pool.take_bytes().capacity(), large);
        pool.give_bytes(vec![0; 16]);
        pool.clear();
        assert_eq!(pool.take_bytes().capacity(), 0, "cleared");
    }

    #[test]
    fn plane_sizes_round_odd_sides_up() {
        assert_eq!(yuv420_bytes((4, 4)), Some((16, 4)));
        assert_eq!(yuv420_bytes((5, 3)), Some((15, 6)));
        assert_eq!(yuv420_bytes((3840, 2160)), Some((8_294_400, 2_073_600)));
        assert_eq!(rgba_bytes((3, 2)), Some(24));
        assert_eq!(rgba_bytes((u32::MAX, u32::MAX)), None);
    }
}
