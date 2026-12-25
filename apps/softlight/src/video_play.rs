//! The playheads of the show's videos. Each surface that plays a video has
//! one, shared by every surface that plays the same video with the same
//! playback settings: they stay on the same instant. A surface with other
//! settings has its own. The inspector's preview of a video counts as one
//! more viewer.
//!
//! What moves a playhead, besides time: a launched scene or cue that brings
//! a video starts it at its in point, unless the media says « Reprendre où
//! elle en était »; a video put on a surface by hand joins the surfaces
//! that already play it, else starts; what a cue covered goes on where it
//! was once the cue ends. Nothing here is saved.
//!
//! `VideoPlay::tick` runs at every tick of the show (`Show::update`, by way
//! of `model/video.rs`), on the window's thread or the playback thread, so
//! videos go on while the window is hidden. The window's thread then reads
//! what to show (`showing`), and brings what is learnt of the files
//! (`note_clip`). It also says what a launched scene still brings
//! (`awaited`) and where a scene would start a video (`starting`): the
//! players of the videos about to start are made ready ahead
//! (`assets/videos.rs`).
//! A new playhead takes the one made ready for its in point; nothing here
//! changes for it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use sl_video::{ClipInfo, Mode, Playhead, Span, Want, can_ping_pong};

use crate::video_settings::{Playback, VideoSettings};

/// Who looks at a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Viewer {
    /// A surface, by index into `Show::surfaces`.
    Surface(usize),
    /// The inspector's preview of the media in focus.
    Preview,
    /// The plan, for a media tried on a surface (`media_trial`), by index.
    Trial(usize),
}

/// A playhead's number, for as long as it lives: what its decoder is kept
/// by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeadId(u64);

impl HeadId {
    /// The number itself: whose sound it is, for the speaker.
    #[must_use]
    pub const fn number(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
impl HeadId {
    /// A playhead's number, for tests made without playheads.
    pub const FIRST: Self = Self(1);
}

/// A video somebody looks at during a tick.
#[derive(Debug, Clone, Copy)]
pub struct Asked<'a> {
    /// Who.
    pub viewer: Viewer,
    /// The library entry.
    pub media: usize,
    /// Its file.
    pub path: &'a Path,
    /// How it plays there.
    pub settings: VideoSettings,
}

/// What a viewer shows now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Showing<'a> {
    /// The playhead.
    pub head: HeadId,
    /// The file.
    pub path: &'a Path,
    /// Where it is, for the decoder.
    pub want: Want,
    /// The video is over and leaves black.
    pub black: bool,
    /// It stands still (`VideoPlay::hold`).
    pub still: bool,
}

/// The show's time at a tick.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    /// Seconds (`Show::now`).
    pub now: f64,
    /// Beats (`Show::beat_clock`).
    pub beat: f64,
    /// Beats per minute.
    pub bpm: f64,
    /// Largest picture computed (`Show::render_quality`), in pixels.
    pub limit: (u32, u32),
}

/// One playhead.
#[derive(Debug, Clone)]
struct Head {
    id: HeadId,
    path: PathBuf,
    playback: Playback,
    at: Playhead,
}

/// A viewer and the playhead it follows.
#[derive(Debug, Clone, Copy)]
struct Seat {
    viewer: Viewer,
    media: usize,
    head: HeadId,
    black_end: bool,
}

/// Where a viewer's playhead comes from, the weakest first: of several
/// viewers that must share one, the strongest decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    /// A video that starts: no reason to be elsewhere than its in point.
    New,
    /// It goes back to where it was.
    Back,
    /// It was already playing here.
    Going,
    /// A scene or a cue starts it.
    Fresh,
}

/// Viewers that share a playhead, being put together during a tick.
#[derive(Debug)]
struct Group<'a> {
    path: &'a Path,
    playback: Playback,
    at: Playhead,
    rank: Rank,
    /// The playhead it goes on from.
    origin: Option<HeadId>,
    viewers: Vec<Asked<'a>>,
}

