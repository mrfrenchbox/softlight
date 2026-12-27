//! Video and camera pictures on the graphics card. What a video or a
//! camera gives a picture this frame (`Shot`: a picture of one of its
//! players, the camera's newest, the black of a video that is over, or
//! nothing yet), then that picture sent to textures of its own form and
//! turned into the RGBA, alpha premultiplied, the rest of the passes work
//! on:
//!
//! - HAP: its compressed blocks, as the card takes them (BC1, BC3, BC4,
//!   BC7), unpacked by the card itself; HAP Q's YCoCg turned to RGB by a
//!   shader (`interne-video-hap.fs`, the formula of `sl-hap`'s doc);
//! - cameras and most videos, through `ffmpeg`: three planes, Y at full size, U and V
//!   at half, turned to RGB by a shader (`interne-video-yuv.fs`) with the
//!   numbers of the video's standard (`sl_video::YuvColors::to_rgb`);
//! - transparent or RGB videos, and HAP on a card without compressed
//!   textures: RGBA, its transparency multiplied in.
//!
//! Called by `Layers::update` (and `passes::draw_media`) on the window's
//! thread, for each video picture drawn: a picture is sent to the card only
//! once (`Picture::serial`), whatever the number of surfaces that show it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::wgpu;
use sl_video::{Picture, Pixels, YuvColors};

use super::Frame;
use super::still::ImageState;
use crate::assets::cameras::Given;
use crate::assets::{Assets, Stream};
use crate::camera::CameraInput;
use crate::gpu_programs::{Pass, Programs, Target};
use crate::media::{Category, Params, ShaderSource};
use crate::model::Show;
use crate::video_play::Viewer;

/// Frames a texture of a player nobody shows any more is kept.
const UNUSED_FRAMES: u64 = 180;
/// Seconds of real time a video picture is taken ahead of its playhead:
/// the even clock (`sl_video::SmoothClock`) may be up to a frame before or
/// after the frame's own time, and a picture shown a little ahead makes up
/// for the frame or two the screen takes to show it.
pub(super) const LEAD: f64 = 1.0 / 30.0;
/// The form numbers of the HAP shader (`forme`).
const HAP_COLOUR: f32 = 0.0;
const HAP_ALPHA: f32 = 1.0;
const HAP_Q: f32 = 2.0;
const HAP_Q_ALPHA: f32 = 3.0;
const HAP_MATTE: f32 = 4.0;

/// What a video or a camera gives a picture this frame.
#[derive(Debug, Clone)]
pub(super) enum Shot<'a> {
    /// A picture of the player, or of the camera, of `stream`.
    Picture {
        /// The player, or the camera.
        stream: Stream,
        /// The file, or the camera's name (`CameraInput::as_path`).
        path: &'a Path,
        /// The picture.
        picture: Arc<Picture>,
    },
    /// The video is over and leaves black.
    Black(&'a Path),
    /// No picture yet: what was there stays.
    Waiting,
    /// It cannot play, or has nothing to show.
    Failed,
}

impl Shot<'_> {
    /// What a still picture depends on in it, as for an image: the
    /// picture's size and number, or black. `None` while there is no
    /// picture.
    pub fn state(&self) -> Option<ImageState> {
        match self {
            Self::Picture { picture, .. } => Some(ImageState { size: picture.size(), version: picture.serial() }),
            Self::Black(_) => Some(ImageState::BLACK),
            Self::Waiting | Self::Failed => None,
        }
    }
}

/// What library entry `media` gives `viewer` this frame, if it is a camera
/// or a video; `None` for anything else, whose picture is made by a pass or
/// read once. `lead`: as for `shot`.
pub(super) fn media_shot<'a>(show: &'a Show, assets: &mut Assets, media: usize, viewer: Viewer, lead: f64) -> Option<Shot<'a>> {
    if let Some(input) = show.library.get(media)?.camera() {
        return Some(match assets.cameras.request(input) {
            Given::Picture(picture) => camera_picture(input, picture),
            Given::Waiting => Shot::Waiting,
            Given::Nothing => Shot::Failed,
        });
    }
    show.video_file(media)?;
    Some(shot(assets, show, viewer, lead))
}

