//! Thumbnails of wheel slots' pictures (the gobos of a GDTF file), made
//! the first time the inspector shows them and kept in egui's memory: the
//! PNG decoded (size and memory bounded), reduced to `SIDE` pixels, put on
//! the graphics card as an egui texture. A picture that cannot be read
//! gives no thumbnail: the slot's name is shown instead.
//!
//! A picture is found again by its bytes' address: the cache keeps a copy
//! of the bytes (`Arc`), so that address cannot be reused by another
//! picture while its thumbnail is kept. At most `MAX_KEPT` thumbnails;
//! beyond, the cache starts again.
//!
//! Called by the inspector's named rows (`course.rs`) every frame they are
//! drawn, on the window's thread; decoding happens once per picture (a
//! few milliseconds for a usual gobo picture).

use std::collections::HashMap;
use std::sync::Arc;

use egui::{ColorImage, Context, Id, TextureHandle, TextureOptions};
use sl_show::functions::Image;

/// Side of a thumbnail, in pixels.
const SIDE: u32 = 96;
/// Largest picture decoded, in pixels per side.
const MAX_PIXELS: u32 = 4096;
/// Most memory decoding one picture may take, in bytes.
const MAX_DECODE_BYTES: u64 = 64 * 1024 * 1024;
/// Thumbnails kept at most.
const MAX_KEPT: usize = 512;

/// Thumbnails made so far, by picture address: the bytes kept alive, and
/// the texture (`None` when the picture could not be read).
#[derive(Clone, Default)]
struct Cache(HashMap<usize, (Arc<[u8]>, Option<TextureHandle>)>);

/// The key of the cache in egui's memory.
fn cache_id() -> Id {
    Id::new("softlight-vignettes-roues")
}

/// The thumbnail of a slot's picture, made on first use; `None` when the
/// picture cannot be read.
pub fn texture(ctx: &Context, image: &Image) -> Option<TextureHandle> {
    let key = image.0.as_ptr().addr();
    let known = ctx.memory_mut(|m| m.data.get_temp_mut_or_default::<Cache>(cache_id()).0.get(&key).map(|(_, t)| t.clone()));
    if let Some(texture) = known {
        return texture;
    }
    let texture = decode(&image.0).map(|picture| ctx.load_texture(format!("roue-{key}"), picture, TextureOptions::LINEAR));
    ctx.memory_mut(|m| {
        let cache = &mut m.data.get_temp_mut_or_default::<Cache>(cache_id()).0;
        if cache.len() >= MAX_KEPT {
            cache.clear();
        }
        cache.insert(key, (Arc::clone(&image.0), texture.clone()));
    });
    texture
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
    fn a_thumbnail_is_made_once() {
        let ctx = Context::default();
        let image = Image(Arc::from(png(8, 8)));
        let first = texture(&ctx, &image).unwrap();
        let again = texture(&ctx, &image).unwrap();
        assert_eq!(first.id(), again.id());
        assert!(texture(&ctx, &Image(Arc::from(&b"abc"[..]))).is_none());
    }
}
