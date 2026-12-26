//! Per-frame pictures, computed on the graphics card: what each surface
//! plays (its media, then its effects in order, then its picture frame and
//! colour correction), library thumbnails (only while the Media tab is
//! open), and the large preview of the media shown in the inspector (both
//! 16:9; an image or a video shows whole inside, with its own shape). A
//! small copy of each surface's picture is read back (one frame late,
//! without waiting) and published (`pixel_map::Sampled`) so pixel-mapped
//! fixtures take the colour under them, on the plan and in the DMX.
//!
//! A picture that cannot change by itself is computed once and kept: a
//! surface whose media is an image file or a shader that never reads the
//! clock (a live input always counts as moving), with only such shaders
//! as effects, records no pass at all while
//! nothing it is made from changes (`still.rs` boils those inputs down to a
//! fingerprint). Its egui texture and its read-back colours stay as they
//! are. The same goes for the thumbnail and the preview of an image or of
//! a clock-free material; videos, shaders that follow TIME or BEAT, and
//! effects (shown on a moving rainbow) are drawn at every frame, as
//! before, and a camera at each picture it gives. One exception: a video's
//! *thumbnail* is one picture of it, the first that comes. The video is then not asked for again, so its player
//! stops by itself (`Assets::retire_idle`) unless a surface or the preview
//! plays it; the thumbnail stays that picture for as long as the show is
//! open (a file replaced on disk is not looked at again, as for an image).
//! A video that cannot be read is not asked for either, but once every ten
//! seconds (`still::asks_video`): its failed player is forgotten meanwhile,
//! and a file that has finished copying ends up with its thumbnail. A
//! camera's thumbnail is its last picture while something else reads it: a
//! thumbnail never turns a camera on. `work` says what the last frame did
//! with the surfaces.
//!
//! `DesignApp::frame` (main.rs) calls `Layers::update` once per frame, on
//! the window's thread, before anything is drawn; while the window is
//! hidden no picture is computed (the playback thread plays the light
//! only). The views drawn after it in the same frame
//! (plan, inspector, sidebar, output windows) only read what it made. Most
//! of the work is recorded and submitted without waiting for the graphics
//! card, but one thing blocks the thread: building a shader the first time
//! it is drawn or after its file changed (`gpu_programs`). An image file is
//! decoded in the background (`assets`): a surface shows what it had until
//! then, as with a video that starts.
//!
//! The one video of the media grid that moves, under the pointer, is in
//! `layers/hovered.rs`. The passes themselves are in `layers/passes.rs`, the
//! fingerprints and the keep-or-draw rules in `layers/still.rs`, the copies
//! for pixel mapping in `layers/read_back.rs`.

#[cfg(test)]
mod blend_tests;
#[cfg(test)]
mod camera_tests;
#[cfg(test)]
mod gpu_tests;
mod hovered;
mod passes;
mod read_back;
#[cfg(test)]
mod sample_tests;
mod still;
mod trial;
mod video;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui_wgpu::{RenderState, Renderer};
use eframe::wgpu;
use egui::TextureId;

use crate::assets::Assets;
use crate::assets::cameras::CameraState;
use crate::camera::CameraInput;
use crate::gpu_programs::{Clock, Pass, Programs, Target};
use crate::media::{Category, Media, Params, Source};
use crate::mesh_cache::MeshCache;
use crate::model::{Focus, Show, Tab};
use crate::pixel_map::{self, Sampled};
use crate::surface_id::SurfaceId;
use crate::state::{Setting, Value};
use passes::{Internal, Painted, Sources, aspect_of, draw_whole, record_picture};
use read_back::Copies;
use video::{Shot, media_shot, seen_shot, thumbnail_shot};
use crate::video_play::Viewer;
use still::{Done, Fingerprint, ImageState, asks_video, keeps, kept_after_draw, surface_fingerprint, thumbnail_fingerprint, video_file, whole_fingerprint};

pub use still::Work;

