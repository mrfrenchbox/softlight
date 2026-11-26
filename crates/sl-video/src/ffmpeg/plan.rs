//! Which `ffmpeg` processes a video needs right now, as a pure rule. A
//! process can only give pictures forward, from a place chosen when it
//! starts, and takes a moment to start: so the next one is started before
//! the picture jumps (the end of a loop, the turn of a ping-pong), and the
//! way back is made of short runs decoded whole, then shown backwards.
//!
//! `plan` says, from where the playhead is (`Need`) and the runs going on
//! (`Seen`): which one to take pictures from, which to keep, which to
//! start. It runs on the decoder's control thread a few dozen times a
//! second, and on the window's thread for `primary` alone, at each request.
//! No clock, no process here: tests say everything.

use crate::playhead::Mode;

/// Seconds before a jump at which the process that plays after it starts.
pub const LEAD: f64 = 1.5;
/// Seconds ahead of the playhead a process that replaces another starts
/// at: about what it takes to give its first picture.
const HANDOVER: f64 = 0.3;
/// Seconds behind the playhead from which a process is given up for one
/// that starts further on.
const TOO_LATE: f64 = 1.5;
/// Seconds a process is left alone after it started, whatever is wanted
/// since: a point being dragged must not start one per frame.
const YOUNG: f64 = 0.25;
/// Pictures per second beyond which none can be seen: a faster playback
/// skips pictures inside `ffmpeg`.
const FASTEST_SHOWN: f64 = 60.0;
/// Memory for a part kept decoded whole, in bytes: short loops and
/// ping-pongs play from there without any process.
const WHOLE_BYTES: usize = 192 << 20;
/// Memory for one run of the way back, in bytes.
const CHUNK_BYTES: usize = 128 << 20;
/// Shortest run of the way back, in seconds: below, starting processes
/// takes longer than playing what they give.
const SHORTEST_CHUNK: f64 = 0.5;

/// Pictures one process gives: every `stride`-th from `from`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    /// Its first picture.
    pub from: u64,
    /// How many it gives.
    pub count: u64,
    /// Distance between two of them.
    pub stride: u64,
    /// All of them are kept, to be shown in any order; otherwise each is
    /// let go once passed.
    pub keep: bool,
}

impl Run {
    /// The picture after its last one.
    pub const fn end(&self) -> u64 {
        self.from
            .saturating_add(self.count.saturating_mul(self.stride))
    }

    const fn holds(&self, picture: u64) -> bool {
        self.from <= picture && picture < self.end()
    }

    /// Whether this run gives every picture of `wanted`, a run kept whole.
    const fn serves(&self, wanted: Run) -> bool {
        self.keep && self.stride == 1 && self.from <= wanted.from && self.end() >= wanted.end()
    }
}

/// A run going on.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    /// Its number.
    pub id: u64,
    /// What it gives.
    pub run: Run,
    /// The last picture taken from it.
    pub taken: Option<u64>,
    /// The last picture it gave.
    pub newest: Option<u64>,
    /// It gave everything it could.
    pub ended: bool,
    /// Seconds since it started.
    pub age: f64,
}

impl Seen {
    /// Whether pictures let go once passed can still lead to `target`.
    fn leads_to(&self, target: u64) -> bool {
        !self.run.keep && self.run.holds(target) && self.taken.is_none_or(|t| t <= target)
    }

    /// How far it got.
    fn reached(&self) -> u64 {
        self.newest.or(self.taken).unwrap_or(self.run.from)
    }

    /// Waiting at its first picture: nothing taken from it yet.
    const fn is_fresh(&self) -> bool {
        self.taken.is_none()
    }
}

/// Where the playhead is, in pictures.
#[derive(Debug, Clone, Copy)]
pub struct Need {
    /// The picture wanted.
    pub target: u64,
    /// On the way back of a ping-pong.
    pub backwards: bool,
    /// The picture will stay the same.
    pub still: bool,
    /// Pictures of the video gone by per real second.
    pub per_second: f64,
    /// The part that plays: its first picture, and the one after its last.
    pub range: (u64, u64),
    /// Pictures in the whole video, when known.
    pub total: Option<u64>,
    /// What happens at the end.
    pub mode: Mode,
    /// Bytes of one picture.
    pub picture_bytes: usize,
    /// The video's own pictures per second.
    pub rate: f64,
    /// The picture on screen.
    pub shown: Option<u64>,
}

/// What to do.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    /// The run to take pictures from.
    pub primary: Option<u64>,
    /// The runs to keep; any other is ended.
    pub keep: Vec<u64>,
    /// A run to start.
    pub start: Option<Run>,
}

impl Need {
    /// Distance between two pictures worth having at this speed.
    pub fn stride(&self) -> u64 {
        // A speed is bounded (`MAX_SPEED`, or a few beats): a small number.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let stride = (self.per_second / FASTEST_SHOWN).floor() as u64;
        stride.max(1)
    }