/// What a camera gives its thumbnail: its last picture while something else
/// reads it. A thumbnail never turns a camera on.
pub(super) fn seen_shot<'a>(assets: &Assets, input: &'a CameraInput) -> Option<Shot<'a>> {
    assets.cameras.seen(&input.device).map(|picture| camera_picture(input, picture))
}

fn camera_picture(input: &CameraInput, picture: Arc<Picture>) -> Shot<'_> {
    Shot::Picture { stream: Stream::Camera(Arc::clone(&input.device)), path: input.as_path(), picture }
}

/// What a viewer's video gives this frame. `lead`: seconds of real time
/// the picture is taken ahead of the playhead (the even clock,
/// `sl_video::SmoothClock`).
fn shot<'a>(assets: &mut Assets, show: &'a Show, viewer: Viewer, lead: f64) -> Shot<'a> {
    let Some(showing) = show.videos.showing(viewer) else { return Shot::Waiting };
    if showing.black {
        return Shot::Black(showing.path);
    }
    let mut want = showing.want;
    want.head = want.ahead(lead);
    let stream = Stream::Head(showing.head);
    match assets.videos.request(stream.clone(), showing.path, &want) {
        Some(picture) => Shot::Picture { stream, path: showing.path, picture },
        None if assets.video_failed(showing.path) => Shot::Failed,
        None => Shot::Waiting,
    }
}

/// What an image or a video file gives its thumbnail: a small picture, once
/// it is made (`assets/thumbnails.rs`).
pub(super) fn file_shot<'a>(assets: &mut Assets, path: &'a Path, category: Category) -> Option<Shot<'a>> {
    let picture = assets.thumbnails.picture(path, category == Category::Video)?;
    Some(Shot::Picture { stream: Stream::Thumbnail(path.to_path_buf()), path, picture })
}

/// What a video gives the media grid's picture under the pointer, played
/// since `seconds`.
pub(super) fn hovered_shot<'a>(assets: &mut Assets, path: &'a Path, seconds: f64) -> Shot<'a> {
    match assets.videos.hovered(path, seconds) {
        Some(picture) => Shot::Picture { stream: Stream::Hovered(path.to_path_buf()), path, picture },
        None => Shot::Waiting,
    }
}

/// The shaders that turn a video picture into RGBA.
#[derive(Debug)]
pub(super) struct Shaders {
    yuv: ShaderSource,
    hap: ShaderSource,
    /// Also for the image files (`passes::draw_media`).
    pub rgba: ShaderSource,
}

impl Shaders {
    /// Parses the three shaders (built into the program).
    pub fn new() -> Self {
        let internal = |name: &'static str, text: &str| ShaderSource::new(crate::media::Origin::BuiltIn(name), text.to_owned(), 0, None);
        Self {
            yuv: internal("interne:vidéo-yuv", crate::builtin_shaders::VIDEO_YUV),
            hap: internal("interne:vidéo-hap", crate::builtin_shaders::VIDEO_HAP),
            rgba: internal("interne:vidéo-rgba", crate::builtin_shaders::VIDEO_RGBA),
        }
    }
}

/// A texture a video picture is sent to.
#[derive(Debug)]
struct Plane {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl Plane {
    fn new(device: &wgpu::Device, (w, h): (u32, u32), format: wgpu::TextureFormat) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vidéo"),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view }
    }

    /// Whether it is a texture of this size and format.
    fn fits(&self, (w, h): (u32, u32), format: wgpu::TextureFormat) -> bool {
        self.texture.width() == w.max(1) && self.texture.height() == h.max(1) && self.texture.format() == format
    }

    /// Sends `bytes` (rows of `row_bytes`, `rows` of them) to it.
    fn write(&self, queue: &wgpu::Queue, bytes: &[u8], row_bytes: usize, rows: usize) {
        let (Ok(row), Ok(rows)) = (u32::try_from(row_bytes), u32::try_from(rows)) else { return };
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(rows) };
        let size = self.texture.size();
        queue.write_texture(self.texture.as_image_copy(), bytes, layout, size);
    }
}

/// The textures of one player, and the picture last sent to them.
#[derive(Debug)]
struct Uploaded {
    planes: Vec<Plane>,
    serial: u64,
    /// How the shader reads them.
    form: Form,
    /// The frame it was last used in.
    used: u64,
}

/// How a picture's textures are read.
#[derive(Debug, Clone, Copy)]
enum Form {
    Yuv(YuvColors, (u32, u32)),
    Hap { form: f32, share: (f32, f32) },
    Rgba,
}

