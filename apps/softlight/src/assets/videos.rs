//! The video players of the show: one per playhead (`video_play::HeadId`),
//! so surfaces that play a video alike share a player and those that play
//! it otherwise have their own, plus one per library thumbnail still
//! waiting for its picture. A player plays only while something asks for
//! its pictures; one nobody asked for lately is stopped (`retire_idle`).
//!
//! The videos about to start (the next scene's, and those a scene fading
//! in brings half-way) get their players ahead, waiting at their in point
//! with their first pictures decoded (`make_ready`): the new playhead that
//! starts one takes that player (`request`), so its first picture is there
//! at once instead of a moment later (an `ffmpeg` takes about a tenth of a
//! second to give its first).
//! A video that cannot be read gives a short reason (`error`), shown by the
//! media inspector; its thumbnail then leaves it alone (`failed`), so its
//! player is forgotten like any other, and tries it again now and then. A
//! playhead that still asks for it opens it again every `RETRY_EVERY`
//! seconds (a file on a drive plugged in late starts by itself), never
//! more often, and keeps saying why it failed meanwhile.
//!
//! What each file is (`ClipInfo`) is learnt in the background, for every
//! video of the library (`learn_library`, the `sl_video::Prober`), and
//! from the players themselves (a length learnt by playing to the end);
//! `learnt` hands it over for the playheads.
//!
//! All on the window's thread, inside `Layers::update` and the frame; no
//! call waits for a player (each has threads of its own).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sl_video::{ClipInfo, Decoder, Failure, Mode, Options, Picture, Player, Playhead, Prober, Span, Status, WantedDevice, Want};

use crate::media::{Category, Media, Source};
use crate::video_play::HeadId;

/// Seconds a video player keeps running once nobody asks for its pictures.
const IDLE_AFTER: f64 = 2.0;
/// A player is kept for at least this many frames without a request, when
/// frames are far apart (`idle_limit`).
const IDLE_FRAMES: f64 = 3.0;
/// Seconds between two looks at what the players learnt of their files.
const LEARN_EVERY: f64 = 0.5;
/// Largest picture a thumbnail's player gives (the preview's size).
const THUMBNAIL_LIMIT: (u32, u32) = (480, 270);
/// Seconds between two openings of a video that cannot play and is still
/// asked for: soon enough for a drive plugged in late, rare enough for a
/// broken file to cost nothing (one opening, one `ffmpeg` at most).
const RETRY_EVERY: f64 = 5.0;

/// How a player is made: `Player::open`, or a made-up one in tests.
#[derive(Debug, Clone, Copy)]
struct Opener(fn(PathBuf, Options) -> Box<dyn Decoder>);

impl Default for Opener {
    fn default() -> Self {
        Self(|path, options| Box::new(Player::open(path, options)))
    }
}

/// What a player plays for, or the camera a picture comes from: whose
/// textures a picture is sent to (`layers/video.rs`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Stream {
    /// A playhead, shared by every surface that plays alike.
    Head(HeadId),
    /// A video about to start, waiting at its in point (seconds, as
    /// `f64::to_bits`): the playhead that starts it there takes the player.
    Ready(PathBuf, u64),
    /// A library thumbnail: the first picture of the file.
    Thumbnail(PathBuf),
    /// The media grid's picture under the pointer, which moves.
    Hovered(PathBuf),
    /// A camera (`cameras.rs`): never a player of this module.
    Camera(Arc<WantedDevice>),
}

/// A player and what it gave.
#[derive(Debug)]
struct Playing {
    player: Box<dyn Decoder>,
    path: PathBuf,
    /// When it was last asked for, in seconds.
    asked: f64,
    /// When it was opened, in seconds.
    opened: f64,
    /// The picture it gave last.
    last: Option<Arc<Picture>>,
    /// Why the file did not play, as last seen: still said while a new
    /// player tries it again.
    failure: Option<Failure>,
}

impl Playing {
    fn new(player: Box<dyn Decoder>, path: PathBuf, now: f64) -> Self {
        Self { player, path, asked: now, opened: now, last: None, failure: None }
    }

    /// Notes whether the player failed, and says whether its file should be
    /// opened again: it failed (but for `ffmpeg` missing, looked for once
    /// at start) and was opened `RETRY_EVERY` seconds ago or more.
    fn try_again(&mut self, now: f64) -> bool {
        match self.player.status() {
            Status::Failed(failure) => {
                let again = failure != Failure::NoFfmpeg && !(0.0..RETRY_EVERY).contains(&(now - self.opened));
                self.failure = Some(failure);
                again
            }
            Status::Playing => {
                self.failure = None;
                false
            }
            Status::Starting => false,
        }
    }

    /// Why it gives no picture: it failed, or it failed before and is
    /// being opened again.
    fn failure(&self) -> Option<Failure> {
        match self.player.status() {
            Status::Failed(failure) => Some(failure),
            Status::Starting => self.failure.clone(),
            Status::Playing => None,
        }
    }
}