/// Library thumbnails and the inspector preview, in pixels.
const THUMB: (u32, u32) = (192, 108);
const PREVIEW: (u32, u32) = (480, 270);
/// The thumbnails are gone through every this many frames, to save work
/// (the still ones already drawn are then left as they are).
const THUMB_EVERY: u64 = 3;
/// Videos started at once for their thumbnail: each is a program decoding
/// (ffmpeg), and the library may be opened during a show.
const THUMB_VIDEOS: usize = 4;
/// Everything one surface needs on the graphics card.
#[derive(Debug)]
struct SurfaceChain {
    /// The media is drawn into the first; each effect reads one and writes
    /// the other.
    work: [Target; 2],
    /// The finished picture (frame and correction applied): what egui shows.
    picture: Target,
    /// `picture` as registered with egui.
    id: TextureId,
    /// `picture`'s colours, brought back for pixel mapping.
    copies: Copies,
    /// The surface shown here now: the chains keep their places when layers
    /// move, the surfaces do not.
    occupant: Option<SurfaceId>,
    /// Whether the surface has a picture this frame: drawn, or kept.
    drawn: bool,
    /// The fingerprint of the still picture in `picture`, once it was drawn
    /// whole and a read-back copy of it was started (`kept_after_draw`):
    /// while the surface asks for that very picture, nothing is recorded.
    /// `None` for a moving picture, and whenever `drawn` is off or the
    /// textures were just made.
    kept: Option<Fingerprint>,
}

/// A library entry's thumbnail.
#[derive(Debug)]
struct Thumb {
    /// The picture, `THUMB` pixels.
    target: Target,
    /// `target` as registered with egui.
    id: TextureId,
    /// The fingerprint of the still picture in `target`, if it is one:
    /// not drawn again while the entry asks for that very picture. A
    /// video's thumbnail is one picture of it, kept the same way.
    kept: Option<Fingerprint>,
    /// For a video still waiting for its first picture: when it was last
    /// seen unable to play, in seconds (`None`: it starts, plays, or was
    /// never tried). It is then left alone for a while (`asks_video`).
    failed_at: Option<f64>,
}

/// The inspector's large preview of the media in focus.
#[derive(Debug)]
struct Preview {
    /// The picture, `PREVIEW` pixels.
    target: Target,
    /// `target` as registered with egui.
    id: TextureId,
    /// Where the media is drawn first: stretched, or the rainbow an effect
    /// is shown on (as `Gpu::thumb_work`).
    work: Target,
    /// As `Thumb::kept`.
    kept: Option<Fingerprint>,
}

/// What `Layers` keeps on the graphics card. The per-show part is freed by
/// `release`; the compiled shaders stay.
#[derive(Debug)]
struct Gpu {
    /// Compiled shaders, kept from one show to the next.
    programs: Programs,
    /// One per surface, in the show's order.
    chains: Vec<SurfaceChain>,
    /// Image files as textures, by path, with the picture version last
    /// uploaded; video pictures by player (`video.rs`).
    sources: Sources,
    /// Library thumbnails by media index.
    thumbs: HashMap<usize, Thumb>,
    /// Where a thumbnail's media is drawn first: stretched, or the rainbow
    /// an effect is shown on.
    thumb_work: Target,
    /// The inspector preview, made the first time a media is in focus.
    preview: Option<Preview>,
    /// The media grid's moving picture, made the first time.
    hovered: hovered::Hovered,
    /// What is tried on the plan.
    trials: Vec<trial::TrialPicture>,
    /// The shaders of softlight's own passes: correction, copy, rainbow.
    internal: Internal,
}

