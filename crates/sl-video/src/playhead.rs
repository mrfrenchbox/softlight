//! Where a video is, as pure maths: the part of it that plays (`Span`), how
//! it plays (`Mode`), how fast (`Pace`), and the position itself
//! (`Playhead`). A position only ever moves by a step, the time gone by ×
//! the speed at that moment, so a change of speed or of tempo bends the
//! playback without making it jump.
//!
//! Called by the show's tick (`apps/softlight`, about every 20 ms, on the
//! window's thread or the playback thread) to move each playhead, and by
//! the decoders (`Want::after`) on their own threads to guess which
//! pictures come next. No state, no clock, no allocation.

/// Fastest playback set by hand, as a factor of the normal speed (400 %).
pub const MAX_SPEED: f64 = 4.0;
/// A part of a video shorter than this, in seconds, stays on its first
/// picture: in and out points at the same place.
pub const MIN_SPAN: f64 = 1e-3;
/// How far before the end of the part the last picture is looked for, in
/// seconds: the end itself is the start of the picture after it.
const JUST_BEFORE: f64 = 1e-6;

/// What happens at the end of the part that plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Mode {
    /// Starts again at the in point.
    #[default]
    Loop,
    /// Stops on the out point.
    Once,
    /// Comes back to the in point, then forward again.
    PingPong,
}

/// The part of a video that plays, in seconds from its start. The length
/// of the video may not be known yet: the span is then open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    start: f64,
    end: f64,
}

impl Span {
    /// The whole of a video whose length is not known yet.
    pub const OPEN: Self = Self {
        start: 0.0,
        end: f64::INFINITY,
    };

    /// The part between two fractions (0 to 1) of a video `duration`
    /// seconds long, in whichever order the two are given. A fraction that
    /// is not a number is the matching end of the video. Open when the
    /// duration is not known.
    #[must_use]
    pub fn of(duration: Option<f64>, from: f64, to: f64) -> Self {
        let Some(duration) = duration.filter(|d| d.is_finite() && *d > 0.0) else {
            return Self::OPEN;
        };
        let from = if from.is_finite() {
            from.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let to = if to.is_finite() {
            to.clamp(0.0, 1.0)
        } else {
            1.0
        };
        Self {
            start: duration * from.min(to),
            end: duration * from.max(to),
        }
    }

    /// The in point, in seconds.
    #[must_use]
    pub const fn start(self) -> f64 {
        self.start
    }

    /// The out point, in seconds; infinite while the length is not known.
    #[must_use]
    pub const fn end(self) -> f64 {
        self.end
    }

    /// Whether the length of the video is not known yet.
    #[must_use]
    pub const fn is_open(self) -> bool {
        !self.end.is_finite()
    }

    /// Seconds from the in point to the out point (infinite when open).
    #[must_use]
    pub const fn length(self) -> f64 {
        self.end - self.start
    }

    /// Whether the part is too short to move in.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.length() < MIN_SPAN
    }
}

/// How fast a video plays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pace {
    /// A factor of its normal speed, 0 (stopped) to `MAX_SPEED`.
    Speed(f64),
    /// The part that plays lasts this many beats at the show's tempo.
    Beats(f64),
}

impl Pace {
    /// Seconds of video to move by when `seconds` went by, with `beats`
    /// beats of the show's tempo in them. Never negative, always a number.
    /// Held to the tempo, the loop lasts the beats: in a ping-pong, the way
    /// out and the way back together.
    #[must_use]
    pub fn step(self, span: Span, mode: Mode, seconds: f64, beats: f64) -> f64 {
        let ways = if mode == Mode::PingPong { 2.0 } else { 1.0 };
        let step = match self {
            Self::Beats(count) if !span.is_open() && count > 0.0 => ways * span.length() * beats / count,
            Self::Beats(_) => seconds,
            Self::Speed(speed) => seconds * speed.clamp(0.0, MAX_SPEED),
        };
        if step.is_finite() { step.max(0.0) } else { 0.0 }
    }

    /// Seconds of video per real second, at `bpm` beats per minute.
    #[must_use]
    pub fn rate(self, span: Span, mode: Mode, bpm: f64) -> f64 {
        self.step(span, mode, 1.0, bpm / 60.0)
    }
}

/// A position in a video, and which way it goes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Playhead {
    /// Seconds from the start of the video.
    pub time: f64,
    /// On the way back of a `Mode::PingPong`.
    pub backwards: bool,
}

impl Playhead {
    /// At the in point, going forward.
    #[must_use]
    pub const fn start(span: Span) -> Self {
        Self {
            time: span.start,
            backwards: false,
        }
    }

    /// The position `step` seconds of video further along (`Pace::step`).
    /// A position outside the part, because the in or out point moved,
    /// comes back into it.
    #[must_use]
    pub fn advance(self, step: f64, span: Span, mode: Mode) -> Self {
        let step = if step.is_finite() { step.max(0.0) } else { 0.0 };
        let time = if self.time.is_finite() {
            self.time
        } else {
            span.start
        };
        if span.is_open() {
            return Self {
                time: time.max(span.start) + step,
                backwards: false,
            };
        }
        if span.is_empty() {
            return Self::start(span);
        }
        match mode {
            Mode::Loop => looped(time, step, span),
            Mode::Once => Self {
                time: (time.clamp(span.start, span.end) + step).min(span.end),
                backwards: false,
            },
            Mode::PingPong => ping_pong(time, self.backwards, step, span),
        }
    }

    /// Whether a video that plays once has reached its out point.
    #[must_use]
    pub fn ended(self, span: Span, mode: Mode) -> bool {
        mode == Mode::Once && !span.is_open() && self.time >= span.end
    }

    /// The instant whose picture is on screen: the position, but the last
    /// picture of the part when the position is its end.
    #[must_use]
    pub fn shown(self, span: Span) -> f64 {
        let last = (span.end - JUST_BEFORE).max(span.start);
        // In this order, a position that is not a number is the in point.
        self.time.max(span.start).min(last)
    }
}

/// Round and round. From outside the part, at its in point.
fn looped(time: f64, step: f64, span: Span) -> Playhead {
    let inside = (span.start..=span.end).contains(&time);
    let from = if inside { time - span.start } else { 0.0 };
    Playhead {
        time: span.start + (from + step).rem_euclid(span.length()),
        backwards: false,
    }
}

/// There and back: the way out then the way back make one loop twice as
/// long as the part.
fn ping_pong(time: f64, backwards: bool, step: f64, span: Span) -> Playhead {
    let length = span.length();
    let from = time.clamp(span.start, span.end) - span.start;
    let phase = if backwards { 2.0 * length - from } else { from };
    let phase = (phase + step).rem_euclid(2.0 * length);
    if phase < length {
        Playhead {
            time: span.start + phase,
            backwards: false,
        }
    } else {
        Playhead {
            time: span.start + 2.0 * length - phase,
            backwards: true,
        }
    }
}

#[cfg(test)]
mod tests;