/// The video textures, by player or camera, and the shape of each file's
/// or camera's pictures.
#[derive(Debug, Default)]
pub(super) struct Textures {
    uploaded: HashMap<Stream, Uploaded>,
    shapes: HashMap<PathBuf, (u32, u32)>,
}

impl Textures {
    /// Width per height of the pictures of `path`, once one was drawn.
    pub fn aspect(&self, path: &Path) -> Option<f32> {
        self.shapes.get(path).map(|size| super::passes::aspect_of(*size))
    }

    /// Lets go of the textures of `stream`, drawn once and for all.
    pub fn let_go(&mut self, stream: &Stream) {
        self.uploaded.remove(stream);
    }

    /// Lets go of the textures no player used lately.
    pub fn forget_unused(&mut self, frame: u64) {
        self.uploaded.retain(|_, u| frame.saturating_sub(u.used) < UNUSED_FRAMES);
    }

    /// Lets go of everything (another show).
    pub fn clear(&mut self) {
        self.uploaded.clear();
        self.shapes.clear();
    }

    /// Draws what `shot` gives into `target`, stretched. Returns the
    /// picture's own width per height when something was drawn; `None`
    /// leaves `target` untouched (no picture yet, or the card cannot take
    /// it).
    pub fn draw(&mut self, programs: &mut Programs, shaders: &Shaders, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, shot: &Shot<'_>, target: &Target) -> Option<f32> {
        match shot {
            Shot::Black(path) => {
                crate::gpu_programs::clear(encoder, &target.view);
                Some(self.aspect(path).unwrap_or(16.0 / 9.0))
            }
            Shot::Waiting | Shot::Failed => None,
            Shot::Picture { stream, path, picture } => {
                let uploaded = self.upload(frame, stream, picture)?;
                uploaded.used = frame.serial;
                let form = uploaded.form;
                let views: Vec<&wgpu::TextureView> = uploaded.planes.iter().map(|p| &p.view).collect();
                let (source, params) = pass_of(shaders, form);
                let pass = Pass { source, params: &params, images: &views, target, mix: 1.0 };
                programs.record(frame.device, encoder, &pass, &frame.clock);
                self.shapes.insert(path.to_path_buf(), picture.size());
                self.aspect(path)
            }
        }
    }

    /// The textures of `stream`, with `picture` sent to them if it is not
    /// there yet. `None` when the card cannot take it: the textures of the
    /// picture before stay, for the next one.
    fn upload(&mut self, frame: &Frame<'_>, stream: &Stream, picture: &Picture) -> Option<&mut Uploaded> {
        let largest = frame.device.limits().max_texture_dimension_2d;
        let (w, h) = picture.size();
        if w > largest || h > largest {
            return None;
        }
        let known = self.uploaded.get(stream).is_some_and(|u| u.serial == picture.serial());
        if !known {
            let (layout, form) = layout_of(frame.device, picture)?;
            let reused = self.uploaded.remove(stream).map(|u| u.planes).unwrap_or_default();
            let planes = send(frame.device, frame.queue, layout, reused);
            self.uploaded.insert(stream.clone(), Uploaded { planes, serial: picture.serial(), form, used: 0 });
        }
        self.uploaded.get_mut(stream)
    }
}

/// The shader and settings that read textures of `form`.
fn pass_of(shaders: &Shaders, form: Form) -> (&ShaderSource, Params) {
    let mut params = Params::default();
    match form {
        Form::Yuv(colors, (width, _)) => {
            for (slot, value) in colors.to_rgb().iter().flatten().enumerate() {
                params.values[3 + slot][0] = *value;
            }
            // A quarter of a colour sample: half a picture's pixel.
            #[allow(clippy::cast_precision_loss)] // a picture's width
            let shift = if colors.left_sited { 0.5 / width.max(1) as f32 } else { 0.0 };
            params.values[15][0] = shift;
            (&shaders.yuv, params)
        }
        Form::Hap { form, share } => {
            params.values[2][0] = form;
            params.values[3][0] = share.0;
            params.values[4][0] = share.1;
            (&shaders.hap, params)
        }
        Form::Rgba => (&shaders.rgba, params),
    }
}

