//! The latest picture of every surface, small, as read back from the
//! graphics card: what pixel mapping reads (`pixel_map`). Each picture
//! belongs to a surface by its identity (`SurfaceId`), never by its place
//! among the layers: after a swap, a deletion or a copy, the colours of a
//! surface are still its own, and those of a surface that is gone are never
//! read for another.
//!
//! `Layers::update` publishes them once per frame, on the window's thread
//! (a copy only when a new one came back). They are read on that thread and
//! on the playback thread, always under the application's lock: plain
//! memory, never the graphics card.

use egui::Pos2;

use crate::surface_id::SurfaceId;

/// Size of the copy of a surface's picture read back for pixel mapping.
///
/// A smooth picture needs few columns: `Picture::sample` interpolates
/// between them, so 64 already gave a 32-pixel bar its 32 different steps.
/// Detail is what asks for more: 256 columns put 35 of them under a 1.1 m
/// bar over an 8 m wide picture, about one per pixel. « Bandes » at its
/// finest there (a band every 20 cm) reaches the bar as it is; at 64 or 128
/// columns it does not (`layers/sample_tests.rs`, tried at each size). 512
/// would only add detail finer than the pixels of such a bar, for four times
/// the bytes.
///
/// Cost at this size, per surface that moves and per frame, measured off
/// screen on an RTX 3070: 3 to 5 µs to take the 147 456 bytes out of the
/// mapped buffer, 1 µs to publish them, plus one pass of as many pixels on
/// the graphics card. 16:9, as pictures are drawn, and a row of 1024 bytes,
/// a multiple of the 256 the card's copies need.
pub const SAMPLE_W: u32 = 256;
/// Rows of the copy (`SAMPLE_W`).
pub const SAMPLE_H: u32 = 144;

/// The latest picture of one surface as read back, small.
#[derive(Debug)]
pub(super) struct Picture {
    /// The surface it is the picture of.
    owner: SurfaceId,
    /// Whether that surface had a picture in the last frame drawn.
    shown: bool,
    /// The frame the copy in `colors` was made in (0: none yet).
    serial: u64,
    /// Columns and rows of `colors`.
    size: (usize, usize),
    /// RGBA, top row first.
    colors: Vec<[u8; 4]>,
}

/// The latest picture of every surface, small: what pixel mapping reads.
#[derive(Debug, Default)]
pub struct Sampled {
    /// One per surface of the show that had one read back, in no order.
    pictures: Vec<Picture>,
}

/// What the place of one surface on the graphics card gives, to publish.
#[derive(Debug, Clone, Copy)]
pub struct ReadBack<'a> {
    /// The surface shown there now.
    pub surface: SurfaceId,
    /// Whether it has a picture in this frame.
    pub shown: bool,
    /// The last colours that came back from there, maybe made for the
    /// surface that was there before.
    pub copy: Option<CopyRead<'a>>,
}

/// Colours that came back from the graphics card.
#[derive(Debug, Clone, Copy)]
pub struct CopyRead<'a> {
    /// The surface they are the picture of.
    pub owner: SurfaceId,
    /// The frame they were made in: taken only when it is new.
    pub serial: u64,
    /// Columns and rows of `colors`.
    pub size: (u32, u32),
    /// RGBA, top row first.
    pub colors: &'a [[u8; 4]],
}

impl Sampled {
    /// Takes every surface's latest picture: `surfaces` is the whole show's,
    /// in any order. A picture that has not changed is not copied again;
    /// copies reuse their memory. The pictures of surfaces that are gone are
    /// forgotten.
    pub fn publish<'a>(&mut self, surfaces: impl Iterator<Item = ReadBack<'a>> + Clone) {
        let here = |id: SurfaceId| surfaces.clone().any(|s| s.surface == id);
        self.pictures.retain(|picture| here(picture.owner));
        for copy in surfaces.clone().filter_map(|s| s.copy).filter(|copy| here(copy.owner)) {
            self.take(&copy);
        }
        for read in surfaces {
            if let Some(picture) = self.pictures.iter_mut().find(|p| p.owner == read.surface) {
                picture.shown = read.shown;
            }
        }
    }

    /// Keeps `copy` when it is newer than what its surface has.
    fn take(&mut self, copy: &CopyRead<'_>) {
        let found = match self.pictures.iter().position(|p| p.owner == copy.owner) {
            Some(found) => found,
            None => {
                self.pictures.push(Picture { owner: copy.owner, shown: false, serial: 0, size: (0, 0), colors: Vec::new() });
                self.pictures.len() - 1
            }
        };
        let Some(picture) = self.pictures.get_mut(found) else { return };
        if picture.serial < copy.serial {
            picture.serial = copy.serial;
            picture.size = (copy.size.0 as usize, copy.size.1 as usize);
            picture.colors.clear();
            picture.colors.extend_from_slice(copy.colors);
        }
    }

    /// Where the picture a surface shows now is (`picture`): `None` without
    /// one. Valid until the next `publish`.
    pub(super) fn picture_index(&self, surface: SurfaceId) -> Option<usize> {
        self.pictures.iter().position(|p| p.owner == surface && p.shown)
    }

    /// The picture at an index given by `picture_index`.
    pub(super) fn picture(&self, index: usize) -> Option<&Picture> {
        self.pictures.get(index)
    }

    /// Forgets every picture (another show is put in place).
    pub fn clear(&mut self) {
        self.pictures.clear();
    }
}

