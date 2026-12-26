//! The tracks put together, and each held to its place: where a sound is
//! must follow where its picture is (`Aim`), though the sound card counts
//! time with a clock of its own.
//!
//! - A little early or late (a few thousandths of a second): the track
//!   plays an unhearable touch slower or faster.
//! - Further: it waits in silence, or skips what is late.
//! - Out of reach (the video was sent elsewhere): it says it is lost, and
//!   the speaker's thread starts it again at the right place.
//!
//! Volumes glide (`GLIDE`), so nothing clicks. `Mixer::fill` is called by
//! the sound card's callback: it never waits, allocates nor frees; tracks
//! come and go through queues, and an aim being written is simply read at
//! the next call. Pure but for that: the time is given.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::Instant;

use rtrb::{Consumer, Producer, RingBuffer};

use crate::MAX_VOICES;
use crate::track::{CHANNELS, Course};

/// Early or late by more than this, in seconds, a track waits or skips.
const JUMP: f64 = 0.040;
/// … after so many calls in a row: one late callback is no reason.
const JUMP_AFTER: u32 = 4;
/// Early by more than this, a track is lost: waiting would be too long.
const MOST_EARLY: f64 = 0.250;
/// Late by more than this, it is lost: what is decoded ahead is too short.
const MOST_LATE: f64 = 1.2;
/// … but at its start, when `ffmpeg` is slow to begin (a sleeping drive):
/// it decodes far faster than sound plays, and catches up.
const MOST_LATE_AT_FIRST: f64 = 15.0;
/// Within this, in seconds, a track plays at its own speed.
const CLOSE_ENOUGH: f64 = 0.002;
/// Seconds in which a small gap is made up for…
const CATCH_UP: f64 = 3.0;
/// … changing the speed by this at most (seven hundredths of a semitone).
const MOST_BEND: f64 = 0.004;
/// How much of each new gap measured counts: callbacks are not regular.
const SMOOTHING: f64 = 0.1;
/// Seconds a volume takes to go from nothing to full.
const GLIDE: f32 = 0.030;
/// Tracks that may be on their way in, or fading out besides those heard.
const QUEUE: usize = MAX_VOICES * 4;

/// Where a sound must be, and how loud.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aim {
    /// Its place in the file, in seconds…
    pub position: f64,
    /// … at this instant; it goes on at normal speed from there.
    pub at: Instant,
    pub gain: f32,
    /// It is over: fade out and go.
    pub leaving: bool,
}

/// What the speaker's thread and the callback share of a track.
#[derive(Debug)]
pub struct Line {
    aim: Mutex<Aim>,
    lost: AtomicBool,
}

impl Line {
    pub fn new(aim: Aim) -> Arc<Self> {
        Arc::new(Self { aim: Mutex::new(aim), lost: AtomicBool::new(false) })
    }

    pub fn aim(&self, aim: Aim) {
        *self.aim.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = aim;
    }

    /// Whether it cannot reach its place: start another track there.
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }
}

/// A track in the callback's hands.
#[derive(Debug)]
pub struct Track {
    samples: Consumer<f32>,
    course: Course,
    line: Arc<Line>,
    aim: Aim,
    /// Frames taken out of `samples`.
    taken: u64,
    /// The four frames around the place being played, and that place
    /// between the second and the third.
    around: [[f32; CHANNELS]; 4],
    between: f64,
    /// Its volume now, on its way to the aim's.
    gain: f32,
    /// How early it is (late when negative), smoothed.
    early: f64,
    /// Calls in a row it was too early or late.
    off: u32,
    /// It is in its place, playing.
    settled: bool,
    /// Some of it was heard: `ffmpeg` has begun.
    arrived: bool,
}

impl Track {
    pub fn new(samples: Consumer<f32>, course: Course, line: Arc<Line>, aim: Aim) -> Self {
        Self { samples, course, line, aim, taken: 0, around: [[0.0; CHANNELS]; 4], between: 0.0, gain: 0.0, early: 0.0, off: 0, settled: false, arrived: false }
    }

    /// How early it is, in seconds, for a sound heard at `heard_at`.
    fn measure(&self, heard_at: Instant) -> f64 {
        let since = heard_at.checked_duration_since(self.aim.at).map_or_else(|| -self.aim.at.duration_since(heard_at).as_secs_f64(), |d| d.as_secs_f64());
        let wanted = self.aim.position + since;
        let here = self.course.position(self.taken);
        match (self.course.turn_seconds(), self.course.end()) {
            // The shortest way round the loop.
            (Some(turn), _) => (here - wanted + turn / 2.0).rem_euclid(turn) - turn / 2.0,
            (None, Some(end)) => here - wanted.min(end),
            (None, None) => here - wanted,
        }
    }

