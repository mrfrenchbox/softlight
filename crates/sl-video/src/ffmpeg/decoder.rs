//! Any video that is not HAP, through the `ffmpeg` program. The video is
//! taken as a list of pictures at a constant rate; `plan` says which runs
//! of them are being decoded, one process each, and `segment` runs them.
//!
//! One control thread per video being played starts and ends the
//! processes, which can take a moment. `request`, on the window's thread,
//! only takes the picture that is due from a run. The thread ends, and its
//! processes with it, when the decoder is dropped (which does not wait).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::clip::ClipInfo;
use crate::decoder::{Decoder, Failure, Options, Status, Want};
use crate::ffmpeg::args::{Form, fitted};
use crate::ffmpeg::pipe::Wire;
use crate::ffmpeg::plan::{self, Need, Plan, Run, Seen};
use crate::ffmpeg::probe::{self, Described};
use crate::ffmpeg::segment::{Ending, Order, Segment};
use crate::picture::{Picture, Pool};

/// How long the control thread waits for another request before looking
/// again.
const LOOK_AGAIN: Duration = Duration::from_millis(40);
/// How long a video whose process failed is left alone before another is
/// started (its last picture stays).
const RETRY_AFTER: Duration = Duration::from_secs(2);
/// Room left for rounding when an instant is turned into a picture.
const ROUNDING: f64 = 1e-4;
/// How near the end said by the file a run that gives nothing is taken to
/// be past the real end, in seconds.
const NEAR_END: f64 = 1.0;
/// Pictures with more pixels than this are worth the graphics card (Full
/// HD, whose height is stored as 1088 by some files). Smaller ones cost
/// the processor little, and start faster without the card.
const HEAVY_PIXELS: u64 = 1920 * 1088;

#[derive(Debug)]
struct State {
    want: Option<Want>,
    /// Largest picture the runs going on were asked for.
    limit: (u32, u32),
    segments: Vec<Segment>,
    /// The picture given last, and its number.
    shown: Option<(u64, Arc<Picture>)>,
    clip: ClipInfo,
    /// The next runs ask the graphics card to decode. Goes off for good at
    /// the first run that fails with it.
    on_card: bool,
    /// No process is started before this moment.
    hold_until: Option<Instant>,
    failed: Option<String>,
    stop: bool,
}

#[derive(Debug)]
struct Core {
    path: PathBuf,
    program: PathBuf,
    /// `Options::one_core`.
    one_core: bool,
    described: Described,
    pool: Arc<Pool>,
    state: Mutex<State>,
    /// Another request came, or the decoder is dropped.
    asked: Condvar,
}

impl Core {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Bytes of a picture inside `limit`.
    fn picture_bytes(&self, limit: (u32, u32)) -> usize {
        let size = fitted(self.described.clip.size, limit);
        let bytes = self.described.wire.picture_bytes(size);
        bytes.unwrap_or(usize::MAX)
    }
}

/// A video being played through `ffmpeg`.
#[derive(Debug)]
pub struct FfmpegDecoder {
    core: Arc<Core>,
}

impl FfmpegDecoder {
    /// Asks `ffmpeg` (`program`) what `path` is, and starts the control
    /// thread. Waits for the description.
    pub(crate) fn open(path: &Path, program: &Path, options: &Options) -> Result<Self, Failure> {
        let described = probe::describe(path, program)?;
        let on_card = options.card && worth_the_card(&described);
        let core = Arc::new(Core {
            path: path.to_path_buf(),
            program: program.to_path_buf(),
            one_core: options.one_core,
            pool: Arc::default(),
            state: Mutex::new(State {
                want: None,
                limit: (0, 0),
                segments: Vec::new(),
                shown: None,
                clip: described.clip.clone(),
                on_card,
                hold_until: None,
                failed: None,
                stop: false,
            }),
            described,
            asked: Condvar::new(),
        });
        let control = Arc::clone(&core);
        std::thread::Builder::new()
            .name("softlight vidéo ffmpeg".to_owned())
            .spawn(move || control_runs(&control))
            .map_err(|e| Failure::Because(format!("lecture impossible à démarrer ({e})")))?;
        Ok(Self { core })
    }
}

impl Drop for FfmpegDecoder {
    fn drop(&mut self) {
        self.core.lock().stop = true;
        self.core.asked.notify_one();
    }
}

impl Decoder for FfmpegDecoder {
    fn request(&mut self, want: &Want) -> Option<Arc<Picture>> {
        let bytes = self.core.picture_bytes(want.limit);
        let mut state = self.core.lock();
        state.want = Some(*want);
        let need = state.need(want, bytes);
        let seen: Vec<Seen> = state.segments.iter().map(Segment::seen).collect();
        let source = plan::primary(&need, &seen);
        let due = state
            .segments
            .iter()
            .find(|s| Some(s.id()) == source)
            .and_then(|s| s.take(need.target));
        if let Some(due) = due {
            state.shown = Some(due);
        }
        let shown = state.shown.as_ref().map(|(_, picture)| Arc::clone(picture));
        drop(state);
        self.core.asked.notify_one();
        shown
    }

