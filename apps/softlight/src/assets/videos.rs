//! The video players of the show: one per playhead (`video_play::HeadId`),
//! so surfaces that play a video alike share a player and those that play
//! it otherwise have their own, plus one per library thumbnail still
//! waiting for its picture. A player plays only while something asks for
//! its pictures; one nobody asked for lately is stopped (`retire_idle`).
//! A video that cannot be read gives a short reason (`error`), shown by the
//! media inspector; its thumbnail then leaves it alone (`failed`), so its
//! player is forgotten like any other, and tries it again now and then.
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

use sl_video::{ClipInfo, Decoder, Failure, Mode, Options, Picture, Player, Playhead, Prober, Span, Status, Want};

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

/// What a player plays for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Stream {
    /// A playhead, shared by every surface that plays alike.
    Head(HeadId),
    /// A library thumbnail: the first picture of the file.
    Thumbnail(PathBuf),
}

/// A player and what it gave.
#[derive(Debug)]
struct Playing {
    player: Box<dyn Decoder>,
    path: PathBuf,
    /// When it was last asked for, in seconds.
    asked: f64,
    /// The picture it gave last.
    last: Option<Arc<Picture>>,
}

/// Every video player of the show. Owned by `Assets`.
#[derive(Debug, Default)]
pub struct Videos {
    playing: HashMap<Stream, Playing>,
    /// This frame's time, in seconds, stamped on the players asked for.
    now: f64,
    /// The graphics card takes HAP's compressed textures.
    blocks: bool,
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

impl Videos {
    /// Says whether the graphics card takes HAP's compressed textures: the
    /// players started from now on hand them over as they are.
    pub const fn set_blocks(&mut self, blocks: bool) {
        self.blocks = blocks;
    }

    fn options(&self) -> Options {
        Options { ffmpeg: crate::assets::ffmpeg().map(Path::to_path_buf), blocks: self.blocks }
    }

    /// The best picture of `stream`, a playhead of `path` where `want`
    /// says: started the first time (its picture comes a moment later).
    pub fn request(&mut self, stream: Stream, path: &Path, want: &Want) -> Option<Arc<Picture>> {
        let now = self.now;
        if !self.playing.contains_key(&stream) {
            let player = Player::open(path.to_path_buf(), self.options());
            self.playing.insert(stream.clone(), Playing { player: Box::new(player), path: path.to_path_buf(), asked: now, last: None });
        }
        let playing = self.playing.get_mut(&stream)?;
        playing.asked = now;
        if let Some(picture) = playing.player.request(want) {
            playing.last = Some(picture);
        }
        playing.last.clone()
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

    /// Notes this frame's time and stops the players nobody asked for
    /// during `IDLE_AFTER`, or three frames when frames are further apart
    /// than that (`idle_limit`), so a video that is not shown stops
    /// decoding. A video that could not start or failed is forgotten the
    /// same way, so it is tried again only when asked for after such a
    /// pause, never in a loop. Call once per frame, before asking for any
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
        self.playing.values().filter(|p| p.path == path).find_map(|p| match p.player.status() {
            Status::Failed(failure) => Some(failure),
            Status::Starting | Status::Playing => None,
        })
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
                let options = self.options();
                self.prober.get_or_insert_with(|| Prober::start(Options { blocks: false, ..options })).ask(path.clone());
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
