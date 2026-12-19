//! The tempo found in a sound, as pure arithmetic: the method of the
//! script used on 13 December 2026 (`bpm-carte-son.ps1`), which held a
//! whole night.
//!
//! Every 10 ms of sound gives one value of an « onset » curve: how much
//! louder the bass (below 150 Hz: the kick drum) and, at 0.7 times that
//! weight, the highs (above 2 kHz: hi-hats, claps) got since the 10 ms
//! before. The last 16 s of that curve are kept. `estimate` takes off
//! their local mean (2 s around each step: a change of level is not a
//! rhythm, the one thing changed from the script), then looks in them
//! for the period that repeats best (an autocorrelation, read at one to
//! eight periods), with a gentle preference for tempos near 145 BPM that
//! settles « half or double » doubts, then for where in that period the
//! beats fall: the time since the last beat.
//!
//! Fed by the listening thread (`listener.rs`) with the samples as they
//! arrive, mixed to one channel; asked for an estimate every half second
//! (`ears.rs`). Everything here is plain memory: tested with sounds made
//! up in the tests.

/// Steps of the onset curve per second: one every 10 ms.
const STEPS_PER_SECOND: u32 = 100;
/// The curve kept: 16 s.
const HISTORY: usize = 1600;
/// Below this much curve (6 s) no estimate is given.
const MIN_HISTORY: usize = 600;
/// The longest lag looked at, in steps (5.6 s).
const MAX_LAG: usize = 560;
/// The bass filter's cut, in hertz (two first-order low-pass stages).
const BASS_CUT: f64 = 150.0;
/// The highs filter's cut, in hertz (what a first-order low-pass leaves).
const HIGHS_CUT: f64 = 2000.0;
/// Weight of the highs in the curve, beside the bass.
const HIGHS_WEIGHT: f64 = 0.7;
/// A step of the curve never counts for more than this: one huge hit does
/// not decide alone.
const ONSET_CAP: f64 = 3.0;
/// The tempo preferred when two are as likely (half or double), and how
/// wide that preference is, in octaves.
const PREFERRED_BPM: f64 = 145.0;
const PREFERENCE_WIDTH: f64 = 0.9;
/// Tempos tried between the bounds, in BPM.
const BPM_STEP: f64 = 0.1;
/// Periods of the autocorrelation read for one tempo.
const PERIODS_READ: u32 = 8;
/// Phases tried within a period, in steps (5 ms).
const PHASE_STEP: f64 = 0.5;
/// How much less each older beat counts when finding the phase.
const PHASE_DECAY: f64 = 0.93;
/// The window of the local mean taken off the curve: 2 s, longer than
/// two beats at the slowest tempo looked for.
const LOCAL_MEAN: usize = 200;
/// The end of the curve weighed by `Estimate::recent`: 2 s.
const RECENT: usize = 200;
/// Below this variance the curve is flat: no rhythm at all.
const FLAT: f64 = 1e-3;
/// Added before taking a logarithm of an energy: silence stays finite.
const FLOOR: f64 = 1e-7;

/// A tempo found in the last seconds of sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    /// Beats per minute.
    pub bpm: f64,
    /// How clearly that tempo repeats, 0 to 1.
    pub confidence: f64,
    /// Seconds from the last beat to the end of the sound given.
    pub since_beat: f64,
    /// How strong the last 2 s of onsets are beside the whole window (1:
    /// as strong). Low in a break with no kick, whose beat is the earlier
    /// music's and should not be trusted for the phase.
    pub recent: f64,
}

/// The onset curve of a sound, fed sample by sample.
#[derive(Debug, Clone)]
pub struct Detector {
    /// Samples per step of the curve.
    hop: u32,
    /// Steps of the curve per second: 100, or close to it when the rate is
    /// not a multiple of 100 (22 050 Hz: 100.23).
    steps_per_second: f64,
    /// Filter coefficients for this sample rate.
    bass_alpha: f64,
    highs_alpha: f64,
    /// The curve, as a ring: step `steps` goes at `steps % HISTORY`.
    curve: Vec<f32>,
    /// Steps of the curve made so far.
    steps: u64,
    /// The filters' memories.
    low1: f64,
    low2: f64,
    smooth: f64,
    /// Energies of the step in progress, and its samples counted.
    bass_energy: f64,
    highs_energy: f64,
    counted: u32,
    /// The previous step's log energies.
    bass_before: f64,
    highs_before: f64,
}

