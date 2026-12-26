//! Real videos played through the real `ffmpeg`, on clips it makes here:
//! each picture of a clip is one shade of grey that says its number, so
//! what is shown can be checked against the playhead.
//!
//! Without `ffmpeg` these tests say so and pass. With
//! `SOFTLIGHT_REQUIRE_FFMPEG` set (to anything but `0`), they fail instead.

#![cfg(test)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sl_video::{Decoder, Mode, Options, Picture, Pixels, Player, Playhead, Span, Status, Want, find_ffmpeg};

/// Pictures per second of the clips.
const RATE: f64 = 25.0;
/// Luma of picture `n` of a clip: `FIRST + n × STEP`.
const FIRST: u32 = 20;
const STEP: u32 = 2;
/// Longest wait for a picture.
const PATIENCE: Duration = Duration::from_secs(20);

fn ffmpeg() -> Option<PathBuf> {
    let found = find_ffmpeg(std::env::var_os("SOFTLIGHT_FFMPEG"), None, std::env::var_os("PATH"));
    if found.is_none() {
        let required = std::env::var_os("SOFTLIGHT_REQUIRE_FFMPEG").is_some_and(|v| v != "0");
        assert!(!required, "pas de ffmpeg, alors que SOFTLIGHT_REQUIRE_FFMPEG demande ces tests");
        eprintln!("ffmpeg_play : pas de ffmpeg, test sauté");
    }
    found
}

/// Makes a clip of `count` pictures of `size` in `dir`.
fn make(dir: &Path, ffmpeg: &Path, name: &str, size: (u32, u32), count: u32, codec: &[&str]) -> PathBuf {
    let path = dir.join(name);
    let source = format!("color=black:size={}x{}:rate={RATE},format=yuv420p,geq=lum={FIRST}+N*{STEP}:cb=128:cr=128", size.0, size.1);
    let status = Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", &source, "-frames:v", &count.to_string()])
        .args(codec)
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success(), "ffmpeg could not make {name}");
    path
}

/// H.264 without loss, a key picture only every 250: any seek decodes from
/// the start.
const H264: &[&str] = &["-c:v", "libx264", "-qp", "0", "-preset", "ultrafast", "-g", "250"];

struct Bench {
    player: Player,
    span: Span,
    mode: Mode,
    _dir: tempfile::TempDir,
}

impl Bench {
    /// A clip of `count` pictures of `size`, opened.
    fn new(size: (u32, u32), count: u32, name: &str, codec: &[&str]) -> Option<Self> {
        let ffmpeg = ffmpeg()?;
        let dir = tempfile::tempdir().unwrap();
        let path = make(dir.path(), &ffmpeg, name, size, count, codec);
        let options = Options {
            ffmpeg: Some(ffmpeg),
            blocks: true,
            ..Options::default()
        };
        let span = Span::of(Some(f64::from(count) / RATE), 0.0, 1.0);
        Some(Self {
            player: Player::open(path, options),
            span,
            mode: Mode::Loop,
            _dir: dir,
        })
    }

    fn want(&self, head: Playhead, rate: f64) -> Want {
        Want {
            head,
            span: self.span,
            mode: self.mode,
            rate,
            limit: (1920, 1080),
        }
    }