/// The pictures of the show on screen, computed on the graphics card once
/// per frame (`update`) and read by every view through egui texture ids.
#[derive(Debug, Default)]
pub struct Layers {
    /// Made at the first `update`, when the graphics card is first reached.
    gpu: Option<Gpu>,
    /// Frames computed so far: the shaders' FRAMEINDEX.
    frame: u64,
    /// Time of the previous `update`, in seconds, for TIMEDELTA.
    last_time: f64,
    /// Another show was put in place: the previous one's pictures are
    /// hidden at once and freed at the next `update`.
    forget: bool,
    /// The video in focus and why it cannot play, if it cannot (copied
    /// from `Assets` by `update`, for the media inspector).
    video_error: Option<(PathBuf, String)>,
    /// The camera in focus and how it is doing (the same way).
    camera: Option<(CameraInput, CameraState)>,
    /// What the last `update` did with the surfaces: drawn, or kept.
    work: Work,
    /// The latest small copy of each surface's picture: what pixel-mapped
    /// fixtures read (the plan, the DMX).
    sampled: Sampled,
    /// The time video pictures are chosen by, without the frames' jitter.
    smooth: sl_video::SmoothClock,
    /// The surfaces cut into triangles, for every view that draws them.
    meshes: MeshCache,
}

/// What a pass needs from the frame, borrowed once.
struct Frame<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    /// The time values every pass's shader receives.
    clock: Clock,
    /// The frame's time, in seconds (egui's clock).
    now: f64,
    /// Frames computed so far.
    serial: u64,
    /// Seconds ahead of its playhead a video picture is taken.
    lead: f64,
}

impl Layers {
    /// The surfaces cut into triangles, kept from one frame to the next.
    #[must_use]
    pub fn meshes(&self) -> &MeshCache {
        &self.meshes
    }