    /// Pictures gone by in `seconds` of real time.
    fn pictures_in(&self, seconds: f64) -> u64 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // saturates
        let pictures = (self.per_second * seconds).ceil() as u64;
        pictures
    }

    /// Whether the playhead covers `pictures` in less than `LEAD`.
    fn soon(&self, pictures: u64) -> bool {
        !self.still && pictures <= self.pictures_in(LEAD)
    }

    /// The run that keeps everything decoded, when it fits in memory: the
    /// whole video, else the part that plays.
    fn whole(&self) -> Option<Run> {
        let fits = |from: u64, to: u64| {
            let count = to.saturating_sub(from);
            let bytes = usize::try_from(count).ok()?.checked_mul(self.picture_bytes)?;
            (count > 0 && bytes <= WHOLE_BYTES).then_some(Run {
                from,
                count,
                stride: 1,
                keep: true,
            })
        };
        let (a, b) = self.range;
        self.total
            .and_then(|total| fits(0, total.max(b)))
            .or_else(|| fits(a, b))
    }

    /// Pictures of one run of the way back.
    fn chunk(&self) -> u64 {
        let pictures = CHUNK_BYTES / self.picture_bytes.max(1);
        u64::try_from(pictures).unwrap_or(1).max(1)
    }

    /// The run of the way back that holds `picture`. Runs are counted from
    /// the end of the part, so the first is whole.
    fn back_run(&self, picture: u64) -> Run {
        let (a, b) = self.range;
        let chunk = self.chunk();
        let rank = b.saturating_sub(1).saturating_sub(picture) / chunk;
        let to = b.saturating_sub(rank * chunk);
        let from = to.saturating_sub(chunk).max(a);
        Run {
            from,
            count: to.saturating_sub(from).max(1),
            stride: 1,
            keep: true,
        }
    }

    /// The run that plays on from `from`.
    fn forward(&self, from: u64) -> Run {
        let (a, b) = self.range;
        let from = from.clamp(a, b.saturating_sub(1).max(a));
        let stride = self.stride();
        let left = b.saturating_sub(from).max(1);
        Run {
            from,
            count: if self.still { 1 } else { left.div_ceil(stride) },
            stride,
            keep: false,
        }
    }
}

/// Whether a ping-pong can be played: the way back needs the part to fit
/// in memory, or runs that last long enough.
pub fn can_go_back(picture_bytes: usize, rate: f64, range: (u64, u64)) -> bool {
    let need = Need {
        target: range.0,
        backwards: true,
        still: false,
        per_second: rate,
        range,
        total: None,
        mode: Mode::PingPong,
        picture_bytes,
        rate,
        shown: None,
    };
    need.whole().is_some() || need.chunk() as f64 >= SHORTEST_CHUNK * rate
}

/// The run to take the picture for `need` from, among those going on.
pub fn primary(need: &Need, seen: &[Seen]) -> Option<u64> {
    let kept = || {
        seen.iter()
            .find(|s| s.run.keep && s.run.holds(need.target) && s.newest.is_some())
    };
    if need.backwards {
        return kept().map(|s| s.id);
    }
    let whole = need.whole();
    let has_it = |s: &&Seen| whole.is_some_and(|w| s.run.serves(w)) && s.newest >= Some(need.target);
    if let Some(whole) = seen.iter().find(has_it) {
        return Some(whole.id);
    }
    // Going forward, a run made for the way back only helps out.
    let leading = leading(need, seen);
    let ready = leading.filter(|s| s.newest.is_some());
    ready.or_else(kept).or(leading).map(|s| s.id)
}

/// The best run that leads forward to the target: one at the right stride
/// that has pictures, else the nearest behind it.
fn leading<'a>(need: &Need, seen: &'a [Seen]) -> Option<&'a Seen> {
    let stride = need.stride();
    seen.iter()
        .filter(|s| s.leads_to(need.target))
        .max_by_key(|s| {
            let ready = s.run.stride == stride && s.newest.is_some();
            (ready, s.taken.unwrap_or(s.run.from))
        })
}

/// What to do for `need`, with these runs going on.
pub fn plan(need: &Need, seen: &[Seen]) -> Plan {
    let mut plan = if need.still {
        plan_still(need, seen)
    } else if let Some(run) = need.whole() {
        plan_whole(need, run, seen)
    } else if need.backwards {
        plan_back(need, seen)
    } else {
        plan_forward(need, seen)
    };
    plan.primary = primary(need, seen);
    plan.keep.extend(plan.primary.filter(|id| !plan.keep.contains(id)));
    // One that only just started is left to give its first picture before
    // another starts; nothing it was needed for is lost.
    let young = |s: &&Seen| s.age < YOUNG && s.newest.is_none() && !s.ended;
    let starting = seen.iter().filter(young).count();
    if starting > 0 && plan.start.is_some() {
        let useful = seen.iter().filter(young).any(|s| plan.keep.contains(&s.id));
        if !useful || starting > 1 {
            plan.start = None;
            plan.keep.extend(seen.iter().filter(young).map(|s| s.id));
        }
    }
    plan.keep.sort_unstable();
    plan.keep.dedup();
    plan
}