impl Picture {
    /// The colour at `uv` (0..1, top row first), between the four nearest
    /// texels; at the edges, the edge's own.
    pub(super) fn sample(&self, uv: Pos2) -> Option<[u8; 4]> {
        let (width, height) = self.size;
        if width == 0 || height == 0 || self.colors.len() < width * height {
            return None;
        }
        // Texel centres are at half a texel: position 0.5 is texel 0.
        let at = |t: f32, count: usize| {
            #[allow(clippy::cast_precision_loss)] // a few hundred texels
            let position = (t.clamp(0.0, 1.0) * count as f32 - 0.5).clamp(0.0, (count - 1) as f32);
            let low = position.floor();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // within the texels
            let low_index = low as usize;
            (low_index, (low_index + 1).min(count - 1), position - low)
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (at(uv.x, width), at(uv.y, height));
        let texel = |x: usize, y: usize| self.colors.get(y * width + x).copied().unwrap_or_default();
        let (top, bottom) = ((texel(x0, y0), texel(x1, y0)), (texel(x0, y1), texel(x1, y1)));
        Some(std::array::from_fn(|c| {
            let row = |(a, b): ([u8; 4], [u8; 4])| f32::from(a[c]) + (f32::from(b[c]) - f32::from(a[c])) * fx;
            let value = row(top) + (row(bottom) - row(top)) * fy;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // between two bytes
            let byte = value.round() as u8;
            byte
        }))
    }
}

/// One surface's picture, read back and shown, for tests.
#[cfg(test)]
impl<'a> ReadBack<'a> {
    pub fn shown(surface: SurfaceId, serial: u64, size: (u32, u32), colors: &'a [[u8; 4]]) -> Self {
        Self { surface, shown: true, copy: Some(CopyRead { owner: surface, serial, size, colors }) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The red a surface's picture (one pixel) shows.
    fn red(sampled: &Sampled, surface: SurfaceId) -> Option<u8> {
        sampled.picture(sampled.picture_index(surface)?).and_then(|p| p.sample(Pos2::new(0.5, 0.5))).map(|[r, ..]| r)
    }

    #[test]
    fn a_copy_is_never_read_for_the_surface_that_took_its_place() {
        let (a, b) = (SurfaceId::fresh(), SurfaceId::fresh());
        let (of_a, of_b) = ([[10, 0, 0, 255]], [[20, 0, 0, 255]]);
        let copy = |owner, serial, colors| Some(CopyRead { owner, serial, size: (1, 1), colors });
        let mut sampled = Sampled::default();
        sampled.publish([ReadBack::shown(a, 1, (1, 1), &of_a), ReadBack::shown(b, 1, (1, 1), &of_b)].into_iter());
        // The layers are swapped: the places on the graphics card still give
        // the copies made for the surfaces that were there.
        let swapped = [ReadBack { surface: b, shown: true, copy: copy(a, 1, &of_a) }, ReadBack { surface: a, shown: true, copy: copy(b, 1, &of_b) }];
        sampled.publish(swapped.into_iter());
        assert_eq!((red(&sampled, a), red(&sampled, b)), (Some(10), Some(20)));
        // `a` is deleted: `b` takes its place, whose last copy is `a`'s; its
        // own place is gone, its colours are not.
        sampled.publish([ReadBack { surface: b, shown: true, copy: copy(a, 1, &of_a) }].into_iter());
        assert_eq!((red(&sampled, a), red(&sampled, b)), (None, Some(20)));
        // Another surface is made there: black until its own copy is back.
        let c = SurfaceId::fresh();
        sampled.publish([ReadBack { surface: b, shown: true, copy: copy(b, 2, &of_b) }, ReadBack { surface: c, shown: true, copy: copy(b, 1, &of_b) }].into_iter());
        assert_eq!(red(&sampled, c), None);
        let of_c = [[30, 0, 0, 255]];
        sampled.publish([ReadBack::shown(b, 2, (1, 1), &of_b), ReadBack::shown(c, 3, (1, 1), &of_c)].into_iter());
        assert_eq!((red(&sampled, b), red(&sampled, c)), (Some(20), Some(30)));
    }

    #[test]
    fn an_older_copy_never_replaces_a_newer_one() {
        let a = SurfaceId::fresh();
        let mut sampled = Sampled::default();
        sampled.publish(std::iter::once(ReadBack::shown(a, 5, (1, 1), &[[50, 0, 0, 255]])));
        sampled.publish(std::iter::once(ReadBack::shown(a, 4, (1, 1), &[[40, 0, 0, 255]])));
        assert_eq!(red(&sampled, a), Some(50));
        // Not shown in this frame (hidden, a mask): no picture to read.
        sampled.publish(std::iter::once(ReadBack { surface: a, shown: false, copy: None }));
        assert_eq!(red(&sampled, a), None);
        sampled.publish(std::iter::once(ReadBack { surface: a, shown: true, copy: None }));
        assert_eq!(red(&sampled, a), Some(50), "back, with its last colours");
    }
}