    /// Draws every surface's picture, the thumbnails and the preview.
    /// Called by `DesignApp::frame` once per frame, before anything is drawn;
    /// blocks while a shader is built.
    pub fn update(&mut self, rs: &RenderState, show: &Show, assets: &mut Assets, now: f64) {
        self.frame += 1;
        self.meshes.keep_only(&show.surfaces);
        #[allow(clippy::cast_possible_truncation)] // shader clocks are f32
        let clock = Clock {
            time: now as f32,
            delta: (now - self.last_time).max(0.0) as f32,
            frame: self.frame,
            // The show's beat clock: a tempo change bends it without a jump.
            beat: show.beat_clock as f32,
            bpm: show.bpm,
        };
        self.last_time = now;
        // Before this frame asks for pictures: players nobody wanted lately stop.
        assets.retire_idle(now);
        if std::mem::take(&mut self.forget)
            && let Some(gpu) = &mut self.gpu
        {
            gpu.release(&mut rs.renderer.write());
        }
        let gpu = self.gpu.get_or_insert_with(|| Gpu::new(&rs.device));
        let lead = self.smooth.tick(now) - now + video::LEAD;
        gpu.sources.videos.forget_unused(self.frame);
        if show.video_on {
            assets.cameras.keep_ready(&show.library);
        }
        assets.videos.set_blocks(rs.device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC));
        let frame = Frame { device: &rs.device, queue: &rs.queue, clock, now, serial: self.frame, lead };
        gpu.programs.begin_frame();
        let mut encoder = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pictures") });
        gpu.fit_chains(rs, show.surfaces.len(), show.render_quality.size());
        let mut work = Work::default();
        for index in 0..show.surfaces.len() {
            work.note(gpu.draw_surface(&frame, &mut encoder, show, assets, index));
        }
        self.work = work;
        if thumbnails_due(show, self.frame) {
            gpu.draw_thumbnails(rs, &frame, &mut encoder, show, assets);
        } else if thumbnails_shown(show) {
            gpu.keep_videos_coming(show, assets);
        }
        gpu.draw_preview(rs, &frame, &mut encoder, show, assets);
        gpu.draw_trials(rs, &frame, &mut encoder, show, assets);
        gpu.draw_hovered(rs, &frame, &mut encoder, show, assets);
        // After the surfaces: a playhead that started takes its player first.
        for (path, want) in show.videos_to_ready() {
            assets.videos.make_ready(path, &want);
        }
        gpu.programs.finish_frame(&rs.queue);
        rs.queue.submit([encoder.finish()]);
        gpu.after_submit(&rs.device, self.frame);
        let reads = gpu.chains.iter().zip(&show.surfaces).map(|(chain, surface)| {
            pixel_map::ReadBack { surface: surface.id, shown: chain.drawn, copy: chain.copies.latest() }
        });
        self.sampled.publish(reads);
        self.note_video_error(show, assets);
        self.note_camera(show, assets);
    }

    /// The latest small copies of the surfaces' pictures, for pixel
    /// mapping (none once the show is forgotten).
    #[must_use]
    pub const fn sampled(&self) -> &Sampled {
        &self.sampled
    }

    /// What the last `update` did with the surfaces: how many pictures it
    /// computed, how many still ones it kept as they were.
    #[must_use]
    pub const fn work(&self) -> Work {
        self.work
    }

    /// Copies why the video in focus cannot play, once its preview asked
    /// for its picture this frame.
    fn note_video_error(&mut self, show: &Show, assets: &Assets) {
        let found = match show.focus {
            Focus::Media(index) => show.library.get(index).and_then(|media| match &media.source {
                Source::File(path) if media.category == Category::Video => assets.video_error(path).map(|reason| (path, reason)),
                _ => None,
            }),
            _ => None,
        };
        let Some((path, reason)) = found else {
            self.video_error = None;
            return;
        };
        if self.video_error.as_ref().is_none_or(|(p, r)| p != path || *r != reason) {
            self.video_error = Some((path.clone(), reason));
        }
    }

    /// Why a video cannot play (`ffmpeg` could not read it), in a few
    /// French words; known for the media in focus only.
    #[must_use]
    pub fn video_error(&self, media: &Media) -> Option<&str> {
        let Source::File(path) = &media.source else { return None };
        self.video_error.as_ref().filter(|(p, _)| p == path).map(|(_, reason)| reason.as_str())
    }

    /// Copies how the camera in focus is doing, once its preview asked for
    /// its picture this frame.
    fn note_camera(&mut self, show: &Show, assets: &Assets) {
        let Focus::Media(index) = show.focus else {
            self.camera = None;
            return;
        };
        let input = show.library.get(index).and_then(Media::camera);
        self.camera = input.and_then(|input| Some((input.clone(), assets.cameras.state(&input.device)?)));
    }

    /// How a camera is doing; known for the media in focus only.
    #[must_use]
    pub fn camera_state(&self, input: &CameraInput) -> Option<&CameraState> {
        self.camera.as_ref().filter(|(known, _)| known.device == input.device).map(|(_, state)| state)
    }

    /// Forgets the previous show's pictures, when another show is put in
    /// place. The textures egui holds are freed at the next `update` (the
    /// only place the renderer is reachable); compiled shaders are kept, so
    /// opening a show does not recompile them.
    pub fn forget_show(&mut self) {
        self.forget = true;
        self.sampled.clear();
    }

    /// The pictures computed for the show on screen: none once it is
    /// forgotten, so nothing of it shows until they are freed.
    fn pictures(&self) -> Option<&Gpu> {
        self.gpu.as_ref().filter(|_| !self.forget)
    }

    /// Texture of what a surface plays, if it plays something.
    #[must_use]
    pub fn surface_texture(&self, surface: usize) -> Option<TextureId> {
        let chain = self.pictures()?.chains.get(surface)?;
        chain.drawn.then_some(chain.id)
    }

    /// Texture of what is tried on a surface, for the plan only
    /// (`media_trial`); `None` until its first picture comes.
    #[must_use]
    pub fn trial_texture(&self, surface: SurfaceId) -> Option<TextureId> {
        self.pictures()?.trial_texture(surface)
    }

    /// The picture on the graphics card behind the texture of a surface or
    /// of what is tried on one, for the programs that read it themselves
    /// (`blend_draw`: « Produit », « Écran »).
    #[must_use]
    pub fn surface_view(&self, texture: TextureId) -> Option<wgpu::TextureView> {
        let gpu = self.pictures()?;
        gpu.chains.iter().find(|chain| chain.drawn && chain.id == texture).map(|chain| chain.picture.view.clone()).or_else(|| gpu.trial_view(texture))
    }

    /// Texture of a library entry's thumbnail, once drawn (refreshed only
    /// while the Media tab or the media grid is open); the moving one when it
    /// is under the grid's pointer.
    #[must_use]
    pub fn thumbnail(&self, media: usize) -> Option<TextureId> {
        let gpu = self.pictures()?;
        gpu.hovered.texture(media).or_else(|| gpu.thumbs.get(&media).map(|thumb| thumb.id))
    }

    /// Texture of the inspector's large preview of the media in focus.
    #[must_use]
    pub fn preview(&self) -> Option<TextureId> {
        self.pictures()?.preview.as_ref().map(|preview| preview.id)
    }

    /// Width per height of a media's picture: a file's own size (a video's
    /// is its own shape, decoded inside 1280 × 720), a camera's, or the
    /// shape materials are drawn in. 16:9 until a first picture is drawn.
    #[must_use]
    pub fn media_aspect(&self, media: &Media) -> f32 {
        const DRAWN: f32 = 16.0 / 9.0;
        match &media.source {
            Source::File(path) => self.pictures().and_then(|g| g.sources.images.get(path).map(|(t, _)| aspect_of(t.size)).or_else(|| g.sources.videos.aspect(path))).unwrap_or(DRAWN),
            Source::Camera(input) => self.pictures().and_then(|g| g.sources.videos.aspect(input.as_path())).unwrap_or(DRAWN),
            Source::Shader(_) => DRAWN,
        }
    }

    /// Why a shader cannot run on the graphics card, if it cannot.
    #[must_use]
    pub fn shader_error(&self, media: &Media) -> Option<&str> {
        let Source::Shader(source) = &media.source else { return None };
        self.gpu.as_ref()?.programs.error_of(&source.origin)
    }

}

