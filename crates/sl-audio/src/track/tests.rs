use std::time::Instant;

use super::*;

/// 1000 frames a second, to count easily.
const RATE: u32 = 1000;

/// A made-up file: frame `n` (from its start) holds `n / 100000` on the
/// left and its opposite on the right; `frames` of them.
struct Fake {
    next: u64,
    last: u64,
    trouble: Option<Failure>,
}

impl Read for Fake {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        let count = usize::try_from(self.last.saturating_sub(self.next)).unwrap().min(bytes.len() / FRAME_BYTES);
        for frame in bytes.as_chunks_mut::<FRAME_BYTES>().0.iter_mut().take(count) {
            #[allow(clippy::cast_precision_loss)]
            let value = self.next as f32 / 100_000.0;
            frame[..4].copy_from_slice(&value.to_le_bytes());
            frame[4..].copy_from_slice(&(-value).to_le_bytes());
            self.next += 1;
        }
        Ok(count * FRAME_BYTES)
    }
}

impl Source for Fake {
    fn trouble(&mut self) -> Option<Failure> {
        self.trouble.take()
    }
}

fn part(start: f64, end: f64, looped: bool) -> Part {
    Part { path: "faux.wav".into(), start, end, looped }
}

/// The first `count` frames (left side, as frame numbers) of `part` played
/// from `from`, in a file of `length` frames.
fn heard(part: &Part, from: f64, length: u64, count: usize) -> Vec<u64> {
    let course = Course::of(part, from, RATE);
    let (_feed, mut samples) = spawn(course, move |at, seconds| {
        let next = frames(at, course.rate);
        let last = seconds.map_or(length, |s| (next + frames(s, course.rate)).min(length));
        Ok(Fake { next, last, trouble: None })
    })
    .unwrap();
    let give_up = Instant::now() + Duration::from_secs(10);
    let mut out = Vec::new();
    while out.len() < count && Instant::now() < give_up {
        match (samples.pop(), samples.is_abandoned()) {
            (Ok(left), _) => {
                while samples.is_empty() {
                    std::thread::yield_now();
                }
                assert_eq!(samples.pop(), Ok(-left), "left and right stay in place");
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                out.push((left * 100_000.0).round() as u64);
            }
            (Err(_), true) => break,
            (Err(_), false) => std::thread::yield_now(),
        }
    }
    out
}

#[test]
fn a_part_plays_once_then_stops() {
    assert_eq!(heard(&part(0.010, 0.020, false), 0.015, 100, 50), [15, 16, 17, 18, 19]);
    assert_eq!(heard(&part(0.0, f64::INFINITY, false), 0.097, 100, 50), [97, 98, 99], "a length not known: to the end");
}

#[test]
fn a_loop_goes_round_without_a_gap() {
    assert_eq!(heard(&part(0.010, 0.014, true), 0.012, 100, 11), [12, 13, 10, 11, 12, 13, 10, 11, 12, 13, 10]);
}

#[test]
fn a_sound_shorter_than_its_picture_ends_in_silence_and_stays_in_step() {
    assert_eq!(heard(&part(0.0, 0.005, true), 0.0, 3, 10), [0, 1, 2, 0, 0, 0, 1, 2, 0, 0]);
    // Longer than what is kept in memory: read again at each turn.
    let long = part(0.0, 25.0, true);
    let twice = heard(&long, 24.999, 25_000, 25_004);
    assert_eq!(twice[..4], [24_999, 0, 1, 2]);
    assert_eq!(twice[25_000..], [24_999, 0, 1, 2]);
}

#[test]
fn the_place_of_each_frame_follows_the_turns() {
    let course = Course::of(&part(1.0, 1.5, true), 1.2, RATE);
    assert_eq!(course.turn_seconds(), Some(0.5));
    for (count, place) in [(0, 1.2), (299, 1.499), (300, 1.0), (800, 1.0), (100_301, 1.001)] {
        assert!((course.position(count) - place).abs() < 1e-9, "{count}");
    }
    let once = Course::of(&part(1.0, 1.5, false), f64::NAN, RATE);
    assert!((once.position(100) - 1.1).abs() < 1e-9 && once.end() == Some(1.5));
}

#[test]
fn nonsense_from_a_show_file_never_breaks_it() {
    for (start, end, from) in [(f64::NAN, f64::NAN, f64::NAN), (5.0, 1.0, -3.0), (-1.0, 0.0, 9.0), (0.0, f64::INFINITY, f64::INFINITY), (2.0, 2.0, 2.0)] {
        let course = Course::of(&part(start, end, true), from, 0);
        assert!(course.position(1000).is_finite(), "{start} {end} {from}");
    }
}

#[test]
fn a_file_without_sound_or_broken_says_why() {
    let course = Course::of(&part(0.0, 1.0, true), 0.0, RATE);
    for why in [Failure::NoSound, Failure::Because("fichier abîmé".to_owned())] {
        let given = why.clone();
        let (feed, samples) = spawn(course, move |_, _| Ok(Fake { next: 0, last: 0, trouble: Some(given.clone()) })).unwrap();
        let give_up = Instant::now() + Duration::from_secs(10);
        while feed.failure().is_none() && Instant::now() < give_up {
            std::thread::yield_now();
        }
        assert_eq!(feed.failure(), Some(why));
        assert!(samples.is_empty());
    }
}

