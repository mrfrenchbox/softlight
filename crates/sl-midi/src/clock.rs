//! The tempo of a MIDI clock: a mixing desk or a sequencer sends 24
//! pulses per beat. `ClockFollower` averages the time between the last
//! pulses (two beats' worth) into beats per minute, holds the figure
//! steady against the jitter of USB, and says the clock stopped once no
//! pulse came for `CLOCK_TIMEOUT` (at 20 BPM, the slowest softlight
//! plays, pulses are 125 ms apart). Start, continue and stop do not
//! change the tempo: many senders keep their clock running while their
//! transport is stopped.
//!
//! One follower per device, in the app's MIDI state, fed with each
//! pulse's arrival time (taken on the port's callback thread) by the
//! tick that applies MIDI input.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Pulses per beat (quarter note), fixed by the MIDI specification.
pub const PULSES_PER_BEAT: u32 = 24;
/// The clock counts as stopped after this long without a pulse.
pub const CLOCK_TIMEOUT: Duration = Duration::from_millis(500);
/// Intervals averaged: two beats.
const INTERVALS: usize = 48;
/// Intervals needed before a tempo is given: half a beat.
const INTERVALS_NEEDED: usize = 12;
/// The tempo shown moves only when the measure moves this much (BPM).
const STEADY: f32 = 0.1;
/// The tempo range softlight plays (`Show::bpm`).
const BPM_RANGE: std::ops::RangeInclusive<f32> = 20.0..=300.0;

/// Follows one device's clock (see the module's header).
#[derive(Debug, Default)]
pub struct ClockFollower {
    /// Arrival times of the last pulses, oldest first.
    pulses: VecDeque<Instant>,
    /// The tempo given, kept steady.
    shown: Option<f32>,
}

impl ClockFollower {
    /// A follower that has heard nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A pulse arrived at `at`.
    pub fn pulse(&mut self, at: Instant) {
        if self.pulses.back().is_some_and(|last| at.saturating_duration_since(*last) > CLOCK_TIMEOUT) {
            // A clock that starts again: the old pulses say nothing.
            self.pulses.clear();
            self.shown = None;
        }
        self.pulses.push_back(at);
        while self.pulses.len() > INTERVALS + 1 {
            self.pulses.pop_front();
        }
        if let Some(measured) = self.measured() {
            let steady = self.shown.is_some_and(|shown| (shown - measured).abs() < STEADY);
            if !steady {
                self.shown = Some((measured * 10.0).round() / 10.0);
            }
        }
    }

    /// The tempo at `now`, in beats per minute; `None` while the clock is
    /// stopped or has not sent enough pulses yet.
    #[must_use]
    pub fn bpm(&self, now: Instant) -> Option<f32> {
        let last = self.pulses.back()?;
        if now.saturating_duration_since(*last) > CLOCK_TIMEOUT {
            return None;
        }
        self.shown
    }

    /// The tempo the pulses kept give, unrounded: the time per pulse is
    /// the slope of the line through all of them (least squares), which
    /// the jitter of the first and last pulses hardly moves.
    fn measured(&self) -> Option<f32> {
        let first = *self.pulses.front()?;
        if self.pulses.len() <= INTERVALS_NEEDED {
            return None;
        }
        // At most 49 pulses: exact as floats.
        #[allow(clippy::cast_precision_loss)]
        let count = self.pulses.len() as f64;
        let mean_x = (count - 1.0) / 2.0;
        let times: Vec<f64> = self.pulses.iter().map(|at| at.saturating_duration_since(first).as_secs_f64()).collect();
        let mean_y = times.iter().sum::<f64>() / count;
        let (mut covariance, mut variance) = (0.0, 0.0);
        for (index, time) in times.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let dx = index as f64 - mean_x;
            covariance += dx * (time - mean_y);
            variance += dx * dx;
        }
        let per_pulse = covariance / variance;
        if !(per_pulse.is_finite() && per_pulse > 0.0) {
            return None;
        }
        // A tempo within a few hundred beats per minute.
        #[allow(clippy::cast_possible_truncation)]
        let bpm = (60.0 / (per_pulse * f64::from(PULSES_PER_BEAT))) as f32;
        BPM_RANGE.contains(&bpm).then_some(bpm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pulses at `bpm` from `start`, `count` of them, each `jitter_us`
    /// early or late in turn. Returns the time of the last one.
    fn send(follower: &mut ClockFollower, start: Instant, bpm: f64, count: u32, jitter_us: u64) -> Instant {
        let interval = 60.0 / (bpm * f64::from(PULSES_PER_BEAT));
        let mut last = start;
        for n in 0..count {
            let base = start + Duration::from_secs_f64(interval * f64::from(n));
            last = if n % 2 == 0 { base + Duration::from_micros(jitter_us) } else { base };
            follower.pulse(last);
        }
        last
    }

    #[test]
    fn a_steady_clock_gives_its_tempo() {
        let mut follower = ClockFollower::new();
        let start = Instant::now();
        let last = send(&mut follower, start, 124.0, 100, 0);
        assert_eq!(follower.bpm(last), Some(124.0));
    }

    #[test]
    fn usb_jitter_does_not_make_the_tempo_flicker() {
        let mut follower = ClockFollower::new();
        let start = Instant::now();
        let mut seen = Vec::new();
        let interval = 60.0 / (128.0 * f64::from(PULSES_PER_BEAT));
        for n in 0..400u32 {
            let jitter = Duration::from_micros(u64::from(n % 3) * 900);
            let at = start + Duration::from_secs_f64(interval * f64::from(n)) + jitter;
            follower.pulse(at);
            if let Some(bpm) = follower.bpm(at) {
                seen.push(bpm);
            }
        }
        let low = seen.iter().copied().fold(f32::MAX, f32::min);
        let high = seen.iter().copied().fold(f32::MIN, f32::max);
        assert!(high - low <= 0.21, "{low} to {high}");
        assert!((seen.last().copied().unwrap() - 128.0).abs() <= 0.11);
    }

    #[test]
    fn nothing_before_half_a_beat_and_nothing_once_stopped() {
        let mut follower = ClockFollower::new();
        let start = Instant::now();
        let last = send(&mut follower, start, 120.0, 10, 0);
        assert_eq!(follower.bpm(last), None, "not enough pulses yet");
        let last = send(&mut follower, last, 120.0, 30, 0);
        assert!(follower.bpm(last).is_some());
        assert_eq!(follower.bpm(last + Duration::from_millis(600)), None, "the clock stopped");
    }

    #[test]
    fn a_new_tempo_is_followed_within_two_beats() {
        let mut follower = ClockFollower::new();
        let start = Instant::now();
        let last = send(&mut follower, start, 100.0, 60, 0);
        let last = send(&mut follower, last + Duration::from_millis(5), 140.0, 60, 0);
        assert_eq!(follower.bpm(last), Some(140.0));
    }

    #[test]
    fn a_clock_that_starts_again_forgets_the_old_pulses() {
        let mut follower = ClockFollower::new();
        let start = Instant::now();
        let last = send(&mut follower, start, 90.0, 60, 0);
        let again = last + Duration::from_secs(3);
        let last = send(&mut follower, again, 150.0, 30, 0);
        assert_eq!(follower.bpm(last), Some(150.0));
    }
}