/// Every video player of the show. Owned by `Assets`.
#[derive(Debug, Default)]
pub struct Videos {
    playing: HashMap<Stream, Playing>,
    /// This frame's time, in seconds, stamped on the players asked for.
    now: f64,
    /// What the graphics card does.
    able: Able,
    /// Looks at the library's files in the background, once started.
    prober: Option<Prober>,
    /// Files asked of the prober.
    probed: HashSet<PathBuf>,
    /// Library entries looked at for files to probe.
    library_seen: usize,
    /// Lengths already handed over, by file, as last learnt from a player.
    reported: HashMap<PathBuf, (Option<u64>, Option<f64>)>,
    /// When the players were last looked at for what they learnt.
    learnt_at: f64,
    opener: Opener,
}

/// How long a player nobody asks for is kept, in seconds, when the last
/// two calls of `retire_idle` were `interval` seconds apart: `IDLE_AFTER`,
/// or `IDLE_FRAMES` frames when that is longer. With frames more than
/// `IDLE_AFTER` apart (the processor drawing alone on a very slow
/// computer), a video that every frame asks for would otherwise be stopped
/// and started again at each of them, and never show a picture. An
/// interval that is no length of time (the first call, another show's
/// clock) gives `IDLE_AFTER`.
fn idle_limit(interval: f64) -> f64 {
    if interval.is_finite() { (interval * IDLE_FRAMES).max(IDLE_AFTER) } else { IDLE_AFTER }
}

/// How players open their files: with the `ffmpeg` found at start, and
/// HAP's compressed textures handed over as they are when `blocks`.
/// A picture that moves under the pointer keeps to one core, and only the
/// show's own playheads may use the graphics card's decoder: a preview must
/// never take either from what is being shown.
fn options(able: Able, stream: &Stream) -> Options {
    Options {
        ffmpeg: crate::assets::ffmpeg().map(Path::to_path_buf),
        blocks: able.blocks,
        one_core: matches!(stream, Stream::Hovered(_)),
        card: !able.processor_only && matches!(stream, Stream::Head(_) | Stream::Ready(..)),
    }
}

/// The player made ready for a playhead of `path` that starts at the in
/// point of `want`.
fn ready_at(path: &Path, want: &Want) -> Stream {
    Stream::Ready(path.to_path_buf(), Playhead::start(want.span).time.to_bits())
}

/// What the graphics card does for videos.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Able {
    /// It takes HAP's compressed textures.
    blocks: bool,
    /// The user keeps it from decoding heavy videos (Performances window).
    processor_only: bool,
}

impl Videos {
    /// Says whether the graphics card takes HAP's compressed textures: the
    /// players started from now on hand them over as they are.
    pub const fn set_blocks(&mut self, blocks: bool) {
        self.able.blocks = blocks;
    }

    /// Says whether the graphics card may decode heavy videos. A change
    /// opens the show's videos again, each keeping its last picture until
    /// the next one comes.
    pub fn set_card(&mut self, card: bool) {
        if self.able.processor_only != card {
            return;
        }
        self.able.processor_only = !card;
        for (stream, playing) in &mut self.playing {
            if matches!(stream, Stream::Head(_) | Stream::Ready(..)) {
                playing.player = (self.opener.0)(playing.path.clone(), options(self.able, stream));
                playing.opened = self.now;
            }
        }
    }

    /// The best picture of `stream`, a playhead of `path` where `want`
    /// says: started the first time (its picture comes a moment later,
    /// unless a player was made ready at its in point: it takes that one),
    /// and opened again now and then while it cannot play (`try_again`).
    pub fn request(&mut self, stream: Stream, path: &Path, want: &Want) -> Option<Arc<Picture>> {
        let (now, able) = (self.now, self.able);
        match self.playing.get_mut(&stream) {
            None => {
                let ready = matches!(stream, Stream::Head(_)).then(|| self.playing.remove(&ready_at(path, want))).flatten();
                let playing = ready.unwrap_or_else(|| Playing::new((self.opener.0)(path.to_path_buf(), options(able, &stream)), path.to_path_buf(), now));
                self.playing.insert(stream.clone(), playing);
            }
            Some(playing) => {
                if playing.try_again(now) {
                    // The new player says nothing yet: the old reason stays.
                    playing.player = (self.opener.0)(playing.path.clone(), options(able, &stream));
                    playing.opened = now;
                }
            }
        }
        let playing = self.playing.get_mut(&stream)?;
        playing.asked = now;
        if let Some(picture) = playing.player.request(want) {
            playing.last = Some(picture);
        }
        playing.last.clone()
    }

    /// Makes a player of `path` ready where `want` starts, its in point, for
    /// a playhead that starts there soon (`Show::videos_to_ready`): opened
    /// the first time, then kept, its first pictures decoded, as long as it
    /// is asked for at every frame.
    pub fn make_ready(&mut self, path: &Path, want: &Want) {
        self.request(ready_at(path, want), path, want);
    }