/// A picture that stays: that one picture, never more, from a run that has
/// it if there is one (a stopped playhead, a thumbnail).
fn plan_still(need: &Need, seen: &[Seen]) -> Plan {
    let mut plan = Plan::default();
    let has_it = |s: &&Seen| s.run.holds(need.target) && (s.run.keep || s.leads_to(need.target));
    match seen.iter().find(has_it) {
        Some(run) => plan.keep.push(run.id),
        None if need.shown != Some(need.target) => plan.start = Some(need.forward(need.target)),
        None => {}
    }
    plan
}

/// Everything in memory: one run, for good. What played until then goes on
/// until it has pictures. A run kept whole that covers
/// more (the video was found shorter than it said) still serves.
fn plan_whole(need: &Need, run: Run, seen: &[Seen]) -> Plan {
    let mut plan = Plan::default();
    match seen.iter().find(|s| s.run.serves(run)) {
        Some(whole) => {
            plan.keep.push(whole.id);
            if whole.newest.is_none() {
                plan.keep.extend(leading(need, seen).map(|s| s.id));
            }
        }
        None => {
            plan.start = Some(run);
            plan.keep.extend(primary(need, seen));
        }
    }
    plan
}

/// The way back: the run that holds the target, then the one before it
/// once the first is complete, or the forward run when the in point comes.
fn plan_back(need: &Need, seen: &[Seen]) -> Plan {
    let mut plan = Plan::default();
    let here = need.back_run(need.target);
    let (a, _) = need.range;
    let Some(playing) = seen.iter().find(|s| s.run == here) else {
        plan.start = Some(here);
        return plan;
    };
    plan.keep.push(playing.id);
    let next = if here.from > a {
        playing.ended.then(|| need.back_run(here.from - 1))
    } else {
        need.soon(need.target - a).then(|| need.forward(a))
    };
    want_next(&mut plan, next, seen, |s, run| s.run == run && (run.keep || s.is_fresh()));
    plan
}

/// The way out: the run that leads to the target, and what comes after the
/// part when its end is near.
fn plan_forward(need: &Need, seen: &[Seen]) -> Plan {
    let mut plan = Plan::default();
    let Some(playing) = leading(need, seen) else {
        if need.shown != Some(need.target) || !need.still {
            plan.start = Some(need.forward(need.target));
        }
        return plan;
    };
    plan.keep.push(playing.id);
    if need.still {
        return plan;
    }
    let late = need.target.saturating_sub(playing.reached()) as f64;
    let too_late = !playing.ended && late > TOO_LATE * need.rate.max(need.per_second);
    let other_stride = playing.run.stride != need.stride();
    if too_late || other_stride {
        replace(need, playing, seen, &mut plan);
        return plan;
    }
    let (a, b) = need.range;
    let next = match need.mode {
        _ if !need.soon(b.saturating_sub(need.target)) => None,
        Mode::Loop => Some(need.forward(a)),
        Mode::PingPong => Some(need.back_run(b.saturating_sub(1))),
        Mode::Once => None,
    };
    let playing = playing.id;
    want_next(&mut plan, next, seen, |s, run| {
        s.id != playing && s.run == run && (run.keep || s.is_fresh())
    });
    plan
}

/// Another forward run takes over from `playing`, a little further on.
fn replace(need: &Need, playing: &Seen, seen: &[Seen], plan: &mut Plan) {
    let taking_over = seen.iter().find(|s| {
        s.id != playing.id
            && !s.run.keep
            && s.is_fresh()
            && s.run.stride == need.stride()
            && s.run.from + need.pictures_in(HANDOVER) >= need.target
    });
    if let Some(other) = taking_over {
        plan.keep.push(other.id);
        return;
    }
    let ahead = need.target + need.pictures_in(HANDOVER);
    if ahead < need.range.1 {
        plan.start = Some(need.forward(ahead));
    }
}

/// Keeps the run `next` when one of `seen` is it (`is_it`), else starts it.
fn want_next(plan: &mut Plan, next: Option<Run>, seen: &[Seen], is_it: impl Fn(&Seen, Run) -> bool) {
    let Some(run) = next else { return };
    match seen.iter().find(|s| is_it(s, run)) {
        Some(ready) => plan.keep.push(ready.id),
        None => plan.start = Some(run),
    }
}

#[cfg(test)]
mod tests;