/// Whether the library thumbnails are drawn this frame: only while the
/// Media tab or the media grid shows them, and every few frames to save work. Elsewhere, no
/// shader runs and no video decodes for a thumbnail nobody sees.
fn thumbnails_due(show: &Show, frame: u64) -> bool {
    thumbnails_shown(show) && frame % THUMB_EVERY == 1
}

/// Whether the library's thumbnails are on screen.
fn thumbnails_shown(show: &Show) -> bool {
    show.tab == Tab::Media || show.media_grid.is_some()
}

impl Gpu {
    fn new(device: &wgpu::Device) -> Self {
        // The first time softlight reaches the graphics card.
        crate::gpu_programs::report_uncaught_errors(device);
        Self {
            programs: Programs::new(device),
            chains: Vec::new(),
            sources: Sources::default(),
            thumbs: HashMap::new(),
            thumb_work: Target::new(device, "thumb work", THUMB),
            preview: None,
            hovered: hovered::Hovered::default(),
            trials: Vec::new(),
            internal: Internal::new(),
        }
    }

    /// Frees every texture registered with egui and every per-show
    /// texture, kept pictures included: the next show draws all of its
    /// own. Compiled shaders stay.
    fn release(&mut self, renderer: &mut Renderer) {
        for chain in self.chains.drain(..) {
            renderer.free_texture(&chain.id);
        }
        for (_, thumb) in self.thumbs.drain() {
            renderer.free_texture(&thumb.id);
        }
        if let Some(preview) = self.preview.take() {
            renderer.free_texture(&preview.id);
        }
        self.hovered.release(renderer);
        self.free_trials(renderer, |_| false);
        self.sources.images.clear();
        self.sources.videos.clear();
    }