    fn status(&self) -> Status {
        let state = self.core.lock();
        match &state.failed {
            Some(reason) => Status::Failed(Failure::Because(reason.clone())),
            None if state.shown.is_some() => Status::Playing,
            None => Status::Starting,
        }
    }

    fn clip(&self) -> Option<ClipInfo> {
        Some(self.core.lock().clip.clone())
    }
}

/// Whether the graphics card is asked to decode a video: heavy pictures,
/// and none that is see-through (no card decodes those).
fn worth_the_card(described: &Described) -> bool {
    let (w, h) = described.clip.size;
    described.wire == Wire::Yuv && u64::from(w) * u64::from(h) > HEAVY_PIXELS
}

/// The pictures of a part: its first, and the one after its last. `total`:
/// how many the video has, when known.
fn range(want: &Want, rate: f64, total: Option<u64>) -> (u64, u64) {
    let total = total.filter(|t| *t > 0).unwrap_or(u64::MAX);
    // Seconds × rate, both bounded: a whole number far below 2^53, or
    // infinite when the length is not known (the cast saturates).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (from, to) = (
        (want.span.start() * rate + ROUNDING).floor() as u64,
        (want.span.end() * rate - ROUNDING).ceil() as u64,
    );
    // At least one picture, and one the video has.
    let to = to.max(from.saturating_add(1)).min(total);
    (from.min(to.saturating_sub(1)), to)
}

/// The picture on screen at `time` seconds, within a part.
fn picture_at(time: f64, rate: f64, (from, to): (u64, u64)) -> u64 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // saturates, then clamped
    let picture = (time * rate + ROUNDING).floor() as u64;
    picture.clamp(from, to.saturating_sub(1).max(from))
}

impl State {
    /// `want` in pictures of `bytes` bytes.
    fn need(&self, want: &Want, bytes: usize) -> Need {
        let rate = self.clip.rate.value();
        let range = range(want, rate, self.clip.frames);
        Need {
            target: picture_at(want.time(), rate, range),
            backwards: want.head.backwards,
            still: want.is_still(),
            per_second: want.rate * rate,
            range,
            total: self.clip.frames,
            mode: want.mode,
            picture_bytes: bytes,
            rate,
            shown: self.shown.as_ref().map(|(number, _)| *number),
        }
    }

    /// Every run that ended, and how.
    fn endings(&self) -> Vec<(Seen, Ending)> {
        self.segments.iter().filter_map(|s| s.ending().map(|ending| (s.seen(), ending))).collect()
    }

    /// Whether a run the graphics card decodes failed: from then on the
    /// processor decodes this video. What is really wrong with the file, if
    /// anything, is then said by a run without the card.
    fn leaves_the_card(&mut self) -> bool {
        let (total, rate) = (self.clip.frames, self.clip.rate.value());
        if self.on_card && self.endings().iter().any(|(seen, ending)| card_failed(seen, ending, total, rate)) {
            self.on_card = false;
            return true;
        }
        false
    }

    /// Looks at the runs that ended: what they say of the video's end, and
    /// those that failed.
    fn learn(&mut self) {
        for (seen, ending) in self.endings() {
            match verdict(&seen, &ending, self.clip.frames, self.clip.rate.value()) {
                Verdict::Fine => {}
                Verdict::EndsAt(total) => self.ends_at(total),
                Verdict::Failed(reason) => {
                    self.segments.retain(|s| s.id() != seen.id);
                    self.hold_until = Some(Instant::now() + RETRY_AFTER);
                    if self.shown.is_none() {
                        self.failed = Some(reason);
                    }
                }
            }
        }
    }

    /// The video has `total` pictures, whatever its file said.
    fn ends_at(&mut self, total: u64) {
        if self.clip.frames != Some(total) {
            self.clip.frames = Some(total);
            self.clip.duration = Some(total as f64 / self.clip.rate.value());
        }
    }

    /// What to do now: the plan, and the runs it ends, taken out.
    fn next(&mut self, core: &Core) -> (Plan, Vec<Segment>) {
        let Some(want) = self.want else {
            return (Plan::default(), Vec::new());
        };
        if self.limit != want.limit {
            // Another picture size: every run starts again.
            self.limit = want.limit;
            // Buffers of the old size would only take room.
            core.pool.clear();
            // The picture shown is of the old size: the one wanted is not there
            // yet (whoever shows it keeps it meanwhile).
            self.shown = None;
            return (Plan::default(), std::mem::take(&mut self.segments));
        }
        if self.leaves_the_card() {
            // Every run starts again, at once; the last picture stays.
            return (Plan::default(), std::mem::take(&mut self.segments));
        }
        self.learn();
        let need = self.need(&want, core.picture_bytes(want.limit));
        let seen: Vec<Seen> = self.segments.iter().map(Segment::seen).collect();
        let mut plan = plan::plan(&need, &seen);
        let held = self.hold_until.is_some_and(|until| Instant::now() < until);
        if held || self.failed.is_some() {
            plan.start = None;
        }
        let all = std::mem::take(&mut self.segments);
        let (kept, ended) = all.into_iter().partition(|s| plan.keep.contains(&s.id()));
        self.segments = kept;
        (plan, ended)
    }
}

