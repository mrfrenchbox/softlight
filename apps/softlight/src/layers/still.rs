//! Telling when a picture need not be computed again. Every pass is a pure
//! function of its inputs and, for some shaders, of the clock: a picture
//! none of whose passes reads the clock (an image file, shaders that never
//! name TIME, BEAT and the like, `isf::reads_clock`) is *still*. Everything
//! such a picture is computed from is boiled down to one number, its
//! `Fingerprint`; as long as that number is the one of the picture already
//! on the graphics card, the picture is kept and no pass is recorded.
//!
//! A fingerprint stands for the content, not for the surface or the library
//! entry it was asked for: after a surface is deleted or two are swapped,
//! a picture is kept only where the very same picture would be drawn.
//!
//! One picture is still by decision, not by nature: a video's thumbnail is
//! one picture of the video, the first that comes, so its fingerprint is
//! the file's path alone, and no video is decoded for a thumbnail once it
//! has its picture (`thumbnail_fingerprint`). It stays that picture for as
//! long as the show is open, even if the file is replaced on disk, as an
//! image file replaced on disk is not read again either. A video that
//! cannot be read is asked for again only now and then (`asks_video`).
//!
//! Called by `Layers::update` (`layers.rs`) once per surface every frame,
//! once per library entry when the thumbnails are due, and once for the
//! preview, on the window's thread. Nothing here touches the graphics
//! card or the disk, and nothing allocates.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;

use super::passes::{Internal, aspect_of, correction_params, letterbox_params};
use crate::media::{Category, Media, Params, ShaderSource, Source};
use crate::model::Show;
use crate::state::Setting;

/// Everything a still picture was computed from, as one number: two
/// pictures with the same fingerprint are the same picture (the number is
/// a 64-bit hash of the inputs, compared inside one run of the program).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Fingerprint(u64);

/// What a still picture depends on in a decoded image file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ImageState {
    /// Width and height of the decoded picture, in pixels.
    pub size: (u32, u32),
    /// Changes with its pixels (`assets::Frame::version`).
    pub version: u64,
}

impl ImageState {
    /// A video that is over and leaves black.
    pub const BLACK: Self = Self { size: (0, 0), version: 0 };
}

/// Gives an image file's state, `None` while it has no decoded picture
/// (`Assets::frame`, or a fake in tests).
pub(super) type ImageLookup<'a> = &'a mut dyn FnMut(&Path) -> Option<ImageState>;

/// The pieces a picture is made of, written into its recipe before what
/// each piece depends on, so two different chains of passes never give
/// the same fingerprint.
#[derive(Debug, Clone, Copy, Hash)]
enum Piece {
    /// A surface's picture (`Gpu::draw_surface`).
    Surface,
    /// A thumbnail or the preview (`passes::draw_whole`).
    Whole,
    /// The rainbow drawn where an effect has nothing below it.
    Rainbow,
    /// A shader that draws a picture.
    Material,
    /// An image file copied from its texture.
    File,
    /// One picture of a video or a camera, by its number
    /// (`sl_video::Picture::serial`).
    Video,
    /// One picture of a video file, for its thumbnail.
    VideoPicture,
    /// One effect of a surface.
    Effect,
    /// The last pass: picture frame and colour correction.
    Correction,
    /// The small copy read back for pixel mapping.
    Shrink,
}

/// What a still picture is made from, written down piece by piece in the
/// order its passes run; `finish` gives the fingerprint.
struct Recipe(DefaultHasher);

impl Recipe {
    /// Starts the recipe of a picture of `size` pixels (every shader
    /// receives the size: RENDERSIZE).
    fn new(kind: Piece, size: (u32, u32)) -> Self {
        let mut recipe = Self(DefaultHasher::new());
        recipe.piece(kind);
        size.hash(&mut recipe.0);
        recipe
    }

    /// Notes which piece comes next.
    fn piece(&mut self, piece: Piece) {
        piece.hash(&mut self.0);
    }

    /// Notes a shader: where it comes from, its version and its file's
    /// date (what its compiled program is kept by, `gpu_programs`). `None`
    /// when it reads the clock: the picture is not still.
    fn shader(&mut self, source: &ShaderSource) -> Option<()> {
        if source.reads_clock() {
            return None;
        }
        source.origin.hash(&mut self.0);
        source.version.hash(&mut self.0);
        source.modified.hash(&mut self.0);
        Some(())
    }

    /// Notes a shader's settings, every slot of them.
    fn params(&mut self, params: &Params) {
        for value in params.values.iter().flatten() {
            self.number(*value);
        }
    }

    /// Notes one number, bit for bit.
    fn number(&mut self, value: f32) {
        value.to_bits().hash(&mut self.0);
    }

    /// The fingerprint of everything noted.
    fn finish(self) -> Fingerprint {
        Fingerprint(self.0.finish())
    }
}