impl Detector {
    /// A detector for samples at `rate` per second (at least 100).
    #[must_use]
    pub fn new(rate: u32) -> Self {
        let rate = rate.max(STEPS_PER_SECOND);
        Self {
            hop: rate / STEPS_PER_SECOND,
            steps_per_second: f64::from(rate) / f64::from(rate / STEPS_PER_SECOND),
            bass_alpha: low_pass(BASS_CUT, rate),
            highs_alpha: low_pass(HIGHS_CUT, rate),
            curve: vec![0.0; HISTORY],
            steps: 0,
            low1: 0.0,
            low2: 0.0,
            smooth: 0.0,
            bass_energy: 0.0,
            highs_energy: 0.0,
            counted: 0,
            bass_before: 0.0,
            highs_before: 0.0,
        }
    }

    /// Seconds of sound one step of the curve stands for.
    #[must_use]
    pub fn step_seconds(&self) -> f64 {
        1.0 / self.steps_per_second
    }

    /// Adds samples (one channel, -1 to 1). Values that are not numbers
    /// count as silence.
    pub fn push(&mut self, samples: &[f32]) {
        for &sample in samples {
            self.push_one(if sample.is_finite() { f64::from(sample) } else { 0.0 });
        }
    }

    fn push_one(&mut self, x: f64) {
        self.low1 += self.bass_alpha * (x - self.low1);
        self.low2 += self.bass_alpha * (self.low1 - self.low2);
        self.bass_energy += self.low2 * self.low2;
        self.smooth += self.highs_alpha * (x - self.smooth);
        let high = x - self.smooth;
        self.highs_energy += high * high;
        self.counted += 1;
        if self.counted < self.hop {
            return;
        }
        let hop = f64::from(self.hop);
        let bass = (FLOOR + self.bass_energy / hop).ln();
        let highs = (FLOOR + self.highs_energy / hop).ln();
        let onset = if self.steps == 0 {
            0.0
        } else {
            (bass - self.bass_before).clamp(0.0, ONSET_CAP) + HIGHS_WEIGHT * (highs - self.highs_before).clamp(0.0, ONSET_CAP)
        };
        self.bass_before = bass;
        self.highs_before = highs;
        self.curve[ring(self.steps)] = to_f32(onset);
        self.steps += 1;
        self.counted = 0;
        self.bass_energy = 0.0;
        self.highs_energy = 0.0;
    }

    /// The tempo between `min` and `max` BPM that the last seconds repeat
    /// best, and where its beats fall; `None` before 6 s of sound, in a
    /// sound without any rhythm, or with bounds that make no sense.
    #[must_use]
    pub fn estimate(&self, min: f64, max: f64) -> Option<Estimate> {
        if !(min.is_finite() && max.is_finite() && min > 0.0 && max >= min) {
            return None;
        }
        let (raw, curve) = self.centred_curve()?;
        let smoothed = smooth(&curve);
        let lags = autocorrelation(&smoothed)?;
        let (bpm, confidence) = best_tempo(&lags, min, max, self.steps_per_second)?;
        let since_steps = phase(&smoothed, 60.0 * self.steps_per_second / bpm);
        Some(Estimate { bpm, confidence: confidence.clamp(0.0, 1.0), since_beat: since_steps * self.step_seconds(), recent: recent_strength(&raw) })
    }

    /// The kept curve, oldest first, as it is and minus its local mean;
    /// `None` when too short or flat.
    fn centred_curve(&self) -> Option<(Vec<f64>, Vec<f64>)> {
        let kept = usize::try_from(self.steps).map_or(HISTORY, |steps| steps.min(HISTORY));
        if kept < MIN_HISTORY {
            return None;
        }
        let first = self.steps - kept as u64;
        let raw: Vec<f64> = (0..kept as u64).map(|i| f64::from(self.curve[ring(first + i)])).collect();
        let curve = minus_local_mean(&raw);
        let variance: f64 = curve.iter().map(|v| v * v).sum();
        (variance >= FLAT).then_some((raw, curve))
    }
}

/// The coefficient of a first-order low-pass filter cutting at `cut` Hz.
fn low_pass(cut: f64, rate: u32) -> f64 {
    1.0 - (-std::f64::consts::TAU * cut / f64::from(rate)).exp()
}

/// Where step `step` sits in the ring.
fn ring(step: u64) -> usize {
    // The remainder is below HISTORY, so it always fits.
    usize::try_from(step % HISTORY as u64).unwrap_or(0)
}

