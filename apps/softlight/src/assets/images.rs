//! The image files the show plays: each is read and decoded once, in the
//! background (`reads.rs`), then kept for the show as RGBA bytes ready for
//! the graphics card.
//!
//! Asked through `Assets` by `layers`, on the window's thread. The
//! library's thumbnails do not come from here but from `thumbnails.rs`,
//! which keeps nothing: a library may hold hundreds of photos.

use std::path::Path;

use image::RgbaImage;

use super::Frame;
use super::reads::Reads;

/// Largest width and height images are kept at.
const LARGEST: (u32, u32) = (2048, 2048);

/// Every image file asked for, by path. Owned by `Assets`.
pub type Images = Reads<RgbaImage>;

impl Images {
    /// The picture of the file at `path`, once decoded (`Reads::get`).
    pub fn picture(&mut self, path: &Path) -> Option<Frame<'_>> {
        self.get(path, |path| load(path, LARGEST)).map(|picture| Frame { rgba: picture.as_raw(), size: picture.dimensions(), version: 1 })
    }
}

/// Reads and decodes an image file, shrunk to fit `largest`, never made
/// larger. Blocks the calling thread while it works.
pub fn load(path: &Path, (width, height): (u32, u32)) -> Option<RgbaImage> {
    let image = image::open(path).ok()?;
    let fits = image.width() <= width && image.height() <= height;
    let image = if fits { image } else { image.resize(width, height, image::imageops::FilterType::Triangle) };
    Some(image.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::super::reads::tests::settle;
    use super::*;

    fn save(path: &Path, (w, h): (u32, u32)) {
        RgbaImage::from_pixel(w, h, image::Rgba([20, 200, 60, 255])).save(path).unwrap();
    }

    #[test]
    fn an_image_is_decoded_then_kept_for_the_show() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vert.png");
        save(&path, (8, 6));
        let mut images = Images::default();
        assert!(images.picture(&path).is_none(), "asked for, not waited for");
        settle(&mut images, &path, 0.0);
        let frame = images.picture(&path).unwrap();
        assert_eq!((frame.size, &frame.rgba[..4]), ((8, 6), &[20, 200, 60, 255][..]));
        std::fs::remove_file(&path).unwrap();
        images.collect(1000.0);
        assert!(images.picture(&path).is_some());
    }

    #[test]
    fn a_large_image_is_shrunk_and_a_small_one_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("grande.png");
        save(&path, (4096, 1024));
        assert_eq!(load(&path, LARGEST).map(|p| p.dimensions()), Some((2048, 512)));
        assert_eq!(load(&path, (480, 270)).map(|p| p.dimensions()), Some((480, 120)));
        save(&path, (8, 6));
        assert_eq!(load(&path, LARGEST).map(|p| p.dimensions()), Some((8, 6)));
    }
}