/// A video a launched scene, a cue or a big timeline brings to a surface.
#[derive(Debug, Clone, Copy)]
struct Brought {
    media: usize,
    /// A big timeline says how long ago it began, in seconds and in beats:
    /// it is put there, whatever the media's own choice.
    since: Option<(f64, f64)>,
}

/// Every playhead of the show. Owned by `Show` (`videos`), never saved.
#[derive(Debug, Default)]
pub struct VideoPlay {
    heads: Vec<Head>,
    seats: Vec<Seat>,
    next_id: u64,
    /// What is known of the files.
    clips: HashMap<PathBuf, ClipInfo>,
    /// Videos a launched scene or cue brings, not seen yet, by viewer.
    brought: BTreeMap<Viewer, Brought>,
    /// The viewers whose video stands still.
    held: BTreeSet<Viewer>,
    /// A cue ended since the last tick: what it covered comes back.
    returned: bool,
    /// Where a viewer left a video.
    left: HashMap<(Viewer, PathBuf), Playhead>,
    /// Where a video was left last, whoever looked at it.
    left_last: HashMap<PathBuf, Playhead>,
    /// The last tick.
    last: Option<Moment>,
}

impl VideoPlay {
    /// A scene was launched that plays these videos (surface, library
    /// entry): what an earlier one brought and was not seen is forgotten.
    pub fn scene_launched(&mut self, videos: impl IntoIterator<Item = (usize, usize)>) {
        self.brought.clear();
        self.cue_started(videos);
    }

    /// A cue was started that plays these videos (surface, library entry).
    pub fn cue_started(&mut self, videos: impl IntoIterator<Item = (usize, usize)>) {
        self.brought.extend(videos.into_iter().map(|(surface, media)| (Viewer::Surface(surface), Brought { media, since: None })));
    }

    /// A big timeline brings `media` to a viewer, as if it had begun
    /// `since` ago (seconds, beats).
    pub fn place(&mut self, viewer: Viewer, media: usize, since: (f64, f64)) {
        self.brought.insert(viewer, Brought { media, since: Some(since) });
    }

    /// The videos of `viewers` stand still, and only those (a big timeline
    /// is paused).
    pub fn hold(&mut self, viewers: BTreeSet<Viewer>) {
        self.held = viewers;
    }

    /// A cue ended: the videos it covered come back where they were.
    pub fn cue_ended(&mut self) {
        self.returned = true;
    }

    /// Puts a viewer's video back to its in point (and every surface that
    /// shares its playhead), by hand.
    pub fn restart(&mut self, viewer: Viewer) {
        let Some(seat) = self.seats.iter().find(|s| s.viewer == viewer) else { return };
        let Some(head) = self.heads.iter_mut().find(|h| h.id == seat.head) else { return };
        head.at = Playhead::start(span_of(self.clips.get(&head.path), &head.playback));
    }

    /// The beat clock was moved by `shift` beats without time going by (a
    /// tap put it on the bar line): the videos held to the tempo go on
    /// from where they are, neither jumping ahead nor waiting for the
    /// clock to come back.
    pub fn shift_beats(&mut self, shift: f64) {
        if let Some(last) = &mut self.last {
            last.beat += shift;
        }
    }

    /// Two surfaces exchanged their layers: their playheads go with them.
    pub fn swap_surfaces(&mut self, a: usize, b: usize) {
        let swapped = |viewer: Viewer| match viewer {
            Viewer::Surface(i) if i == a => Viewer::Surface(b),
            Viewer::Surface(i) if i == b => Viewer::Surface(a),
            Viewer::Trial(i) if i == a => Viewer::Trial(b),
            Viewer::Trial(i) if i == b => Viewer::Trial(a),
            other => other,
        };
        for seat in &mut self.seats {
            seat.viewer = swapped(seat.viewer);
        }
        self.brought = std::mem::take(&mut self.brought).into_iter().map(|(v, m)| (swapped(v), m)).collect();
        self.left = std::mem::take(&mut self.left).into_iter().map(|((v, path), at)| ((swapped(v), path), at)).collect();
    }