    /// Asks for `head` until its picture (number `picture`) is shown.
    fn until(&mut self, head: Playhead, picture: u32) -> Arc<Picture> {
        let give_up = Instant::now() + PATIENCE;
        let mut last = None;
        loop {
            let want = self.want(head, 0.0);
            if let Some(shown) = self.player.request(&want) {
                let number = number(&shown);
                if number == picture {
                    return shown;
                }
                last = Some(number);
            }
            let status = self.player.status();
            assert!(Instant::now() < give_up, "picture {picture} never shown, last {last:?}, {status:?}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Has the whole clip decoded and kept, so that only what is shown is
    /// checked next, not how long `ffmpeg` takes to start on a busy
    /// computer: a stopped playhead only gets its own picture, so it plays
    /// until pictures come, then waits for the last one (`last`).
    fn decode_all(&mut self, last: u32) {
        let give_up = Instant::now() + PATIENCE;
        while self.play(at(0), 1.0, 0.2).is_empty() {
            assert!(Instant::now() < give_up, "nothing to play: {:?}", self.player.status());
        }
        self.until(at(last), last);
    }

    /// Plays in real time from `head` for `seconds` at `rate`, as the
    /// window does: 60 requests per second. Gives, for each, the picture
    /// the playhead was on and the one shown.
    fn play(&mut self, mut head: Playhead, rate: f64, seconds: f64) -> Vec<(u32, u32)> {
        const FRAME: f64 = 1.0 / 60.0;
        let started = Instant::now();
        let mut seen = Vec::new();
        let mut elapsed = 0.0;
        while elapsed < seconds {
            let want = self.want(head, rate);
            if let Some(shown) = self.player.request(&want) {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a short clip
                let wanted = (want.time() * RATE + 1e-4) as u32;
                seen.push((wanted, number(&shown)));
            }
            head = head.advance(rate * FRAME, self.span, self.mode);
            elapsed += FRAME;
            let next = Duration::from_secs_f64(elapsed);
            std::thread::sleep(next.saturating_sub(started.elapsed()));
        }
        seen
    }
}

/// The number of a picture, from its shade.
fn number(picture: &Picture) -> u32 {
    match picture.pixels() {
        Pixels::Yuv420 { data, .. } => (u32::from(data[0]) - FIRST) / STEP,
        other => panic!("not planes: {other:?}"),
    }
}

fn at(picture: u32) -> Playhead {
    Playhead {
        time: f64::from(picture) / RATE,
        backwards: false,
    }
}

#[test]
fn any_instant_shows_its_picture() {
    // Small: kept in memory whole. Large: one process per seek.
    for size in [(64, 48), (1920, 1080)] {
        let Some(mut bench) = Bench::new(size, 100, "clip.mp4", H264) else { return };
        bench.span = Span::of(Some(4.0), 0.0, 1.0);
        for picture in [0, 40, 7, 99, 98, 50] {
            let shown = bench.until(at(picture), picture);
            assert_eq!(shown.size(), size);
        }
        let middle = Playhead { time: 12.5 / RATE, backwards: false };
        bench.until(middle, 12);
        assert_eq!(bench.player.status(), Status::Playing);
        let clip = bench.player.clip().unwrap();
        assert_eq!((clip.codec.as_str(), clip.size, clip.frames), ("H.264", size, Some(100)));
    }
}

#[test]
fn a_loop_plays_every_picture_in_order_round_after_round() {
    let Some(mut bench) = Bench::new((64, 48), 50, "clip.mp4", H264) else { return };
    bench.decode_all(49);
    bench.until(at(0), 0);
    let seen = bench.play(at(0), 1.0, 5.0);
    let on_time = seen.iter().filter(|(wanted, shown)| wanted == shown).count();
    assert!(on_time * 100 >= seen.len() * 95, "{on_time} of {} on time: {seen:?}", seen.len());
    let rounds = seen.windows(2).filter(|w| w[1].1 < w[0].1).count();
    assert_eq!(rounds, 2, "twice round in five seconds");
}

#[test]
fn a_part_too_big_for_memory_loops_without_a_gap() {
    // 150 Full HD pictures: 466 MB. One process per round, the next one
    // started before the end.
    let Some(mut bench) = Bench::new((1920, 1080), 110, "clip.mp4", H264) else { return };
    bench.until(at(0), 0);
    let seen = bench.play(at(0), 1.0, 9.0);
    let rounds = seen.windows(2).filter(|w| w[1].1 < w[0].1).count();
    assert!(rounds >= 1, "never went round: {seen:?}");
    // A busy computer may be late now and then; never by half a second.
    let late = seen
        .iter()
        .map(|(wanted, shown)| (i64::from(*wanted) - i64::from(*shown)).rem_euclid(110))
        .max();
    assert!(late <= Some(12), "late by {late:?} pictures");
}

#[test]
fn a_ping_pong_comes_back_through_the_same_pictures() {
    let Some(mut bench) = Bench::new((64, 48), 50, "clip.mp4", H264) else { return };
    bench.mode = Mode::PingPong;
    bench.decode_all(49);
    bench.until(at(40), 40);
    let seen = bench.play(at(40), 1.0, 2.0);
    let highest = seen.iter().map(|(_, shown)| *shown).max();
    assert_eq!(highest, Some(49));
    let (_, last) = seen[seen.len() - 1];
    assert!((8..=13).contains(&last), "{last}: ten up, then forty down");
    let on_time = seen.iter().filter(|(wanted, shown)| wanted == shown).count();
    assert!(on_time * 100 >= seen.len() * 95, "{seen:?}");
}

#[test]
fn a_big_ping_pong_is_played_backwards_by_runs() {
    let Some(mut bench) = Bench::new((1920, 1080), 110, "clip.mp4", H264) else { return };
    bench.mode = Mode::PingPong;
    bench.until(at(80), 80);
    let seen = bench.play(at(80), 1.0, 5.0);
    // Up to 109, then back down, close behind the playhead.
    let turned = seen.iter().position(|(_, shown)| *shown == 109);
    assert!(turned.is_some(), "never reached the end: {seen:?}");
    let back = &seen[turned.unwrap()..];
    assert!(back.windows(2).all(|w| w[1].1 <= w[0].1), "one way: {back:?}");
    let (wanted, shown) = back[back.len() - 1];
    assert!(shown < 90 && shown.abs_diff(wanted) <= 12, "{wanted} wanted, {shown} shown");
}

#[test]
fn every_speed_stays_with_the_playhead() {
    let Some(mut bench) = Bench::new((64, 48), 100, "clip.mp4", H264) else { return };
    bench.until(at(99), 99);
    for rate in [0.25, 2.0, 4.0] {
        bench.until(at(0), 0);
        let seen = bench.play(at(0), rate, 0.9);
        let on_time = seen.iter().filter(|(wanted, shown)| wanted == shown).count();
        assert!(on_time * 100 >= seen.len() * 90, "× {rate}: {seen:?}");
    }
}

#[test]
fn a_file_shorter_than_it_says_loops_at_its_real_end() {
    // One second of sound more than pictures: the file is as long as its
    // sound.
    let Some(program) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let silent = make(dir.path(), &program, "muet.mp4", (1920, 1080), 100, H264);
    let path = dir.path().join("clip.mp4");
    let status = Command::new(&program)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(&silent)
        .args(["-f", "lavfi", "-i", "anullsrc", "-t", "5", "-c:v", "copy", "-c:a", "aac"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let options = Options { ffmpeg: Some(program), blocks: true, ..Options::default() };
    let mut player = Player::open(path, options);
    let give_up = Instant::now() + PATIENCE;
    // Its length as it says: five seconds.
    let want = |time: f64| Want {
        head: Playhead { time, backwards: false },
        span: Span::of(Some(5.0), 0.0, 1.0),
        mode: Mode::Once,
        rate: 1.0,
        limit: (1920, 1080),
    };
    let mut time: f64 = 3.6;
    while player.clip().is_none_or(|c| c.frames != Some(100)) {
        assert!(Instant::now() < give_up, "{:?}", player.clip());
        player.request(&want(time.min(4.9)));
        time += 0.01;
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(player.clip().unwrap().duration, Some(4.0));
    // Past the real end: its last picture (a busy computer may still be
    // bringing it).
    let last = loop {
        let shown = player.request(&want(4.9)).map(|p| number(&p));
        if shown == Some(99) || Instant::now() > give_up {
            break shown;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(last, Some(99), "its last picture stays");
}

#[test]
fn smaller_pictures_come_when_less_is_enough() {
    let Some(mut bench) = Bench::new((1920, 1080), 60, "clip.mp4", H264) else { return };
    bench.until(at(10), 10);
    let give_up = Instant::now() + PATIENCE;
    loop {
        let want = Want { limit: (640, 360), ..bench.want(at(10), 0.0) };
        let size = bench.player.request(&want).map(|p| p.size());
        if size == Some((640, 360)) {
            return;
        }
        assert!(Instant::now() < give_up, "{size:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_transparent_video_comes_as_rgba() {
    let Some(program) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mov");
    let source = "color=red@0.5:size=64x48:rate=25,format=rgba";
    let status = Command::new(&program)
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", source, "-frames:v", "10", "-c:v", "qtrle"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let options = Options { ffmpeg: Some(program), blocks: true, ..Options::default() };
    let mut player = Player::open(path, options);
    let want = Want {
        head: at(0),
        span: Span::of(Some(0.4), 0.0, 1.0),
        mode: Mode::Loop,
        rate: 0.0,
        limit: (1920, 1080),
    };
    let give_up = Instant::now() + PATIENCE;
    let picture = loop {
        if let Some(picture) = player.request(&want) {
            break picture;
        }
        assert!(Instant::now() < give_up, "{:?}", player.status());
        std::thread::sleep(Duration::from_millis(2));
    };
    let Pixels::Rgba { data, opaque } = picture.pixels() else { panic!("not RGBA") };
    assert!(!opaque);
    let [r, g, b, a] = [data[0], data[1], data[2], data[3]];
    assert!(r > 250 && g < 5 && b < 5 && a.abs_diff(128) <= 2, "{r} {g} {b} {a}");
}

#[test]
fn a_file_that_is_no_video_says_so() {
    let Some(program) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cassée.mp4");
    std::fs::write(&path, b"pas une video").unwrap();
    let mut player = Player::open(path, Options { ffmpeg: Some(program), blocks: true, ..Options::default() });
    let give_up = Instant::now() + PATIENCE;
    loop {
        let want = Want { head: at(0), span: Span::OPEN, mode: Mode::Loop, rate: 1.0, limit: (640, 360) };
        assert!(player.request(&want).is_none());
        if let Status::Failed(failure) = player.status() {
            assert!(failure.reason().is_some(), "{failure:?}");
            return;
        }
        assert!(Instant::now() < give_up);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_hap_copy_plays_without_ffmpeg() {
    use sl_video::convert::{Conversion, Progress, hap_path};
    let Some(program) = ffmpeg() else { return };
    let encoders = Command::new(&program).args(["-hide_banner", "-encoders"]).output().unwrap();
    if !String::from_utf8_lossy(&encoders.stdout).contains(" hap ") {
        eprintln!("ffmpeg_play : ce ffmpeg n'a pas l'encodeur HAP, test sauté");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    // Sides that are no multiple of 4.
    let source = make(dir.path(), &program, "boucle.mp4", (66, 50), 50, H264);
    let mut conversion = Conversion::start(&source, false, Some(2.0), &program).unwrap();
    let give_up = Instant::now() + PATIENCE;
    let copy = loop {
        match conversion.poll() {
            Progress::Running(share) => assert!(share.is_some_and(|s| (0.0..=1.0).contains(&s))),
            Progress::Done(copy) => break copy,
            Progress::Failed(why) => panic!("{why}"),
        }
        assert!(Instant::now() < give_up);
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(copy, hap_path(&source));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "nothing unfinished left");
    let mut player = Player::open(copy, Options::default());
    let want = Want { head: at(0), span: Span::OPEN, mode: Mode::Loop, rate: 0.0, limit: (640, 360) };
    while player.request(&want).is_none() {
        assert!(Instant::now() < give_up, "{:?}", player.status());
        std::thread::sleep(Duration::from_millis(2));
    }
    let clip = player.clip().unwrap();
    assert_eq!((clip.codec.as_str(), clip.size, clip.frames), ("HAP", (68, 52), Some(50)));
}

#[test]
fn a_conversion_dropped_leaves_nothing() {
    use sl_video::convert::Conversion;
    let Some(program) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let source = make(dir.path(), &program, "boucle.mp4", (1920, 1080), 100, H264);
    let conversion = Conversion::start(&source, false, Some(4.0), &program).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    drop(conversion);
    let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left, ["boucle.mp4"]);
}

#[test]
#[ignore = "a measure, not a check: run it in release with --ignored --nocapture"]
fn cost_of_4k_at_60_pictures_per_second() {
    let Some(program) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("4k60.mp4");
    let status = Command::new(&program)
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=3840x2160:rate=60:duration=8"])
        .args(["-c:v", "libx264", "-preset", "veryfast", "-b:v", "40M", "-pix_fmt", "yuv420p"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let mut player = Player::open(path, Options { ffmpeg: Some(program), blocks: true, ..Options::default() });
    let span = Span::of(Some(8.0), 0.0, 1.0);
    let mut head = Playhead::start(span);
    let started = Instant::now();
    let (mut first, mut shown, mut last, mut longest) = (None, 0u32, 0, 0.0f64);
    let (mut changed_at, mut elapsed) = (Instant::now(), 0.0);
    while elapsed < 16.0 {
        let want = Want { head, span, mode: Mode::Loop, rate: 1.0, limit: (3840, 2160) };
        if let Some(picture) = player.request(&want)
            && picture.serial() != last
        {
            if first.is_some() {
                longest = longest.max(changed_at.elapsed().as_secs_f64());
            }
            first.get_or_insert(started.elapsed());
            last = picture.serial();
            shown += 1;
            changed_at = Instant::now();
        }
        head = head.advance(1.0 / 60.0, span, Mode::Loop);
        elapsed += 1.0 / 60.0;
        std::thread::sleep(Duration::from_secs_f64(elapsed).saturating_sub(started.elapsed()));
    }
    eprintln!("4K60 H.264 : première image après {first:?}, {shown} images montrées en 16 s (960 au plus), plus long trou {longest:.3} s");
}

/// Larger than Full HD, so the graphics card is asked to decode it.
const HEAVY: (u32, u32) = (2560, 1440);

/// Opens `path` with the graphics card allowed and checks a few pictures.
fn plays_with_the_card(path: &Path, program: PathBuf) {
    let options = Options { ffmpeg: Some(program), blocks: true, card: true, ..Options::default() };
    let span = Span::of(Some(30.0 / RATE), 0.0, 1.0);
    let player = Player::open(path.to_path_buf(), options);
    let mut bench = Bench { player, span, mode: Mode::Loop, _dir: tempfile::tempdir().unwrap() };
    for picture in [0, 20, 7, 29] {
        bench.until(at(picture), picture);
    }
    assert_eq!(bench.player.status(), Status::Playing);
}

#[test]
fn a_heavy_video_shows_the_right_pictures_with_the_graphics_card_allowed() {
    // With no card that decodes, `ffmpeg` does it with the processor: the
    // same pictures either way.
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    // What cards decode (they refuse the lossless H.264 of the other clips).
    let codec = ["-c:v", "libx264", "-crf", "1", "-preset", "ultrafast", "-pix_fmt", "yuv420p"];
    let path = make(dir.path(), &ffmpeg, "clip.mp4", HEAVY, 30, &codec);
    plays_with_the_card(&path, ffmpeg);
}

/// A card whose driver fails, made up by a script around `ffmpeg` that
/// stops with an error as soon as the card is asked for.
#[cfg(unix)]
#[test]
fn a_heavy_video_goes_back_to_the_processor_when_the_card_fails() {
    use std::os::unix::fs::PermissionsExt;
    let Some(ffmpeg) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = make(dir.path(), &ffmpeg, "clip.mp4", HEAVY, 30, H264);
    let script = dir.path().join("ffmpeg");
    let asked = dir.path().join("carte-demandee");
    let text = format!(
        "#!/bin/sh\nfor a in \"$@\"; do\n  if [ \"$a\" = -hwaccel ]; then echo x >> '{}'; echo 'carte en panne' >&2; exit 1; fi\ndone\nexec '{}' \"$@\"\n",
        asked.display(),
        ffmpeg.display()
    );
    std::fs::write(&script, text).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    plays_with_the_card(&path, script);
    let times = std::fs::read_to_string(&asked).unwrap().lines().count();
    assert_eq!(times, 1, "asked once, then left alone");
}
