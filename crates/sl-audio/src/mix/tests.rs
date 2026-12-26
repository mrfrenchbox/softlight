use std::time::Duration;

use super::*;
use crate::track::Part;

const RATE: u32 = 48_000;
/// Frames of a call: ten milliseconds.
const CALL: usize = 480;

/// A track whose frame `n` holds `n` times a small step, on a mixer whose
/// time is counted here.
struct Bench {
    mixer: Mixer,
    desk: Desk,
    line: Arc<Line>,
    samples: Producer<f32>,
    course: Course,
    made: u64,
    zero: Instant,
    /// Seconds since `zero`.
    now: f64,
    out: Vec<f32>,
}

/// Small enough for ten minutes.
const STEP: f32 = 3e-8;

impl Bench {
    /// `part` started at `from`, aimed at `position` now.
    fn new(part: (f64, f64, bool), from: f64, position: f64) -> Self {
        let part = Part { path: "faux".into(), start: part.0, end: part.1, looped: part.2 };
        let course = Course::of(&part, from, RATE);
        let (samples, taken) = RingBuffer::new(RATE as usize * 3);
        let (mixer, mut desk) = mixer();
        let zero = Instant::now();
        let aim = Aim { position, at: zero, gain: 1.0, leaving: false };
        let line = Line::new(aim);
        assert!(desk.add(Track::new(taken, course, Arc::clone(&line), aim)));
        Self { mixer, desk, line, samples, course, made: 0, zero, now: 0.0, out: vec![0.0; CALL * CHANNELS] }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn decode(&mut self, seconds: f64) {
        for _ in 0..(seconds * f64::from(RATE)) as u64 {
            if self.samples.slots() < CHANNELS {
                return;
            }
            // The value says where in the file it comes from.
            let place = (self.course.position(self.made) * f64::from(RATE)).round() as f32;
            let _ = self.samples.push(place * STEP);
            let _ = self.samples.push(place * STEP);
            self.made += 1;
        }
    }

    fn at(&self, seconds: f64) -> Instant {
        self.zero + Duration::from_secs_f64(seconds)
    }

    /// One call; the sound card's clock runs `drift` faster than the time.
    fn call(&mut self, drift: f64) {
        let at = self.at(self.now);
        self.mixer.fill(&mut self.out, at);
        self.now += CALL as f64 / f64::from(RATE) / (1.0 + drift);
    }

    /// The place in the file, in seconds, of the last frame heard.
    fn heard(&self) -> f64 {
        f64::from(self.out[self.out.len() - 1] / STEP) / f64::from(RATE)
    }

    /// How far what is heard is from where the picture is.
    fn error(&self) -> f64 {
        (self.heard() - self.now).abs()
    }
}

#[test]
fn a_sound_decoded_late_joins_its_picture() {
    let mut bench = Bench::new((0.0, 60.0, false), 0.0, 0.0);
    // `ffmpeg` takes a tenth of a second to start.
    for _ in 0..10 {
        bench.call(0.0);
        assert!(bench.out.iter().all(|s| *s == 0.0));
    }
    bench.decode(1.0);
    for _ in 0..10 {
        bench.call(0.0);
    }
    assert!(bench.error() < 0.003, "{} at {}", bench.heard(), bench.now);
    assert!(!bench.line.is_lost());
}

#[test]
fn a_very_slow_start_is_caught_up_instead_of_begun_again() {
    let mut bench = Bench::new((0.0, 60.0, false), 0.0, 0.0);
    for _ in 0..400 {
        bench.call(0.0);
    }
    for _ in 0..20 {
        bench.decode(1.5);
        bench.call(0.0);
    }
    assert!(!bench.line.is_lost() && bench.error() < 0.003, "{} at {}", bench.heard(), bench.now);
}

#[test]
fn a_sound_card_s_clock_that_drifts_is_followed() {
    for drift in [0.000_5, -0.000_5] {
        let mut bench = Bench::new((0.0, 600.0, false), 0.0, 0.0);
        for _ in 0..12_000 {
            bench.decode(0.012);
            bench.call(drift);
        }
        // Two minutes: without help, 60 ms.
        assert!(bench.error() < 0.010, "{drift}: {} at {}", bench.heard(), bench.now);
        assert!(!bench.line.is_lost());
    }
}

#[test]
fn a_loop_stays_with_its_picture_turn_after_turn() {
    let mut bench = Bench::new((1.0, 1.4, true), 1.2, 1.2);
    let mut worst: f64 = 0.0;
    for n in 0..2_000 {
        bench.decode(0.012);
        bench.call(0.0);
        // The picture's playhead, wrapped.
        let picture = 1.0 + (0.2 + bench.now).rem_euclid(0.4);
        let gap = (bench.heard() - picture).abs();
        if n > 10 {
            worst = worst.max(gap.min(0.4 - gap));
        }
    }
    assert!(worst < 0.004, "{worst}");
}

#[test]
fn a_picture_sent_far_away_loses_its_sound_and_a_near_one_does_not() {
    for (jump, lost) in [(0.5, false), (0.1, false), (-0.1, false), (30.0, true), (-2.0, true)] {
        let mut bench = Bench::new((0.0, 60.0, false), 5.0, 5.0);
        for _ in 0..50 {
            bench.decode(0.05);
            bench.call(0.0);
        }
        let position = 5.0 + bench.now + jump;
        bench.line.aim(Aim { position, at: bench.at(bench.now), gain: 1.0, leaving: false });
        for _ in 0..60 {
            bench.decode(0.05);
            bench.call(0.0);
        }
        assert_eq!(bench.line.is_lost(), lost, "{jump}");
        if !lost {
            let picture = 5.0 + jump + bench.now;
            assert!((bench.heard() - picture).abs() < 0.005, "{jump}: {} instead of {picture}", bench.heard());
        }
    }
}

#[test]
fn volumes_glide_and_a_sound_that_leaves_fades_before_it_goes() {
    let mut bench = Bench::new((0.0, 60.0, false), 10.0, 10.0);
    bench.decode(1.0);
    bench.call(0.0);
    let level = |frame: usize, bench: &Bench| bench.out[frame * CHANNELS] / (10.0 * RATE as f32 * STEP);
    assert!(level(10, &bench) < 0.02 && level(CALL - 1, &bench) > 0.2, "no click at the start");
    for _ in 0..5 {
        bench.call(0.0);
    }
    assert!(level(0, &bench) > 0.99);
    bench.line.aim(Aim { position: 10.0, at: bench.zero, gain: 1.0, leaving: true });
    bench.call(0.0);
    assert!(level(5, &bench) > 0.9 && level(CALL - 1, &bench) < 0.8, "no click at the end");
    for _ in 0..5 {
        bench.call(0.0);
    }
    assert!(bench.mixer.heard.is_empty() && !bench.desk.going.is_empty());
    bench.desk.sweep();
    assert!(bench.out.iter().all(|s| *s == 0.0));
}

#[test]
fn a_decoder_too_slow_leaves_a_silence_then_the_sound_is_back_in_place() {
    let mut bench = Bench::new((0.0, 60.0, false), 0.0, 0.0);
    bench.decode(0.3);
    for _ in 0..60 {
        bench.call(0.0);
    }
    assert!(bench.out.iter().all(|s| *s == 0.0), "nothing more was decoded");
    for _ in 0..30 {
        bench.decode(0.05);
        bench.call(0.0);
    }
    assert!(bench.error() < 0.005, "{} at {}", bench.heard(), bench.now);
}

#[test]
fn sounds_together_never_pass_the_limit() {
    let (mut mixer, mut desk) = mixer();
    let part = Part { path: "faux".into(), start: 0.0, end: 60.0, looped: false };
    let course = Course::of(&part, 0.0, RATE);
    let aim = Aim { position: 0.0, at: Instant::now(), gain: 1.0, leaving: false };
    let mut feeds = Vec::new();
    for _ in 0..3 {
        let (mut samples, taken) = RingBuffer::new(RATE as usize);
        while samples.push(0.9).is_ok() {}
        feeds.push(samples);
        assert!(desk.add(Track::new(taken, course, Line::new(aim), aim)));
    }
    let mut out = vec![0.0; 4800 * CHANNELS];
    mixer.fill(&mut out, aim.at);
    assert_eq!(out.last(), Some(&1.0));
}
