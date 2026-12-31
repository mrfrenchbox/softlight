//! The passes `layers` records for one picture: a media into a target
//! (shader, or image or video file copied from its texture), a media shown
//! whole in a thumbnail or the preview, an effect shown on the rainbow, and
//! the settings of the last pass of a surface (picture frame and colour
//! correction). Also the three shaders softlight runs for itself
//! (`Internal`).
//!
//! Called by `Layers::update` (`layers.rs`) for every picture it computes,
//! on the window's thread. `still.rs` reads the same pieces (`Internal`,
//! `correction_params`, `letterbox_params`, `aspect_of`) to tell what a
//! picture depends on, so both always agree.

use std::collections::HashMap;
use std::path::PathBuf;

use super::video::{Shot, Textures};

use eframe::wgpu;

use super::Frame;
use crate::assets::Assets;
use crate::gpu_programs::{Pass, Programs, Target};
use crate::media::{Category, Media, Origin, Params, ShaderSource, Source};
use crate::model::Show;
use crate::picture_fit::{Fit, PictureFrame};
use crate::state::{Adjust, Setting};

/// The shaders softlight runs for its own passes. None of them is in the
/// library; they are parsed once, when the graphics card is first reached.
#[derive(Debug)]
pub(super) struct Internal {
    /// Last pass of every surface: picture frame and colour correction.
    pub correction: ShaderSource,
    /// Pictures into the small copy read back for pixel mapping, each pixel
    /// the average of the area it covers.
    pub reduce: ShaderSource,
    /// What an effect is shown on when nothing is below it.
    pub rainbow: ShaderSource,
    /// What turns a video's picture, or an image's, into RGBA.
    pub video: super::video::Shaders,
}

impl Internal {
    /// Parses the shaders (built into the program: nothing is read
    /// from disk).
    pub fn new() -> Self {
        let internal = |name: &'static str, text: &str| ShaderSource::new(Origin::BuiltIn(name), text.to_owned(), 0, None);
        let rainbow = crate::builtin_shaders::BUILTIN.iter().find(|(n, _)| *n == "Arc-en-ciel").map_or("", |(_, t)| t);
        Self {
            correction: internal("interne:correction", crate::builtin_shaders::CORRECTION),
            reduce: internal("interne:reduction", crate::builtin_shaders::REDUCE),
            rainbow: internal("interne:arc-en-ciel", rainbow),
            video: super::video::Shaders::new(),
        }
    }
}

/// The pictures of files on the graphics card: images by path, with the
/// version last sent; videos by player (`video.rs`).
#[derive(Debug, Default)]
pub(super) struct Sources {
    pub images: HashMap<PathBuf, (Target, u64)>,
    pub videos: Textures,
}

/// Draws a media (shader, image or video) into `target`. Returns the
/// picture's own width per height when something was drawn. A video or a
/// camera is drawn from `shot`, what it gives this frame, and so is an
/// image for its thumbnail: a small picture instead of the whole file.
#[allow(clippy::too_many_arguments)] // the pieces of one frame, passed apart to satisfy the borrow checker
pub(super) fn draw_media(
    programs: &mut Programs,
    sources: &mut Sources,
    internal: &Internal,
    frame: &Frame<'_>,
    encoder: &mut wgpu::CommandEncoder,
    assets: &mut Assets,
    (media, shot): (&Media, Option<&Shot<'_>>),
    params: &Params,
    target: &Target,
) -> Option<f32> {
    let drawn = |ok: bool, aspect: f32| ok.then_some(aspect);
    let target_aspect = aspect_of(target.size);
    match &media.source {
        Source::Shader(_) if media.category == Category::Effect => {
            // An effect alone has nothing below it: show it on a rainbow.
            let pass = Pass { source: &internal.rainbow, params: &Params::default(), images: &[], target, mix: 1.0 };
            programs.record(frame.device, encoder, &pass, &frame.clock);
            Some(target_aspect)
        }
        Source::Shader(source) => {
            let pass = Pass { source, params, images: &[], target, mix: 1.0 };
            drawn(programs.record(frame.device, encoder, &pass, &frame.clock), target_aspect)
        }
        Source::File(path) if media.category != Category::Video && shot.is_none() => {
            let Some(picture) = assets.image(path) else {
                crate::gpu_programs::clear(encoder, &target.view);
                return None;
            };
            // Looked up by reference: an image is asked for every frame,
            // which must not copy its path each time.
            let sources = &mut sources.images;
            if !sources.contains_key(path) {
                sources.insert(path.clone(), (Target::new(frame.device, "file", picture.size), 0));
            }
            let entry = sources.get_mut(path)?;
            if entry.0.size != picture.size {
                *entry = (Target::new(frame.device, "file", picture.size), 0);
            }
            if entry.1 != picture.version {
                upload(frame.queue, &entry.0, picture.rgba);
                entry.1 = picture.version;
            }
            let aspect = aspect_of(entry.0.size);
            let pass = Pass { source: &internal.video.rgba, params: &Params::default(), images: &[&entry.0.view], target, mix: 1.0 };
            drawn(programs.record(frame.device, encoder, &pass, &frame.clock), aspect)
        }
        // Lines: the views draw them themselves (`laser_draw`).
        Source::Laser(_) => None,
        Source::File(_) | Source::Camera(_) => {
            let drawn = shot.and_then(|shot| sources.videos.draw(programs, &internal.video, frame, encoder, shot, target));
            if drawn.is_none() {
                crate::gpu_programs::clear(encoder, &target.view);
            }
            drawn
        }
    }
}

/// A media painted as a surface shows it: which surface and media (indices),
/// what its video gives, and where.
pub(super) struct Painted<'a> {
    pub surface: usize,
    pub media: usize,
    pub shot: Option<&'a Shot<'a>>,
    /// The media is drawn into the first; each effect reads one and writes
    /// the other.
    pub work: &'a [Target; 2],
    /// The finished picture.
    pub picture: &'a Target,
}