    /// One chain per surface, at the chosen picture size. The chains of
    /// deleted surfaces are dropped, their pictures freed in egui too. A
    /// chain made or resized here holds no picture yet: nothing is kept.
    fn fit_chains(&mut self, rs: &RenderState, count: usize, size: (u32, u32)) {
        let device = &rs.device;
        if self.chains.len() > count {
            for chain in self.chains.drain(count..) {
                rs.renderer.write().free_texture(&chain.id);
            }
        }
        for chain in &mut self.chains {
            if chain.picture.size != size {
                chain.work = [Target::new(device, "work", size), Target::new(device, "work", size)];
                chain.picture = Target::new(device, "picture", size);
                chain.kept = None;
                rs.renderer.write().update_egui_texture_from_wgpu_texture(device, &chain.picture.view, wgpu::FilterMode::Linear, chain.id);
            }
        }
        while self.chains.len() < count {
            let picture = Target::new(device, "picture", size);
            let id = rs.renderer.write().register_native_texture(device, &picture.view, wgpu::FilterMode::Linear);
            self.chains.push(SurfaceChain {
                work: [Target::new(device, "work", size), Target::new(device, "work", size)],
                picture,
                id,
                copies: Copies::new(device),
                occupant: None,
                drawn: false,
                kept: None,
            });
        }
    }

    /// One surface for this frame. A hidden surface, a mask, a surface
    /// without media or whose media cannot be drawn gets no picture
    /// (`drawn` stays off, and nothing is kept: it is drawn again when it
    /// comes back). A still picture that is the very one wanted is kept:
    /// nothing is recorded, its texture and its read-back colours stay.
    /// Otherwise its passes are recorded (`record_surface`) and a copy of
    /// the result is sent back for pixel mapping.
    fn draw_surface(&mut self, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets, index: usize) -> Done {
        let Some(chain) = self.chains.get_mut(index) else { return Done::Nothing };
        let had_picture = std::mem::take(&mut chain.drawn);
        chain.copies.begin();
        let surface = show.surfaces.get(index).map(|s| s.id);
        let moved_in = std::mem::replace(&mut chain.occupant, surface) != surface;
        // Put back below only if this frame wants that very picture; never
        // for a surface that was not there: its copy read back would be the
        // other's.
        let kept = chain.kept.take().filter(|_| !moved_in);
        if !surface_visible(show, index) || show.surfaces.get(index).is_none_or(|s| s.mask) {
            return Done::Nothing;
        }
        let playing = show.output.media(Setting::SurfaceMedia(index));
        let shot = playing.and_then(|media| media_shot(show, assets, media, Viewer::Surface(index), frame.lead));
        if had_picture && (matches!(shot, Some(Shot::Waiting)) || surface_image(show, index).is_some_and(|path| assets.image_waits(path))) {
            // A video or a camera that starts, an image being read: the
            // picture that was there stays.
            chain.drawn = true;
            return Done::Kept;
        }
        let video = shot.as_ref().map(Shot::state);
        let mut lookup = |path: &Path| video.unwrap_or_else(|| image_state(assets, path));
        let wanted = surface_fingerprint(show, index, chain.picture.size, &self.internal, &mut lookup);
        if keeps(wanted, kept) {
            chain.drawn = true;
            chain.kept = kept;
            return Done::Kept;
        }
        if !self.record_surface(frame, encoder, show, assets, (index, shot.as_ref())) {
            return Done::Nothing;
        }
        let complete = !self.programs.ran_out();
        let Some(chain) = self.chains.get_mut(index) else { return Done::Nothing };
        chain.drawn = true;
        let copied = chain.copies.start(encoder, chain.occupant);
        chain.kept = kept_after_draw(wanted, complete, copied);
        Done::Drawn
    }