/// An onset value kept in the ring (small, never more than ~5).
#[allow(clippy::cast_possible_truncation)] // bounded by ONSET_CAP
fn to_f32(value: f64) -> f32 {
    value as f32
}

/// The mean of the last `RECENT` steps of `curve` over the mean of all of
/// it; 0 for a curve without any onset.
fn recent_strength(curve: &[f64]) -> f64 {
    let mean = |part: &[f64]| part.iter().sum::<f64>() / part.len().max(1) as f64;
    let whole = mean(curve);
    if whole <= 0.0 {
        return 0.0;
    }
    mean(&curve[curve.len().saturating_sub(RECENT)..]) / whole
}

/// The curve minus its mean over the `LOCAL_MEAN` steps around each
/// step. A global mean would make a change of level (silence, then a
/// crowd) look like a rhythm at every tempo: the silent part, all below
/// the mean, would agree with itself at every lag.
fn minus_local_mean(curve: &[f64]) -> Vec<f64> {
    let n = curve.len();
    let mut sums = Vec::with_capacity(n + 1);
    sums.push(0.0);
    for value in curve {
        sums.push(sums[sums.len() - 1] + value);
    }
    (0..n)
        .map(|i| {
            let from = i.saturating_sub(LOCAL_MEAN / 2);
            let to = (i + LOCAL_MEAN / 2 + 1).min(n);
            curve[i] - (sums[to] - sums[from]) / (to - from) as f64
        })
        .collect()
}

/// The curve blurred over three steps (1/4, 1/2, 1/4).
fn smooth(curve: &[f64]) -> Vec<f64> {
    let n = curve.len();
    (0..n)
        .map(|i| {
            let before = if i > 0 { curve[i - 1] } else { 0.0 };
            let after = if i + 1 < n { curve[i + 1] } else { 0.0 };
            0.5 * curve[i] + 0.25 * before + 0.25 * after
        })
        .collect()
}

/// The curve's autocorrelation at lags 0 to the longest read plus one,
/// normalised by its energy and by how many steps each lag pairs.
fn autocorrelation(curve: &[f64]) -> Option<Vec<f64>> {
    let n = curve.len();
    let energy: f64 = curve.iter().map(|v| v * v).sum();
    if energy <= 0.0 {
        return None;
    }
    let longest = (n - 100).min(MAX_LAG);
    let mut lags = vec![0.0; longest + 2];
    for (k, lag) in lags.iter_mut().enumerate().skip(1) {
        let sum: f64 = (k..n).map(|i| curve[i] * curve[i - k]).sum();
        *lag = sum / energy * n as f64 / (n - k) as f64;
    }
    Some(lags)
}

/// The tempo whose periods the autocorrelation likes best, weighted
/// towards `PREFERRED_BPM`; with how much it liked it.
fn best_tempo(lags: &[f64], min: f64, max: f64, steps_per_second: f64) -> Option<(f64, f64)> {
    let longest = (lags.len() - 2) as f64;
    let mut best: Option<(f64, f64, f64)> = None;
    let tries = ((max - min) / BPM_STEP).round();
    let mut index = 0.0;
    while index <= tries {
        let bpm = min + index * BPM_STEP;
        index += 1.0;
        let lag = 60.0 * steps_per_second / bpm;
        let (mut sum, mut count) = (0.0, 0.0);
        for k in 1..=PERIODS_READ {
            let at = f64::from(k) * lag;
            if at >= longest {
                break;
            }
            sum += read_between(lags, at);
            count += 1.0;
        }
        if count == 0.0 {
            continue;
        }
        let liked = sum / count;
        let octaves = (bpm / PREFERRED_BPM).log2() / PREFERENCE_WIDTH;
        let weighted = liked * (-0.5 * octaves * octaves).exp();
        if best.is_none_or(|(_, w, _)| weighted > w) {
            best = Some((bpm, weighted, liked));
        }
    }
    best.map(|(bpm, _, liked)| (bpm, liked))
}

/// `values` read at a fractional index, in a straight line between the
/// two around it.
fn read_between(values: &[f64], at: f64) -> f64 {
    let floor = at.floor();
    let fraction = at - floor;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // at is positive and inside values
    let i = floor as usize;
    let next = values.get(i + 1).copied().unwrap_or(values[i]);
    values[i] + fraction * (next - values[i])
}