/// Records the passes of a surface's picture: its media, its effects, the
/// frame and colour correction. `false` when the media cannot be drawn.
pub(super) fn record_picture((programs, sources, internal): (&mut Programs, &mut Sources, &Internal), frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets, painted: &Painted<'_>) -> bool {
    let (index, work) = (painted.surface, painted.work);
    let Some(media) = show.library.get(painted.media) else { return false };
    let params = show.surface_params(index, painted.media);
    let mut current = 0;
    let Some(picture_aspect) = draw_media(programs, sources, internal, frame, encoder, assets, (media, painted.shot), &params, &work[0]) else {
        return false;
    };
    for slot in show.output.effects(Setting::SurfaceEffects(index)) {
        let Some(Source::Shader(effect)) = show.library.get(slot.media).map(|m| &m.source) else { continue };
        let effect_params = show.media_params(slot.media);
        let (from, to) = (&work[current], &work[1 - current]);
        let pass = Pass { source: effect, params: &effect_params, images: &[&from.view], target: to, mix: slot.amount };
        if programs.record(frame.device, encoder, &pass, &frame.clock) {
            current = 1 - current;
        }
    }
    let correction = correction_params(show, index, picture_aspect);
    let pass = Pass { source: &internal.correction, params: &correction, images: &[&work[current].view], target: painted.picture, mix: 1.0 };
    programs.record(frame.device, encoder, &pass, &frame.clock);
    true
}