/// The textures a picture is sent to, and how to read them. `None` when
/// its bytes are too few for its size, or the card lacks the compressed
/// formats.
fn layout_of<'a>(device: &wgpu::Device, picture: &'a Picture) -> Option<(Vec<Layout<'a>>, Form)> {
    let size = picture.size();
    let (layout, form) = match picture.pixels() {
        Pixels::Yuv420 { data, colors } => (yuv_planes(size, data)?, Form::Yuv(*colors, size)),
        Pixels::Rgba { data, .. } => (vec![(size, wgpu::TextureFormat::Rgba8Unorm, data.as_slice(), size.0 as usize * 4, size.1 as usize)], Form::Rgba),
        Pixels::Blocks(blocks) => hap_planes(device, blocks)?,
    };
    let whole = layout.iter().all(|(_, _, bytes, row, rows)| row.checked_mul(*rows).is_some_and(|needed| bytes.len() >= needed));
    whole.then_some((layout, form))
}

/// Sends a picture's planes (`layout_of`) to textures, those of `reused`
/// when they fit.
fn send(device: &wgpu::Device, queue: &wgpu::Queue, layout: Vec<Layout<'_>>, reused: Vec<Plane>) -> Vec<Plane> {
    let mut reused = reused.into_iter();
    layout
        .into_iter()
        .map(|(plane_size, format, bytes, row, rows)| {
            let plane = match reused.next() {
                Some(old) if old.fits(plane_size, format) => old,
                _ => Plane::new(device, plane_size, format),
            };
            plane.write(queue, bytes, row, rows);
            plane
        })
        .collect()
}

/// One texture to send: its size, format, bytes, bytes per row, rows.
type Layout<'a> = ((u32, u32), wgpu::TextureFormat, &'a [u8], usize, usize);

/// The three planes of a YUV 4:2:0 picture.
fn yuv_planes(size: (u32, u32), data: &[u8]) -> Option<Vec<Layout<'_>>> {
    let (luma, chroma) = sl_video::yuv420_bytes(size)?;
    let half = (size.0.div_ceil(2), size.1.div_ceil(2));
    let r8 = wgpu::TextureFormat::R8Unorm;
    let y = data.get(..luma)?;
    let u = data.get(luma..luma + chroma)?;
    let v = data.get(luma + chroma..luma + 2 * chroma)?;
    let rows = |s: (u32, u32)| (s.0 as usize, s.1 as usize);
    let ((yw, yh), (cw, ch)) = (rows(size), rows(half));
    Some(vec![(size, r8, y, yw, yh), (half, r8, u, cw, ch), (half, r8, v, cw, ch)])
}

/// The textures of a HAP picture, and how to read them.
fn hap_planes<'a>(device: &wgpu::Device, frame: &'a sl_hap::Frame) -> Option<(Vec<Layout<'a>>, Form)> {
    use sl_hap::{Codec, TextureFormat as Hap};
    if !device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        return None;
    }
    let padded = (frame.padded_width(), frame.padded_height());
    #[allow(clippy::cast_precision_loss)] // picture sizes
    let share = (frame.width() as f32 / padded.0.max(1) as f32, frame.height() as f32 / padded.1.max(1) as f32);
    let layout = frame
        .textures()
        .iter()
        .map(|t| {
            let format = match t.format() {
                Hap::Bc1 => wgpu::TextureFormat::Bc1RgbaUnorm,
                Hap::Bc3 | Hap::Bc3YCoCg => wgpu::TextureFormat::Bc3RgbaUnorm,
                Hap::Bc4 => wgpu::TextureFormat::Bc4RUnorm,
                Hap::Bc7 => wgpu::TextureFormat::Bc7RgbaUnorm,
            };
            (padded, format, t.data(), t.bytes_per_row(), t.block_rows())
        })
        .collect::<Vec<_>>();
    let form = match frame.codec() {
        Codec::Hap => HAP_COLOUR,
        Codec::HapAlpha | Codec::HapR => HAP_ALPHA,
        Codec::HapQ => HAP_Q,
        Codec::HapQAlpha => HAP_Q_ALPHA,
        Codec::HapAlphaOnly => HAP_MATTE,
    };
    (!layout.is_empty()).then_some((layout, Form::Hap { form, share }))
}

#[cfg(test)]
#[path = "video_tests.rs"]
mod tests;