    /// Adds `out`'s worth of sound to it, the first frame heard at
    /// `heard_at`. `false` once it is over.
    fn add(&mut self, out: &mut [f32], heard_at: Instant) -> bool {
        match self.line.aim.try_lock() {
            Ok(aim) => self.aim = *aim,
            // Being written now: at the next call.
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Poisoned(aim)) => self.aim = *aim.into_inner(),
        }
        if self.aim.leaving && self.gain <= 0.0 {
            return false;
        }
        let measured = self.measure(heard_at);
        if !measured.is_finite() {
            return false;
        }
        self.early = if self.settled { self.early + (measured - self.early) * SMOOTHING } else { measured };
        // On its way to its place, it goes right there; once there, only a
        // gap that lasts moves it.
        let too_far = measured.abs() > if self.settled { JUMP } else { CLOSE_ENOUGH };
        self.off = if too_far { self.off.saturating_add(1) } else { 0 };
        let mut wait = 0;
        // Leaving, it ends where it is.
        if too_far && !self.aim.leaving && (!self.settled || self.off >= JUMP_AFTER) {
            let most_late = if self.arrived { MOST_LATE } else { MOST_LATE_AT_FIRST };
            if measured > MOST_EARLY || measured < -most_late {
                self.line.lost.store(true, Ordering::Relaxed);
                self.gain = 0.0;
                return true;
            }
            self.gain = 0.0;
            self.between = 0.0;
            self.settled = false;
            if measured > 0.0 {
                wait = self.frames(measured) * CHANNELS;
                if wait >= out.len() {
                    return true;
                }
            } else {
                self.skip(self.frames(-measured));
                if self.measure(heard_at) < -CLOSE_ENOUGH {
                    // Not decoded yet: silent until it is.
                    return true;
                }
            }
            self.early = 0.0;
            self.off = 0;
        }
        self.settled = true;
        let bend = if self.early.abs() > CLOSE_ENOUGH { (-self.early / CATCH_UP).clamp(-MOST_BEND, MOST_BEND) } else { 0.0 };
        self.sound(out.get_mut(wait..).unwrap_or_default(), 1.0 + bend);
        true
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a second or two
    fn frames(&self, seconds: f64) -> usize {
        (seconds * self.course.rate) as usize
    }

    /// Leaves out `count` frames, or all there are.
    fn skip(&mut self, count: usize) {
        let there = self.samples.slots() / CHANNELS;
        let count = count.min(there);
        if let Ok(chunk) = self.samples.read_chunk(count * CHANNELS) {
            chunk.commit_all();
            self.taken += count as u64;
        }
    }

    /// Adds its sound to `out`, `speed` frames of it for each of `out`'s.
    fn sound(&mut self, out: &mut [f32], speed: f64) {
        let target = if self.aim.leaving { 0.0 } else { self.aim.gain };
        #[allow(clippy::cast_possible_truncation)] // a sample rate
        let step = 1.0 / (GLIDE * self.course.rate as f32);
        for frame in out.as_chunks_mut::<CHANNELS>().0 {
            while self.between >= 1.0 {
                if !self.next() {
                    // Nothing decoded (or it is over): silent, and gliding
                    // in again, in its place, when it comes back.
                    self.gain = 0.0;
                    self.settled = false;
                    return;
                }
                self.between -= 1.0;
            }
            self.gain += (target - self.gain).clamp(-step, step);
            #[allow(clippy::cast_possible_truncation)] // 0 to 1
            let place = self.between as f32;
            for (channel, sample) in frame.iter_mut().enumerate() {
                *sample += curve(self.around.map(|f| f[channel]), place) * self.gain;
            }
            self.between += speed;
        }
    }

    /// The next frame decoded comes among those around.
    fn next(&mut self) -> bool {
        let mut frame = [0.0; CHANNELS];
        if self.samples.slots() < CHANNELS {
            return false;
        }
        for sample in &mut frame {
            *sample = self.samples.pop().unwrap_or(0.0);
        }
        self.around.rotate_left(1);
        self.around[3] = frame;
        self.taken += 1;
        self.arrived = true;
        true
    }
}

/// The value at `place` (0 to 1) between the second and the third of four
/// samples (Catmull-Rom).
fn curve([a, b, c, d]: [f32; 4], place: f32) -> f32 {
    let slope = 0.5 * (c - a);
    let bend = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let twist = 0.5 * (d - a) + 1.5 * (b - c);
    ((twist * place + bend) * place + slope) * place + b
}

/// Every track heard, in the callback.
#[derive(Debug)]
pub struct Mixer {
    coming: Consumer<Track>,
    /// Where tracks go to be freed, outside the callback.
    going: Producer<Track>,
    heard: Vec<Track>,
}

/// The speaker thread's end of a mixer.
#[derive(Debug)]
pub struct Desk {
    coming: Producer<Track>,
    going: Consumer<Track>,
}

/// A mixer and its desk.
pub fn mixer() -> (Mixer, Desk) {
    let (coming_in, coming) = RingBuffer::new(QUEUE);
    let (going, going_out) = RingBuffer::new(QUEUE);
    (Mixer { coming, going, heard: Vec::with_capacity(QUEUE) }, Desk { coming: coming_in, going: going_out })
}

impl Desk {
    /// Hands a track to the callback; `false` when it takes none now.
    pub fn add(&mut self, track: Track) -> bool {
        self.coming.push(track).is_ok()
    }

    /// Frees the tracks the callback is done with.
    pub fn sweep(&mut self) {
        while let Ok(track) = self.going.pop() {
            drop(track);
        }
    }
}

impl Mixer {
    /// Fills `out` (left, right, left…) with what is heard from `heard_at`
    /// on.
    pub fn fill(&mut self, out: &mut [f32], heard_at: Instant) {
        out.fill(0.0);
        while self.heard.len() < self.heard.capacity()
            && let Ok(track) = self.coming.pop()
        {
            self.heard.push(track);
        }
        let mut index = 0;
        while let Some(track) = self.heard.get_mut(index) {
            if track.add(out, heard_at) || self.going.is_full() {
                index += 1;
                continue;
            }
            let track = self.heard.swap_remove(index);
            // There is room: looked at just above.
            let _ = self.going.push(track);
        }
        for sample in out {
            *sample = sample.clamp(-1.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests;
