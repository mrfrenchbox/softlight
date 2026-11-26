//! Thumbnails of wheel slots' pictures (the gobos of a GDTF file), made
//! the first time the inspector shows them and kept in egui's memory: the
//! PNG decoded (at most `MAX_PIXELS` a side, memory bounded), reduced to
//! `SIDE` pixels, put on the graphics card as an egui texture. A picture
//! that cannot be read gives no thumbnail: the slot's name is shown
//! instead.
//!
//! The window never waits for many of them: at most `DECODES_PER_FRAME`
//! pictures are decoded in one frame; the others show their name and the
//! next frame is asked for, so a wheel of 20 gobos fills in over a few
//! frames. Thumbnails are kept by their picture's content (the same gobo
//! of two types, or of a show opened again, is decoded once); the content
//! of a picture already met is found again by its bytes' address, kept
//! alive by the cache so that address cannot be reused meanwhile. At most
//! `MAX_KEPT` thumbnails: beyond, the one used least recently goes, never
//! one shown in this frame.
//!
//! Called by the inspector's named rows (`course.rs`) every frame they are
//! drawn, on the window's thread.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use egui::{ColorImage, Context, Id, TextureHandle, TextureOptions};
use sl_show::functions::Image;

/// Side of a thumbnail, in pixels.
const SIDE: u32 = 96;
/// Largest picture decoded, in pixels per side (real gobos are a few
/// hundred).
const MAX_PIXELS: u32 = 1024;
/// Most memory decoding one picture may take, in bytes.
const MAX_DECODE_BYTES: u64 = 16 * 1024 * 1024;
/// Thumbnails kept at most.
const MAX_KEPT: usize = 512;
/// Pictures decoded at most in one frame.
const DECODES_PER_FRAME: u32 = 2;

/// A thumbnail made: the texture (`None` when the picture could not be
/// read), and the frame it was last shown in.
#[derive(Clone)]
struct Made {
    texture: Option<TextureHandle>,
    shown: u64,
}

/// What egui's memory keeps.
#[derive(Clone, Default)]
struct Cache {
    /// Picture bytes met (kept alive), by address, with their content's
    /// hash.
    met: HashMap<usize, (Arc<[u8]>, u64)>,
    /// Thumbnails by content hash.
    made: HashMap<u64, Made>,
    /// The frame of the last decodes, and how many were made in it.
    decoded: (u64, u32),
}

/// The key of the cache in egui's memory.
fn cache_id() -> Id {
    Id::new("softlight-vignettes-roues")
}