    /// Surfaces changed places behind the playheads' back (a step undone
    /// or redone put layers back): each playhead goes with its surface, at
    /// the same instant; those of surfaces no longer there are let go.
    pub fn renumber_surfaces(&mut self, place: impl Fn(usize) -> Option<usize>) {
        let moved = |viewer: Viewer| match viewer {
            Viewer::Surface(i) => place(i).map(Viewer::Surface),
            Viewer::Preview => Some(Viewer::Preview),
            Viewer::Trial(i) => place(i).map(Viewer::Trial),
        };
        self.seats = std::mem::take(&mut self.seats).into_iter().filter_map(|seat| Some(Seat { viewer: moved(seat.viewer)?, ..seat })).collect();
        self.brought = std::mem::take(&mut self.brought).into_iter().filter_map(|(v, m)| Some((moved(v)?, m))).collect();
        self.left = std::mem::take(&mut self.left).into_iter().filter_map(|((v, path), at)| Some(((moved(v)?, path), at))).collect();
    }

    /// Notes what a file is.
    pub fn note_clip(&mut self, path: &Path, clip: ClipInfo) {
        match self.clips.get_mut(path) {
            Some(known) => *known = clip,
            None => {
                self.clips.insert(path.to_path_buf(), clip);
            }
        }
    }

    /// What a file is, when known.
    #[must_use]
    pub fn clip(&self, path: &Path) -> Option<&ClipInfo> {
        self.clips.get(path)
    }