/// Notes what `passes::draw_media` draws for `media` into a target of
/// `target` pixels, and returns the picture's own width per height (as
/// `draw_media` does). `None` when the result may change with time alone
/// (a simulated live input, a shader that reads the clock, the rainbow
/// below an effect), or when an image, a video or a camera has no picture
/// yet (`image` gives a video's picture as the one its playhead shows, a
/// camera's as its newest). `params` gives the media's
/// settings; it is asked only for a shader that may be still, so a moving
/// surface costs no reading of its settings here.
fn media_piece(recipe: &mut Recipe, internal: &Internal, media: &Media, params: impl FnOnce() -> Params, target: (u32, u32), image: ImageLookup<'_>) -> Option<f32> {
    match &media.source {
        Source::Shader(_) if media.category == Category::Effect => {
            recipe.piece(Piece::Rainbow);
            recipe.shader(&internal.rainbow)?;
            Some(aspect_of(target))
        }
        Source::Shader(source) => {
            // It imitates pictures that come from outside: never still.
            if media.category == Category::Live {
                return None;
            }
            recipe.piece(Piece::Material);
            recipe.shader(source)?;
            recipe.params(&params());
            Some(aspect_of(target))
        }
        Source::File(path) => {
            let piece = match media.category {
                Category::Image => Piece::File,
                // The picture its playhead shows now: still while paused,
                // over, or between two pictures of the video.
                Category::Video => Piece::Video,
                Category::Material | Category::Live | Category::Effect => return None,
            };
            picture_piece(recipe, internal, piece, path, image)
        }
        // Its newest picture: still between two of them, and once it is cut.
        Source::Camera(input) => picture_piece(recipe, internal, Piece::Video, input.as_path(), image),
    }
}

/// Notes the picture `image` gives for `path`; `None` when there is none.
fn picture_piece(recipe: &mut Recipe, internal: &Internal, piece: Piece, path: &Path, image: ImageLookup<'_>) -> Option<f32> {
    let state = image(path)?;
    recipe.piece(piece);
    path.hash(&mut recipe.0);
    state.hash_into(recipe);
    recipe.shader(&internal.copy)?;
    Some(aspect_of(state.size))
}

impl ImageState {
    /// Notes the decoded picture's size and version.
    fn hash_into(self, recipe: &mut Recipe) {
        self.size.hash(&mut recipe.0);
        self.version.hash(&mut recipe.0);
    }
}

/// The fingerprint of the picture `Gpu::draw_surface` computes for surface
/// `index` at `size` pixels: its media and the media's settings, each
/// effect in order with its settings and amount, the picture frame and
/// colour correction, and the shaders softlight adds. `None` when the
/// picture is not still (a video, or a pass that reads the clock), when the
/// surface plays nothing, or when its image has no decoded picture yet:
/// nothing is kept then. The caller has checked that the surface is shown
/// and is not a mask.
pub(super) fn surface_fingerprint(show: &Show, index: usize, size: (u32, u32), internal: &Internal, image: ImageLookup<'_>) -> Option<Fingerprint> {
    let media_index = show.output.media(Setting::SurfaceMedia(index))?;
    let media = show.library.get(media_index)?;
    let mut recipe = Recipe::new(Piece::Surface, size);
    let picture_aspect = media_piece(&mut recipe, internal, media, || show.surface_params(index, media_index), size, image)?;
    for slot in show.output.effects(Setting::SurfaceEffects(index)) {
        // As `Gpu::record_surface`: an entry that is not a shader is skipped.
        let Some((category, Source::Shader(effect))) = show.library.get(slot.media).map(|m| (m.category, &m.source)) else { continue };
        // A live input moves wherever it is put, as in `media_piece`.
        if category == Category::Live {
            return None;
        }
        recipe.piece(Piece::Effect);
        recipe.shader(effect)?;
        recipe.params(&show.media_params(slot.media));
        recipe.number(slot.amount);
    }
    recipe.piece(Piece::Correction);
    recipe.shader(&internal.correction)?;
    recipe.params(&correction_params(show, index, picture_aspect));
    recipe.piece(Piece::Shrink);
    recipe.shader(&internal.reduce)?;
    Some(recipe.finish())
}

