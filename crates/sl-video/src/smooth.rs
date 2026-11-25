//! The time pictures are chosen by. The window's frames start a little
//! early or late each time (the processor is shared), while the screen
//! shows them at a steady pace: choosing a video's picture by the raw time
//! would now and then show one twice and skip the next, a visible judder
//! when the video and the screen have the same rate. This clock follows
//! the raw one, evened out.
//!
//! Ticked once per frame on the window's thread (`Layers::update`). Pure:
//! the raw time is given.

/// How much of the gap to the raw time is made up at each frame.
const PULL: f64 = 0.1;
/// How fast the estimated interval between two frames follows the real
/// one.
const LEARN: f64 = 0.1;
/// Longest interval between two frames that is evened out, in seconds;
/// beyond, the clock is simply set.
const LONGEST: f64 = 0.1;

/// A clock that follows another one without its jitter.
#[derive(Debug, Clone, Copy, Default)]
pub struct SmoothClock {
    /// The raw time and this clock's at the last frame.
    last: Option<(f64, f64)>,
    /// Estimated interval between two frames.
    interval: Option<f64>,
}

impl SmoothClock {
    /// The evened out time of a frame that starts at `now`, in seconds.
    /// Never more than one interval from `now`.
    pub fn tick(&mut self, now: f64) -> f64 {
        let Some((raw, smooth)) = self.last else {
            return self.set(now);
        };
        let gap = now - raw;
        if !(gap > 0.0 && gap <= LONGEST) {
            return self.set(now);
        }
        let interval = self.interval.map_or(gap, |i| i + (gap - i) * LEARN);
        let expected = smooth + interval;
        let error = now - expected;
        if error.abs() > interval {
            return self.set(now);
        }
        let smooth = expected + error * PULL;
        self.interval = Some(interval);
        self.last = Some((now, smooth));
        smooth
    }

    fn set(&mut self, now: f64) -> f64 {
        *self = Self {
            last: Some((now, now)),
            interval: None,
        };
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 60.0;

    /// Up to 3 ms early or late, always the same sequence.
    fn jitter(frame: u32) -> f64 {
        f64::from((frame * 7919) % 13) / 12.0 * 0.006 - 0.003
    }

    #[test]
    fn jitter_is_evened_out() {
        let mut clock = SmoothClock::default();
        let times: Vec<f64> = (0..600u32).map(|f| clock.tick(10.0 + f64::from(f) * FRAME + jitter(f))).collect();
        let steps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
        let worst = steps.iter().skip(60).map(|s| (s - FRAME).abs()).fold(0.0, f64::max);
        assert!(worst < 0.001, "{worst} s of jitter left, of 6 ms");
        // And it does not drift away.
        let last = times[599] - (10.0 + 599.0 * FRAME);
        assert!(last.abs() < 0.003, "{last}");
    }

    #[test]
    fn a_video_as_fast_as_the_screen_shows_each_picture_once() {
        let mut clock = SmoothClock::default();
        // The worst place: half a millisecond from the edge of a picture.
        let pictures: Vec<i64> = (0..600u32)
            .map(|f| {
                let time = clock.tick(1.0 + f64::from(f) * FRAME + jitter(f));
                #[allow(clippy::cast_possible_truncation)] // a few hundred
                let picture = ((time + FRAME * 0.5) / FRAME).floor() as i64;
                picture
            })
            .collect();
        let uneven = pictures.windows(2).skip(60).filter(|w| w[1] - w[0] != 1).count();
        assert!(uneven <= 1, "{uneven} pictures shown twice or skipped");
    }

    #[test]
    fn another_rate_is_followed() {
        let mut clock = SmoothClock::default();
        let mut now = 0.0;
        for frame in 0..400u32 {
            now += if frame < 200 { FRAME } else { FRAME / 2.0 };
            let time = clock.tick(now);
            assert!((time - now).abs() <= FRAME, "frame {frame}");
        }
        assert!((clock.tick(now + FRAME / 2.0) - now - FRAME / 2.0).abs() < 0.001);
    }

    #[test]
    fn a_pause_or_a_clock_set_back_sets_it() {
        let mut clock = SmoothClock::default();
        clock.tick(5.0);
        clock.tick(5.0 + FRAME);
        assert_eq!(clock.tick(9.0), 9.0, "the window was held");
        assert_eq!(clock.tick(2.0), 2.0, "another show's clock");
        assert_eq!(clock.tick(2.0), 2.0);
        assert_eq!(clock.tick(f64::NAN).to_bits(), f64::NAN.to_bits(), "no number: as it is");
        assert_eq!(clock.tick(3.0), 3.0, "and it goes on from there");
    }
}