    /// What a viewer shows now.
    #[must_use]
    pub fn showing(&self, viewer: Viewer) -> Option<Showing<'_>> {
        let moment = self.last?;
        let seat = self.seats.iter().find(|s| s.viewer == viewer)?;
        let head = self.heads.iter().find(|h| h.id == seat.head)?;
        let clip = self.clips.get(&head.path);
        let span = span_of(clip, &head.playback);
        let mode = mode_of(clip, &head.playback, span, moment.limit);
        Some(Showing {
            head: head.id,
            path: &head.path,
            want: Want { head: head.at, span, mode, rate: head.playback.pace.rate(span, mode, moment.bpm), limit: moment.limit },
            black: seat.black_end && head.at.ended(span, mode),
            still: self.held.contains(&viewer),
        })
    }

    /// The videos a launched scene or cue brings to surfaces that are not
    /// there yet (a fade puts them on half-way), but for those a big
    /// timeline places: (surface, library entry).
    pub fn awaited(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.brought.iter().filter_map(|(viewer, brought)| match viewer {
            Viewer::Surface(surface) if brought.since.is_none() => Some((*surface, brought.media)),
            _ => None,
        })
    }

    /// Where a scene that brings `media` (its file `path`, played with
    /// `settings`) to `viewer` now would start it, when that is on a new
    /// playhead at its in point: what a player made ready for it ahead
    /// wants (`assets::Videos::make_ready`). `None` when it would go on, or
    /// start again, on a playhead there already (the viewer's own, or that
    /// of another viewer playing it alike), or go back to where it was left
    /// (« Reprendre où elle en était »).
    #[must_use]
    pub fn starting(&self, viewer: Viewer, media: usize, path: &Path, settings: &VideoSettings) -> Option<Want> {
        let moment = self.last?;
        let head_of = |seat: &Seat| self.heads.iter().find(|h| h.id == seat.head);
        let own = self.seats.iter().any(|s| s.viewer == viewer && s.media == media && head_of(s).is_some_and(|h| h.path == path));
        let alike = self.heads.iter().any(|h| h.path == path && h.playback == settings.playback);
        if own || alike {
            return None;
        }
        let clip = self.clips.get(path);
        let span = span_of(clip, &settings.playback);
        let mode = mode_of(clip, &settings.playback, span, moment.limit);
        let left = self.left.get(&(viewer, path.to_path_buf())).or_else(|| self.left_last.get(path));
        if settings.resume && left.is_some_and(|at| !at.ended(span, settings.playback.mode)) {
            return None;
        }
        Some(Want { head: Playhead::start(span), span, mode, rate: settings.playback.pace.rate(span, mode, moment.bpm), limit: moment.limit })
    }

    /// Whether a ping-pong asked of `path` cannot be played (the way back
    /// through `ffmpeg` needs too much memory): it is looped instead.
    #[must_use]
    pub fn loops_instead(&self, path: &Path, playback: &Playback) -> bool {
        let (Some(clip), Some(moment)) = (self.clips.get(path), self.last) else { return false };
        playback.mode == Mode::PingPong && !can_ping_pong(clip, span_of(Some(clip), playback), moment.limit)
    }

    /// One tick: every playhead moves on by the time gone by, then the
    /// viewers are seated again for what they look at now. A playhead that
    /// starts in this tick is exactly at its in point.
    pub fn tick(&mut self, moment: Moment, asked: &[Asked<'_>]) {
        let (seconds, beats) = self.last.map_or((0.0, 0.0), |last| ((moment.now - last.now).max(0.0), (moment.beat - last.beat).max(0.0)));
        self.last = Some(moment);
        let still: BTreeSet<HeadId> = self.seats.iter().filter(|s| self.held.contains(&s.viewer)).map(|s| s.head).collect();
        for head in self.heads.iter_mut().filter(|h| !still.contains(&h.id)) {
            let clip = self.clips.get(&head.path);
            let span = span_of(clip, &head.playback);
            let mode = mode_of(clip, &head.playback, span, moment.limit);
            head.at = head.at.advance(head.playback.pace.step(span, mode, seconds, beats), span, mode);
        }
        self.remember_left(asked);
        let groups = self.grouped(asked);
        self.seat(groups);
        self.returned = false;
        for a in asked {
            if self.brought.get(&a.viewer).is_some_and(|b| b.media == a.media) {
                self.brought.remove(&a.viewer);
            }
        }
    }

    /// Notes where the videos nobody looks at any more were.
    fn remember_left(&mut self, asked: &[Asked<'_>]) {
        for seat in &self.seats {
            let stays = asked.iter().any(|a| a.viewer == seat.viewer && a.media == seat.media);
            if let Some(head) = self.heads.iter().find(|h| h.id == seat.head).filter(|_| !stays) {
                self.left.insert((seat.viewer, head.path.clone()), head.at);
                self.left_last.insert(head.path.clone(), head.at);
            }
        }
    }

    /// The viewers put together by video and playback settings, each group
    /// with the playhead its strongest viewer gives.
    fn grouped<'a>(&self, asked: &[Asked<'a>]) -> Vec<Group<'a>> {
        let mut groups: Vec<Group<'a>> = Vec::new();
        for a in asked {
            let (rank, at, origin) = self.coming(a);
            match groups.iter_mut().find(|g| g.path == a.path && g.playback == a.settings.playback) {
                Some(group) => {
                    // Of two that were already playing, the older one.
                    let older = rank == group.rank && rank == Rank::Going && origin < group.origin;
                    if rank > group.rank || older {
                        (group.rank, group.at) = (rank, at);
                    }
                    group.origin = match (group.origin, origin) {
                        (Some(one), Some(other)) => Some(one.min(other)),
                        (one, other) => one.or(other),
                    };
                    group.viewers.push(*a);
                }
                None => groups.push(Group { path: a.path, playback: a.settings.playback, at, rank, origin, viewers: vec![*a] }),
            }
        }
        groups
    }

    /// Where a viewer's video is, and why: the playhead it had, if any.
    fn coming(&self, a: &Asked<'_>) -> (Rank, Playhead, Option<HeadId>) {
        let clip = self.clips.get(a.path);
        let span = span_of(clip, &a.settings.playback);
        let start = Playhead::start(span);
        let bringing = self.brought.get(&a.viewer).filter(|b| b.media == a.media);
        let brought = bringing.is_some();
        let unfinished = |at: &Playhead| !at.ended(span, a.settings.playback.mode);
        let here = self.seats.iter().find(|s| s.viewer == a.viewer && s.media == a.media);
        let here = here.and_then(|seat| self.heads.iter().find(|h| h.id == seat.head && h.path == a.path));
        if let Some((seconds, beats)) = bringing.and_then(|b| b.since) {
            let playback = &a.settings.playback;
            let mode = mode_of(clip, playback, span, self.last.map_or((0, 0), |m| m.limit));
            return (Rank::Fresh, start.advance(playback.pace.step(span, mode, seconds, beats), span, mode), here.map(|h| h.id));
        }
        if let Some(head) = here {
            // A video that finished has nowhere to go on from.
            let goes_on = !brought || (a.settings.resume && unfinished(&head.at));
            // A trial goes on, but never decides where the public's is.
            let going = if matches!(a.viewer, Viewer::Trial(_)) { Rank::New } else { Rank::Going };
            return if goes_on { (going, head.at, Some(head.id)) } else { (Rank::Fresh, start, Some(head.id)) };
        }
        if brought && !a.settings.resume {
            return (Rank::Fresh, start, None);
        }
        let goes_back = a.settings.resume || self.returned;
        let left = self.left.get(&(a.viewer, a.path.to_path_buf())).or_else(|| self.left_last.get(a.path));
        match left.filter(|at| goes_back && unfinished(at)) {
            Some(at) => (Rank::Back, *at, None),
            None => (Rank::New, start, None),
        }
    }

    /// Gives each group its playhead: the one it goes on from keeps its
    /// number (and so its decoder), and stays with the group whose
    /// settings did not change when a group splits.
    fn seat(&mut self, groups: Vec<Group<'_>>) {
        let unchanged = |group: &Group<'_>, heads: &[Head]| group.origin.filter(|id| heads.iter().any(|h| h.id == *id && h.playback == group.playback));
        let mut numbers: Vec<Option<HeadId>> = vec![None; groups.len()];
        for (number, group) in numbers.iter_mut().zip(&groups) {
            *number = unchanged(group, &self.heads);
        }
        for (i, group) in groups.iter().enumerate() {
            let free = group.origin.filter(|id| !numbers.contains(&Some(*id)));
            if let Some(number) = numbers.get_mut(i).filter(|n| n.is_none()) {
                *number = free;
            }
        }
        let mut heads = Vec::with_capacity(groups.len());
        let mut seats = Vec::new();
        for (group, number) in groups.into_iter().zip(numbers) {
            let id = number.unwrap_or_else(|| {
                self.next_id += 1;
                HeadId(self.next_id)
            });
            seats.extend(group.viewers.iter().map(|a| Seat { viewer: a.viewer, media: a.media, head: id, black_end: a.settings.black_end }));
            let known = self.heads.iter_mut().find(|h| h.id == id).map(|h| std::mem::take(&mut h.path));
            let path = known.unwrap_or_else(|| group.path.to_path_buf());
            heads.push(Head { id, path, playback: group.playback, at: group.at });
        }
        (self.heads, self.seats) = (heads, seats);
    }
}

/// The part of a video that plays.
fn span_of(clip: Option<&ClipInfo>, playback: &Playback) -> Span {
    Span::of(clip.and_then(|c| c.duration), playback.from, playback.to)
}

/// How it plays: a ping-pong that cannot be played is looped.
fn mode_of(clip: Option<&ClipInfo>, playback: &Playback, span: Span, limit: (u32, u32)) -> Mode {
    let possible = playback.mode != Mode::PingPong || clip.is_none_or(|clip| can_ping_pong(clip, span, limit));
    if possible { playback.mode } else { Mode::Loop }
}

#[cfg(test)]
mod tests;