    /// A picture of `path` for its thumbnail: one a player already gave,
    /// else the file's first, from a player of its own.
    pub fn thumbnail(&mut self, path: &Path) -> Option<Arc<Picture>> {
        let given = self.playing.values().filter(|p| p.path == path).find_map(|p| p.last.clone());
        if given.is_some() {
            return given;
        }
        let first = Want { head: Playhead::default(), span: Span::OPEN, mode: Mode::Loop, rate: 0.0, limit: THUMBNAIL_LIMIT };
        self.request(Stream::Thumbnail(path.to_path_buf()), path, &first)
    }

    /// A picture of `path` played in a loop since `seconds`, small and on
    /// its own player, whatever the show does with the same video: the
    /// media grid's, under the pointer. The one before is stopped at once.
    pub fn hovered(&mut self, path: &Path, seconds: f64) -> Option<Arc<Picture>> {
        self.only_hovered(Some(path));
        let stream = Stream::Hovered(path.to_path_buf());
        let length = self.playing.get(&stream).and_then(|p| p.player.clip()).and_then(|clip| clip.duration);
        let span = Span::of(length, 0.0, 1.0);
        let head = Playhead::start(span).advance(seconds, span, Mode::Loop);
        self.request(stream, path, &Want { head, span, mode: Mode::Loop, rate: 1.0, limit: THUMBNAIL_LIMIT })
    }

    /// Stops the players of pictures under the pointer, but that of `path`.
    pub fn only_hovered(&mut self, path: Option<&Path>) {
        self.playing.retain(|stream, _| !matches!(stream, Stream::Hovered(p) if Some(p.as_path()) != path));
    }

    /// The thumbnail of `path` has its picture: the player started for it
    /// alone, if any, is stopped at once, to leave room for the next ones.
    pub fn thumbnail_taken(&mut self, path: &Path) {
        self.playing.remove(&Stream::Thumbnail(path.to_path_buf()));
    }

    /// Notes this frame's time and stops the players nobody asked for
    /// during `IDLE_AFTER`, or three frames when frames are further apart
    /// than that (`idle_limit`), so a video that is not shown stops
    /// decoding. A video that could not start or failed is forgotten the
    /// same way, so it is tried again only when asked for after such a
    /// pause, or every `RETRY_EVERY` seconds while asked for, never in a
    /// loop. Call once per frame, before asking for any
    /// picture.
    pub fn retire_idle(&mut self, now: f64) {
        let limit = idle_limit(now - self.now);
        self.now = now;
        self.playing.retain(|_, playing| now - playing.asked < limit);
    }

    /// Players kept now (each one decoding, or failed and waiting to be
    /// forgotten), for the Performances window.
    #[must_use]
    pub fn players(&self) -> usize {
        self.playing.len()
    }

    /// Why the video at `path`, asked for lately, cannot play, in a few
    /// French words (`None` while it starts or plays, and when `ffmpeg` is
    /// missing, which the inspector says apart).
    #[must_use]
    pub fn error(&self, path: &Path) -> Option<String> {
        match self.failure(path)? {
            Failure::Because(reason) => Some(reason),
            Failure::NoFfmpeg => None,
        }
    }

    /// Whether the video at `path`, asked for lately, will give no picture:
    /// it could not start (no `ffmpeg` either), or stopped on an error.
    #[must_use]
    pub fn failed(&self, path: &Path) -> bool {
        self.failure(path).is_some()
    }

    fn failure(&self, path: &Path) -> Option<Failure> {
        self.playing.values().filter(|p| p.path == path).find_map(Playing::failure)
    }

    /// Asks for every video file of the library not asked for yet to be
    /// looked at in the background. Cheap when the library did not grow.
    pub fn learn_library(&mut self, library: &[Media]) {
        if library.len() == self.library_seen {
            return;
        }
        self.library_seen = library.len();
        for media in library {
            let Source::File(path) = &media.source else { continue };
            if media.category == Category::Video && self.probed.insert(path.clone()) {
                self.prober.get_or_insert_with(|| Prober::start(Options { ffmpeg: crate::assets::ffmpeg().map(Path::to_path_buf), ..Options::default() })).ask(path.clone());
            }
        }
    }

    /// What was learnt of files since the last call: found in the
    /// background, or by a player (a length learnt by playing to the end).
    pub fn learnt(&mut self) -> Vec<(PathBuf, ClipInfo)> {
        let mut found = Vec::new();
        if let Some(prober) = &self.prober {
            while let Some((path, clip)) = prober.take() {
                if let Ok(clip) = clip {
                    found.push((path, clip));
                }
            }
        }
        if self.now - self.learnt_at >= LEARN_EVERY || self.now < self.learnt_at {
            self.learnt_at = self.now;
            for playing in self.playing.values() {
                let Some(clip) = playing.player.clip() else { continue };
                let length = (clip.frames, clip.duration);
                if self.reported.get(&playing.path) != Some(&length) {
                    self.reported.insert(playing.path.clone(), length);
                    found.push((playing.path.clone(), clip));
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests;