/// The hash of a picture's bytes.
fn content(bytes: &[u8]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// What the cache knows of a picture now.
enum Known {
    /// Its thumbnail (or that it cannot be read).
    Made(Option<TextureHandle>),
    /// Not made yet; whether this frame may still decode one.
    Missing { may_decode: bool, hash: u64 },
}

/// The thumbnail of a slot's picture, made on first use; `None` when the
/// picture cannot be read, or is waiting for a later frame (the next
/// frame is then asked for).
pub fn texture(ctx: &Context, image: &Image) -> Option<TextureHandle> {
    let frame = ctx.cumulative_pass_nr();
    let known = ctx.memory_mut(|m| look_up(m.data.get_temp_mut_or_default::<Cache>(cache_id()), image, frame));
    let hash = match known {
        Known::Made(texture) => return texture,
        Known::Missing { may_decode: false, .. } => {
            ctx.request_repaint();
            return None;
        }
        Known::Missing { may_decode: true, hash } => hash,
    };
    let texture = decode(&image.0).map(|picture| ctx.load_texture(format!("roue-{hash:x}"), picture, TextureOptions::LINEAR));
    ctx.memory_mut(|m| {
        let cache = m.data.get_temp_mut_or_default::<Cache>(cache_id());
        cache.decoded = (frame, if cache.decoded.0 == frame { cache.decoded.1 + 1 } else { 1 });
        keep(cache, hash, Made { texture: texture.clone(), shown: frame });
    });
    texture
}

/// Finds a picture's thumbnail, noting it is shown in `frame`.
fn look_up(cache: &mut Cache, image: &Image, frame: u64) -> Known {
    let address = image.0.as_ptr().addr();
    let hash = match cache.met.get(&address) {
        Some((_, hash)) => *hash,
        None => {
            let hash = content(&image.0);
            if cache.met.len() >= MAX_KEPT * 2 {
                cache.met.clear(); // Only the addresses: their hashes are found again.
            }
            cache.met.insert(address, (Arc::clone(&image.0), hash));
            hash
        }
    };
    match cache.made.get_mut(&hash) {
        Some(made) => {
            made.shown = frame;
            Known::Made(made.texture.clone())
        }
        None => Known::Missing { may_decode: cache.decoded.0 != frame || cache.decoded.1 < DECODES_PER_FRAME, hash },
    }
}

/// Keeps a thumbnail; beyond `MAX_KEPT`, the one shown least recently
/// before this frame goes.
fn keep(cache: &mut Cache, hash: u64, made: Made) {
    let frame = made.shown;
    cache.made.insert(hash, made);
    if cache.made.len() > MAX_KEPT
        && let Some(oldest) = cache.made.iter().filter(|(_, m)| m.shown < frame).min_by_key(|(_, m)| m.shown).map(|(h, _)| *h)
    {
        cache.made.remove(&oldest);
    }
}

/// A picture file decoded and reduced to a thumbnail.
fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PIXELS);
    limits.max_image_height = Some(MAX_PIXELS);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let small = reader.decode().ok()?.thumbnail(SIDE, SIDE).to_rgba8();
    let size = [usize::try_from(small.width()).ok()?, usize::try_from(small.height()).ok()?];
    Some(ColorImage::from_rgba_unmultiplied(size, small.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbaImage::from_pixel(width, height, image::Rgba([255, 255, 255, 255])).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        bytes
    }

    #[test]
    fn a_picture_becomes_a_small_thumbnail_and_garbage_none() {
        let thumbnail = decode(&png(300, 200)).unwrap();
        assert_eq!(thumbnail.size, [96, 64]);
        assert!(decode(b"pas une image").is_none());
    }

    #[test]
    fn a_huge_picture_is_refused() {
        assert!(decode(&png(MAX_PIXELS + 1, 1)).is_none());
    }

    #[test]
    fn a_thumbnail_is_made_once_and_the_same_picture_shares_it() {
        let ctx = Context::default();
        let image = Image(Arc::from(png(8, 8)));
        let first = texture(&ctx, &image).unwrap();
        let again = texture(&ctx, &image).unwrap();
        assert_eq!(first.id(), again.id());
        let copy = Image(Arc::from(png(8, 8)));
        assert_eq!(texture(&ctx, &copy).map(|t| t.id()), Some(first.id()), "the same content, another copy");
    }

    #[test]
    fn only_a_few_pictures_are_decoded_in_one_frame() {
        let ctx = Context::default();
        let images: Vec<Image> = (1..=5).map(|n| Image(Arc::from(png(n, 1)))).collect();
        let made = images.iter().filter(|i| texture(&ctx, i).is_some()).count();
        assert_eq!(made, usize::try_from(DECODES_PER_FRAME).unwrap(), "the rest wait for the next frame");
    }

    #[test]
    fn the_oldest_thumbnail_goes_first_never_one_shown_now() {
        let mut cache = Cache::default();
        for hash in 0..u64::try_from(MAX_KEPT).unwrap() {
            keep(&mut cache, hash, Made { texture: None, shown: hash });
        }
        keep(&mut cache, 9999, Made { texture: None, shown: 10_000 });
        assert_eq!(cache.made.len(), MAX_KEPT);
        assert!(!cache.made.contains_key(&0) && cache.made.contains_key(&1) && cache.made.contains_key(&9999));
    }
}