/// A media as its thumbnail or the preview shows it, drawn into `target`
/// through `work`: an effect on the rainbow, anything else whole, with its
/// own shape and black bars. Returns whether the media gave a picture:
/// `false` leaves `target` black (an image or a video without a decoded
/// picture yet, a shader that cannot run).
#[allow(clippy::too_many_arguments)] // the pieces of one frame, passed apart to satisfy the borrow checker
pub(super) fn draw_whole(
    programs: &mut Programs,
    sources: &mut Sources,
    internal: &Internal,
    frame: &Frame<'_>,
    encoder: &mut wgpu::CommandEncoder,
    assets: &mut Assets,
    (media, shot): (&Media, Option<&Shot<'_>>),
    params: &Params,
    work: &Target,
    target: &Target,
) -> bool {
    if media.category == Category::Effect {
        return draw_effect_demo(programs, &internal.rainbow, frame, encoder, media, params, work, target);
    }
    let aspect = draw_media(programs, sources, internal, frame, encoder, assets, (media, shot), params, work);
    show_whole(programs, &internal.correction, frame, encoder, aspect, work, target);
    aspect.is_some()
}

/// Copies `from`, where `draw_media` stretched a picture `picture_aspect`
/// wide, into `to` with the picture's own shape and black bars, for a
/// thumbnail or the preview. A material drawn at the target's shape is
/// copied as is; `to` turns black when nothing was drawn.
fn show_whole(programs: &mut Programs, correction: &ShaderSource, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, picture_aspect: Option<f32>, from: &Target, to: &Target) {
    let Some(aspect) = picture_aspect else {
        crate::gpu_programs::clear(encoder, &to.view);
        return;
    };
    let params = letterbox_params(aspect_of(to.size), aspect);
    let pass = Pass { source: correction, params: &params, images: &[&from.view], target: to, mix: 1.0 };
    programs.record(frame.device, encoder, &pass, &frame.clock);
}

/// An effect shown on a rainbow, for its thumbnail and preview. Returns
/// whether the effect ran (`target` is left as it was for an entry that
/// is not a shader, black for a shader that cannot run).
#[allow(clippy::too_many_arguments)] // the pieces of one frame, passed apart to satisfy the borrow checker
fn draw_effect_demo(programs: &mut Programs, rainbow: &ShaderSource, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, media: &Media, params: &Params, work: &Target, target: &Target) -> bool {
    let Source::Shader(effect) = &media.source else { return false };
    let below = Pass { source: rainbow, params: &Params::default(), images: &[], target: work, mix: 1.0 };
    programs.record(frame.device, encoder, &below, &frame.clock);
    let pass = Pass { source: effect, params, images: &[&work.view], target, mix: 1.0 };
    programs.record(frame.device, encoder, &pass, &frame.clock)
}

/// The colour correction (inputs 1 to 4) and picture frame of a surface,
/// as the correction shader's inputs (input 0 is the picture).
pub(super) fn correction_params(show: &Show, index: usize, picture_aspect: f32) -> Params {
    let frame = show.surfaces.get(index).map(|s| s.frame).unwrap_or_default();
    let adjust = |adjust: Adjust| show.output.number(Setting::SurfaceAdjust(index, adjust), adjust.neutral());
    framed_params(&frame, show.surface_aspect(index), picture_aspect, adjust)
}

/// The correction shader's inputs that show a picture `picture_aspect`
/// wide whole, with its own shape and black bars, in a target
/// `target_aspect` wide, colours untouched: how thumbnails and the
/// preview show an image or a video.
pub(super) fn letterbox_params(target_aspect: f32, picture_aspect: f32) -> Params {
    let whole = PictureFrame { fit: Fit::Contain, ..PictureFrame::default() };
    let mut params = framed_params(&whole, target_aspect, picture_aspect, Adjust::neutral);
    params.values[BARS][0] = 1.0;
    params
}

/// The correction shader's input that makes what is outside the picture
/// black; at 0, as on every surface, what is below shows there.
const BARS: usize = 12;

/// The correction shader's inputs: `adjust` gives inputs 1 to 4 (colour),
/// `frame` laid on a surface `surface_aspect` wide gives inputs 5 to 11.
fn framed_params(frame: &PictureFrame, surface_aspect: f32, picture_aspect: f32, adjust: impl Fn(Adjust) -> f32) -> Params {
    let mut params = Params::default();
    for (slot, which) in Adjust::ALL.into_iter().enumerate() {
        params.values[slot + 1][0] = adjust(which);
    }
    let size = frame.picture_size(surface_aspect, picture_aspect);
    let values = [surface_aspect, size.x, size.y, frame.zoom, frame.rotation, frame.offset.x, frame.offset.y];
    for (slot, value) in values.into_iter().enumerate() {
        params.values[5 + slot][0] = value;
    }
    params
}

/// Width per height of a picture size.
pub(super) fn aspect_of((w, h): (u32, u32)) -> f32 {
    #[allow(clippy::cast_precision_loss)] // picture sizes
    let aspect = w.max(1) as f32 / h.max(1) as f32;
    aspect
}

/// Sends a decoded picture to its texture; nothing when the bytes are too
/// few for the texture's size.
fn upload(queue: &wgpu::Queue, target: &Target, rgba: &[u8]) {
    let (w, h) = target.size;
    if rgba.len() < (w as usize) * (h as usize) * 4 {
        return;
    }
    queue.write_texture(
        target.texture.as_image_copy(),
        rgba,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picture frame part of correction inputs: aspect, width, height,
    /// zoom, rotation, shift.
    fn frame_inputs(params: &Params) -> [f32; 7] {
        std::array::from_fn(|slot| params.values[5 + slot][0])
    }

    #[test]
    fn previews_show_a_picture_whole_with_its_own_shape() {
        let wide = 16.0 / 9.0;
        let close = |a: [f32; 7], b: [f32; 7]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
        let four_three = letterbox_params(wide, 4.0 / 3.0);
        let inputs = crate::isf::Shader::parse(crate::builtin_shaders::CORRECTION).unwrap().inputs;
        assert_eq!(inputs[BARS].name, "bandes");
        assert!((four_three.number(BARS) - 1.0).abs() < 1e-6, "a thumbnail keeps its black bars");
        assert!(close(frame_inputs(&four_three), [wide, 4.0 / 3.0, 1.0, 1.0, 0.0, 0.0, 0.0]), "bars on the sides");
        let upright = letterbox_params(wide, 9.0 / 16.0);
        assert!(close(frame_inputs(&upright), [wide, 9.0 / 16.0, 1.0, 1.0, 0.0, 0.0, 0.0]), "a vertical video stays vertical");
        let cinema = letterbox_params(wide, 21.0 / 9.0);
        assert!(close(frame_inputs(&cinema), [wide, wide, wide / (21.0 / 9.0), 1.0, 0.0, 0.0, 0.0]), "bars above and below");
        let same = letterbox_params(wide, wide);
        assert!(close(frame_inputs(&same), [wide, wide, 1.0, 1.0, 0.0, 0.0, 0.0]), "a 16:9 picture fills it");
        for (slot, adjust) in Adjust::ALL.into_iter().enumerate() {
            assert!((four_three.values[slot + 1][0] - adjust.neutral()).abs() < 1e-6, "colours untouched");
        }
    }
}