    /// Records one surface's passes: its media, its effects, the frame and
    /// colour correction pass, then the small copy to read back. `false`
    /// when the surface plays nothing or its media cannot be drawn: it has
    /// no picture then.
    fn record_surface(&mut self, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets, (index, shot): (usize, Option<&Shot<'_>>)) -> bool {
        let Some(chain) = self.chains.get(index) else { return false };
        let Some(media) = show.output.media(Setting::SurfaceMedia(index)) else { return false };
        let painted = Painted { surface: index, media, shot, work: &chain.work, picture: &chain.picture };
        if !record_picture((&mut self.programs, &mut self.sources, &self.internal), frame, encoder, show, assets, &painted) {
            return false;
        }
        let shrink = Pass { source: &self.internal.reduce, params: &Params::default(), images: &[&chain.picture.view], target: &chain.copies.small, mix: 1.0 };
        self.programs.record(frame.device, encoder, &shrink, &frame.clock);
        true
    }

    /// The library's thumbnails, when they are due. A still one already
    /// drawn is left as it is: an image, a material that does not read the
    /// clock, and a video, whose thumbnail is one picture of it. A video
    /// is asked for its picture only until one came: the player started for
    /// it is then stopped; a surface or the preview that plays the video
    /// has its own. A video that cannot be read is not asked for either, so
    /// its failed player is forgotten the same way, and no work is spent on
    /// it; it is tried again every `still::VIDEO_RETRY_EVERY` seconds. No
    /// more than `THUMB_VIDEOS` are asked for at once, in the library's
    /// order: the next ones wait for their turn. A camera's follows its
    /// pictures while something else reads it.
    fn draw_thumbnails(&mut self, rs: &RenderState, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets) {
        let mut videos = 0;
        for (index, media) in show.library.iter().enumerate() {
            let camera = media.camera().map(|input| seen_shot(assets, input));
            if matches!(camera, Some(None)) {
                // Not being read: its last thumbnail stays, or its icon.
                continue;
            }
            let camera = camera.flatten();
            let thumb = self.thumbs.entry(index).or_insert_with(|| {
                let target = Target::new(&rs.device, "thumbnail", THUMB);
                let id = rs.renderer.write().register_native_texture(&rs.device, &target.view, wgpu::FilterMode::Linear);
                Thumb { target, id, kept: None, failed_at: None }
            });
            let params = show.media_params(index);
            let seen = camera.as_ref().map(Shot::state);
            let wanted = thumbnail_fingerprint(media, &params, THUMB, &self.internal, &mut |path| seen.unwrap_or_else(|| assets.image_thumbnail(path).map(image_state_of)));
            if keeps(wanted, thumb.kept) {
                continue;
            }
            if wanted.is_none() && image_file(media).is_some_and(|path| !assets.image_failed(path)) {
                // Its file waits its turn or is being read. One that cannot
                // be read turns the thumbnail black below.
                continue;
            }
            let video = video_file(media);
            if video.is_some() && !asks_video(thumb.failed_at, frame.now) {
                continue;
            }
            if video.is_some() {
                videos += 1;
                if videos > THUMB_VIDEOS {
                    continue;
                }
            }
            let shot = camera.or_else(|| video.map(|path| thumbnail_shot(assets, path)));
            let drawn = draw_whole(&mut self.programs, &mut self.sources, &self.internal, frame, encoder, assets, (media, shot.as_ref()), &params, &self.thumb_work, &thumb.target);
            thumb.kept = kept_after_draw(wanted, drawn && !self.programs.ran_out(), true);
            if let Some(path) = video {
                // Just asked for: whether it failed is known.
                thumb.failed_at = assets.video_failed(path).then_some(frame.now);
                if thumb.kept.is_some() {
                    assets.videos.thumbnail_taken(path);
                }
            }
        }
    }

    /// Between two thumbnail passes, while the Media tab is open: asks
    /// again for each video whose thumbnail still waits for its first
    /// picture. On a slow computer (a frame per second or so) two passes
    /// are further apart than the pause after which a video nobody asks
    /// for is stopped (`Assets::retire_idle`): without this, such a video
    /// would be started again at every pass and never give a picture. A
    /// video seen unable to play is not asked for (`asks_video`): only a
    /// thumbnail pass tries it again. As many at once as in a pass.
    fn keep_videos_coming(&self, show: &Show, assets: &mut Assets) {
        let waiting = |index: usize| self.thumbs.get(&index).is_some_and(|thumb| thumb.kept.is_none() && thumb.failed_at.is_none());
        let videos = show.library.iter().enumerate().filter(|(index, _)| waiting(*index)).filter_map(|(_, media)| video_file(media));
        for path in videos.take(THUMB_VIDEOS) {
            // Only the request counts here; the next pass draws it.
            let _ = assets.videos.thumbnail(path);
        }
    }

    /// The large preview of the media in focus: drawn every frame (a video
    /// plays in it), but a still picture already there, which is kept.
    fn draw_preview(&mut self, rs: &RenderState, frame: &Frame<'_>, encoder: &mut wgpu::CommandEncoder, show: &Show, assets: &mut Assets) {
        let Focus::Media(index) = show.focus else { return };
        let Some(media) = show.library.get(index) else { return };
        let preview = self.preview.get_or_insert_with(|| {
            let target = Target::new(&rs.device, "preview", PREVIEW);
            let id = rs.renderer.write().register_native_texture(&rs.device, &target.view, wgpu::FilterMode::Linear);
            Preview { target, id, work: Target::new(&rs.device, "preview work", PREVIEW), kept: None }
        });
        let params = show.media_params(index);
        let shot = media_shot(show, assets, index, Viewer::Preview, frame.lead);
        let video = shot.as_ref().map(Shot::state);
        let mut lookup = |path: &Path| video.unwrap_or_else(|| image_state(assets, path));
        let wanted = whole_fingerprint(media, &params, PREVIEW, &self.internal, &mut lookup);
        if keeps(wanted, preview.kept) {
            return;
        }
        let drawn = draw_whole(&mut self.programs, &mut self.sources, &self.internal, frame, encoder, assets, (media, shot.as_ref()), &params, &preview.work, &preview.target);
        preview.kept = kept_after_draw(wanted, drawn && !self.programs.ran_out(), true);
    }

    /// Starts reading back this frame's small copies (numbered `serial`),
    /// and collects the ones the graphics card already finished, without
    /// waiting: also for the surfaces whose picture was kept this frame,
    /// whose last copy may still be on its way.
    fn after_submit(&mut self, device: &wgpu::Device, serial: u64) {
        for chain in &mut self.chains {
            chain.copies.submitted(serial);
        }
        // Non-blocking: only runs callbacks of work the GPU already finished.
        let _ = device.poll(wgpu::PollType::Poll);
        for chain in &mut self.chains {
            if !chain.copies.collect() {
                // The copy lost may be the kept picture's: it is drawn and
                // copied again.
                chain.kept = None;
            }
        }
    }
}

/// The decoded picture of an image file, as the fingerprints need it;
/// `None` until it is read.
fn image_state(assets: &mut Assets, path: &Path) -> Option<ImageState> {
    assets.image(path).map(image_state_of)
}

const fn image_state_of(picture: crate::assets::Frame<'_>) -> ImageState {
    ImageState { size: picture.size, version: picture.version }
}

/// The image file a surface plays, if it plays one.
fn surface_image(show: &Show, index: usize) -> Option<&Path> {
    show.library.get(show.output.media(Setting::SurfaceMedia(index))?).and_then(image_file)
}

/// The file of a library entry that is an image, `None` for anything else.
fn image_file(media: &Media) -> Option<&Path> {
    match &media.source {
        Source::File(path) if media.category == Category::Image => Some(path),
        _ => None,
    }
}

/// Whether a surface is shown in the output state.
#[must_use]
pub fn surface_visible(show: &Show, index: usize) -> bool {
    show.output.get(Setting::SurfaceVisible(index)) != Some(&Value::Flag(false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn thumbnails_are_drawn_only_while_the_media_tab_or_the_grid_is_open() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.tab = Tab::Surfaces;
        assert!(!(1..=THUMB_EVERY).any(|frame| thumbnails_due(&show, frame)));
        show.choose_media(&[]);
        assert!((1..=THUMB_EVERY).any(|frame| thumbnails_due(&show, frame)));
        show.media_grid = None;
        show.tab = Tab::Media;
        assert!((1..=THUMB_EVERY).any(|frame| thumbnails_due(&show, frame)));
    }
}