/// What the end of a run says.
#[derive(Debug, PartialEq)]
enum Verdict {
    /// Nothing: it gave what it was asked for.
    Fine,
    /// The video has this many pictures.
    EndsAt(u64),
    /// The file cannot be read there: why.
    Failed(String),
}

/// What the end of a run says of a video thought to have `total` pictures.
fn verdict(seen: &Seen, ending: &Ending, total: Option<u64>, rate: f64) -> Verdict {
    let next = seen.newest.map_or(seen.run.from, |n| n + seen.run.stride);
    if next >= seen.run.end() {
        return Verdict::Fine;
    }
    match ending {
        // It could have gone on: the video ends there.
        Ending::Quiet if seen.newest.is_some() => Verdict::EndsAt(next.min(total.unwrap_or(next))),
        // Nothing at all, where the file says it ends, or near: that end
        // is a little further than its last picture.
        Ending::Quiet => match total {
            Some(total) if seen.run.from > 0 && total.saturating_sub(seen.run.from) as f64 <= NEAR_END * rate => {
                Verdict::EndsAt(seen.run.from)
            }
            _ => Verdict::Failed("aucune image décodée".to_owned()),
        },
        // Damaged further on: what came before plays.
        Ending::Error(_) if seen.newest.is_some() => Verdict::Fine,
        Ending::Error(reason) => Verdict::Failed(reason.clone()),
    }
}

/// Whether what stopped a run may be the graphics card's doing: any error
/// before its last picture, or no picture at all.
fn card_failed(seen: &Seen, ending: &Ending, total: Option<u64>, rate: f64) -> bool {
    let complete = seen.newest.is_some_and(|n| n + seen.run.stride >= seen.run.end());
    let failed = matches!(verdict(seen, ending, total, rate), Verdict::Failed(_));
    !complete && (failed || matches!(ending, Ending::Error(_)))
}

/// The control thread: starts and ends runs as the plan says, until the
/// decoder is dropped.
fn control_runs(core: &Core) {
    let mut next_id = 1;
    loop {
        let mut state = core.lock();
        if state.stop {
            let ended = std::mem::take(&mut state.segments);
            drop(state);
            drop(ended);
            return;
        }
        let (plan, ended) = state.next(core);
        let (limit, on_card) = (state.limit, state.on_card);
        drop(state);
        // Ending and starting processes take a moment: without the lock.
        let nothing_ended = ended.is_empty();
        drop(ended);
        if let Some(run) = plan.start {
            let started = start(core, next_id, run, limit, on_card);
            next_id += 1;
            let mut state = core.lock();
            match started {
                Ok(segment) => state.segments.push(segment),
                Err(reason) => state.failed = Some(reason),
            }
        } else if nothing_ended {
            let state = core.lock();
            drop(core.asked.wait_timeout(state, LOOK_AGAIN));
        }
    }
}

fn start(core: &Core, id: u64, run: Run, limit: (u32, u32), on_card: bool) -> Result<Segment, String> {
    let order = Order {
        path: &core.path,
        program: &core.program,
        form: Form {
            rate: core.described.clip.rate,
            wire: core.described.wire,
            limit,
            one_core: core.one_core,
            on_card,
        },
        colors: core.described.colors,
        opaque: !core.described.clip.alpha,
        picture_bytes: core.picture_bytes(limit),
        pool: &core.pool,
    };
    Segment::start(id, run, &order)
}

/// Whether a ping-pong of `span` can be played within `limit`: HAP always;
/// through `ffmpeg`, the way back needs memory.
#[must_use]
pub fn can_ping_pong(clip: &ClipInfo, span: crate::playhead::Span, limit: (u32, u32)) -> bool {
    if clip.reader == crate::clip::Reader::Hap || span.is_open() {
        return true;
    }
    let wire = if clip.rgba {
        crate::ffmpeg::pipe::Wire::Rgba
    } else {
        crate::ffmpeg::pipe::Wire::Yuv
    };
    let bytes = wire.picture_bytes(fitted(clip.size, limit)).unwrap_or(usize::MAX);
    let rate = clip.rate.value();
    let want = Want {
        head: crate::playhead::Playhead::start(span),
        span,
        mode: crate::playhead::Mode::PingPong,
        rate: 1.0,
        limit,
    };
    plan::can_go_back(bytes, rate, range(&want, rate, clip.frames))
}

#[cfg(test)]
mod tests;