#[test]
fn ffmpeg_s_messages_become_a_reason() {
    assert_eq!(reason("Stream map '0:a:0' matches no streams."), Some(Failure::NoSound));
    assert_eq!(reason("x.mp4: Invalid data found when processing input"), Some(Failure::Because("fichier abîmé ou format inconnu".to_owned())));
    assert_eq!(reason("autre chose"), Some(Failure::Because("son illisible".to_owned())));
    assert_eq!(reason(""), None);
}

#[test]
fn ffmpeg_only_opens_a_local_file() {
    assert!(args(Path::new("http://exemple.fr/a.mp3"), 0.0, None, 48_000).is_err());
    let args = args(Path::new("a.mp3"), 1.5, Some(2.0), 48_000).unwrap();
    let place = |word: &str| args.iter().position(|a| a == word).unwrap();
    assert!(place("-ss") < place("-i") && place("-i") < place("-t"));
}

/// With the real `ffmpeg`: without it these tests say so and pass, unless
/// `SOFTLIGHT_REQUIRE_FFMPEG` is set.
fn ffmpeg() -> Option<PathBuf> {
    let found = sl_video::find_ffmpeg(std::env::var_os("SOFTLIGHT_FFMPEG"), None, std::env::var_os("PATH"));
    let required = std::env::var_os("SOFTLIGHT_REQUIRE_FFMPEG").is_some_and(|v| v != "0");
    assert!(found.is_some() || !required, "ffmpeg is asked for");
    found
}

/// A file made by `ffmpeg` from these arguments.
fn made(ffmpeg: &Path, dir: &Path, name: &str, args: &[&str]) -> PathBuf {
    let path = dir.join(name);
    let status = std::process::Command::new(ffmpeg).args(["-hide_banner", "-loglevel", "error"]).args(args).arg(&path).status().unwrap();
    assert!(status.success(), "{name}");
    path
}

/// Left samples of a track until `count` came or it ended.
fn left_of(samples: &mut Consumer<f32>, feed: &Feed, count: usize) -> Vec<f32> {
    let give_up = Instant::now() + Duration::from_secs(20);
    let mut out = Vec::new();
    while out.len() < count * CHANNELS && feed.failure().is_none() && Instant::now() < give_up {
        match samples.pop() {
            Ok(sample) => out.push(sample),
            Err(_) if samples.is_abandoned() => break,
            Err(_) => std::thread::yield_now(),
        }
    }
    out.into_iter().step_by(CHANNELS).collect()
}

/// Where the sound goes from silence to a tone, in seconds.
fn tone_starts(left: &[f32], rate: u32) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    left.iter().position(|s| s.abs() > 0.05).map_or(f64::NAN, |i| i as f64 / f64::from(rate))
}

/// Half a second of silence then half a second of tone, in a video and in
/// a compressed sound file: found where they are, from any place, and in
/// place again at each turn of a loop.
#[test]
fn real_files_are_read_where_asked_and_looped_in_place() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let tone = "sine=frequency=440:sample_rate=44100:duration=1,volume=enable='lt(t,0.5)':volume=0";
    let video = made(&ffmpeg, dir.path(), "a.mp4", &["-f", "lavfi", "-i", "color=black:size=64x48:rate=25:duration=1", "-f", "lavfi", "-i", tone, "-c:v", "mpeg4", "-c:a", "aac", "-shortest"]);
    let sound = made(&ffmpeg, dir.path(), "a.flac", &["-f", "lavfi", "-i", tone]);
    for path in [video, sound] {
        let part = Part { path: path.clone(), start: 0.0, end: 1.0, looped: true };
        let (feed, mut samples, _) = start(&ffmpeg, &part, 0.25, 48_000).unwrap();
        let left = left_of(&mut samples, &feed, 48_000 * 2);
        assert_eq!(feed.failure(), None);
        assert!((tone_starts(&left, 48_000) - 0.25).abs() < 0.03, "{}: {}", path.display(), tone_starts(&left, 48_000));
        // The second turn begins at 0.75 s.
        let second = tone_starts(&left[48_000 * 3 / 4 + 4800..], 48_000) + 0.1;
        assert!((second - 0.5).abs() < 0.03, "{}: {second}", path.display());
    }
}

#[test]
fn real_files_without_sound_or_broken_are_told_apart() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let mute = made(&ffmpeg, dir.path(), "muet.mp4", &["-f", "lavfi", "-i", "color=black:size=64x48:rate=25:duration=1", "-c:v", "mpeg4"]);
    let broken = dir.path().join("casse.mp4");
    std::fs::write(&broken, vec![7_u8; 5000]).unwrap();
    let why = |path: PathBuf| {
        let part = Part { path, start: 0.0, end: 1.0, looped: true };
        let (feed, mut samples, _) = start(&ffmpeg, &part, 0.0, 48_000).unwrap();
        assert!(left_of(&mut samples, &feed, 10).is_empty());
        feed.failure()
    };
    assert_eq!(why(mute), Some(Failure::NoSound));
    assert_eq!(why(broken), Some(Failure::Because("fichier abîmé ou format inconnu".to_owned())));
    assert_eq!(why(dir.path().join("parti.mp4")), Some(Failure::Because("fichier introuvable".to_owned())));
}