/// Steps from the last beat to the curve's end, for beats every `period`
/// steps: the offset whose beats, counted back from the end (each older
/// one a little less), fall on the most onset.
fn phase(curve: &[f64], period: f64) -> f64 {
    let n = curve.len();
    let mut best = (f64::MIN, 0.0);
    let mut offset = 0.0;
    while offset < period {
        let mut sum = 0.0;
        let mut weight = 1.0;
        let mut at = (n - 1) as f64 - offset;
        while at >= 1.0 {
            sum += weight * read_between(curve, at);
            at -= period;
            weight *= PHASE_DECAY;
        }
        if sum > best.0 {
            best = (sum, offset);
        }
        offset += PHASE_STEP;
    }
    best.1
}

#[cfg(test)]
// Sounds made up from small known numbers: samples, counts and seconds.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) mod tests {
    use super::*;

    /// A small random number maker, the same every run.
    pub(crate) struct Noise(u64);

    impl Noise {
        pub(crate) const fn new(seed: u64) -> Self {
            Self(seed | 1)
        }

        /// Between -0.5 and 0.5.
        pub(crate) fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        }
    }

    /// `seconds` of a beat at `bpm`: a kick (55 Hz, decaying) on each beat,
    /// a hi-hat (noise) between, and some background noise at `noise`.
    /// Starts on a beat.
    pub(crate) fn beat(bpm: f64, seconds: f64, rate: u32, noise: f64) -> Vec<f32> {
        let mut random = Noise::new(7);
        let rate_f = f64::from(rate);
        let period = rate_f * 60.0 / bpm;
        let count = (seconds * rate_f) as usize;
        (0..count)
            .map(|i| {
                let i = i as f64;
                let t = (i % period) / rate_f;
                let u = ((i + period / 2.0) % period) / rate_f;
                let kick = 0.6 * (-t * 18.0).exp() * (std::f64::consts::TAU * 55.0 * t).sin();
                let hat = 0.15 * (-u * 60.0).exp() * random.next();
                (kick + hat + noise * random.next()) as f32
            })
            .collect()
    }

    /// Like `beat`, with music on top: a rolling bass line pushed on the
    /// off-beats, a chord held, and a lot of noise. (A bass that starts
    /// from silence on every off-beat, louder than the kick, can put the
    /// beat there instead: said in `docs/vagues/bpm-auto.md`.)
    pub(crate) fn music(bpm: f64, seconds: f64, rate: u32) -> Vec<f32> {
        let rate_f = f64::from(rate);
        let period = rate_f * 60.0 / bpm;
        let mut random = Noise::new(99);
        beat(bpm, seconds, rate, 0.08)
            .into_iter()
            .enumerate()
            .map(|(i, x)| {
                let i = i as f64;
                let time = i / rate_f;
                let off = ((i + period / 2.0) % period) / rate_f;
                let bass = 0.12 * (0.6 + 0.4 * (-off * 6.0).exp()) * (std::f64::consts::TAU * 82.4 * time).sin();
                let chord = 0.05 * ((std::f64::consts::TAU * 261.6 * time).sin() + (std::f64::consts::TAU * 329.6 * time).sin() + (std::f64::consts::TAU * 392.0 * time).sin());
                x + (bass + chord + 0.05 * random.next()) as f32
            })
            .collect()
    }

    /// Seconds since the last beat at the end of `seconds` of `beat`.
    pub(crate) fn true_since(bpm: f64, seconds: f64, rate: u32) -> f64 {
        let rate_f = f64::from(rate);
        let period = rate_f * 60.0 / bpm;
        let last = (seconds * rate_f).floor() - 1.0;
        (last % period) / rate_f
    }

    fn estimate_of(samples: &[f32], rate: u32) -> Option<Estimate> {
        let mut detector = Detector::new(rate);
        detector.push(samples);
        detector.estimate(85.0, 205.0)
    }

    fn assert_found(found: Option<Estimate>, bpm: f64, seconds: f64, rate: u32) {
        let found = found.unwrap_or_else(|| unreachable!("no tempo found at {bpm} BPM"));
        assert!((found.bpm - bpm).abs() < 1.0, "{bpm} BPM found as {:.1}", found.bpm);
        let period = 60.0 / bpm;
        let error = (found.since_beat - true_since(bpm, seconds, rate)).rem_euclid(period);
        let error = error.min(period - error);
        assert!(error < 0.03, "{bpm} BPM: beat {:.0} ms off", error * 1000.0);
        assert!(found.confidence > 0.25, "{bpm} BPM: confidence {:.2}", found.confidence);
    }

    #[test]
    fn clicks_at_120_128_and_174_bpm_are_found_with_their_beat() {
        for bpm in [120.0, 128.0, 174.0] {
            assert_found(estimate_of(&beat(bpm, 12.0, 44_100, 0.02), 44_100), bpm, 12.0, 44_100);
        }
    }

    #[test]
    fn a_tempo_is_found_at_48_khz_and_off_the_round_numbers() {
        assert_found(estimate_of(&beat(155.5, 12.0, 48_000, 0.02), 48_000), 155.5, 12.0, 48_000);
        assert_found(estimate_of(&beat(100.0, 12.0, 48_000, 0.02), 48_000), 100.0, 12.0, 48_000);
    }

    #[test]
    fn a_rate_that_is_not_a_multiple_of_100_keeps_the_right_tempo() {
        // 22 050 Hz: 220 samples a step, 100.23 steps a second.
        assert_found(estimate_of(&beat(128.0, 12.0, 22_050, 0.02), 22_050), 128.0, 12.0, 22_050);
        let found = estimate_of(&beat(174.0, 12.0, 22_050, 0.02), 22_050).unwrap_or_else(|| unreachable!());
        assert!((found.bpm - 174.0).abs() < 0.3, "{:.2}", found.bpm);
    }

    #[test]
    fn a_break_without_kick_is_weak_at_the_end_of_the_window() {
        let mut samples = beat(128.0, 12.0, 44_100, 0.02);
        let found = estimate_of(&samples, 44_100).unwrap_or_else(|| unreachable!());
        assert!(found.recent > 0.7, "the beat goes on: {:.2}", found.recent);
        // 3 s of a held chord and a little noise: still sound, no onset.
        let mut random = Noise::new(5);
        samples.extend((0..44_100 * 3).map(|i| {
            let t = f64::from(i) / 44_100.0;
            (0.1 * (std::f64::consts::TAU * 220.0 * t).sin() + 0.01 * random.next()) as f32
        }));
        let found = estimate_of(&samples, 44_100);
        assert!(found.is_none_or(|e| e.recent < 0.5), "{found:?}");
    }

    #[test]
    fn music_with_noise_still_gives_its_tempo() {
        for bpm in [120.0, 128.0, 174.0] {
            assert_found(estimate_of(&music(bpm, 14.0, 48_000), 48_000), bpm, 14.0, 48_000);
        }
    }

    #[test]
    fn silence_too_little_sound_or_bad_bounds_give_nothing() {
        assert_eq!(estimate_of(&vec![0.0; 44_100 * 10], 44_100), None, "silence");
        assert_eq!(estimate_of(&beat(128.0, 4.0, 44_100, 0.02), 44_100), None, "only 4 s");
        let mut detector = Detector::new(44_100);
        detector.push(&beat(128.0, 10.0, 44_100, 0.02));
        assert_eq!(detector.estimate(200.0, 100.0), None);
        assert_eq!(detector.estimate(f64::NAN, 200.0), None);
    }

    #[test]
    fn a_change_of_level_is_not_a_rhythm() {
        // Silence, then a crowd (noise): no tempo worth taking.
        let mut random = Noise::new(3);
        let mut samples = vec![0.0f32; 44_100 * 8];
        samples.extend((0..44_100 * 8).map(|_| (0.3 * random.next()) as f32));
        let found = estimate_of(&samples, 44_100);
        assert!(found.is_none_or(|e| e.confidence <= 0.15), "{found:?}");
    }

    #[test]
    fn values_that_are_not_numbers_count_as_silence() {
        let mut samples = beat(128.0, 12.0, 44_100, 0.02);
        samples[1000] = f32::NAN;
        samples[2000] = f32::INFINITY;
        assert_found(estimate_of(&samples, 44_100), 128.0, 12.0, 44_100);
    }

    #[test]
    fn the_curve_keeps_only_the_last_16_seconds() {
        // 20 s at 100 BPM, then 16 s at 140: only the second is heard.
        let mut detector = Detector::new(44_100);
        detector.push(&beat(100.0, 20.0, 44_100, 0.02));
        let second = beat(140.0, 16.0, 44_100, 0.02);
        detector.push(&second);
        let found = detector.estimate(85.0, 205.0).unwrap_or_else(|| unreachable!());
        assert!((found.bpm - 140.0).abs() < 1.0, "{:.1}", found.bpm);
    }
}