/// The fingerprint of a library entry's preview (`passes::draw_whole`) at
/// `size` pixels, with the settings `params`; also its thumbnail's, but
/// for a video (`thumbnail_fingerprint`). `None` when it is not still, as
/// for `surface_fingerprint`: a video plays in the preview. An effect is
/// shown on the rainbow, which moves with the tempo: never still today.
pub(super) fn whole_fingerprint(media: &Media, params: &Params, size: (u32, u32), internal: &Internal, image: ImageLookup<'_>) -> Option<Fingerprint> {
    let mut recipe = Recipe::new(Piece::Whole, size);
    if media.category == Category::Effect {
        // As `passes::draw_effect_demo`: the rainbow, then the effect on it.
        let Source::Shader(effect) = &media.source else { return None };
        recipe.piece(Piece::Rainbow);
        recipe.shader(&internal.rainbow)?;
        recipe.piece(Piece::Effect);
        recipe.shader(effect)?;
        recipe.params(params);
    } else {
        let picture_aspect = media_piece(&mut recipe, internal, media, || *params, size, image)?;
        recipe.piece(Piece::Correction);
        recipe.shader(&internal.correction)?;
        recipe.params(&letterbox_params(aspect_of(size), picture_aspect));
    }
    Some(recipe.finish())
}

/// The file of a library entry that is a video, `None` for anything else.
pub(super) fn video_file(media: &Media) -> Option<&Path> {
    match &media.source {
        Source::File(path) if media.category == Category::Video => Some(path),
        _ => None,
    }
}

/// The fingerprint of a library entry's thumbnail. A video's thumbnail is
/// one picture of it, the first that comes: its fingerprint is its file's
/// path, and once drawn the video is not asked for again, so no video is
/// decoded for a thumbnail and the disk is never read for one. The file
/// replaced on disk keeps its thumbnail until the show is opened again.
/// Anything else is as its preview (`whole_fingerprint`).
pub(super) fn thumbnail_fingerprint(media: &Media, params: &Params, size: (u32, u32), internal: &Internal, image: ImageLookup<'_>) -> Option<Fingerprint> {
    let Some(path) = video_file(media) else {
        return whole_fingerprint(media, params, size, internal, image);
    };
    let mut recipe = Recipe::new(Piece::VideoPicture, size);
    path.hash(&mut recipe.0);
    Some(recipe.finish())
}

/// Seconds a thumbnail leaves alone a video that cannot be read before it
/// tries it once more (the file may have finished copying meanwhile).
pub(super) const VIDEO_RETRY_EVERY: f64 = 10.0;

/// Whether a thumbnail that still waits for its video's first picture asks
/// for the video at `now` (seconds). `failed_at`: when the video was last
/// seen unable to play (`None`: it starts, plays, or was never tried). A
/// video that failed is left alone for `VIDEO_RETRY_EVERY`, so its player
/// is retired (`Assets::retire_idle`) instead of being kept for nothing,
/// then tried once more; never in a loop. Asked again at once if the clock
/// went back.
pub(super) fn asks_video(failed_at: Option<f64>, now: f64) -> bool {
    failed_at.is_none_or(|at| now < at || now - at >= VIDEO_RETRY_EVERY)
}

/// Whether the picture already computed can be shown as it is: the one
/// wanted this frame is still (`wanted` has a fingerprint) and is the very
/// one kept (`kept`, see `kept_after_draw`).
pub(super) fn keeps(wanted: Option<Fingerprint>, kept: Option<Fingerprint>) -> bool {
    wanted.is_some() && wanted == kept
}

/// What to remember of the picture just drawn, for `keeps` at the next
/// frames: its fingerprint when it is still, but only if every one of its
/// passes ran (`complete`: the frame had room for them, `Programs::ran_out`)
/// and, for a surface, a read-back copy of it was started (`sampled`: the
/// ring can be full), so the colours of pixel mapping end up being its own.
/// Otherwise nothing: it is drawn again at the next frame.
pub(super) fn kept_after_draw(wanted: Option<Fingerprint>, complete: bool, sampled: bool) -> Option<Fingerprint> {
    wanted.filter(|_| complete && sampled)
}

/// Whether a read-back copy started at frame `copy` is newer than the one
/// whose colours are in use (`sampled`, 0 when none): two copies can come
/// back from the graphics card in the same frame, in any order, and the
/// older one must not win.
pub(super) const fn is_newer(copy: u64, sampled: u64) -> bool {
    copy > sampled
}

/// What `Layers::update` did with one surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Done {
    /// No picture: hidden, a mask, nothing to play, or a media that cannot
    /// be drawn.
    Nothing,
    /// Its still picture was kept as it was: no pass recorded.
    Kept,
    /// Its picture was computed: it moves, it is new, or one of its
    /// settings changed.
    Drawn,
}

/// What the last `Layers::update` did with the surfaces, for the
/// Performances window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Work {
    /// Surfaces whose picture was computed in that frame.
    pub drawn: usize,
    /// Still surfaces whose picture was kept as it was.
    pub kept: usize,
}

impl Work {
    /// Counts one surface.
    pub(super) fn note(&mut self, done: Done) {
        match done {
            Done::Nothing => {}
            Done::Kept => self.kept += 1,
            Done::Drawn => self.drawn += 1,
        }
    }
}

#[cfg(test)]
mod tests;
